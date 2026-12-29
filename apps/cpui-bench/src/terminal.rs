//! The terminal engine side of the Terminal window: `rio-vt` runs the PTY, parses the output and
//! keeps the grid, the scrollback, the selection and the reflow; this file starts it, takes
//! snapshots of the visible rows (only the rows that changed are copied), turns cells into drawing
//! data, and sends keys, text, paste and mouse reports through the shared encoder
//! (`term_input.rs`). The window itself is in `terminal_ui.rs`.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use cpui::Waker;
use rio_vt::ansi::CursorShape;
use rio_vt::config::colors::{AnsiColor, NamedColor};
use rio_vt::corcovado::channel::Sender;
use rio_vt::crosswords::grid::Scroll;
use rio_vt::crosswords::grid::row::Row;
use rio_vt::crosswords::pos::{Column, Line, Pos, Side};
use rio_vt::crosswords::square::{ContentTag, Square, Wide};
use rio_vt::crosswords::style::{Style, StyleFlags};
use rio_vt::crosswords::{Crosswords, CrosswordsSize, Mode};
use rio_vt::event::sync::TerminalLock;
use rio_vt::event::{EventListener, Msg, RioEvent, TerminalDamage, WindowId, WindowSize};
use rio_vt::performer::Machine;
use rio_vt::selection::{Selection, SelectionType};
use rio_vt::teletypewriter::create_pty_with_spawn;

use crate::term_input::{MouseMode, MouseTracking};

/// Lines of scrollback kept above the screen.
pub const SCROLLBACK: usize = 10_000;

/// What the reader thread tells the UI: set a flag and wake it, nothing else (the callback runs
/// on the reader thread and must not touch the terminal).
#[derive(Clone)]
pub struct Listener {
    damaged: Arc<AtomicBool>,
    exited: Arc<Mutex<Option<Instant>>>,
    title: Arc<Mutex<Option<String>>>,
    /// Bytes written to the PTY by the engine itself (answers to queries such as cursor position).
    waker: Waker,
    events: Arc<AtomicU64>,
}

impl EventListener for Listener {
    fn send_event(&self, event: RioEvent, _window: WindowId) {
        self.events.fetch_add(1, Ordering::Relaxed);
        match event {
            RioEvent::TerminalDamaged(_) | RioEvent::Render => {
                self.damaged.store(true, Ordering::Release);
                self.waker.wake();
            }
            RioEvent::Title(_, title) => {
                if let Ok(mut slot) = self.title.lock() {
                    *slot = Some(title);
                }
                self.waker.wake();
            }
            RioEvent::ChildExited(..) | RioEvent::CloseTerminal(_) => {
                if let Ok(mut slot) = self.exited.lock() {
                    slot.get_or_insert_with(Instant::now);
                }
                self.damaged.store(true, Ordering::Release);
                self.waker.wake();
            }
            _ => {}
        }
    }
}

/// A cell as the painter needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    pub ch: char,
    pub fg: AnsiColor,
    pub bg: AnsiColor,
    pub flags: StyleFlags,
    pub wide: Wide,
}

/// What `Term::refresh` found.
#[derive(Debug, Default)]
pub struct Refreshed {
    /// Rows to draw again.
    pub dirty: Vec<usize>,
    /// The grid has a different size or the whole screen changed.
    pub full: bool,
}

pub struct Term {
    term: Arc<TerminalLock<Crosswords<Listener>>>,
    tx: Sender<Msg>,
    listener: Listener,
    rows: Vec<Row<Square>>,
    styles: Vec<Vec<Style>>,
    extras: rustc_hash::FxHashMap<u16, rio_vt::crosswords::square::Extras>,
    pub cols: usize,
    pub lines: usize,
    /// Cursor cell (row, column), visible, and the shape, as of the latest refresh.
    pub cursor: (usize, usize),
    pub cursor_visible: bool,
    pub display_offset: usize,
    pub history: usize,
    pub mode: Mode,
    /// The selection as screen cells `(row, col)` start to end (inclusive), as of the latest refresh.
    pub selection: Option<((usize, usize), (usize, usize))>,
    shown_offset: usize,
    _io: std::thread::JoinHandle<(
        Machine<rio_vt::teletypewriter::Pty, Listener>,
        rio_vt::performer::State,
    )>,
}

fn key_cell(c: usize) -> Column {
    Column(c)
}

