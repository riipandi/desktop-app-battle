//! The Terminal window (View > Terminal, Ctrl+Backquote) and the terminal scenarios' screen.
//! Rune ships the grid: `rune::grid` paints rows of cells on a monospace grid from `GridRow`s (a
//! row is shaped once and kept while the app hands back the same `Rc`, so a screen where one row
//! changed shapes that row only) and exposes it to accessibility as a terminal. The app builds a
//! `GridRow` from each row `rio-vt` reports dirty, draws the cursor, the selection and the scroll
//! bar, and turns keys, text, paste and mouse events into bytes with the shared encoder.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use rune::{
    Color, Cx, Drag, El, Family, GridRow, Ime, KeyEvent, Phase, SharedWindowSpec, Span, TextStyle,
    Tx, WheelEvent, col, el, grid,
};

use crate::app::{State, window_on_key};
use crate::bench;
use crate::term_input::{self, Mods, MouseButton, MouseEvent, MouseKind};
use crate::terminal::{self, Term};
use crate::theme::Tokens;
use crate::ui::{muted, theme_for};

/// Obel Mono at 13 px on a 17 px line.
pub const FONT_PX: f32 = 13.0;
pub const CELL_H: f32 = 17.0;
const PAD: f32 = 8.0;
const BAR_W: f32 = 10.0;

/// What runs in the terminal: the user's login shell, or a fixed command (the `term-*` scenarios).
#[derive(Clone, Debug)]
pub enum Command {
    Shell,
    Program(String, Vec<String>),
}

pub struct Terminal {
    pub window_open: bool,
    /// A scenario shows the terminal alone in the main window.
    pub scene: bool,
    pub engine: Option<Term>,
    pub rows: Vec<Rc<GridRow>>,
    pub error: Option<String>,
    /// Started on the first poll after a view has measured the window.
    pub pending: Option<Command>,
    /// Columns and lines the last view fits (written by the view).
    pub want: Cell<(usize, usize)>,
    /// A scenario sets the size itself; the view's size is ignored.
    pub fixed: bool,
    pub cell_w: f32,
    built_dark: bool,
    pub started: Option<Instant>,
    /// The last refresh rebuilt rows at this size.
    pub final_marked: bool,
    /// Screen cells holding an `x` (the `term-echo` scenario).
    pub count_x: Option<usize>,
    pub reflow_ms: Option<f64>,
    wheel: f32,
}

impl Terminal {
    pub fn new() -> Terminal {
        Terminal {
            window_open: false,
            scene: false,
            engine: None,
            rows: Vec::new(),
            error: None,
            pending: None,
            want: Cell::new((0, 0)),
            fixed: false,
            cell_w: mono_advance(crate::EMBEDDED_FONTS[3], FONT_PX).unwrap_or(7.8),
            built_dark: false,
            started: None,
            final_marked: false,
            count_x: None,
            reflow_ms: None,
            wheel: 0.0,
        }
    }

    fn running(&self) -> bool {
        self.window_open || self.scene
    }
}

