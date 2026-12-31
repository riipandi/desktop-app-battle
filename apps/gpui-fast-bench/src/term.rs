//! The terminal engine without any UI: `rio-vt` 0.6.0 (grid, parser, scrollback, selection,
//! reflow, and the PTY with its reader thread). Follows `docs/research/terminal-engine.md`.
//! The reader thread parses PTY output into the grid and tells the UI through `Wake`; the UI
//! takes a snapshot of the rows that changed (`sync`) and draws them.

use std::borrow::Cow;
use std::sync::Arc;

use rio_vt::ansi::CursorShape;
use rio_vt::config::colors::AnsiColor;
use rio_vt::crosswords::grid::Scroll;
use rio_vt::crosswords::pos::{Column, Line, Pos, Side};
use rio_vt::crosswords::square::{Square, Wide};
use rio_vt::crosswords::style::{Style, StyleFlags};
use rio_vt::crosswords::{Crosswords, CrosswordsSize, Mode};
use rio_vt::event::sync::TerminalLock;
use rio_vt::event::{EventListener, Msg, RioEvent, TerminalDamage, WindowId, WindowSize};
use rio_vt::performer::Machine;
use rio_vt::selection::{Selection, SelectionType};
use rio_vt::teletypewriter::create_pty_with_spawn;

use crate::term_input::{MouseMode, MouseTracking};

/// Lines of scrollback.
pub const SCROLLBACK: usize = 10_000;

/// Runs on the PTY reader thread: sends a message on a channel, nothing else. `wake` is bounded
/// to one message, so a flood of output is one pending wake-up, not a queue.
#[derive(Clone)]
pub struct Wake {
    wake: async_channel::Sender<()>,
    exit: async_channel::Sender<std::time::Instant>,
}

impl Wake {
    pub fn new(
        wake: async_channel::Sender<()>,
        exit: async_channel::Sender<std::time::Instant>,
    ) -> Self {
        Self { wake, exit }
    }
}

impl EventListener for Wake {
    fn send_event(&self, event: RioEvent, _: WindowId) {
        match event {
            RioEvent::TerminalDamaged(_) | RioEvent::Render => {
                self.wake.try_send(()).ok();
            }
            // The command ended: the reader has parsed everything it wrote.
            RioEvent::ChildExited(..) => {
                self.exit.try_send(std::time::Instant::now()).ok();
            }
            _ => {}
        }
    }
}

/// One cell as the UI draws it.
#[derive(Clone, Copy)]
pub struct Cell {
    pub ch: char,
    pub wide: Wide,
    pub style: Style,
}

pub struct Terminal {
    term: Arc<TerminalLock<Crosswords<Wake>>>,
    tx: rio_vt::corcovado::channel::Sender<Msg>,
    rows: Vec<rio_vt::crosswords::grid::row::Row<Square>>,
    styles: Vec<Vec<Style>>,
    extras: rustc_hash::FxHashMap<u16, rio_vt::crosswords::square::Extras>,
    _io: std::thread::JoinHandle<(
        Machine<rio_vt::teletypewriter::Pty, Wake>,
        rio_vt::performer::State,
    )>,
}

/// Cursor and scroll state read together under one lock.
#[derive(Clone, Copy, Default)]
pub struct Status {
    pub cursor: Option<(usize, usize)>,
    pub app_cursor: bool,
    pub bracketed_paste: bool,
    pub mouse: Option<MouseMode>,
    pub history: usize,
    pub display_offset: usize,
}

impl Terminal {
    /// Starts `command` (or the user's login shell) on a PTY of `cols` x `rows` cells.
    pub fn spawn(
        command: Option<(&str, Vec<String>)>,
        cols: u16,
        rows: u16,
        wake: Wake,
    ) -> std::io::Result<Self> {
        let size = CrosswordsSize::new(cols as usize, rows as usize);
        let term = Arc::new(TerminalLock::new(Crosswords::new(
            size,
            CursorShape::Block,
            wake.clone(),
            WindowId::from(1),
            1,
            SCROLLBACK,
        )));
        let (shell, args) = command.map_or((None, Vec::new()), |(shell, args)| (Some(shell), args));
        let env = vec![
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("COLORTERM".to_string(), "truecolor".to_string()),
        ];
        let pty = create_pty_with_spawn(shell, args, &None, Some(env), cols, rows, 0, 0)?;
        let machine = Machine::new(term.clone(), pty, wake, WindowId::from(1), 1)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let tx = machine.channel();
        Ok(Self {
            term,
            tx,
            rows: Vec::new(),
            styles: Vec::new(),
            extras: Default::default(),
            _io: machine.spawn(),
        })
    }