impl Term {
    /// Starts `command` (or the user's login shell) on a PTY of `cols` x `lines` cells.
    pub fn spawn(
        command: Option<(&str, Vec<String>)>,
        cols: usize,
        lines: usize,
        waker: Waker,
    ) -> std::io::Result<Term> {
        let listener = Listener {
            damaged: Arc::new(AtomicBool::new(true)),
            exited: Arc::new(Mutex::new(None)),
            title: Arc::new(Mutex::new(None)),
            waker,
            events: Arc::new(AtomicU64::new(0)),
        };
        let size = CrosswordsSize::new(cols, lines);
        let term = Arc::new(TerminalLock::new(Crosswords::new(
            size,
            CursorShape::Block,
            listener.clone(),
            WindowId::from(1),
            1,
            SCROLLBACK,
        )));
        let (shell, args) = match command {
            Some((program, args)) => (Some(program), args),
            None => (None, Vec::new()),
        };
        let env = vec![
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("COLORTERM".to_string(), "truecolor".to_string()),
        ];
        let pty = create_pty_with_spawn(
            shell,
            args,
            &None,
            Some(env),
            cols as u16,
            lines as u16,
            0,
            0,
        )?;
        let machine = Machine::new(term.clone(), pty, listener.clone(), WindowId::from(1), 1)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let tx = machine.channel();
        let io = machine.spawn();
        Ok(Term {
            term,
            tx,
            listener,
            rows: Vec::new(),
            styles: Vec::new(),
            extras: Default::default(),
            cols,
            lines,
            cursor: (0, 0),
            cursor_visible: true,
            display_offset: 0,
            history: 0,
            mode: Mode::NONE,
            selection: None,
            shown_offset: 0,
            _io: io,
        })
    }

