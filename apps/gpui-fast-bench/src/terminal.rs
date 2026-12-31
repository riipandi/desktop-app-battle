//! The Terminal window (View > Terminal, Ctrl+Backquote) and the terminal of the `term-*`
//! scenarios. The engine is `rio-vt` (`term.rs`); this file draws its grid with GPUI: Obel Mono
//! at 13 px, one shaped line per run of cells, only the rows the engine marked dirty are shaped
//! again (the shaped lines are cached and every frame paints them), a block cursor, the
//! selection, and a scrollbar over the 10,000 lines of scrollback. Keys, paste and mouse reports
//! go through the shared encoder in `term_input.rs`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    Bounds, ClipboardItem, Context, FocusHandle, Font, FontStyle, FontWeight, Hsla, KeyBinding,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render,
    Rgba, ScrollDelta, ScrollEvent, ShapedLine, SharedString, StrikethroughStyle, TextRun,
    UnderlineStyle, Window, actions, canvas, div, fill, point, prelude::*, px, size,
};
use rio_vt::config::colors::{AnsiColor, NamedColor};
use rio_vt::crosswords::square::Wide;
use rio_vt::crosswords::style::StyleFlags;

use crate::fonts::Fonts;
use crate::scrollbar::{self, Axis, ScrollSource, ScrollbarState};
use crate::term::{Cell, Terminal, Wake};
use crate::term_input::{self, Key, Mods, MouseButton as TermButton, MouseEvent, MouseKind};
use crate::text_input;
use crate::theme::Theme;

pub const FONT_SIZE: f32 = 13.0;
pub const LINE_HEIGHT: f32 = 17.0;
pub const CONTEXT: &str = "Terminal";
/// Columns and rows before the first paint tells the real size.
const INITIAL_SIZE: (u16, u16) = (80, 24);

actions!(terminal, [TerminalTab, TerminalBacktab]);

pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        // Tab belongs to the program in the terminal, not to focus traversal.
        KeyBinding::new("tab", TerminalTab, Some(CONTEXT)),
        KeyBinding::new("shift-tab", TerminalBacktab, Some(CONTEXT)),
        KeyBinding::new("cmd-c", text_input::Copy, Some(CONTEXT)),
        KeyBinding::new("cmd-v", text_input::Paste, Some(CONTEXT)),
        KeyBinding::new("cmd-a", text_input::SelectAll, Some(CONTEXT)),
    ]
}

/// What the scenario drivers wait for.
pub enum Event {
    /// The command ended; the instant is when the reader thread saw it.
    ChildExited(Instant),
}

/// A shaped piece of a row: `start` is the first column.
struct Segment {
    start: usize,
    line: ShapedLine,
}

#[derive(Default)]
struct RowShape {
    segments: Vec<Segment>,
    /// Cell backgrounds that differ from the window: `(first column, columns, color)`.
    backgrounds: Vec<(usize, usize, Rgba)>,
    /// Cells with a glyph (for the echo scenario).
    glyphs: usize,
}

/// Terminal and what is drawn from it. Shared between the view and its paint closure.
struct Grid {
    term: Option<Terminal>,
    rows: Vec<RowShape>,
    /// Cell size in pixels, measured from the font once.
    cell: Option<(f32, f32)>,
    /// Pixel size of the plot at the last paint, and the grid size it gave.
    plot: Bounds<Pixels>,
    dark: bool,
    painted_glyphs: usize,
    /// The last resize: when the reflow call returned and how long it took.
    resized: Option<(Instant, f64)>,
    scroll_source: Option<TermScroll>,
}

pub struct TerminalView {
    grid: Rc<RefCell<Grid>>,
    focus: FocusHandle,
    command: Option<(String, Vec<String>)>,
    error: Option<String>,
    bar: ScrollbarState,
    selecting: bool,
    task: Option<gpui::Task<()>>,
    exit_task: Option<gpui::Task<()>>,
    pub exit_tx: Option<async_channel::Sender<Event>>,
}