    pub fn write(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            self.tx.send(Msg::Input(Cow::Owned(bytes))).ok();
        }
    }

    /// Reflows the grid (and its scrollback) and tells the PTY the new size.
    pub fn resize(&self, cols: u16, rows: u16, width: u16, height: u16) {
        self.term
            .lock()
            .resize(CrosswordsSize::new(cols as usize, rows as usize));
        self.tx
            .send(Msg::Resize(WindowSize {
                rows,
                cols,
                width,
                height,
            }))
            .ok();
    }

    pub fn size(&self) -> (usize, usize) {
        let term = self.term.lock();
        (term.columns(), term.screen_lines())
    }

    /// Takes the damage, copies the rows that changed into the snapshot and returns their
    /// indices (all rows after a resize or a scroll). Empty means nothing to redraw.
    pub fn sync(&mut self) -> Vec<usize> {
        let mut term = self.term.lock();
        let damage = if self.rows.is_empty() {
            TerminalDamage::Full
        } else {
            term.peek_damage_event().unwrap_or_default()
        };
        term.reset_damage();
        // Without this the reader never wakes the UI again.
        term.damage_event_in_flight = false;
        term.snapshot_visible(&damage, &mut self.rows, &mut self.styles, &mut self.extras);
        let dirty = (0..self.rows.len())
            .filter(|&index| self.rows[index].dirty())
            .collect();
        for row in &mut self.rows {
            row.set_dirty(false);
        }
        dirty
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// The cells of snapshot row `y`.
    pub fn row(&self, y: usize) -> Vec<Cell> {
        let (Some(row), Some(styles)) = (self.rows.get(y), self.styles.get(y)) else {
            return Vec::new();
        };
        (0..row.inner.len())
            .map(|x| {
                let square = row[Column(x)];
                Cell {
                    ch: square.c(),
                    wide: square.wide(),
                    style: styles.get(x).copied().unwrap_or_else(|| Style {
                        fg: AnsiColor::Named(rio_vt::config::colors::NamedColor::Foreground),
                        bg: AnsiColor::Named(rio_vt::config::colors::NamedColor::Background),
                        underline_color: None,
                        flags: StyleFlags::empty(),
                    }),
                }
            })
            .collect()
    }

    pub fn status(&self) -> Status {
        let term = self.term.lock();
        let cursor = term.cursor();
        let mode = term.mode();
        let tracking = if mode.contains(Mode::MOUSE_MOTION) {
            MouseTracking::Motion
        } else if mode.contains(Mode::MOUSE_DRAG) {
            MouseTracking::Drag
        } else if mode.intersects(Mode::MOUSE_REPORT_CLICK | Mode::MOUSE_REPORT_X10) {
            MouseTracking::Click
        } else {
            MouseTracking::Off
        };
        Status {
            cursor: (cursor.content != CursorShape::Hidden)
                .then(|| (cursor.pos.col.0, cursor.pos.row.0.max(0) as usize)),
            app_cursor: mode.contains(Mode::APP_CURSOR),
            bracketed_paste: mode.contains(Mode::BRACKETED_PASTE),
            mouse: (tracking != MouseTracking::Off).then_some(MouseMode {
                tracking,
                sgr: mode.contains(Mode::SGR_MOUSE),
            }),
            history: term.history_size(),
            display_offset: term.display_offset(),
        }
    }

    /// Scrolls the view by `lines` (positive goes back into the history).
    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_to_bottom(&self) {
        self.term.lock().scroll_display(Scroll::Bottom);
    }

    /// The grid line under visible row `row` (negative in the scrollback).
    fn line_at(term: &Crosswords<Wake>, row: usize) -> Line {
        Line(row as i32 - term.display_offset() as i32)
    }

    /// Starts a selection at the cell (`row`, `col`) of the visible rows.
    pub fn select_start(&self, row: usize, col: usize, right_half: bool) {
        let mut term = self.term.lock();
        let pos = Pos::new(Self::line_at(&term, row), Column(col));
        let side = if right_half { Side::Right } else { Side::Left };
        term.selection = Some(Selection::new(SelectionType::Simple, pos, side));
    }

    pub fn select_update(&self, row: usize, col: usize, right_half: bool) {
        let mut term = self.term.lock();
        let pos = Pos::new(Self::line_at(&term, row), Column(col));
        let side = if right_half { Side::Right } else { Side::Left };
        if let Some(selection) = term.selection.as_mut() {
            selection.update(pos, side);
        }
    }

    pub fn select_all(&self) {
        let mut term = self.term.lock();
        let top = Line(-(term.history_size() as i32));
        let bottom = Line(term.screen_lines() as i32 - 1);
        let last = Column(term.columns().saturating_sub(1));
        let mut selection =
            Selection::new(SelectionType::Simple, Pos::new(top, Column(0)), Side::Left);
        selection.update(Pos::new(bottom, last), Side::Right);
        term.selection = Some(selection);
    }

    pub fn clear_selection(&self) {
        self.term.lock().selection = None;
    }

    pub fn selected_text(&self) -> Option<String> {
        self.term.lock().selection_to_string()
    }

    /// Per visible row, the selected column range `(first, last)`, if any.
    pub fn selection_spans(&self) -> Vec<Option<(usize, usize)>> {
        let term = self.term.lock();
        let rows = term.screen_lines();
        let columns = term.columns();
        let Some(range) = term
            .selection
            .as_ref()
            .and_then(|selection| selection.to_range(&term))
        else {
            return vec![None; rows];
        };
        (0..rows)
            .map(|row| {
                let line = Self::line_at(&term, row);
                let mut first = None;
                let mut last = 0;
                for col in 0..columns {
                    if range.contains(Pos::new(line, Column(col))) {
                        first.get_or_insert(col);
                        last = col;
                    }
                }
                first.map(|first| (first, last))
            })
            .collect()
    }

    /// The text of visible row `y` (trailing blanks trimmed), for tests.
    #[cfg(test)]
    pub fn row_text(&self, y: usize) -> String {
        let text: String = self
            .row(y)
            .iter()
            .filter(|cell| cell.wide != Wide::Spacer)
            .map(|cell| if cell.ch == '\0' { ' ' } else { cell.ch })
            .collect();
        text.trim_end().to_string()
    }

    /// All visible rows as text.
    #[cfg(test)]
    pub fn screen_text(&self) -> String {
        (0..self.rows.len())
            .map(|y| self.row_text(y))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.tx.send(Msg::Shutdown).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn run(
        command: &str,
        args: &[&str],
        cols: u16,
        rows: u16,
    ) -> (Terminal, async_channel::Receiver<()>) {
        let (sender, receiver) = async_channel::bounded(1);
        let terminal = Terminal::spawn(
            Some((command, args.iter().map(|arg| arg.to_string()).collect())),
            cols,
            rows,
            Wake::new(sender, async_channel::unbounded().0),
        )
        .expect("spawn");
        (terminal, receiver)
    }

    /// Syncs until `done` holds for the screen text or 5 s pass.
    fn wait(terminal: &mut Terminal, done: impl Fn(&str) -> bool) -> String {
        let started = Instant::now();
        loop {
            terminal.sync();
            let text = terminal.screen_text();
            if done(&text) || started.elapsed() > Duration::from_secs(5) {
                return text;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn output_colors_and_wide_characters_reach_the_grid() {
        let (mut terminal, _) = run(
            "/bin/sh",
            &[
                "-c",
                "printf 'plain \\033[1;31mred\\033[0m \\346\\227\\245\\n'; sleep 1",
            ],
            40,
            5,
        );
        let text = wait(&mut terminal, |text| text.contains("red"));
        assert!(text.starts_with("plain red \u{65e5}"), "{text:?}");
        // The cells of "red" are bold and not the default foreground.
        let cells = terminal.row(0);
        assert!(cells[6].style.flags.contains(StyleFlags::BOLD));
        assert!(matches!(
            cells[6].style.fg,
            AnsiColor::Named(_) | AnsiColor::Indexed(_)
        ));
        assert!(cells.iter().any(|cell| cell.wide == Wide::Wide));
    }

    #[test]
    fn typed_input_is_echoed_and_only_changed_rows_are_dirty() {
        let (mut terminal, _) = run("/bin/cat", &[], 40, 5);
        terminal.sync();
        terminal.write(b"hello\n".to_vec());
        let text = wait(&mut terminal, |text| text.starts_with("hello\nhello"));
        assert!(text.starts_with("hello\nhello"), "{text:?}");
        // Nothing changed since the last sync: no dirty rows.
        std::thread::sleep(Duration::from_millis(50));
        terminal.sync();
        assert!(terminal.sync().is_empty());
        terminal.write(b"x".to_vec());
        let started = Instant::now();
        let mut dirty = Vec::new();
        while dirty.is_empty() && started.elapsed() < Duration::from_secs(3) {
            dirty = terminal.sync();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!dirty.is_empty() && dirty.len() < 5, "{dirty:?}");
    }

    #[test]
    fn scrollback_selection_and_resize_reflow() {
        let (mut terminal, _) = run(
            "/bin/sh",
            &[
                "-c",
                "i=0; while [ $i -lt 100 ]; do echo line-$i; i=$((i+1)); done; sleep 2",
            ],
            20,
            5,
        );
        wait(&mut terminal, |text| text.contains("line-99"));
        let status = terminal.status();
        assert!(status.history >= 90, "history {}", status.history);
        terminal.scroll(10);
        terminal.sync();
        assert_eq!(terminal.status().display_offset, 10);
        // Select the first visible row and copy it.
        terminal.select_start(0, 0, false);
        terminal.select_update(0, 19, true);
        let copied = terminal.selected_text().expect("a selection");
        assert!(copied.starts_with("line-"), "{copied:?}");
        assert!(terminal.selection_spans()[0].is_some());
        terminal.clear_selection();
        assert!(terminal.selected_text().is_none());
        // Resizing keeps the size the engine reports in step.
        terminal.resize(40, 10, 0, 0);
        assert_eq!(terminal.size(), (40, 10));
    }
}