/// The advance of the (monospace) font's glyphs at `px`: the most common `hmtx` advance of its first
/// glyphs over `unitsPerEm`, read from the TrueType tables.
pub fn mono_advance(font: &[u8], px: f32) -> Option<f32> {
    let u16_at = |at: usize| {
        font.get(at..at + 2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
    };
    let u32_at = |at: usize| {
        font.get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let tables = u16_at(4)? as usize;
    let table = |tag: &[u8; 4]| {
        (0..tables).find_map(|i| {
            let record = 12 + i * 16;
            (font.get(record..record + 4)? == tag).then(|| u32_at(record + 8))?
        })
    };
    let units = u16_at(table(b"head")? + 18)? as f32;
    let count = u16_at(table(b"hhea")? + 34)? as usize;
    let hmtx = table(b"hmtx")?;
    let mut seen: Vec<(u16, usize)> = Vec::new();
    for glyph in 0..count.min(512) {
        let advance = u16_at(hmtx + glyph * 4)?;
        if advance == 0 {
            // Combining marks and .notdef.
            continue;
        }
        match seen.iter_mut().find(|(a, _)| *a == advance) {
            Some((_, n)) => *n += 1,
            None => seen.push((advance, 1)),
        }
    }
    let (advance, _) = seen.into_iter().max_by_key(|(_, n)| *n)?;
    (units > 0.0).then(|| px * f32::from(advance) / units)
}

// ---- colors and rows --------------------------------------------------------------------------

fn srgb_decode(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn rgb(v: u32) -> Color {
    let channel = |shift: u32| srgb_decode(((v >> shift) & 0xff) as f32 / 255.0);
    Color {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

struct Palette {
    dark: bool,
    fg: Color,
    bg: Color,
    selection: Color,
    cursor: Color,
}

fn row_style() -> TextStyle {
    TextStyle::new(FONT_PX, 400.0)
        .family(Family::Mono)
        .lh(CELL_H)
}

/// One screen row as a `GridRow`: the narrow cells as a line of styled spans, each wide cell
/// pinned to its column, background runs, the selection and the cursor as fills.
fn build_row(term: &Term, y: usize, p: &Palette) -> Rc<GridRow> {
    let style = row_style();
    let mut text = String::with_capacity(term.cols);
    let mut spans: Vec<Span> = Vec::new();
    let mut pinned: Vec<(u16, u16, String, Color)> = Vec::new();
    let mut fills: Vec<(u16, u16, Color)> = Vec::new();
    for x in 0..term.cols {
        let Some(cell) = term.cell(y, x) else {
            text.push(' ');
            continue;
        };
        let mut fg = terminal::resolve(cell.fg, p.dark).map_or(p.fg, rgb);
        let mut bg = terminal::resolve(cell.bg, p.dark).map(rgb);
        if cell
            .flags
            .contains(rio_vt::crosswords::style::StyleFlags::INVERSE)
        {
            let swapped_bg = bg.unwrap_or(p.fg);
            bg = Some(fg);
            fg = if swapped_bg == fg { p.bg } else { swapped_bg };
            if bg == Some(p.fg) {
                fg = p.bg;
            }
        }
        if cell
            .flags
            .contains(rio_vt::crosswords::style::StyleFlags::DIM)
        {
            fg = fg.alpha(0.6);
        }
        if let Some(bg) = bg {
            match fills.last_mut() {
                Some(last) if last.1 as usize == x && last.2 == bg => last.1 += 1,
                _ => fills.push((x as u16, x as u16 + 1, bg)),
            }
        }
        use rio_vt::crosswords::square::Wide;
        let hidden = cell
            .flags
            .contains(rio_vt::crosswords::style::StyleFlags::HIDDEN);
        match cell.wide {
            Wide::Spacer => text.push(' '),
            Wide::Wide => {
                text.push(' ');
                if !hidden {
                    pinned.push((x as u16, 2, cell.ch.to_string(), fg));
                }
            }
            _ => {
                let start = text.len();
                text.push(if hidden { ' ' } else { cell.ch });
                let bold = cell
                    .flags
                    .contains(rio_vt::crosswords::style::StyleFlags::BOLD);
                let italic = cell
                    .flags
                    .contains(rio_vt::crosswords::style::StyleFlags::ITALIC);
                let underline = cell
                    .flags
                    .intersects(rio_vt::crosswords::style::StyleFlags::ALL_UNDERLINES);
                let mut span = Span::new(start, text.len()).color(fg);
                if bold {
                    span = span.weight(700.0);
                }
                span.italic = italic;
                if underline {
                    span.underline = Some(fg);
                }
                // Neighbours with the same look share a span.
                match spans.last_mut() {
                    Some(last)
                        if last.end as usize == start
                            && last.color == span.color
                            && last.weight == span.weight
                            && last.italic == span.italic
                            && last.underline == span.underline =>
                    {
                        last.end = text.len() as u32;
                    }
                    _ => spans.push(span),
                }
            }
        }
    }
    let mut row = GridRow::new(text, spans, style);
    for (col, width, ch, color) in pinned {
        row = row.cell(col, width, ch, style, color);
    }
    for (start, end, color) in fills {
        row = row.fill(start, end, color);
    }
    if let Some(((r0, c0), (r1, c1))) = term.selection
        && (r0..=r1).contains(&y)
    {
        let start = if y == r0 { c0 } else { 0 };
        let end = if y == r1 { c1 + 1 } else { term.cols };
        row = row.fill(start as u16, end as u16, p.selection);
    }
    if term.cursor_visible && term.cursor.0 == y {
        row = row.fill(term.cursor.1 as u16, term.cursor.1 as u16 + 1, p.cursor);
    }
    Rc::new(row)
}

impl State {
    fn terminal_palette(&self) -> Palette {
        let dark = self.dark_now();
        let t = crate::theme::builtin(
            if dark {
                crate::theme::ThemeChoice::Dark
            } else {
                crate::theme::ThemeChoice::Light
            },
            dark,
        );
        let accent = t.accent.unwrap_or(t.accent_fallback);
        Palette {
            dark,
            fg: t.text,
            bg: t.background,
            selection: accent.alpha(0.35),
            cursor: accent.alpha(0.7),
        }
    }

    /// View > Terminal.
    pub fn open_terminal(&mut self, tx: &mut Tx) {
        if self.terminal.window_open {
            return;
        }
        self.terminal.window_open = true;
        if self.terminal.engine.is_none() && self.terminal.pending.is_none() {
            self.terminal.pending = Some(Command::Shell);
        }
        let spec = SharedWindowSpec::new("terminal", "Terminal", (900.0, 600.0), terminal_view)
            .min_size((480.0, 300.0))
            .chrome(rune::Chrome {
                full_size_content: false,
                ..rune::Chrome::DEFAULT
            })
            .on_key(window_on_key)
            .on_ime(terminal_ime)
            .on_ready(bench::announce_window)
            .on_close(|s: &mut State, _| {
                s.terminal.window_open = false;
                s.sync_policy();
            });
        tx.open_shared_window(spec);
        tx.focus("terminal", false);
    }

    fn start_terminal(&mut self, command: Command, cols: usize, lines: usize) {
        let Some(waker) = self.images.waker.clone() else {
            self.terminal.error = Some("No event loop to wake.".into());
            return;
        };
        let spawn = match command {
            Command::Shell => Term::spawn(None, cols, lines, waker),
            Command::Program(program, args) => {
                Term::spawn(Some((program.as_str(), args)), cols, lines, waker)
            }
        };
        match spawn {
            Ok(term) => {
                self.terminal.started = Some(Instant::now());
                self.terminal.engine = Some(term);
            }
            Err(e) => self.terminal.error = Some(e.to_string()),
        }
    }

    /// Per frame, from `poll`: starts a pending command once the window has been measured, follows
    /// the window size, and rebuilds the rows the engine says changed. True when rows changed.
    pub fn terminal_poll(&mut self) -> bool {
        let t = &mut self.terminal;
        if !t.running() {
            return false;
        }
        let want = t.want.get();
        if t.engine.is_none()
            && want != (0, 0)
            && let Some(command) = t.pending.take()
        {
            self.start_terminal(command, want.0, want.1);
        }
        let dark = self.dark_now();
        let palette = self.terminal_palette();
        let t = &mut self.terminal;
        let Some(engine) = t.engine.as_mut() else {
            return false;
        };
        if !t.fixed && want != (0, 0) && want != (engine.cols, engine.lines) {
            t.reflow_ms = Some(engine.resize(want.0, want.1, (0, 0)));
        }
        let theme_changed = t.built_dark != dark;
        if !engine.damaged() && t.rows.len() == engine.lines && !theme_changed {
            return false;
        }
        let refreshed = engine.refresh(theme_changed);
        t.built_dark = dark;
        if refreshed.full || t.rows.len() != engine.lines {
            t.rows = (0..engine.lines)
                .map(|y| build_row(engine, y, &palette))
                .collect();
        } else {
            for y in refreshed.dirty {
                t.rows[y] = build_row(engine, y, &palette);
            }
        }
        if t.count_x.is_some() {
            t.count_x = Some(
                (0..engine.lines)
                    .map(|y| engine.row_text(y).matches('x').count())
                    .sum(),
            );
        }
        if engine.exited_at().is_some() {
            t.final_marked = true;
        }
        bench::mark_rows_landed();
        true
    }

    /// The terminal's size changed to `cols` x `lines` (the `term-resize` scenario): reflow, then
    /// build every row again. Returns the reflow time in milliseconds.
    pub fn terminal_resize(&mut self, cols: usize, lines: usize) -> Option<f64> {
        let palette = self.terminal_palette();
        let t = &mut self.terminal;
        let engine = t.engine.as_mut()?;
        let ms = engine.resize(cols, lines, (0, 0));
        engine.refresh(true);
        t.rows = (0..engine.lines)
            .map(|y| build_row(engine, y, &palette))
            .collect();
        t.reflow_ms = Some(ms);
        bench::mark_rows_landed();
        Some(ms)
    }

    // ---- input ----------------------------------------------------------------------------------

    fn terminal_write(&mut self, bytes: Vec<u8>) {
        if let Some(engine) = self.terminal.engine.as_mut() {
            engine.scroll_to_bottom();
            engine.write(bytes);
        }
    }

    /// A key pressed with the terminal focused. Cmd shortcuts belong to the app (copy, paste); the
    /// rest becomes the bytes a terminal program expects.
    pub fn terminal_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        use term_input::Key as K;
        let Some(engine) = self.terminal.engine.as_mut() else {
            return false;
        };
        let mods = Mods {
            shift: ev.mods.shift,
            alt: ev.mods.alt,
            ctrl: ev.mods.ctrl,
            meta: ev.mods.cmd && cfg!(target_os = "macos"),
        };
        let app_cursor = engine.app_cursor();
        let bytes = match &ev.key {
            rune::Key::Command('c') => {
                if let Some(text) = engine.selected_text() {
                    tx.copy(text);
                }
                return true;
            }
            // Rune's `on_paste` runs only on the root element, so the terminal reads the clipboard.
            rune::Key::Command('v') => {
                tx.read_clipboard(|s: &mut State, content, _| s.terminal_paste(content.text()));
                return true;
            }
            // Other Cmd chords are the app's.
            rune::Key::Command(_) => return false,
            rune::Key::Text(text) => {
                if (mods.ctrl || mods.alt) && text.chars().count() == 1 {
                    let c = text.chars().next().unwrap_or(' ');
                    term_input::encode_key(K::Char(c), mods, app_cursor)
                } else {
                    term_input::encode_text(text)
                }
            }
            rune::Key::Enter => term_input::encode_key(K::Enter, mods, app_cursor),
            rune::Key::Tab => term_input::encode_key(K::Tab, mods, app_cursor),
            rune::Key::Backspace => term_input::encode_key(K::Backspace, mods, app_cursor),
            rune::Key::Escape => term_input::encode_key(K::Escape, mods, app_cursor),
            rune::Key::Up => term_input::encode_key(K::Up, mods, app_cursor),
            rune::Key::Down => term_input::encode_key(K::Down, mods, app_cursor),
            rune::Key::Left => term_input::encode_key(K::Left, mods, app_cursor),
            rune::Key::Right => term_input::encode_key(K::Right, mods, app_cursor),
            rune::Key::Home => term_input::encode_key(K::Home, mods, app_cursor),
            rune::Key::End => term_input::encode_key(K::End, mods, app_cursor),
            rune::Key::PageUp if mods.shift => {
                engine.scroll(i32::try_from(engine.lines).unwrap_or(24) - 1);
                return true;
            }
            rune::Key::PageDown if mods.shift => {
                engine.scroll(-(i32::try_from(engine.lines).unwrap_or(24) - 1));
                return true;
            }
            rune::Key::PageUp => term_input::encode_key(K::PageUp, mods, app_cursor),
            rune::Key::PageDown => term_input::encode_key(K::PageDown, mods, app_cursor),
            rune::Key::Insert => term_input::encode_key(K::Insert, mods, app_cursor),
            rune::Key::Delete => term_input::encode_key(K::Delete, mods, app_cursor),
            rune::Key::Function(n) => term_input::encode_key(K::F(*n), mods, app_cursor),
            _ => return false,
        };
        if bytes.is_empty() {
            return false;
        }
        self.terminal_write(bytes);
        true
    }

    pub fn terminal_paste(&mut self, text: &str) {
        let bracketed = self
            .terminal
            .engine
            .as_ref()
            .is_some_and(Term::bracketed_paste);
        self.terminal_write(term_input::encode_paste(text, bracketed));
    }

    fn cell_at(&self, x: f32, y: f32) -> (usize, usize, bool) {
        let t = &self.terminal;
        let (cols, lines) = t.engine.as_ref().map_or((1, 1), |e| (e.cols, e.lines));
        let fx = (x / t.cell_w).max(0.0);
        let col = (fx as usize).min(cols.saturating_sub(1));
        let row = ((y / CELL_H).max(0.0) as usize).min(lines.saturating_sub(1));
        (row, col, fx.fract() > 0.5)
    }

    fn terminal_drag(&mut self, d: &Drag) {
        let (row, col, right) = self.cell_at(d.x, d.y);
        let Some(engine) = self.terminal.engine.as_mut() else {
            return;
        };
        let mode = engine.mouse_mode();
        if mode.tracking != term_input::MouseTracking::Off {
            // The program asked for the mouse: report it (Shift keeps selection for the app).
            let kind = match d.phase {
                Phase::Down => MouseKind::Press(MouseButton::Left),
                Phase::Move => MouseKind::Move(Some(MouseButton::Left)),
                Phase::Up => MouseKind::Release(MouseButton::Left),
            };
            let bytes = term_input::encode_mouse(
                MouseEvent {
                    kind,
                    mods: Mods::NONE,
                    col: col as u32,
                    row: row as u32,
                },
                mode,
            );
            engine.write(bytes);
            return;
        }
        match d.phase {
            Phase::Down => {
                engine.clear_selection();
                engine.start_selection(row, col, right, d.clicks >= 2);
            }
            Phase::Move => engine.update_selection(row, col, right),
            Phase::Up => {}
        }
        self.terminal.engine.as_mut().map(|e| e.refresh(false));
        self.terminal.final_marked = self.terminal.final_marked
            && self
                .terminal
                .engine
                .as_ref()
                .is_some_and(|e| e.exited_at().is_some());
    }

    fn terminal_wheel(&mut self, e: &WheelEvent) {
        let t = &mut self.terminal;
        t.wheel += e.dy / CELL_H;
        let lines = t.wheel as i32;
        if lines == 0 {
            return;
        }
        t.wheel -= lines as f32;
        if let Some(engine) = t.engine.as_mut() {
            engine.scroll(lines);
        }
    }
}

/// Composed text (Japanese, Pinyin, dead keys) goes to the shell when it commits.
pub fn terminal_ime(s: &mut State, ime: &Ime, _tx: &mut Tx) -> bool {
    if let Ime::Commit(text) = ime {
        s.terminal_write(term_input::encode_text(text));
        return true;
    }
    false
}

// ---- views ------------------------------------------------------------------------------------

pub fn terminal_view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    s.reduced_motion.set(cx.is_reduced_motion());
    let (w, h) = cx.window_size();
    col()
        .w_full()
        .h_full()
        .fill(t.background)
        .child(content(s, t, w, h))
}

/// The grid, the cursor's input-method anchor and the scroll bar, filling `width` x `height`.
pub fn content(s: &State, t: &Tokens, width: f32, height: f32) -> El {
    let term = &s.terminal;
    if let Some(error) = &term.error {
        return col()
            .key("terminal")
            .grow(1.0)
            .center()
            .gap(t.space_sm)
            .child(crate::ui::title(t, 1.0, "Could not start the shell."))
            .child(muted(t, 1.0, error.clone()));
    }
    let cols = (((width - 2.0 * PAD - BAR_W) / term.cell_w).floor() as usize).max(8);
    let lines = (((height - 2.0 * PAD) / CELL_H).floor() as usize).max(3);
    term.want.set((cols, lines));
    let (show_cols, show_lines) = term
        .engine
        .as_ref()
        .map_or((cols, lines), |e| (e.cols, e.lines));
    let (gw, gh) = (show_cols as f32 * term.cell_w, show_lines as f32 * CELL_H);
    let screen = grid(show_cols as u16, term.cell_w, CELL_H, term.rows.clone())
        .key("terminal-grid")
        .w(gw)
        .h(gh);
    let mut stack = el().w(gw).h(gh).child(screen);
    if let Some(e) = &term.engine
        && e.cursor_visible
    {
        // Where the input method puts its candidate window, and Option acts as Alt.
        stack = stack.child(
            el().absolute(e.cursor.1 as f32 * term.cell_w, e.cursor.0 as f32 * CELL_H)
                .size(term.cell_w, CELL_H)
                .ime_cursor()
                .ime_option_as_alt(true)
                .ime_purpose(rune::ImePurpose::Terminal),
        );
    }
    let body = stack
        .on_drag(|s: &mut State, d: &mut Drag, _| s.terminal_drag(d))
        .on_wheel(|s: &mut State, e: WheelEvent, _| {
            s.terminal_wheel(&e);
            true
        });
    let bar = scroll_bar(s, t, gh);
    let status = term
        .engine
        .as_ref()
        .map(|e| {
            format!(
                "{} × {} · {} lines of scrollback",
                e.cols, e.lines, e.history
            )
        })
        .unwrap_or_default();
    col()
        .key("terminal")
        .role("group")
        .label(if status.is_empty() {
            "Terminal".to_string()
        } else {
            format!("Terminal, {status}")
        })
        .focusable(true)
        .focus_ring(0.0, 0.0, t.border)
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .padding(PAD)
        .on_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| s.terminal_key(ev, tx))
        .child(rune::row().gap(0.0).child(body).child(bar))
}

/// A scroll bar for the scrollback: Rune's `ScrollBar` needs a scroll container, and the terminal
/// scrolls by `display_offset` inside the engine, so this one is drawn by hand (no fade, no
/// hover widening).
fn scroll_bar(s: &State, t: &Tokens, height: f32) -> El {
    let (offset, history, lines) = s
        .terminal
        .engine
        .as_ref()
        .map_or((0, 0, 1), |e| (e.display_offset, e.history, e.lines));
    let track = el().key("terminal-scroll").w(BAR_W).h(height);
    if history == 0 {
        return track;
    }
    let total = (history + lines) as f32;
    let thumb_h = (height * lines as f32 / total).max(24.0).min(height);
    let top = (height - thumb_h) * (1.0 - offset as f32 / history as f32);
    track
        .role("scrollbar")
        .label("Scrollback")
        .child(
            el().absolute(2.0, top)
                .size(BAR_W - 4.0, thumb_h)
                .radius((BAR_W - 4.0) / 2.0)
                .fill(t.text_muted.alpha(0.5)),
        )
        .on_drag(move |s: &mut State, d: &mut Drag, _| {
            // The thumb follows the pointer: its centre is at the pointer's height.
            let free = (height - thumb_h).max(1.0);
            let from_top = ((d.y - thumb_h / 2.0) / free).clamp(0.0, 1.0);
            let target = ((1.0 - from_top) * history as f32).round() as i32;
            if let Some(e) = s.terminal.engine.as_mut() {
                let delta = target - e.display_offset as i32;
                e.scroll(delta);
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obel_mono_has_a_whole_advance_at_13_px() {
        let advance = mono_advance(crate::EMBEDDED_FONTS[3], FONT_PX).expect("the font's tables");
        assert!(
            (6.5..9.5).contains(&advance),
            "a monospace advance at 13 px is about 0.6 em: {advance}"
        );
    }

    #[test]
    fn scrollback_is_ten_thousand_lines() {
        assert_eq!(crate::terminal::SCROLLBACK, 10_000);
    }

    #[test]
    fn view_terminal_has_a_ctrl_backquote_accelerator() {
        assert!(crate::keymap::shortcut("show_terminal").is_some());
    }
}