impl TerminalView {
    /// A terminal that runs `command` (a program and its arguments), or the login shell.
    pub fn new(command: Option<(String, Vec<String>)>, cx: &mut Context<Self>) -> Self {
        Self {
            grid: Rc::new(RefCell::new(Grid {
                term: None,
                rows: Vec::new(),
                cell: None,
                plot: Bounds::default(),
                dark: false,
                painted_glyphs: 0,
                resized: None,
                scroll_source: None,
            })),
            focus: cx.focus_handle().tab_stop(true),
            command,
            error: None,
            bar: ScrollbarState::default(),
            selecting: false,
            task: None,
            exit_task: None,
            exit_tx: None,
        }
    }

    /// Starts the process. Output wakes the view through a channel the reader thread feeds.
    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (wake_tx, wake_rx) = async_channel::bounded::<()>(1);
        let (exit_tx, exit_rx) = async_channel::unbounded::<Instant>();
        let wake = Wake::new(wake_tx, exit_tx);
        let command = self
            .command
            .as_ref()
            .map(|(program, args)| (program.as_str(), args.clone()));
        match Terminal::spawn(command, INITIAL_SIZE.0, INITIAL_SIZE.1, wake) {
            Ok(term) => {
                let mut grid = self.grid.borrow_mut();
                grid.scroll_source = Some(TermScroll(self.grid.clone()));
                grid.term = Some(term);
            }
            Err(error) => {
                self.error = Some(error.to_string());
                cx.notify();
                return;
            }
        }
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            while wake_rx.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        }));
        self.exit_task = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(at) = exit_rx.recv().await {
                let sent = this.update(cx, |view, cx| {
                    if let Some(sender) = &view.exit_tx {
                        sender.try_send(Event::ChildExited(at)).ok();
                    }
                    cx.notify();
                });
                if sent.is_err() {
                    break;
                }
            }
        }));
        window.focus(&self.focus, cx);
    }

    /// Bytes to the program (typed text, paste, and the scenarios' keystrokes).
    pub fn send(&self, bytes: Vec<u8>) {
        if let Some(term) = &self.grid.borrow().term {
            term.write(bytes);
        }
    }

    pub fn type_text(&self, text: &str) {
        self.send(term_input::encode_text(text));
    }

    /// Text on the screen as last read from the engine (tests and scenarios).
    #[cfg(test)]
    pub fn screen_text(&self) -> String {
        self.grid
            .borrow()
            .term
            .as_ref()
            .map_or_else(String::new, Terminal::screen_text)
    }

    /// Glyph cells that the last paint drew (the echo scenario waits for this to grow).
    pub fn painted_glyphs(&self) -> usize {
        self.grid.borrow().painted_glyphs
    }

    /// Columns and rows of the grid.
    pub fn grid_size(&self) -> (usize, usize) {
        self.grid
            .borrow()
            .term
            .as_ref()
            .map_or((0, 0), Terminal::size)
    }

    /// Scrollback lines and the scroll position.
    pub fn history(&self) -> (usize, usize) {
        self.grid.borrow().term.as_ref().map_or((0, 0), |term| {
            let status = term.status();
            (status.history, status.display_offset)
        })
    }

    /// When the last reflow call returned and how long it took (ms).
    pub fn last_resize(&self) -> Option<(Instant, f64)> {
        self.grid.borrow().resized
    }

    pub fn scroll_lines(&self, lines: i32, cx: &mut Context<Self>) {
        if let Some(term) = &self.grid.borrow().term {
            term.scroll(lines);
        }
        cx.notify();
    }

    fn cell_at(&self, position: Point<Pixels>) -> (usize, usize, bool) {
        let grid = self.grid.borrow();
        let (width, height) = grid.cell.unwrap_or((8.0, LINE_HEIGHT));
        let x = f32::from(position.x - grid.plot.origin.x).max(0.0);
        let y = f32::from(position.y - grid.plot.origin.y).max(0.0);
        let (columns, rows) = grid.term.as_ref().map_or((1, 1), Terminal::size);
        let col = ((x / width) as usize).min(columns.saturating_sub(1));
        let row = ((y / height) as usize).min(rows.saturating_sub(1));
        (col, row, (x / width).fract() > 0.5)
    }

    fn mods(event: &gpui::Modifiers) -> Mods {
        Mods {
            shift: event.shift,
            alt: event.alt,
            ctrl: event.control,
            meta: event.platform,
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let mods = Self::mods(&stroke.modifiers);
        if mods.meta {
            return; // Cmd shortcuts belong to the app
        }
        let key = match stroke.key.as_str() {
            "enter" => Some(Key::Enter),
            "tab" => Some(Key::Tab),
            "backspace" => Some(Key::Backspace),
            "escape" => Some(Key::Escape),
            "up" => Some(Key::Up),
            "down" => Some(Key::Down),
            "left" => Some(Key::Left),
            "right" => Some(Key::Right),
            "home" => Some(Key::Home),
            "end" => Some(Key::End),
            "pageup" => Some(Key::PageUp),
            "pagedown" => Some(Key::PageDown),
            "insert" => Some(Key::Insert),
            "delete" => Some(Key::Delete),
            name if name.starts_with('f') && name[1..].parse::<u8>().is_ok() => {
                name[1..].parse().ok().map(Key::F)
            }
            _ => None,
        };
        let app_cursor = self
            .grid
            .borrow()
            .term
            .as_ref()
            .is_some_and(|term| term.status().app_cursor);
        let bytes = match (key, &stroke.key_char) {
            (Some(key), _) => term_input::encode_key(key, mods, app_cursor),
            // Text as the layout produced it, unless Ctrl or Alt make it a key chord.
            (None, Some(text)) if !mods.ctrl && !mods.alt => term_input::encode_text(text),
            (None, _) => match stroke.key.chars().next() {
                Some(c) if stroke.key.chars().count() == 1 => {
                    term_input::encode_key(Key::Char(c), mods, app_cursor)
                }
                _ => Vec::new(),
            },
        };
        if bytes.is_empty() {
            return;
        }
        self.clear_selection_and_follow();
        self.send(bytes);
        cx.stop_propagation();
    }

    fn clear_selection_and_follow(&self) {
        if let Some(term) = &self.grid.borrow().term {
            term.clear_selection();
            term.scroll_to_bottom();
        }
    }

    fn report(&self, kind: MouseKind, position: Point<Pixels>, mods: Mods) -> bool {
        let (col, row, _) = self.cell_at(position);
        let grid = self.grid.borrow();
        let Some(term) = &grid.term else { return false };
        let Some(mode) = term.status().mouse else {
            return false;
        };
        let bytes = term_input::encode_mouse(
            MouseEvent {
                kind,
                mods,
                col: col as u32,
                row: row as u32,
            },
            mode,
        );
        term.write(bytes);
        true
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let mods = Self::mods(&event.modifiers);
        let button = match event.button {
            MouseButton::Left => TermButton::Left,
            MouseButton::Middle => TermButton::Middle,
            _ => TermButton::Right,
        };
        // Shift gives the mouse back to the app (selection) while a program tracks it.
        if !mods.shift && self.report(MouseKind::Press(button), event.position, mods) {
            return;
        }
        if event.button == MouseButton::Left {
            let (col, row, right) = self.cell_at(event.position);
            if let Some(term) = &self.grid.borrow().term {
                term.clear_selection();
                term.select_start(row, col, right);
            }
            self.selecting = true;
            cx.notify();
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let mods = Self::mods(&event.modifiers);
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            let (col, row, right) = self.cell_at(event.position);
            if let Some(term) = &self.grid.borrow().term {
                term.select_update(row, col, right);
            }
            cx.notify();
        } else if !mods.shift {
            let held =
                (event.pressed_button == Some(MouseButton::Left)).then_some(TermButton::Left);
            self.report(MouseKind::Move(held), event.position, mods);
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let mods = Self::mods(&event.modifiers);
        if self.selecting {
            self.selecting = false;
            cx.notify();
        } else if event.button == MouseButton::Left && !mods.shift {
            self.report(MouseKind::Release(TermButton::Left), event.position, mods);
        }
    }

    fn wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let lines = match event.delta {
            ScrollDelta::Pixels(delta) => f32::from(delta.y) / LINE_HEIGHT,
            ScrollDelta::Lines(delta) => delta.y,
            ScrollDelta::Pages(delta) => delta.y,
        };
        let steps = lines.round() as i32;
        if steps == 0 {
            return;
        }
        let kind = if steps > 0 {
            MouseKind::WheelUp
        } else {
            MouseKind::WheelDown
        };
        let mods = Self::mods(&event.modifiers);
        let tracked = (0..steps.unsigned_abs()).any(|_| self.report(kind, event.position, mods));
        if !tracked {
            self.scroll_lines(steps, cx);
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let text = self
            .grid
            .borrow()
            .term
            .as_ref()
            .and_then(Terminal::selected_text);
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let bracketed = self
            .grid
            .borrow()
            .term
            .as_ref()
            .is_some_and(|term| term.status().bracketed_paste);
        self.clear_selection_and_follow();
        self.send(term_input::encode_paste(&text, bracketed));
    }
}

/// The scrollback as a scroll source for the scrollbar: one line is `LINE_HEIGHT` px.
#[derive(Clone)]
struct TermScroll(Rc<RefCell<Grid>>);

impl ScrollSource for TermScroll {
    fn viewport(&self) -> gpui::Size<Pixels> {
        self.0.borrow().plot.size
    }
    fn max_offset(&self) -> gpui::Size<Pixels> {
        let history = self
            .0
            .borrow()
            .term
            .as_ref()
            .map_or(0, |term| term.status().history);
        size(px(0.0), px(history as f32 * LINE_HEIGHT))
    }
    fn offset(&self) -> Point<Pixels> {
        // Scrolled to the bottom is the most negative offset.
        let status = self.0.borrow().term.as_ref().map(Terminal::status);
        let (history, offset) = status.map_or((0, 0), |s| (s.history, s.display_offset));
        point(
            px(0.0),
            px(-((history - offset.min(history)) as f32) * LINE_HEIGHT),
        )
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        let grid = self.0.borrow();
        let Some(term) = &grid.term else { return };
        let status = term.status();
        let from_top = (-f32::from(offset.y) / LINE_HEIGHT).round() as i64;
        let wanted_offset = status.history as i64 - from_top;
        term.scroll((wanted_offset - status.display_offset as i64) as i32);
    }
}

/// The 16 ANSI colors (xterm-like), for the dark and the light theme.
fn ansi(index: usize, dark: bool) -> Rgba {
    const DARK: [u32; 16] = [
        0x1d1f21, 0xcc6666, 0xb5bd68, 0xf0c674, 0x81a2be, 0xb294bb, 0x8abeb7, 0xc5c8c6, 0x969896,
        0xde935f, 0xa3be8c, 0xf9e2af, 0x8fbcf0, 0xd0a8e0, 0x95e0d8, 0xffffff,
    ];
    const LIGHT: [u32; 16] = [
        0x24292f, 0xcf222e, 0x116329, 0x9a6700, 0x0969da, 0x8250df, 0x1b7c83, 0x6e7781, 0x57606a,
        0xa40e26, 0x1a7f37, 0x7d4e00, 0x218bff, 0xa475f9, 0x3192aa, 0x8c959f,
    ];
    gpui::rgb(if dark {
        DARK[index % 16]
    } else {
        LIGHT[index % 16]
    })
}

/// A color of the engine as the theme draws it; `None` is the default foreground or background.
fn resolve(color: AnsiColor, dark: bool) -> Option<Rgba> {
    match color {
        AnsiColor::Spec(rgb) => Some(gpui::rgb(
            (u32::from(rgb.r) << 16) | (u32::from(rgb.g) << 8) | u32::from(rgb.b),
        )),
        AnsiColor::Indexed(index) => Some(match index {
            0..=15 => ansi(index as usize, dark),
            16..=231 => {
                let n = u32::from(index) - 16;
                let level = |v: u32| if v == 0 { 0 } else { 55 + v * 40 };
                gpui::rgb((level(n / 36) << 16) | (level(n / 6 % 6) << 8) | level(n % 6))
            }
            _ => {
                let v = 8 + (u32::from(index) - 232) * 10;
                gpui::rgb((v << 16) | (v << 8) | v)
            }
        }),
        AnsiColor::Named(name) => {
            let index = name as usize;
            match name {
                NamedColor::Foreground
                | NamedColor::Background
                | NamedColor::Cursor
                | NamedColor::LightForeground
                | NamedColor::DimForeground => None,
                _ if index < 16 => Some(ansi(index, dark)),
                // Dim colors: the base color (the dim flag lowers the opacity).
                _ => Some(ansi(
                    index.saturating_sub(NamedColor::DimBlack as usize),
                    dark,
                )),
            }
        }
    }
}

/// Text and runs of one piece of a row.
fn shape_segment(
    cells: &[Cell],
    window: &mut Window,
    fonts: &Fonts,
    theme: &Theme,
    dark: bool,
) -> (SharedString, Vec<TextRun>) {
    let mut text = String::new();
    let mut runs: Vec<TextRun> = Vec::new();
    for cell in cells {
        let style = cell.style;
        // Inverse swaps the colors: the glyph takes the cell's background (the row's
        // background quads draw the other half).
        let fg = if style.flags.contains(StyleFlags::INVERSE) {
            Some(resolve(style.bg, dark).unwrap_or(theme.background))
        } else {
            resolve(style.fg, dark)
        };
        let mut color = fg.unwrap_or(theme.text);
        if style.flags.contains(StyleFlags::DIM) {
            color.a *= 0.6;
        }
        if style.flags.contains(StyleFlags::HIDDEN) {
            color.a = 0.0;
        }
        let ch = if cell.ch == '\0' { ' ' } else { cell.ch };
        let bold = style.flags.contains(StyleFlags::BOLD);
        let underline = style.flags.intersects(StyleFlags::ALL_UNDERLINES);
        let strike = style.flags.contains(StyleFlags::STRIKEOUT);
        let color: Hsla = color.into();
        let weight = if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        };
        text.push(ch);
        let len = ch.len_utf8();
        match runs.last_mut() {
            Some(last)
                if last.color == color
                    && last.font.weight == weight
                    && last.underline.is_some() == underline
                    && last.strikethrough.is_some() == strike =>
            {
                last.len += len
            }
            _ => runs.push(TextRun {
                len,
                font: Font {
                    family: fonts.mono.clone(),
                    features: Default::default(),
                    fallbacks: None,
                    weight,
                    style: FontStyle::Normal,
                },
                color,
                background_color: None,
                underline: underline.then(|| UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(color),
                    wavy: false,
                }),
                strikethrough: strike.then(|| StrikethroughStyle {
                    thickness: px(1.0),
                    color: Some(color),
                }),
            }),
        }
    }
    let _ = window;
    (text.into(), runs)
}

