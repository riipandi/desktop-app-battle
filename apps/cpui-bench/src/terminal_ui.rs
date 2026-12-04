//! The Terminal window (View > Terminal, Ctrl+Backquote): a grid of cells from `rio-vt`, drawn in
//! Obel Mono 13 px. cpui repaints a custom area only when its revision changes, so each screen row
//! is an area of its own and only the rows the engine marked dirty (and the rows the cursor or the
//! selection touched) are painted again. Input arrives through one focusable area on top of the
//! rows; keys, text and paste go through the shared encoder (`term_input.rs`).

use std::time::{Duration, Instant};

use cpui::{Color, Font, Frame, IconName, Key, Rect, Shortcut, Sizing, Stroke, Ui, Waker};

use crate::cmd::Cmd;
use crate::term_input::{
    self as ti, Mods, MouseButton, MouseEvent, MouseKind, encode_key, encode_mouse, encode_paste,
    encode_text,
};
use crate::terminal::{Cell, SCROLLBACK, Term, resolve};
use rio_vt::crosswords::square::Wide;
use rio_vt::crosswords::style::StyleFlags;

/// Tags of the custom areas: row `y` is `TAG_ROW + y`.
pub const TAG_ROW: u32 = 300;
pub const TAG_ROW_END: u32 = TAG_ROW + 199;
pub const TAG_INPUT: u32 = 500;

pub const FONT_SIZE: f32 = 13.0;
pub const CELL_HEIGHT: f32 = 18.0;
const BASELINE: f32 = 13.5;
const PAD: f32 = 8.0;
const HEADER: f32 = 44.0;
const MIN_COLS: usize = 20;
const MIN_ROWS: usize = 4;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// A keystroke of `term-echo`: where the glyph will appear and when it was sent.
#[derive(Debug)]
pub struct EchoProbe {
    pub row: usize,
    pub col: usize,
    pub ch: char,
    pub at: Instant,
    pub visible: Option<Instant>,
}