    pub fn write(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            let _ = self.tx.send(Msg::Input(Cow::Owned(bytes)));
        }
    }

    /// Resizes the grid (reflowing the scrollback) and tells the PTY. Returns how long the
    /// reflow took, in milliseconds.
    pub fn resize(&mut self, cols: usize, lines: usize, px: (u16, u16)) -> f64 {
        let started = Instant::now();
        self.term.lock().resize(CrosswordsSize::new(cols, lines));
        let took = started.elapsed().as_secs_f64() * 1000.0;
        let _ = self.tx.send(Msg::Resize(WindowSize {
            rows: lines as u16,
            cols: cols as u16,
            width: px.0,
            height: px.1,
        }));
        (self.cols, self.lines) = (cols, lines);
        self.rows.clear();
        took
    }

    /// When the child process ended (its output is all parsed by then).
    pub fn exited_at(&self) -> Option<Instant> {
        self.listener.exited.lock().ok().and_then(|slot| *slot)
    }

    pub fn title(&self) -> Option<String> {
        self.listener
            .title
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
    }

    /// Takes the damage the reader raised, copies the rows that changed and says which they are.
    /// `force` redraws everything.
    pub fn refresh(&mut self, force: bool) -> Refreshed {
        let mut term = self.term.lock();
        let offset = term.display_offset();
        let full = force
            || self.rows.is_empty()
            || offset != self.shown_offset
            || self.rows.len() != term.screen_lines();
        let damage = if full {
            TerminalDamage::Full
        } else {
            term.peek_damage_event().unwrap_or(TerminalDamage::Noop)
        };
        term.reset_damage();
        // Without this the reader never raises another damage event.
        term.damage_event_in_flight = false;
        self.listener.damaged.store(false, Ordering::Release);
        term.snapshot_visible(&damage, &mut self.rows, &mut self.styles, &mut self.extras);
        let mut dirty: Vec<usize> = (0..self.rows.len())
            .filter(|&y| self.rows[y].dirty())
            .collect();
        for row in &mut self.rows {
            row.set_dirty(false);
        }
        self.shown_offset = offset;
        self.display_offset = offset;
        self.history = term.history_size();
        self.mode = term.mode();
        self.cols = term.columns();
        self.lines = term.screen_lines();
        let cursor = term.cursor();
        let new_cursor = (
            (cursor.pos.row.0.max(0) as usize).min(self.lines.saturating_sub(1)),
            cursor.pos.col.0.min(self.cols.saturating_sub(1)),
        );
        let visible = offset == 0
            && cursor.content != CursorShape::Hidden
            && self.mode.contains(Mode::SHOW_CURSOR);
        let old_selection = self.selection;
        self.selection = term.selection.as_ref().and_then(|selection| {
            let range = selection.to_range(&term)?;
            // Grid lines count from the top of the screen at offset 0; the view is `offset` lines up.
            let row = |line: i32| (line + offset as i32).clamp(0, self.lines as i32 - 1) as usize;
            Some((
                (row(range.start.row.0), range.start.col.0),
                (row(range.end.row.0), range.end.col.0),
            ))
        });
        drop(term);
        let mut extra = |y: usize| {
            if y < self.rows.len() && !dirty.contains(&y) {
                dirty.push(y);
            }
        };
        if (new_cursor, visible) != (self.cursor, self.cursor_visible) {
            extra(self.cursor.0);
            extra(new_cursor.0);
        }
        if old_selection != self.selection {
            for sel in [old_selection, self.selection].into_iter().flatten() {
                (sel.0.0..=sel.1.0).for_each(&mut extra);
            }
        }
        self.cursor = new_cursor;
        self.cursor_visible = visible;
        dirty.sort_unstable();
        Refreshed {
            dirty,
            full: matches!(damage, TerminalDamage::Full),
        }
    }

    /// The cell at screen position `(row, col)` of the latest snapshot.
    pub fn cell(&self, row: usize, col: usize) -> Option<Cell> {
        let line = self.rows.get(row)?;
        if col >= line.inner.len() {
            return None;
        }
        let square = &line[key_cell(col)];
        let style = match square.content_tag() {
            ContentTag::Codepoint => self
                .styles
                .get(row)
                .and_then(|styles| styles.get(col))
                .copied()
                .unwrap_or_default(),
            ContentTag::BgPalette => Style {
                bg: AnsiColor::Indexed(square.bg_palette_index()),
                ..Style::default()
            },
            ContentTag::BgRgb => {
                let (r, g, b) = square.bg_rgb();
                Style {
                    bg: AnsiColor::Spec(rio_vt::config::colors::ColorRgb { r, g, b }),
                    ..Style::default()
                }
            }
        };
        let ch = match square.content_tag() {
            ContentTag::Codepoint => match square.c() {
                '\0' => ' ',
                c => c,
            },
            _ => ' ',
        };
        Some(Cell {
            ch,
            fg: style.fg,
            bg: style.bg,
            flags: style.flags,
            wide: square.wide(),
        })
    }

    /// The text of screen row `row` (blank cells as spaces, wide spacers skipped).
    pub fn row_text(&self, row: usize) -> String {
        (0..self.cols)
            .filter_map(|col| self.cell(row, col))
            .filter(|cell| cell.wide != Wide::Spacer)
            .map(|cell| cell.ch)
            .collect()
    }

    /// Cells holding something other than a blank, over the whole screen.
    #[cfg(test)]
    pub fn ink(&self) -> usize {
        (0..self.rows.len())
            .map(|row| self.row_text(row).chars().filter(|c| *c != ' ').count())
            .sum()
    }

    // ---- selection and scrollback ------------------------------------------------------------

    fn pos(&self, row: usize, col: usize) -> Pos {
        Pos::new(Line(row as i32 - self.display_offset as i32), Column(col))
    }

    /// Starts a selection at a cell; a double click (`word`) selects the word under it.
    pub fn start_selection(&mut self, row: usize, col: usize, right: bool, word: bool) {
        let side = if right { Side::Right } else { Side::Left };
        let at = self.pos(row, col);
        let kind = if word {
            SelectionType::Semantic
        } else {
            SelectionType::Simple
        };
        self.term.lock().selection = Some(Selection::new(kind, at, side));
    }

    pub fn update_selection(&mut self, row: usize, col: usize, right: bool) {
        let side = if right { Side::Right } else { Side::Left };
        let at = self.pos(row, col);
        if let Some(selection) = self.term.lock().selection.as_mut() {
            selection.update(at, side);
        }
    }

    pub fn clear_selection(&mut self) {
        self.term.lock().selection = None;
    }

    /// A selection that covers at least one cell (a click leaves an empty one).
    pub fn has_selection_text(&self) -> bool {
        self.selection
            .is_some_and(|(start, end)| start != end || self.selected_text().is_some())
    }

    pub fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    pub fn selected_text(&self) -> Option<String> {
        self.term
            .lock()
            .selection_to_string()
            .filter(|text| !text.is_empty())
    }

    /// Scrolls the view by `lines` (positive: up into the scrollback).
    pub fn scroll(&mut self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_to_bottom(&mut self) {
        self.term.lock().scroll_display(Scroll::Bottom);
    }

    pub fn mouse_mode(&self) -> MouseMode {
        let tracking = if self.mode.contains(Mode::MOUSE_MOTION) {
            MouseTracking::Motion
        } else if self.mode.contains(Mode::MOUSE_DRAG) {
            MouseTracking::Drag
        } else if self.mode.contains(Mode::MOUSE_REPORT_CLICK) {
            MouseTracking::Click
        } else {
            MouseTracking::Off
        };
        MouseMode {
            tracking,
            sgr: self.mode.contains(Mode::SGR_MOUSE),
        }
    }

    pub fn app_cursor(&self) -> bool {
        self.mode.contains(Mode::APP_CURSOR)
    }

    pub fn bracketed_paste(&self) -> bool {
        self.mode.contains(Mode::BRACKETED_PASTE)
    }

    pub fn alt_screen(&self) -> bool {
        self.mode.contains(Mode::ALT_SCREEN)
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Shutdown);
    }
}