impl Grid {
    /// Shapes row `y` again from the engine's snapshot: runs of narrow cells become one shaped
    /// line, each wide character its own (so a wider fallback glyph cannot shift the columns).
    fn shape_row(&mut self, y: usize, window: &mut Window, fonts: &Fonts, theme: &Theme) {
        let Some(term) = &self.term else { return };
        let cells = term.row(y);
        let dark = self.dark;
        let mut shape = RowShape::default();
        let mut start = 0;
        let mut pending: Vec<Cell> = Vec::new();
        let text_system = window.text_system().clone();
        let flush =
            |pending: &mut Vec<Cell>, start: usize, shape: &mut RowShape, window: &mut Window| {
                if pending.is_empty() {
                    return;
                }
                let (text, runs) = shape_segment(pending, window, fonts, theme, dark);
                if text.chars().any(|c| c != ' ') {
                    let line = text_system.shape_line(text, px(FONT_SIZE), &runs, None);
                    shape.segments.push(Segment { start, line });
                }
                pending.clear();
            };
        let mut column = 0;
        while column < cells.len() {
            let cell = cells[column];
            // Backgrounds.
            let mut bg = resolve(cell.style.bg, dark);
            if cell.style.flags.contains(StyleFlags::INVERSE) {
                bg = Some(resolve(cell.style.fg, dark).unwrap_or(theme.text));
            }
            if let Some(color) = bg {
                match shape.backgrounds.last_mut() {
                    Some((first, count, last)) if *first + *count == column && *last == color => {
                        *count += 1
                    }
                    _ => shape.backgrounds.push((column, 1, color)),
                }
            }
            if cell.ch != '\0' && cell.ch != ' ' {
                shape.glyphs += 1;
            }
            match cell.wide {
                Wide::Wide => {
                    flush(&mut pending, start, &mut shape, window);
                    let mut single = vec![cell];
                    flush(&mut single, column, &mut shape, window);
                    start = column + 2;
                    column += 2;
                    continue;
                }
                Wide::Spacer | Wide::LeadingSpacer => {}
                Wide::Narrow => {
                    if pending.is_empty() {
                        start = column;
                    }
                    pending.push(cell);
                }
            }
            column += 1;
        }
        flush(&mut pending, start, &mut shape, window);
        if y < self.rows.len() {
            self.rows[y] = shape;
        }
    }
}

