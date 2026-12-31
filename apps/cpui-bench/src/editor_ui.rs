//! The editor window and route: two tabs, a plain textarea (cpui's own widget) and a code editor
//! drawn by hand on a canvas. cpui has no code editor, so the canvas takes focus, keys and text
//! (`.focusable().keys().ime()`), keeps its own scroll offset and draws only the lines on screen.
//!
//! Immediate mode forces one trick: the canvas returns its `Response` only after it has drawn,
//! but typing must change the text before the frame is drawn, or every key would show up one frame
//! late. So the input of a pass is handled first, using the focus state and rectangle the canvas
//! had in the previous pass, and the canvas is drawn from the result.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use cpui::accesskit::Role;
use cpui::{Color, Font, IconName, Key, Rect, Sizing, Ui, Waker};

use crate::app::thousands;
use crate::editor::{Editor, Highlighter, Pos, fixture_dir};

pub const FONT_SIZE: f32 = 13.0;
pub const LINE_HEIGHT: f32 = 20.0;
const GUTTER_PAD: f32 = 12.0;
/// Lines highlighted before the first frame on the loader thread.
const FIRST_SCREEN: usize = 48;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Plain,
    Code,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Load {
    Idle,
    Loading,
    Ready,
    Failed(String),
}

/// A change the user (or a scenario) made, timed until a frame shows it.
#[derive(Debug, Clone, Copy)]
pub struct Probe {
    pub sent: Instant,
    /// `EditorState::seen` has to reach this value for the frame to show the change.
    pub target: u64,
    pub visible: Option<Instant>,
}

struct Loaded {
    plain: String,
    code: Editor,
    highlighter: Highlighter,
    done_at: Instant,
}

pub struct EditorState {
    pub bar: crate::scrollbar::BarState,
    pub tab: Tab,
    pub load: Load,
    pub plain: String,
    pub code: Option<Editor>,
    highlighter: Option<Highlighter>,
    /// Scroll offset of the code editor in pixels.
    pub scroll: f32,
    rect: Option<Rect>,
    focused: bool,
    dragging: bool,
    pub want_focus: bool,
    /// Byte offset the caret of the plain text goes to in the next pass.
    plain_caret: Option<usize>,
    pub caret_placed: bool,
    last_click: Option<(Instant, usize)>,
    rx: Option<Receiver<Result<Loaded, String>>>,
    pub dir: Option<PathBuf>,
    pub dark: bool,
    // What the scenarios read.
    pub requested: Option<Instant>,
    pub done_at: Option<Instant>,
    pub code_drawn: bool,
    pub code_visible: Option<Instant>,
    /// Version of the code buffer (or length of the plain text) the latest pass drew.
    pub seen: u64,
    pub probes: Vec<Probe>,
    /// Clipboard text a copy or cut asks the app to set (needs `Ui`).
    copy: Option<String>,
}

impl EditorState {
    pub fn new(dir: Option<PathBuf>) -> EditorState {
        EditorState {
            tab: Tab::Plain,
            load: Load::Idle,
            plain: String::new(),
            code: None,
            highlighter: None,
            scroll: 0.0,
            bar: crate::scrollbar::BarState::default(),
            rect: None,
            focused: false,
            dragging: false,
            want_focus: false,
            plain_caret: None,
            caret_placed: false,
            last_click: None,
            rx: None,
            dir,
            dark: false,
            requested: None,
            done_at: None,
            code_drawn: false,
            code_visible: None,
            seen: 0,
            probes: Vec::new(),
            copy: None,
        }
    }

    /// Reads both fixtures and prepares the first screen of the code editor on a thread.
    pub fn start_load(&mut self, waker: Waker) {
        if self.load != Load::Idle {
            return;
        }
        let Some(dir) = fixture_dir(self.dir.as_deref()) else {
            self.load = Load::Failed("scripts/editor-fixtures.sh has not been run".into());
            return;
        };
        self.requested = Some(Instant::now());
        self.load = Load::Loading;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let dark = self.dark;
        std::thread::spawn(move || {
            let result = (|| {
                let plain = std::fs::read_to_string(dir.join("plain.txt"))
                    .map_err(|e| format!("plain.txt: {e}"))?;
                let sample = std::fs::read_to_string(dir.join("sample.rs"))
                    .map_err(|e| format!("sample.rs: {e}"))?;
                let mut code = Editor::new(&sample);
                let mut highlighter = Highlighter::new("rs", code.line_count(), dark);
                highlighter.sync(&mut code);
                highlighter.spans(&code, 0..FIRST_SCREEN);
                Ok(Loaded {
                    plain,
                    code,
                    highlighter,
                    done_at: Instant::now(),
                })
            })();
            let _ = tx.send(result);
            waker.wake();
        });
    }