// ---- colors -----------------------------------------------------------------------------------

/// The sixteen ANSI colors as 0xRRGGBB, for a light and a dark background.
pub const ANSI_LIGHT: [u32; 16] = [
    0x24292f, 0xcf222e, 0x116329, 0x7d4e00, 0x0969da, 0x8250df, 0x1b7c83, 0x6e7781, 0x57606a,
    0xa40e26, 0x1a7f37, 0x9a6700, 0x218bff, 0xa475f9, 0x3192aa, 0x8c959f,
];
pub const ANSI_DARK: [u32; 16] = [
    0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xcba6f7, 0x94e2d5, 0xbac2de, 0x585b70,
    0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
];

/// A cell color as 0xRRGGBB. `default` is what `Foreground` and `Background` stand for.
pub fn resolve(color: AnsiColor, dark: bool, default: u32) -> u32 {
    let palette = if dark { &ANSI_DARK } else { &ANSI_LIGHT };
    match color {
        AnsiColor::Spec(rgb) => u32::from(rgb.r) << 16 | u32::from(rgb.g) << 8 | u32::from(rgb.b),
        AnsiColor::Indexed(n) => indexed(n, palette),
        AnsiColor::Named(named) => {
            let n = named as usize;
            match n {
                0..=15 => palette[n],
                // Dim colors: the normal color.
                n if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize)
                    .contains(&n) =>
                {
                    palette[n - NamedColor::DimBlack as usize]
                }
                _ => default,
            }
        }
    }
}