fn paint(
    grid: &Rc<RefCell<Grid>>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut gpui::App,
    theme: Theme,
    fonts: &Fonts,
) {
    window.paint_quad(fill(bounds, theme.background));
    let mut g = grid.borrow_mut();
    let dark = theme.is_dark_theme();
    let (cell_w, cell_h) = g.cell.unwrap_or((8.0, LINE_HEIGHT));
    if g.term.is_none() {
        return;
    }
    // Rows the engine changed (all of them after a resize), and all of them when the theme
    // switched, since the colors are part of the shaped runs.
    let mut dirty = g.term.as_mut().map_or_else(Vec::new, Terminal::sync);
    let count = g.term.as_ref().map_or(0, Terminal::row_count);
    if g.rows.len() != count {
        g.rows.resize_with(count, RowShape::default);
        dirty = (0..count).collect();
    }
    if g.dark != dark {
        g.dark = dark;
        dirty = (0..count).collect();
    }
    for y in dirty {
        g.shape_row(y, window, fonts, &theme);
    }
    g.painted_glyphs = g.rows.iter().map(|row| row.glyphs).sum();
    let spans = g
        .term
        .as_ref()
        .map_or_else(Vec::new, Terminal::selection_spans);
    let status = g.term.as_ref().map(Terminal::status);
    let (left, top) = (bounds.left(), bounds.top());
    window.paint_layer(bounds, |window| {
        for (y, row) in g.rows.iter().enumerate() {
            let row_top = top + px(y as f32 * cell_h);
            for (first, columns, color) in &row.backgrounds {
                window.paint_quad(fill(
                    Bounds::new(
                        point(left + px(*first as f32 * cell_w), row_top),
                        size(px(*columns as f32 * cell_w), px(cell_h)),
                    ),
                    *color,
                ));
            }
            if let Some(Some((first, last))) = spans.get(y) {
                let mut selection = theme.selection;
                selection.a = selection.a.max(0.35);
                window.paint_quad(fill(
                    Bounds::new(
                        point(left + px(*first as f32 * cell_w), row_top),
                        size(px((last - first + 1) as f32 * cell_w), px(cell_h)),
                    ),
                    selection,
                ));
            }
        }
        if let Some(status) = status
            && status.display_offset == 0
            && let Some((col, row)) = status.cursor
        {
            let mut color = theme.text;
            color.a = 0.55;
            window.paint_quad(fill(
                Bounds::new(
                    point(
                        left + px(col as f32 * cell_w),
                        top + px(row as f32 * cell_h),
                    ),
                    size(px(cell_w), px(cell_h)),
                ),
                color,
            ));
        }
    });
    for (y, row) in g.rows.iter().enumerate() {
        for segment in &row.segments {
            let origin = point(
                left + px(segment.start as f32 * cell_w),
                top + px(y as f32 * cell_h + (cell_h - LINE_HEIGHT).max(0.0) / 2.0),
            );
            segment
                .line
                .paint(
                    origin,
                    px(LINE_HEIGHT),
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        if let Some(error) = &self.error {
            return div()
                .flex()
                .flex_col()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(theme.spacing_sm))
                .bg(theme.background)
                .text_color(theme.text)
                .font_family(fonts.sans.clone())
                .child(
                    div()
                        .text_size(px(theme.font_lg))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("The terminal could not start"),
                )
                .child(div().text_color(theme.text_muted).child(error.clone()))
                .into_any_element();
        }
        let grid = self.grid.clone();
        let paint_grid = self.grid.clone();
        let paint_fonts = fonts.clone();
        let surface = canvas(
            move |bounds, window, _| {
                // Measure the font once, then keep the engine's grid in step with the size.
                let mut g = grid.borrow_mut();
                if g.cell.is_none() {
                    let font = Font {
                        family: fonts.mono.clone(),
                        features: Default::default(),
                        fallbacks: None,
                        weight: FontWeight::NORMAL,
                        style: FontStyle::Normal,
                    };
                    let id = window.text_system().resolve_font(&font);
                    let advance = window
                        .text_system()
                        .advance(id, px(FONT_SIZE), 'm')
                        .map_or(FONT_SIZE * 0.6, |size| f32::from(size.width));
                    g.cell = Some((advance, LINE_HEIGHT));
                }
                let (cell_w, cell_h) = g.cell.unwrap_or((8.0, LINE_HEIGHT));
                g.plot = bounds;
                let columns = ((f32::from(bounds.size.width) / cell_w) as u16).max(2);
                let rows = ((f32::from(bounds.size.height) / cell_h) as u16).max(1);
                if let Some(term) = &g.term {
                    let (now_columns, now_rows) = term.size();
                    if (now_columns, now_rows) != (columns as usize, rows as usize) {
                        let started = Instant::now();
                        term.resize(
                            columns,
                            rows,
                            f32::from(bounds.size.width) as u16,
                            f32::from(bounds.size.height) as u16,
                        );
                        let took = started.elapsed().as_secs_f64() * 1000.0;
                        g.resized = Some((Instant::now(), took));
                    }
                }
                bounds
            },
            move |bounds, _, window, cx| {
                paint(&paint_grid, bounds, window, cx, theme, &paint_fonts);
            },
        )
        .size_full();
        let source = self.grid.borrow().scroll_source.clone();
        div()
            .id("terminal")
            .relative()
            .size_full()
            .overflow_hidden()
            .p(px(theme.spacing_sm))
            .bg(theme.background)
            .track_focus(&self.focus)
            .key_context(CONTEXT)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.key_down(event, cx)))
            .on_action(cx.listener(|this, _: &TerminalTab, _, _| {
                this.send(term_input::encode_key(Key::Tab, Mods::NONE, false))
            }))
            .on_action(cx.listener(|this, _: &TerminalBacktab, _, _| {
                this.send(term_input::encode_key(
                    Key::Tab,
                    Mods {
                        shift: true,
                        ..Mods::NONE
                    },
                    false,
                ))
            }))
            .on_action(cx.listener(|this, _: &text_input::Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &text_input::Paste, _, cx| this.paste(cx)))
            .on_action(cx.listener(|this, _: &text_input::SelectAll, _, cx| {
                if let Some(term) = &this.grid.borrow().term {
                    term.select_all();
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.mouse_down(event, window, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.mouse_down(event, window, cx)
                }),
            )
            .on_mouse_move(
                cx.listener(|this, event: &MouseMoveEvent, _, cx| this.mouse_move(event, cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| this.mouse_up(event, cx)),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| this.wheel(event, cx)))
            .child(surface)
            .children(source.map(|source| {
                scrollbar::scrollbar(Axis::Vertical, source, &self.bar, theme, 0.0, 0.0)
            }))
            .into_any_element()
    }
}

/// `results/tmp/files/term-10mb.txt` and the other terminal fixtures.
pub fn fixture(name: &str) -> PathBuf {
    crate::editor::fixture_path(&format!("files/{name}"))
}

/// View > Terminal window size.
pub const WINDOW_SIZE: (f32, f32) = (900.0, 600.0);

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn open<'a>(
        cx: &'a mut gpui::TestAppContext,
        command: (&str, &[&str]),
    ) -> (
        gpui::WindowHandle<TerminalView>,
        &'a mut gpui::VisualTestContext,
    ) {
        cx.executor().allow_parking();
        cx.update(|cx| {
            cx.set_global(crate::fonts::Fonts::system());
            cx.set_global(crate::actions::UiState::default());
            crate::actions::bind_keys(cx, &Default::default());
        });
        let command = (
            command.0.to_string(),
            command.1.iter().map(|arg| arg.to_string()).collect(),
        );
        let window =
            crate::tests::open_window_in(cx, gpui::WindowOptions::default(), move |window, cx| {
                cx.new(|cx| {
                    let mut view = TerminalView::new(Some(command), cx);
                    view.start(window, cx);
                    view
                })
            });
        let visual = gpui::VisualTestContext::from_window(window.into(), cx).into_mut();
        visual.run_until_parked();
        (window, visual)
    }

    /// Draws and runs tasks until the screen text satisfies `done` (the real clock: the PTY
    /// reader is a thread).
    fn settle(
        window: gpui::WindowHandle<TerminalView>,
        visual: &mut gpui::VisualTestContext,
        done: impl Fn(&str) -> bool,
    ) -> String {
        let mut text = String::new();
        for _ in 0..200 {
            visual.update(|window, cx| window.draw(cx).clear(cx));
            visual.run_until_parked();
            text = window
                .read_with(visual, |view, _| view.screen_text())
                .expect("read");
            if done(&text) {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        text
    }

    #[gpui::test]
    fn keys_reach_the_program_and_the_echo_is_drawn(cx: &mut gpui::TestAppContext) {
        let (window, visual) = open(cx, ("/bin/cat", &[]));
        settle(window, visual, |_| true);
        visual.simulate_keystrokes("h i enter");
        let text = settle(window, visual, |text| text.starts_with("hi\nhi"));
        assert!(text.starts_with("hi\nhi"), "{text:?}");
        let glyphs = window
            .read_with(visual, |view, _| view.painted_glyphs())
            .expect("read");
        assert_eq!(glyphs, 4, "two lines of two glyphs were painted");
    }

    #[gpui::test]
    fn the_grid_follows_the_size_and_output_scrolls_into_the_history(
        cx: &mut gpui::TestAppContext,
    ) {
        let script = "i=0; while [ $i -lt 400 ]; do echo row-$i; i=$((i+1)); done; exec sleep 5";
        let (window, visual) = open(cx, ("/bin/sh", &["-c", script]));
        let text = settle(window, visual, |text| text.contains("row-399"));
        assert!(text.contains("row-399"), "{text:?}");
        let (size, (history, offset)) = window
            .read_with(visual, |view, _| (view.grid_size(), view.history()))
            .expect("read");
        assert!(size.0 >= 2 && size.1 >= 1);
        assert!(history >= 150, "history {history}");
        assert_eq!(offset, 0);
        window
            .update(visual, |view, _, cx| view.scroll_lines(20, cx))
            .expect("scroll");
        let (_, offset) = window
            .read_with(visual, |view, _| view.history())
            .expect("read");
        assert_eq!(offset, 20);
    }
}