    /// Takes the result of the loader thread.
    pub fn drain(&mut self) {
        let Some(rx) = &self.rx else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.rx = None;
        match result {
            Ok(loaded) => {
                self.plain = loaded.plain;
                self.code = Some(loaded.code);
                self.highlighter = Some(loaded.highlighter);
                self.done_at = Some(loaded.done_at);
                self.load = Load::Ready;
            }
            Err(error) => self.load = Load::Failed(error),
        }
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    pub fn lines(&self) -> usize {
        self.code.as_ref().map_or(0, Editor::line_count)
    }

    /// Puts the caret of both views at the start of `line` (from 0), on screen.
    pub fn place_caret(&mut self, line: usize) {
        self.caret_placed = true;
        self.plain_caret = Some(
            self.plain
                .split_inclusive('\n')
                .take(line)
                .map(str::len)
                .sum(),
        );
        if let Some(code) = &mut self.code {
            code.place(Pos { line, col: 0 }, false);
            let half = self.rect.map_or(400.0, |r| r.h) / 2.0;
            self.scroll = (code.caret.line as f32 * LINE_HEIGHT - half).max(0.0);
        }
    }

    /// Select all and delete, as Cmd+A then Backspace do; returns the version that shows it.
    pub fn bulk_delete(&mut self) -> u64 {
        let Some(code) = &mut self.code else { return 0 };
        code.select_all();
        code.backspace();
        code.version
    }

    pub fn undo(&mut self) -> u64 {
        let Some(code) = &mut self.code else { return 0 };
        code.undo();
        code.version
    }

    /// Moves the stamps taken at paint time to the time the frame was presented.
    pub fn restamp(&mut self, fix: &dyn Fn(&mut Option<Instant>)) {
        fix(&mut self.code_visible);
        self.probes.iter_mut().for_each(|p| fix(&mut p.visible));
    }

    /// Stamps the probes whose change a presented frame shows.
    pub fn mark_visible(&mut self, now: Instant) {
        if self.code_visible.is_none() && self.code_drawn {
            self.code_visible = Some(now);
        }
        for probe in self.probes.iter_mut().filter(|p| p.visible.is_none()) {
            if self.seen >= probe.target {
                probe.visible = Some(now);
            }
        }
    }

    /// Selection and caret of the code editor as "Ln 3, Col 14", for the status line.
    fn position_text(&self) -> String {
        match &self.code {
            Some(code) => {
                let line = code.line(code.caret.line);
                let col = line[..code.caret.col].chars().count() + 1;
                format!("Ln {}, Col {col}", code.caret.line + 1)
            }
            None => String::new(),
        }
    }
}

/// Number of digits of `n`.
fn digits(n: usize) -> usize {
    n.max(1).ilog10() as usize + 1
}

/// The pixel x of byte offset `col` of `line`, from the text start. ASCII lines (almost all of
/// them) cost no measuring; the font is monospaced.
fn column_x(measure: &dyn Fn(&str) -> f32, char_w: f32, line: &str, col: usize) -> f32 {
    let col = col.min(line.len());
    if line.is_ascii() {
        col as f32 * char_w
    } else {
        measure(&line[..col])
    }
}

/// Byte offset of the character nearest pixel `x` of `line`.
fn column_at(measure: &dyn Fn(&str) -> f32, char_w: f32, line: &str, x: f32) -> usize {
    if x <= 0.0 {
        return 0;
    }
    if line.is_ascii() {
        return ((x / char_w).round() as usize).min(line.len());
    }
    let mut best = (f32::MAX, line.len());
    for (at, _) in line
        .char_indices()
        .chain(std::iter::once((line.len(), ' ')))
    {
        let distance = (column_x(measure, char_w, line, at) - x).abs();
        if distance < best.0 {
            best = (distance, at);
        }
    }
    best.1
}

/// The editor: tab strip, one of the two views and the status line. `height` is the room for
/// the views in logical pixels (the textarea needs a row count).
pub fn show(ui: &mut Ui<'_>, state: &mut EditorState, height: f32) {
    state.dark = ui.theme().is_dark();
    state.start_load(ui.waker());
    ui.column().fill().children(|ui| {
        ui.row().w_fill().px(16).pt(8).children(|ui| {
            ui.tabs(
                &mut state.tab,
                &[(Tab::Plain, "Plain Text"), (Tab::Code, "Code")],
            );
        });
        ui.separator();
        match state.load.clone() {
            Load::Idle | Load::Loading => {
                ui.column()
                    .fill()
                    .items_center()
                    .justify_center()
                    .gap(12)
                    .children(|ui| {
                        ui.spinner();
                        ui.text("Opening documents\u{2026}").muted();
                    });
            }
            Load::Failed(error) => {
                ui.empty("Could not open the documents")
                    .icon(IconName::Alert)
                    .description(error);
            }
            Load::Ready => match state.tab {
                Tab::Plain => plain_view(ui, state, height),
                Tab::Code => code_view(ui, state),
            },
        }
    });
}

fn plain_view(ui: &mut Ui<'_>, state: &mut EditorState, height: f32) {
    // cpui's own multi-line text input, as it ships: the UI font (it has no font option, KI-010).
    let rows = ((height - 24.0) / 22.0).max(4.0) as u32;
    ui.column().fill().p(16).gap(8).children(|ui| {
        let response = ui
            .textarea(&mut state.plain)
            .multiline(rows)
            .aria_label("Plain text")
            .response();
        if std::mem::take(&mut state.want_focus) {
            ui.focus(&response);
        }
        if let Some(at) = state.plain_caret.take() {
            ui.select_text(&response, at..at);
        }
        state.focused = response.focused();
        state.seen = state.plain.len() as u64;
        let lines = state.plain.matches('\n').count() + 1;
        ui.text(format!("{} lines", thousands(lines)))
            .muted()
            .text_sm();
    });
}

fn code_view(ui: &mut Ui<'_>, state: &mut EditorState) {
    let theme = ui.theme();
    let font = Font::mono(FONT_SIZE);
    let number_font = Font::mono(FONT_SIZE - 1.0);
    let char_w = ui.font_system().measure(font, "M");
    let (Some(code), Some(highlighter)) = (&mut state.code, &mut state.highlighter) else {
        return;
    };
    highlighter.set_theme(theme.is_dark());
    let lines = code.line_count();
    let gutter = digits(lines) as f32 * char_w + GUTTER_PAD * 2.0;
    let viewport = state.rect.map_or(400.0, |r| r.h);
    let max_scroll = (lines as f32 * LINE_HEIGHT - viewport + LINE_HEIGHT).max(0.0);

    // 1. Input, from the previous pass's geometry.
    let before = (code.version, code.caret);
    let fonts = ui.font_system();
    let measure = |text: &str| fonts.measure(font, text);
    let input = ui.input();
    let pointer = input.pointer;
    // The scrollbar's grab area at the right edge is not the text.
    let bar = if max_scroll > 0.0 {
        crate::scrollbar::BAR
    } else {
        0.0
    };
    let inside = state
        .rect
        .zip(pointer)
        .is_some_and(|(r, (x, y))| r.contains(x, y) && x < r.x + r.w - bar);
    let extend = input.shift;
    let hit = |code: &Editor, rect: Rect, x: f32, y: f32, scroll: f32| {
        let line = (((y - rect.y + scroll) / LINE_HEIGHT).floor().max(0.0)) as usize;
        let line = line.min(lines - 1);
        let col = column_at(&measure, char_w, code.line(line), x - rect.x - gutter - 8.0);
        Pos { line, col }
    };
    if inside {
        state.scroll = (state.scroll + input.scroll).clamp(0.0, max_scroll);
    }
    if let (Some(rect), Some((x, y))) = (state.rect, pointer) {
        if input.pressed && inside {
            let at = hit(code, rect, x, y, state.scroll);
            code.place(at, extend);
            let now = Instant::now();
            let line = code.caret.line;
            if state
                .last_click
                .is_some_and(|(at, l)| l == line && now.duration_since(at) < DOUBLE_CLICK)
            {
                code.select_word();
            }
            state.last_click = Some((now, line));
            state.dragging = true;
        } else if input.down && state.dragging {
            let at = hit(code, rect, x, y, state.scroll);
            code.place(at, true);
        }
    }
    if input.released || !input.down {
        state.dragging = false;
    }
    if state.focused {
        let keys = input.keys.clone();
        let (shift, text) = (input.shift, input.text.clone());
        // `.ime()` claims the editing keys, including Undo and Redo, so Cmd+Z arrives as
        // `Key::Undo` and `shortcut_pressed` no longer sees it.
        for key in keys {
            match key {
                Key::Left => code.left(shift, false),
                Key::Right => code.right(shift, false),
                Key::WordLeft => code.left(shift, true),
                Key::WordRight => code.right(shift, true),
                Key::Up => code.vertical(-1, shift),
                Key::Down => code.vertical(1, shift),
                Key::PageUp => code.vertical(-((viewport / LINE_HEIGHT) as isize), shift),
                Key::PageDown => code.vertical((viewport / LINE_HEIGHT) as isize, shift),
                Key::Home => code.home(shift),
                Key::End => code.end(shift),
                Key::Backspace => code.backspace(),
                Key::Delete => code.delete(),
                Key::Enter => code.newline(),
                Key::SelectAll => code.select_all(),
                Key::Copy if code.has_selection() => state.copy = Some(code.selected_text()),
                Key::Cut if code.has_selection() => state.copy = Some(code.cut()),
                Key::Undo => {
                    code.undo();
                }
                Key::Redo => {
                    code.redo();
                }
                _ => {}
            }
        }
        let typed: String = text
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        code.insert(&typed);
    }
    let changed = (code.version, code.caret) != before;
    if changed {
        // Keep the caret on screen.
        let top = code.caret.line as f32 * LINE_HEIGHT;
        if top < state.scroll {
            state.scroll = top;
        } else if top + LINE_HEIGHT > state.scroll + viewport {
            state.scroll = top + LINE_HEIGHT - viewport;
        }
        state.scroll = state.scroll.clamp(0.0, max_scroll);
    }
    highlighter.sync(code);

    // 2. Draw what is on screen.
    let first = (state.scroll / LINE_HEIGHT).floor() as usize;
    let count = (viewport / LINE_HEIGHT).ceil() as usize + 2;
    let spans = highlighter.spans(code, first..first + count);
    let default = highlighter
        .foreground()
        .map_or(theme.foreground, Color::hex);
    let scroll = state.scroll;
    let focused = state.focused;
    let version = code.version;
    let code_ref: &Editor = code;
    let (sel_start, sel_end) = code_ref.selection();
    let caret = code_ref.caret;
    let response = ui
        .canvas(Sizing::FILL, Sizing::FILL)
        .focusable()
        .keys(&[
            Key::Left,
            Key::Right,
            Key::Up,
            Key::Down,
            Key::WordLeft,
            Key::WordRight,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::Backspace,
            Key::Delete,
            Key::Enter,
            Key::SelectAll,
            Key::Copy,
            Key::Cut,
            Key::Undo,
            Key::Redo,
        ])
        .ime()
        .aria_role(Role::MultilineTextInput)
        .aria_label("Code editor")
        .aria_value(code_ref.line(caret.line))
        .paint(|p| {
            let (w, h) = p.size();
            p.rect(Rect::new(0.0, 0.0, w, h), theme.background);
            let text_x = gutter + 8.0;
            let preedit = p.ime().map(|ime| ime.preedit().to_string());
            for (offset, line_spans) in spans.iter().enumerate() {
                let index = first + offset;
                if index >= lines {
                    break;
                }
                let y = index as f32 * LINE_HEIGHT - scroll;
                let text = code_ref.line(index);
                if index == caret.line && !code_ref.has_selection() {
                    p.rect(Rect::new(gutter, y, w - gutter, LINE_HEIGHT), theme.muted);
                }
                if index >= sel_start.line && index <= sel_end.line && code_ref.has_selection() {
                    let from = if index == sel_start.line {
                        sel_start.col
                    } else {
                        0
                    };
                    let (to, newline) = if index == sel_end.line {
                        (sel_end.col, 0.0)
                    } else {
                        (text.len(), char_w)
                    };
                    let x0 = text_x + column_x(&|t| p.measure(font, t), char_w, text, from);
                    let x1 = text_x + column_x(&|t| p.measure(font, t), char_w, text, to) + newline;
                    p.rect(
                        Rect::new(x0, y, (x1 - x0).max(2.0), LINE_HEIGHT),
                        theme.selection,
                    );
                }
                let mut covered = 0;
                for span in line_spans {
                    let piece = &text[span.range.clone()];
                    if !piece.trim().is_empty() {
                        let x = text_x
                            + column_x(&|t| p.measure(font, t), char_w, text, span.range.start);
                        p.text(font, (x, y + 3.0), piece, Color::hex(span.rgb));
                    }
                    covered = span.range.end;
                }
                if covered < text.len() {
                    let x = text_x + column_x(&|t| p.measure(font, t), char_w, text, covered);
                    p.text(font, (x, y + 3.0), &text[covered..], default);
                }
            }
            // The gutter is drawn over the text that scrolls under it horizontally (none here)
            // and carries the line numbers.
            p.rect(Rect::new(0.0, 0.0, gutter, h), theme.surface);
            for offset in 0..spans.len() {
                let index = first + offset;
                if index >= lines {
                    break;
                }
                let y = index as f32 * LINE_HEIGHT - scroll;
                let number = (index + 1).to_string();
                let x = gutter - GUTTER_PAD - number.len() as f32 * char_w;
                let color = if index == caret.line {
                    theme.foreground
                } else {
                    theme.muted_foreground
                };
                p.text(number_font, (x, y + 3.0), number, color);
            }
            // Caret (a solid bar: a blinking one would keep the app redrawing while idle).
            let line_text = code_ref.line(caret.line);
            let caret_x = text_x + column_x(&|t| p.measure(font, t), char_w, line_text, caret.col);
            let caret_y = caret.line as f32 * LINE_HEIGHT - scroll;
            if let Some(preedit) = preedit.filter(|text| !text.is_empty()) {
                let width = p.measure(font, &preedit);
                p.rect(
                    Rect::new(caret_x, caret_y + LINE_HEIGHT - 3.0, width, 1.0),
                    theme.foreground,
                );
                p.text(font, (caret_x, caret_y + 3.0), preedit, theme.foreground);
            }
            if focused {
                p.rect(
                    Rect::new(caret_x, caret_y + 2.0, 2.0, LINE_HEIGHT - 4.0),
                    theme.accent,
                );
                p.ime_caret(Rect::new(caret_x, caret_y, 2.0, LINE_HEIGHT));
            }
        });
    state.rect = Some(response.rect());
    // The scrollbar (overlay or legacy, drag and click-to-page): see `scrollbar.rs`.
    let rect = response.rect();
    let extent = lines as f32 * LINE_HEIGHT + LINE_HEIGHT;
    if let Some(offset) = crate::scrollbar::vertical(
        ui,
        "editor",
        &mut state.bar,
        rect,
        (state.scroll, extent, rect.h),
        &theme,
    ) {
        state.scroll = offset.clamp(0.0, max_scroll);
    }
    state.focused = response.focused();
    state.seen = version;
    state.code_drawn = true;
    if std::mem::take(&mut state.want_focus) {
        ui.focus(&response);
    }
    if let Some(text) = state.copy.take() {
        ui.copy_text(text);
    }
    // Status line.
    let position = state.position_text();
    ui.row()
        .w_fill()
        .h(28)
        .px(16)
        .items_center()
        .children(|ui| {
            ui.text(format!("{position} \u{b7} {} lines", thousands(lines)))
                .muted()
                .text_sm();
        });
}