/// xterm 256-color palette: 16 ANSI, a 6x6x6 cube and 24 grays.
fn indexed(n: u8, ansi: &[u32; 16]) -> u32 {
    match n {
        0..=15 => ansi[n as usize],
        16..=231 => {
            let n = u32::from(n) - 16;
            let level = |v: u32| if v == 0 { 0 } else { 55 + v * 40 };
            level(n / 36) << 16 | level(n / 6 % 6) << 8 | level(n % 6)
        }
        232..=255 => {
            let v = 8 + (u32::from(n) - 232) * 10;
            v << 16 | v << 8 | v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn wait(term: &mut Term, what: &str, done: impl Fn(&Term) -> bool) {
        let started = Instant::now();
        loop {
            term.refresh(false);
            if done(term) {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "timed out: {what}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn run(script: &str, cols: usize, lines: usize) -> Term {
        let command = ("/bin/sh", vec!["-c".to_string(), script.to_string()]);
        Term::spawn(Some((command.0, command.1)), cols, lines, Waker::new(|| {})).unwrap()
    }

    #[test]
    fn output_attributes_and_wide_characters_reach_the_grid() {
        let mut term = run(
            "printf 'plain \\033[1;31mred bold\\033[0m \\033[38;2;1;2;3mtrue\\033[0m \\033[4mul\\033[0m \\346\\227\\245\\n'; sleep 5",
            40,
            5,
        );
        wait(&mut term, "the first line", |t| {
            t.row_text(0).starts_with("plain red bold")
        });
        let red = term.cell(0, 6).unwrap();
        assert_eq!(red.ch, 'r');
        assert!(red.flags.contains(StyleFlags::BOLD));
        assert_eq!(resolve(red.fg, false, 0), ANSI_LIGHT[1]);
        let true_color = term.cell(0, 15).unwrap();
        assert_eq!(resolve(true_color.fg, false, 0), 0x010203);
        let at = term.row_text(0).find(" ul ").unwrap() + 1;
        let underlined = term.cell(0, at).unwrap();
        assert!(underlined.flags.intersects(StyleFlags::ALL_UNDERLINES));
        let wide = (0..40)
            .filter_map(|c| term.cell(0, c))
            .find(|c| c.ch == '\u{65e5}')
            .unwrap();
        assert_eq!(wide.wide, Wide::Wide);
        assert_eq!(term.cursor.0, 1, "the cursor is on the next line");
    }

    #[test]
    fn only_the_changed_rows_are_reported_dirty() {
        let mut term = run(
            "printf 'one\\ntwo\\n'; sleep 0.3; printf 'three\\n'; sleep 5",
            20,
            6,
        );
        wait(&mut term, "two lines", |t| t.row_text(1).starts_with("two"));
        term.refresh(false);
        // Nothing changes for a moment: no rows.
        assert!(term.refresh(false).dirty.is_empty());
        let started = Instant::now();
        let mut seen = Vec::new();
        while !seen.contains(&2) && started.elapsed() < Duration::from_secs(5) {
            seen = term.refresh(false).dirty;
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            seen.contains(&2) && !seen.contains(&0),
            "dirty rows: {seen:?}"
        );
    }

    #[test]
    fn keys_reach_the_program_and_cat_echoes_them() {
        let mut term =
            Term::spawn(Some(("/bin/cat", Vec::new())), 30, 4, Waker::new(|| {})).unwrap();
        term.write(crate::term_input::encode_text("hello"));
        wait(&mut term, "the echo", |t| {
            t.row_text(0).starts_with("hello")
        });
        assert_eq!(term.ink(), 5);
    }

    #[test]
    fn selection_copies_the_cells_and_scrollback_scrolls() {
        let mut term = run(
            "i=0; while [ $i -lt 40 ]; do echo line$i; i=$((i+1)); done; sleep 5",
            20,
            5,
        );
        wait(&mut term, "the last line", |t| {
            t.row_text(3).starts_with("line39") || t.row_text(4).starts_with("line39")
        });
        assert!(term.history > 30);
        term.start_selection(0, 0, false, false);
        term.update_selection(0, 4, true);
        term.refresh(false);
        assert!(term.has_selection());
        let copied = term.selected_text().unwrap();
        assert!(copied.starts_with("line"), "{copied:?}");
        term.clear_selection();
        let bottom = term.row_text(0);
        term.scroll(10);
        term.refresh(false);
        assert_eq!(term.display_offset, 10);
        assert_ne!(term.row_text(0), bottom, "scrolled up into the history");
        term.scroll_to_bottom();
        term.refresh(false);
        assert_eq!(term.display_offset, 0);
    }

    #[test]
    fn resize_reflows_wrapped_lines_and_reports_the_time() {
        let mut term = run(
            "awk 'BEGIN{for(i=1;i<=200;i++) printf \"%03d %s\\n\", i, \"abcdefghijklmnopqrstuvwxyz0123456789\"}'; sleep 5",
            80,
            10,
        );
        wait(&mut term, "the output", |t| {
            t.row_text(8).starts_with("200") || t.row_text(9).starts_with("200")
        });
        let before = term.history;
        let ms = term.resize(20, 10, (0, 0));
        term.refresh(true);
        assert!(ms >= 0.0);
        assert!(
            term.history > before,
            "narrower columns wrap into more lines: {} -> {}",
            before,
            term.history
        );
        assert_eq!(term.cols, 20);
    }

    #[test]
    fn a_finished_command_reports_its_exit() {
        let mut term = run("echo done", 20, 3);
        wait(&mut term, "the exit", |t| t.exited_at().is_some());
        assert!(term.row_text(0).starts_with("done"));
    }

    #[test]
    fn the_login_shell_starts_and_runs_a_command() {
        // `None` is the user's login shell, wrapped in /usr/bin/login on macOS.
        let mut term = Term::spawn(None, 100, 20, Waker::new(|| {})).unwrap();
        term.write(b"echo marker_$((1 + 2))\r".to_vec());
        wait(&mut term, "the shell's answer", |t| {
            (0..t.lines).any(|row| t.row_text(row).starts_with("marker_3"))
        });
    }

    #[test]
    fn colors_resolve_through_the_palette_the_cube_and_the_grays() {
        use rio_vt::config::colors::ColorRgb;
        assert_eq!(
            resolve(AnsiColor::Named(NamedColor::Red), true, 0),
            ANSI_DARK[1]
        );
        assert_eq!(
            resolve(AnsiColor::Named(NamedColor::Foreground), true, 0xabcdef),
            0xabcdef
        );
        assert_eq!(resolve(AnsiColor::Indexed(196), false, 0), 0xff0000);
        assert_eq!(resolve(AnsiColor::Indexed(244), false, 0), 0x808080);
        assert_eq!(
            resolve(AnsiColor::Spec(ColorRgb { r: 9, g: 8, b: 7 }), false, 0),
            0x090807
        );
    }
}