pub struct TerminalState {
    pub term: Option<Term>,
    /// A fixed command (the scenarios); the login shell when none.
    pub command: Option<(String, Vec<String>)>,
    pub error: Option<String>,
    waker: Option<Waker>,
    cell_w: f32,
    /// The rectangle of the first row's area at its latest paint, and the number of rows drawn.
    area: Option<Rect>,
    row_rev: Vec<u64>,
    rev: u64,
    pub dark: bool,
    palette: Palette,
    /// The terminal replaces the page of the main window (the `term-*` scenarios).
    pub in_main: bool,
    focused: bool,
    selecting: bool,
    last_click: Option<Instant>,
    scroll_accum: f32,
    /// Time of the latest reflow, in ms, and when it ended.
    pub resize_ms: Option<f64>,
    pub resized_at: Option<Instant>,
    /// Size in cells the engine had before the latest resize.
    pub resized_from: Option<(usize, usize)>,
    /// The first row painted after the latest resize.
    pub resize_visible: Option<Instant>,
    pub probe: Option<EchoProbe>,
    bar: crate::scrollbar::BarState,
    /// The engine reported the child's exit and the pass after it refreshed the grid; the first
    /// row painted after that shows the final screen.
    pub final_refreshed: bool,
    pub final_visible: Option<Instant>,
    pub final_marker_seen: bool,
    pub marker: Option<String>,
    /// Rows painted since the last presented frame (the scenarios wait for the first).
    pub painted: u64,
    /// Bytes sent to the program from the keyboard, for tests.
    pub sent: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Palette {
    fg: u32,
    bg: u32,
    selection: Color,
}

impl TerminalState {
    pub fn new() -> TerminalState {
        TerminalState {
            term: None,
            command: None,
            error: None,
            waker: None,
            cell_w: 7.8,
            area: None,
            row_rev: Vec::new(),
            rev: 1,
            dark: false,
            palette: Palette {
                fg: 0,
                bg: 0x00_00_01,
                selection: Color::hex(0x3b82f6),
            },
            in_main: false,
            focused: false,
            selecting: false,
            last_click: None,
            scroll_accum: 0.0,
            resize_ms: None,
            resized_at: None,
            resized_from: None,
            resize_visible: None,
            probe: None,
            bar: crate::scrollbar::BarState::default(),
            final_refreshed: false,
            final_visible: None,
            final_marker_seen: false,
            marker: None,
            painted: 0,
            sent: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn revisions(&self) -> Vec<u64> {
        self.row_rev.clone()
    }

    #[cfg(test)]
    pub fn area(&self) -> Option<Rect> {
        self.area
    }

    #[cfg(test)]
    pub fn cell_width(&self) -> f32 {
        self.cell_w
    }

    /// Cells that fit in `width` x `height` logical pixels.
    pub fn grid_for(&self, width: f32, height: f32) -> (usize, usize) {
        (
            ((width / self.cell_w).floor() as usize).max(MIN_COLS),
            ((height / CELL_HEIGHT).floor() as usize).max(MIN_ROWS),
        )
    }

    fn bump_all(&mut self) {
        self.rev += 1;
        let rev = self.rev;
        self.row_rev.iter_mut().for_each(|r| *r = rev);
    }

    /// The cell under window position `(x, y)`, clamped to the grid, and whether the pointer is in
    /// the right half of it.
    fn cell_at(&self, x: f32, y: f32) -> Option<(usize, usize, bool)> {
        let (area, term) = (self.area?, self.term.as_ref()?);
        let (fx, fy) = ((x - area.x) / self.cell_w, (y - area.y) / CELL_HEIGHT);
        let col = (fx.floor().max(0.0) as usize).min(term.cols.saturating_sub(1));
        let row = (fy.floor().max(0.0) as usize).min(term.lines.saturating_sub(1));
        Some((row, col, fx.fract() >= 0.5))
    }

    fn inside(&self, x: f32, y: f32) -> bool {
        self.area
            .zip(self.term.as_ref())
            .is_some_and(|(area, term)| {
                x >= area.x
                    && y >= area.y
                    && x < area.x + term.cols as f32 * self.cell_w - bar_width(term.history)
                    && y < area.y + term.lines as f32 * CELL_HEIGHT
            })
    }
}

/// The part of the grid's right edge that the scrollbar covers (there is one once there is
/// scrollback), so a press there is not a selection.
fn bar_width(history: usize) -> f32 {
    if history > 0 {
        crate::scrollbar::BAR
    } else {
        0.0
    }
}

fn mods_of(shortcut: &Shortcut, shift: bool) -> Mods {
    Mods {
        shift: shift || shortcut.mods.shift,
        alt: shortcut.mods.alt,
        ctrl: shortcut.mods.ctrl,
        meta: shortcut.mods.cmd,
    }
}

/// The window or page: a header, the grid, and the keyboard and mouse handling.
pub fn show(ui: &mut Ui<'_>, state: &mut TerminalState, left: f32, commands: &mut Vec<Cmd>) {
    state.waker.get_or_insert_with(|| ui.waker());
    let theme = ui.theme();
    let dark = theme.is_dark();
    let colors = color_bits(theme.background);
    if dark != state.dark || colors != state.palette.bg {
        state.dark = dark;
        state.bump_all();
    }
    state.palette = Palette {
        fg: color_bits(theme.foreground),
        bg: color_bits(theme.background),
        selection: theme.selection,
    };
    let (window_w, window_h) = ui.window_size();
    state.cell_w = ui
        .font_system()
        .measure(Font::mono(FONT_SIZE), "M")
        .max(1.0);
    let (cols, lines) = state.grid_for(
        window_w - left - 2.0 * PAD,
        window_h - HEADER - 1.0 - 2.0 * PAD,
    );
    // Start the program once the size is known; follow the window afterwards.
    if state.term.is_none() && state.error.is_none() {
        let command = state
            .command
            .as_ref()
            .map(|(program, args)| (program.as_str(), args.clone()));
        match Term::spawn(command, cols, lines, ui.waker()) {
            Ok(term) => state.term = Some(term),
            Err(error) => state.error = Some(error.to_string()),
        }
    }
    if let Some(term) = state.term.as_mut()
        && (term.cols, term.lines) != (cols, lines)
    {
        let from = (term.cols, term.lines);
        let px = (
            (cols as f32 * state.cell_w) as u16,
            (lines as f32 * CELL_HEIGHT) as u16,
        );
        let ms = term.resize(cols, lines, px);
        state.resize_ms = Some(ms);
        state.resized_from = Some(from);
        state.resized_at = Some(Instant::now());
        state.resize_visible = None;
        state.scroll_accum = 0.0;
        state.row_rev.resize(lines, 0);
    }
    handle_input(ui, state);
    let needed = state.term.as_ref().map_or(0, |t| t.lines);
    state.row_rev.resize(needed, 0);
    // Take what the reader produced and mark the rows to repaint.
    let force = state.row_rev.iter().all(|r| *r == 0);
    if let Some(term) = state.term.as_mut() {
        let refreshed = term.refresh(force);
        if refreshed.full {
            state.rev += 1;
            let rev = state.rev;
            state.row_rev.iter_mut().for_each(|r| *r = rev);
        } else if !refreshed.dirty.is_empty() {
            state.rev += 1;
            let rev = state.rev;
            for y in refreshed.dirty {
                if let Some(slot) = state.row_rev.get_mut(y) {
                    *slot = rev;
                }
            }
        }
        if term.exited_at().is_some() {
            state.final_refreshed = true;
            state.final_marker_seen = state
                .marker
                .as_ref()
                .is_some_and(|m| (0..term.lines).any(|y| term.row_text(y).contains(m.as_str())));
        }
    }
    let title = state
        .term
        .as_ref()
        .and_then(Term::title)
        .unwrap_or_else(|| "Terminal".to_string());
    let status = match (&state.error, &state.term) {
        (Some(error), _) => format!("Could not start the shell: {error}"),
        (None, Some(term)) => format!(
            "{} \u{d7} {} \u{b7} {} lines of scrollback",
            term.cols,
            term.lines,
            crate::app::thousands(SCROLLBACK)
        ),
        _ => String::new(),
    };
    let rows = state.row_rev.clone();
    let bg = Color::hex(state.palette.bg);
    let mut copy = false;
    ui.column().fill().children(|ui| {
        ui.row()
            .w_fill()
            .h(HEADER)
            .px(16)
            .gap(12)
            .items_center()
            .bg(theme.surface)
            .children(|ui| {
                ui.text(title.as_str()).font_bold();
                ui.spacer();
                ui.text(status.as_str()).muted().text_sm();
                if ui
                    .button("Copy")
                    .icon(IconName::Copy)
                    .small()
                    .disabled(!state.term.as_ref().is_some_and(Term::has_selection))
                    .clicked()
                {
                    copy = true;
                }
            });
        ui.separator();
        if state.term.is_none() {
            ui.empty("No terminal")
                .icon(IconName::Alert)
                .description(state.error.clone().unwrap_or_default());
            return;
        }
        ui.stack().w_fill().h_fill().children(|ui| {
            ui.column().w_fill().h_fill().p(PAD).bg(bg).children(|ui| {
                for (y, rev) in rows
                    .iter()
                    .enumerate()
                    .take((TAG_ROW_END - TAG_ROW) as usize)
                {
                    ui.custom_area(TAG_ROW + y as u32, Sizing::FILL, CELL_HEIGHT)
                        .revision(*rev);
                }
            });
            let area = ui
                .custom_area(TAG_INPUT, Sizing::FILL, Sizing::FILL)
                .focusable()
                .keys(&KEYS)
                .ime()
                .revision(0)
                .response();
            state.focused = area.focused();
        });
    });
    scrollback_bar(ui, state, &theme);
    if copy {
        copy_selection(ui, state);
    }
    let _ = commands;
}

/// The scrollback's scrollbar at the right edge of the grid: the top of the track is the oldest
/// line, so the offset counts from there.
fn scrollback_bar(ui: &mut Ui<'_>, state: &mut TerminalState, theme: &cpui::Theme) {
    let (Some(area), Some(term)) = (state.area, state.term.as_ref()) else {
        return;
    };
    let (history, offset, lines) = (term.history, term.display_offset, term.lines);
    let track = Rect::new(area.x, area.y, area.w + PAD, lines as f32 * CELL_HEIGHT);
    let extent = (history + lines) as f32 * CELL_HEIGHT;
    let from_top = (history - offset.min(history)) as f32 * CELL_HEIGHT;
    let moved = crate::scrollbar::vertical(
        ui,
        "terminal",
        &mut state.bar,
        track,
        (from_top, extent, lines as f32 * CELL_HEIGHT),
        theme,
    );
    if let Some(top) = moved
        && let Some(term) = state.term.as_mut()
    {
        let wanted = history as i32 - (top / CELL_HEIGHT).round() as i32;
        term.scroll(wanted - offset as i32);
    }
}

fn color_bits(color: Color) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

const KEYS: [Key; 28] = [
    Key::Backspace,
    Key::Delete,
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::WordLeft,
    Key::WordRight,
    Key::Copy,
    Key::Home,
    Key::End,
    Key::Enter,
    Key::Tab,
    Key::Escape,
    Key::PageUp,
    Key::PageDown,
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
];

fn copy_selection(ui: &mut Ui<'_>, state: &mut TerminalState) {
    if let Some(text) = state.term.as_ref().and_then(Term::selected_text) {
        ui.copy_text(text);
    }
}

fn send(state: &mut TerminalState, bytes: Vec<u8>) {
    if bytes.is_empty() {
        return;
    }
    state.sent.extend_from_slice(&bytes);
    if let Some(term) = state.term.as_mut() {
        term.scroll_to_bottom();
        term.write(bytes);
    }
}

fn handle_input(ui: &mut Ui<'_>, state: &mut TerminalState) {
    // `Input` is not `Clone`: keep the fields this function reads.
    struct Snap {
        pointer: Option<(f32, f32)>,
        pressed: bool,
        released: bool,
        down: bool,
        scroll: f32,
        shift: bool,
        keys: Vec<Key>,
        shortcuts: Vec<Shortcut>,
        text: String,
    }
    let input = {
        let raw = ui.input();
        Snap {
            pointer: raw.pointer,
            pressed: raw.pressed,
            released: raw.released,
            down: raw.down,
            scroll: raw.scroll,
            shift: raw.shift,
            keys: raw.keys.clone(),
            shortcuts: raw.shortcuts.clone(),
            text: raw.text.clone(),
        }
    };
    let Some(term) = state.term.as_ref() else {
        return;
    };
    let (app_cursor, bracketed, mouse_mode, alt_screen) = (
        term.app_cursor(),
        term.bracketed_paste(),
        term.mouse_mode(),
        term.alt_screen(),
    );
    let pointer = input.pointer;
    let inside = pointer.is_some_and(|(x, y)| state.inside(x, y));
    // Wheel: the scrollback, or the program's own scrolling when it asked for the mouse.
    if inside && input.scroll != 0.0 {
        if mouse_mode.tracking != ti::MouseTracking::Off {
            if let Some((row, col, _)) = pointer.and_then(|(x, y)| state.cell_at(x, y)) {
                let kind = if input.scroll > 0.0 {
                    MouseKind::WheelDown
                } else {
                    MouseKind::WheelUp
                };
                let event = MouseEvent {
                    kind,
                    mods: Mods::NONE,
                    col: col as u32,
                    row: row as u32,
                };
                send(state, encode_mouse(event, mouse_mode));
            }
        } else if alt_screen {
            let key = if input.scroll > 0.0 {
                ti::Key::Down
            } else {
                ti::Key::Up
            };
            send(state, encode_key(key, Mods::NONE, app_cursor));
        } else {
            state.scroll_accum += input.scroll / CELL_HEIGHT;
            let lines = state.scroll_accum.trunc();
            state.scroll_accum -= lines;
            if lines != 0.0
                && let Some(term) = state.term.as_mut()
            {
                // Positive scroll moves toward newer output.
                term.scroll(-(lines as i32));
            }
        }
    }
    // Mouse: reports to the program, or selection.
    if let Some((x, y)) = pointer {
        let cell = state.cell_at(x, y);
        if mouse_mode.tracking != ti::MouseTracking::Off {
            if let Some((row, col, _)) = cell {
                let report = |kind| MouseEvent {
                    kind,
                    mods: Mods {
                        shift: input.shift,
                        ..Mods::NONE
                    },
                    col: col as u32,
                    row: row as u32,
                };
                if input.pressed && inside {
                    state.selecting = true;
                    send(
                        state,
                        encode_mouse(report(MouseKind::Press(MouseButton::Left)), mouse_mode),
                    );
                } else if input.released && state.selecting {
                    state.selecting = false;
                    send(
                        state,
                        encode_mouse(report(MouseKind::Release(MouseButton::Left)), mouse_mode),
                    );
                } else if input.down && state.selecting {
                    send(
                        state,
                        encode_mouse(report(MouseKind::Move(Some(MouseButton::Left))), mouse_mode),
                    );
                }
            }
        } else if let Some((row, col, right)) = cell {
            if input.pressed && inside {
                let now = Instant::now();
                let double = state
                    .last_click
                    .is_some_and(|at| now.duration_since(at) < DOUBLE_CLICK);
                state.last_click = Some(now);
                if let Some(term) = state.term.as_mut() {
                    term.start_selection(row, col, right, double);
                }
                state.selecting = true;
            } else if state.selecting
                && input.down
                && let Some(term) = state.term.as_mut()
            {
                term.update_selection(row, col, right);
            }
            if input.released {
                state.selecting = false;
                // A click without a drag selects nothing: drop the empty selection's highlight.
                if let Some(term) = state.term.as_mut()
                    && !term.has_selection_text()
                {
                    term.clear_selection();
                }
            }
        }
    }
    if !state.focused {
        return;
    }
    let shift = input.shift;
    // Cmd+C copies, Cmd+V pastes; Ctrl+C and the other Ctrl and Alt keys go to the program.
    if input.keys.contains(&Key::Copy) {
        copy_selection(ui, state);
    }
    let typed: String = input.text.chars().filter(|c| !c.is_control()).collect();
    if !typed.is_empty() {
        send(state, encode_text(&typed));
    }
    for key in &input.keys {
        let mods = Mods {
            shift,
            ..Mods::NONE
        };
        let mapped = match key {
            Key::Enter => Some((ti::Key::Enter, mods)),
            Key::Tab => Some((ti::Key::Tab, mods)),
            Key::Backspace => Some((ti::Key::Backspace, mods)),
            Key::Escape => Some((ti::Key::Escape, mods)),
            Key::Up => Some((ti::Key::Up, mods)),
            Key::Down => Some((ti::Key::Down, mods)),
            Key::Left => Some((ti::Key::Left, mods)),
            Key::Right => Some((ti::Key::Right, mods)),
            Key::WordLeft => Some((ti::Key::Left, Mods { alt: true, ..mods })),
            Key::WordRight => Some((ti::Key::Right, Mods { alt: true, ..mods })),
            Key::Home => Some((ti::Key::Home, mods)),
            Key::End => Some((ti::Key::End, mods)),
            Key::PageUp => Some((ti::Key::PageUp, mods)),
            Key::PageDown => Some((ti::Key::PageDown, mods)),
            Key::Delete => Some((ti::Key::Delete, mods)),
            Key::F1 => Some((ti::Key::F(1), mods)),
            Key::F2 => Some((ti::Key::F(2), mods)),
            Key::F3 => Some((ti::Key::F(3), mods)),
            Key::F4 => Some((ti::Key::F(4), mods)),
            Key::F5 => Some((ti::Key::F(5), mods)),
            Key::F6 => Some((ti::Key::F(6), mods)),
            Key::F7 => Some((ti::Key::F(7), mods)),
            Key::F8 => Some((ti::Key::F(8), mods)),
            Key::F9 => Some((ti::Key::F(9), mods)),
            Key::F10 => Some((ti::Key::F(10), mods)),
            Key::F11 => Some((ti::Key::F(11), mods)),
            Key::F12 => Some((ti::Key::F(12), mods)),
            _ => None,
        };
        if let Some((key, mods)) = mapped {
            send(state, encode_key(key, mods, app_cursor));
        }
    }
    for shortcut in &input.shortcuts {
        if shortcut.mods.cmd {
            if *shortcut == Shortcut::command('v')
                && let Some(text) = ui.clipboard_text()
            {
                send(state, encode_paste(&text, bracketed));
            }
            continue;
        }
        if (shortcut.mods.ctrl || shortcut.mods.alt)
            && let cpui::KeyCode::Char(c) = shortcut.key
        {
            send(
                state,
                encode_key(ti::Key::Char(c), mods_of(shortcut, shift), app_cursor),
            );
        }
    }
}

// ---- painting -------------------------------------------------------------------------------

pub fn paint(state: &mut TerminalState, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
    if tag == TAG_INPUT {
        return;
    }
    let y = (tag - TAG_ROW) as usize;
    state.painted += 1;
    if y == 0 {
        state.area = Some(rect);
    }
    let Some(term) = state.term.as_ref() else {
        return;
    };
    let (palette, dark, cell_w) = (state.palette, state.dark, state.cell_w);
    let (fg_default, bg_default) = (palette.fg, palette.bg);
    let selection = term.selection;
    let in_selection = |row: usize, col: usize| {
        selection.is_some_and(|(start, end)| (row, col) >= start && (row, col) <= end)
    };
    frame.rect(rect, Color::hex(bg_default));
    let mut col = 0;
    while col < term.cols {
        let Some(first) = term.cell(y, col) else {
            break;
        };
        if first.wide == Wide::Spacer {
            col += 1;
            continue;
        }
        // A run: neighbouring cells with the same colors, flags and selection state.
        let key = |c: &Cell, sel: bool| (c.fg, c.bg, c.flags, sel);
        let selected = in_selection(y, col);
        let mut text = String::new();
        let mut width = 0usize;
        let mut end = col;
        while end < term.cols {
            let Some(cell) = term.cell(y, end) else { break };
            if cell.wide == Wide::Spacer {
                end += 1;
                width += 1;
                continue;
            }
            if key(&cell, in_selection(y, end)) != key(&first, selected)
                || (cell.wide == Wide::Wide && end > col)
                || (first.wide == Wide::Wide && end > col)
            {
                break;
            }
            text.push(cell.ch);
            width += if cell.wide == Wide::Wide { 2 } else { 1 };
            end += 1;
        }
        draw_run(
            frame, rect, col, width, &text, &first, selected, dark, cell_w, &palette,
        );
        col = end.max(col + 1);
    }
    // The cursor: a block with the glyph in the background color; an outline when the window
    // does not have the keyboard focus.
    if term.cursor_visible && term.cursor.0 == y {
        let (x, c) = (rect.x + term.cursor.1 as f32 * cell_w, term.cursor.1);
        let cell = term.cell(y, c);
        let wide = cell.is_some_and(|cell| cell.wide == Wide::Wide);
        let w = if wide { 2.0 * cell_w } else { cell_w };
        let block = Rect::new(x, rect.y, w, CELL_HEIGHT);
        if state.focused {
            frame.rect(block, Color::hex(fg_default));
            if let Some(cell) = cell.filter(|c| c.ch != ' ') {
                let font = font_of(&cell);
                frame.text(
                    font,
                    (x, rect.y + BASELINE),
                    &cell.ch.to_string(),
                    Color::hex(bg_default),
                    block,
                );
            }
        } else {
            let (l, t, r, b) = (
                block.x + 0.5,
                block.y + 0.5,
                block.x + w - 0.5,
                block.y + CELL_HEIGHT - 0.5,
            );
            frame.stroke(
                &[
                    Stroke::Line(l, t, r, t),
                    Stroke::Line(r, t, r, b),
                    Stroke::Line(r, b, l, b),
                    Stroke::Line(l, b, l, t),
                ],
                1.0,
                Color::hex(fg_default),
                rect,
            );
        }
    }
    // Probes: this paint is when the frame that shows the glyph or the final screen goes out.
    let now = Instant::now();
    if let Some(probe) = state.probe.as_mut()
        && probe.visible.is_none()
        && probe.row == y
        && term
            .cell(y, probe.col)
            .is_some_and(|cell| cell.ch == probe.ch)
    {
        probe.visible = Some(now);
    }
    if state.final_refreshed && state.final_visible.is_none() {
        state.final_visible = Some(now);
    }
    if state.resized_at.is_some() && state.resize_visible.is_none() && term.cols != 0 {
        let at = state.resized_at;
        if at.is_some_and(|at| now >= at) {
            state.resize_visible = Some(now);
        }
    }
}

fn font_of(cell: &Cell) -> Font {
    let mut font = Font::mono(FONT_SIZE);
    if cell.flags.contains(StyleFlags::BOLD) {
        font = font.bold();
    }
    if cell.flags.contains(StyleFlags::ITALIC) {
        font = font.italic();
    }
    font
}

#[allow(clippy::too_many_arguments)]
fn draw_run(
    frame: &mut Frame<'_>,
    rect: Rect,
    col: usize,
    width: usize,
    text: &str,
    cell: &Cell,
    selected: bool,
    dark: bool,
    cell_w: f32,
    palette: &Palette,
) {
    let (mut fg, mut bg) = (
        resolve(cell.fg, dark, palette.fg),
        resolve(cell.bg, dark, palette.bg),
    );
    if cell.flags.contains(StyleFlags::INVERSE) {
        std::mem::swap(&mut fg, &mut bg);
    }
    let x = rect.x + col as f32 * cell_w;
    let run = Rect::new(x, rect.y, width as f32 * cell_w, CELL_HEIGHT);
    if selected {
        frame.rect(run, palette.selection);
    } else if bg != palette.bg {
        frame.rect(run, Color::hex(bg));
    }
    if text.trim().is_empty() && !cell.flags.intersects(StyleFlags::ALL_UNDERLINES) {
        return;
    }
    let mut ink = Color::hex(fg);
    if cell.flags.contains(StyleFlags::DIM) {
        ink = ink.alpha(0.6);
    }
    if selected {
        ink = Color::hex(0xffffff);
    }
    if !cell.flags.contains(StyleFlags::HIDDEN) {
        // One glyph per cell column so the grid stays aligned whatever the shaper's advance.
        frame.text(font_of(cell), (x, rect.y + BASELINE), text, ink, run);
    }
    let strokes = |y: f32| [Stroke::Line(run.x, rect.y + y, run.x + run.w, rect.y + y)];
    if cell.flags.intersects(StyleFlags::ALL_UNDERLINES) {
        frame.stroke(&strokes(CELL_HEIGHT - 3.5), 1.0, ink, run);
    }
    if cell.flags.contains(StyleFlags::STRIKEOUT) {
        frame.stroke(&strokes(CELL_HEIGHT / 2.0), 1.0, ink, run);
    }
}
