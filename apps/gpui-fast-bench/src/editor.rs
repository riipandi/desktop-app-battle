//! The editor: a plain textarea and a code editor with syntax highlighting, both on the same
//! hand-built core (`buffer.rs`, `highlight.rs`). GPUI Fast has no multi-line text widget:
//! this is a virtualized list of lines (`uniform_list`) plus an input handler for the platform
//! text input (IME). Used in the Editor route and in the Editor window (File > Open Editor).
//!
//! Limits: no soft wrap and no horizontal scroll (long lines are clipped), one cursor, no
//! scroll bar, monospace text only (the cursor and selection use the shaped line, so wide
//! characters still land correctly, but columns are not aligned for them).

use std::cell::Cell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, ClipboardEntry, ClipboardItem, Context, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, FontWeight, HighlightStyle, MouseButton,
    MouseDownEvent, MouseMoveEvent, ObjectFit, Pixels, Point, ScrollStrategy, SharedString,
    StyledText, TextRun, UTF16Selection, UnderlineStyle, UniformListScrollHandle, Window, actions,
    canvas, div, font, img, point, prelude::*, px, uniform_list,
};

use crate::actions::{Redo, UiState, Undo};
use crate::buffer::{Buffer, Pos};
use crate::fonts::Fonts;
use crate::highlight::HighlightCache;
use crate::text_input::{Copy, Cut, Paste, SelectAll};
use crate::ui::{Theme, button};

actions!(
    editor,
    [
        Up,
        Down,
        Left,
        Right,
        SelectUp,
        SelectDown,
        SelectLeft,
        SelectRight,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        LineStart,
        LineEnd,
        SelectLineStart,
        SelectLineEnd,
        DocStart,
        DocEnd,
        PageUp,
        PageDown,
        Enter,
        Tab,
        Backspace,
        Delete,
    ]
);

pub const KEY_CONTEXT: &str = "Editor";
pub const LINE_HEIGHT: f32 = 20.0;
pub const FONT_SIZE: f32 = 13.0;
const GUTTER_WIDTH: f32 = 56.0;
const TEXT_PAD: f32 = 8.0;
/// Lines highlighted when the code editor is built, so `open_done_ms` includes the first screen.
const FIRST_SCREEN: usize = 60;

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    use gpui::KeyBinding;
    let c = Some(KEY_CONTEXT);
    vec![
        KeyBinding::new("up", Up, c),
        KeyBinding::new("down", Down, c),
        KeyBinding::new("left", Left, c),
        KeyBinding::new("right", Right, c),
        KeyBinding::new("shift-up", SelectUp, c),
        KeyBinding::new("shift-down", SelectDown, c),
        KeyBinding::new("shift-left", SelectLeft, c),
        KeyBinding::new("shift-right", SelectRight, c),
        KeyBinding::new("alt-left", WordLeft, c),
        KeyBinding::new("alt-right", WordRight, c),
        KeyBinding::new("shift-alt-left", SelectWordLeft, c),
        KeyBinding::new("shift-alt-right", SelectWordRight, c),
        KeyBinding::new("cmd-left", LineStart, c),
        KeyBinding::new("cmd-right", LineEnd, c),
        KeyBinding::new("home", LineStart, c),
        KeyBinding::new("end", LineEnd, c),
        KeyBinding::new("shift-cmd-left", SelectLineStart, c),
        KeyBinding::new("shift-cmd-right", SelectLineEnd, c),
        KeyBinding::new("cmd-up", DocStart, c),
        KeyBinding::new("cmd-down", DocEnd, c),
        KeyBinding::new("pageup", PageUp, c),
        KeyBinding::new("pagedown", PageDown, c),
        KeyBinding::new("enter", Enter, c),
        KeyBinding::new("tab", Tab, c),
        KeyBinding::new("backspace", Backspace, c),
        KeyBinding::new("delete", Delete, c),
        KeyBinding::new("cmd-a", SelectAll, c),
        KeyBinding::new("cmd-c", Copy, c),
        KeyBinding::new("cmd-x", Cut, c),
        KeyBinding::new("cmd-v", Paste, c),
    ]
}

/// Folder with the fixtures of `scripts/editor-fixtures.sh`: `--fixtures=<dir>`, else the app
/// data folder when it holds an `editor/` folder (`make install-data`), else `results/tmp`
/// found above the working directory or the executable.
static FIXTURES: OnceLock<PathBuf> = OnceLock::new();
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_data_dir(dir: PathBuf) {
    DATA_DIR.set(dir).ok();
}

pub fn set_fixtures_dir(dir: PathBuf) {
    FIXTURES.set(dir).ok();
}

pub fn fixture_path(name: &str) -> PathBuf {
    let base = FIXTURES.get_or_init(|| {
        if let Some(data) = DATA_DIR.get().filter(|dir| dir.join("editor").is_dir()) {
            return data.clone();
        }
        let starts = [
            std::env::current_dir().ok(),
            std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(PathBuf::from)),
        ];
        starts
            .into_iter()
            .flatten()
            .flat_map(|start| start.ancestors().map(PathBuf::from).collect::<Vec<_>>())
            .map(|dir| dir.join("results/tmp"))
            .find(|dir| dir.join("editor").is_dir())
            .unwrap_or_else(|| PathBuf::from("results/tmp"))
    });
    base.join(name)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Plain textarea: no gutter, no highlighting.
    Plain,
    /// Code editor: line numbers, syntax highlighting, current line highlight.
    Code,
}

impl Kind {
    fn file(self) -> &'static str {
        match self {
            Kind::Plain => "editor/plain.txt",
            Kind::Code => "editor/sample.rs",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Kind::Plain => "Plain Text",
            Kind::Code => "Code",
        }
    }
}

pub struct EditorView {
    kind: Kind,
    buffer: Buffer,
    anchor: Pos,
    head: Pos,
    /// Column (in chars) that Up and Down try to keep.
    goal: Option<usize>,
    /// IME composition: the line and the byte range of the marked text.
    marked: Option<(usize, Range<usize>)>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    bar: crate::scrollbar::ScrollbarState,
    last_visible: Range<usize>,
    highlight: Option<HighlightCache>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    selecting: bool,
    mono: SharedString,
    error: Option<String>,
    /// An image pasted from the clipboard: shown above the editor, never written anywhere.
    pasted: Option<Arc<gpui::Image>>,
    /// When the buffer (and for code the first screen of colors) was ready.
    pub opened_at: Instant,
}

impl EditorView {
    pub fn pasted_image(&self) -> Option<Arc<gpui::Image>> {
        self.pasted.clone()
    }

    pub fn clear_pasted_image(&mut self, cx: &mut Context<Self>) {
        self.pasted = None;
        cx.notify();
    }

    /// Reads the fixture of `kind` and builds the buffer. A file that cannot be read gives an
    /// empty buffer and an error the view shows.
    pub fn open(kind: Kind, cx: &mut Context<Self>) -> Self {
        let path = fixture_path(kind.file());
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::from_text(kind, &text, None, cx),
            Err(error) => {
                Self::from_text(kind, "", Some(format!("{}: {error}", path.display())), cx)
            }
        }
    }

    pub fn from_text(
        kind: Kind,
        text: &str,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let buffer = Buffer::from_text(text);
        let dark = Theme::current(cx).is_dark_theme();
        let highlight = (kind == Kind::Code).then(|| {
            let mut cache = HighlightCache::new(dark, buffer.line_count());
            for line in 0..FIRST_SCREEN.min(buffer.line_count()) {
                cache.runs(&buffer, line);
            }
            cache
        });
        Self {
            kind,
            buffer,
            anchor: Pos::default(),
            head: Pos::default(),
            goal: None,
            marked: None,
            focus: cx.focus_handle().tab_index(40).tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            bar: Default::default(),
            last_visible: 0..0,
            highlight,
            bounds: Rc::new(Cell::new(Bounds::default())),
            selecting: false,
            mono: cx.global::<Fonts>().mono.clone(),
            error,
            pasted: None,
            opened_at: Instant::now(),
        }
    }

    pub fn focus_handle_ref(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn line_count(&self) -> usize {
        self.buffer.line_count()
    }

    pub fn cursor(&self) -> Pos {
        self.head
    }

    fn selection(&self) -> (Pos, Pos) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    fn gutter(&self) -> f32 {
        if self.kind == Kind::Code {
            GUTTER_WIDTH
        } else {
            0.0
        }
    }

    /// Moves the caret (extending the selection when `extend`), keeps it visible and redraws.
    fn move_to(&mut self, pos: Pos, extend: bool, keep_goal: bool, cx: &mut Context<Self>) {
        self.head = pos;
        if !extend {
            self.anchor = pos;
        }
        if !keep_goal {
            self.goal = None;
        }
        self.marked = None;
        self.reveal(pos.line);
        cx.notify();
    }

    /// Scrolls so that `line` is on screen.
    fn reveal(&self, line: usize) {
        let visible = &self.last_visible;
        if visible.is_empty() {
            self.scroll.scroll_to_item(line, ScrollStrategy::Center);
        } else if line < visible.start {
            self.scroll.scroll_to_item(line, ScrollStrategy::Top);
        } else if line + 1 >= visible.end {
            self.scroll.scroll_to_item(line, ScrollStrategy::Bottom);
        }
    }

    /// Puts the caret at `pos` and scrolls it to the middle of the view (scenarios, tests).
    pub fn set_cursor(&mut self, pos: Pos, cx: &mut Context<Self>) {
        let line = pos.line.min(self.buffer.line_count() - 1);
        let col = pos.col.min(self.buffer.line(line).len());
        self.head = Pos::new(line, col);
        self.anchor = self.head;
        self.scroll.scroll_to_item(line, ScrollStrategy::Center);
        cx.notify();
    }

    /// Scrolls the first visible line to `line` (editor-scroll).
    pub fn scroll_to_line(&self, line: usize) {
        self.scroll
            .scroll_to_item(line.min(self.buffer.line_count() - 1), ScrollStrategy::Top);
    }

    fn vertical(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        let line = self
            .head
            .line
            .saturating_add_signed(delta)
            .min(self.buffer.line_count() - 1);
        if line == self.head.line && delta != 0 {
            // At the first or last line Up and Down go to the line start or end.
            let edge = if delta < 0 {
                0
            } else {
                self.buffer.line(line).len()
            };
            self.move_to(Pos::new(line, edge), extend, false, cx);
            return;
        }
        let goal = self
            .goal
            .unwrap_or_else(|| self.buffer.chars_before(self.head.line, self.head.col));
        let col = self.buffer.col_for_char(line, goal);
        self.move_to(Pos::new(line, col), extend, true, cx);
        self.goal = Some(goal);
    }

    fn page(&self) -> isize {
        (self.last_visible.len().max(2) - 1) as isize
    }

    /// Replaces the selection (or the marked text) with `text` and puts the caret after it.
    fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        let (start, end) = self.selection();
        self.replace(start, end, text, cx);
    }

    fn replace(&mut self, start: Pos, end: Pos, text: &str, cx: &mut Context<Self>) {
        let caret = self.buffer.edit(start, end, text);
        self.after_edit(start.line, caret, cx);
    }

    fn after_edit(&mut self, from_line: usize, caret: Pos, cx: &mut Context<Self>) {
        if let Some(cache) = &mut self.highlight {
            cache.invalidate_from(from_line, self.buffer.line_count());
        }
        self.head = caret;
        self.anchor = caret;
        self.goal = None;
        self.reveal(caret.line);
        cx.notify();
    }

    /// Types `text` through the same path the platform input method uses.
    pub fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(None, text, window, cx);
    }

    pub fn select_all_text(&mut self, cx: &mut Context<Self>) {
        self.anchor = Pos::default();
        self.head = self.buffer.end();
        self.marked = None;
        cx.notify();
    }

    /// Deletes the selection, or one grapheme before (`backward`) or after the caret.
    pub fn delete_selection_or(&mut self, backward: bool, cx: &mut Context<Self>) {
        let (start, end) = self.selection();
        if start != end {
            self.replace(start, end, "", cx);
        } else if backward {
            let from = self.buffer.left(self.head);
            self.replace(from, self.head, "", cx);
        } else {
            let to = self.buffer.right(self.head);
            self.replace(self.head, to, "", cx);
        }
    }

    pub fn undo_edit(&mut self, cx: &mut Context<Self>) {
        if let Some(caret) = self.buffer.undo() {
            self.after_edit(0, caret, cx);
        }
    }

    pub fn redo_edit(&mut self, cx: &mut Context<Self>) {
        if let Some(caret) = self.buffer.redo() {
            self.after_edit(0, caret, cx);
        }
    }

    fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection();
        (start != end).then(|| self.buffer.text_in(start, end))
    }

    fn shaped(&self, line: usize, window: &Window) -> gpui::ShapedLine {
        let text: SharedString = self.buffer.line(line).to_string().into();
        let run = TextRun {
            len: text.len(),
            font: font(self.mono.clone()),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_line(text, px(FONT_SIZE), &[run], None)
    }

    /// Buffer position under a window point, from the bounds of the last paint.
    fn pos_for_point(&self, position: Point<Pixels>, window: &Window) -> Pos {
        let bounds = self.bounds.get();
        let offset = self.scroll.0.borrow().base_handle.offset();
        let content_y = f32::from(position.y - bounds.top() - offset.y);
        let line =
            ((content_y / LINE_HEIGHT).floor().max(0.0) as usize).min(self.buffer.line_count() - 1);
        let x = position.x - bounds.left() - px(self.gutter() + TEXT_PAD);
        let col = self
            .shaped(line, window)
            .closest_index_for_x(x.max(px(0.0)));
        Pos::new(line, col.min(self.buffer.line(line).len()))
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.selecting = true;
        let pos = self.pos_for_point(event.position, window);
        self.move_to(pos, event.modifiers.shift, false, cx);
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            let pos = self.pos_for_point(event.position, window);
            self.move_to(pos, true, false, cx);
        }
    }

    // Line-local UTF-16 offsets for the platform input handler: the "document" the input
    // method sees is the caret's line (or the marked line), which keeps every call O(line).

    fn input_line(&self) -> usize {
        self.marked
            .as_ref()
            .map_or(self.head.line, |(line, _)| *line)
    }

    fn utf16_to_byte(&self, line: usize, offset: usize) -> usize {
        let text = self.buffer.line(line);
        let mut units = 0;
        for (index, ch) in text.char_indices() {
            if units >= offset {
                return index;
            }
            units += ch.len_utf16();
        }
        text.len()
    }

    fn byte_to_utf16(&self, line: usize, byte: usize) -> usize {
        self.buffer.line(line)[..byte.min(self.buffer.line(line).len())]
            .chars()
            .map(char::len_utf16)
            .sum()
    }

    /// Colored, selected and underlined ranges of a row, merged into one list.
    fn row_highlights(&mut self, ix: usize, theme: Theme) -> Vec<(Range<usize>, HighlightStyle)> {
        let length = self.buffer.line(ix).len();
        let (start, end) = self.selection();
        let selected = (start != end && ix >= start.line && ix <= end.line).then(|| {
            let from = if ix == start.line { start.col } else { 0 };
            let to = if ix == end.line { end.col } else { length };
            from..to
        });
        let selected = selected.filter(|range| range.start < range.end);
        let marked = self
            .marked
            .as_ref()
            .filter(|(line, _)| *line == ix)
            .map(|(_, range)| range.clone());
        let runs = match &mut self.highlight {
            Some(cache) => cache.runs(&self.buffer, ix),
            None => Default::default(),
        };
        if runs.is_empty() && selected.is_none() && marked.is_none() {
            return Vec::new();
        }
        let mut cuts: Vec<usize> = vec![0, length];
        for range in runs
            .iter()
            .map(|(range, _)| range)
            .chain(selected.iter())
            .chain(marked.iter())
        {
            cuts.extend([range.start.min(length), range.end.min(length)]);
        }
        cuts.sort_unstable();
        cuts.dedup();
        let inside = |range: &Option<Range<usize>>, at: usize| {
            range
                .as_ref()
                .is_some_and(|range| range.start <= at && at < range.end)
        };
        cuts.windows(2)
            .filter_map(|pair| {
                let (a, b) = (pair[0], pair[1]);
                let color = runs
                    .iter()
                    .find(|(range, _)| range.start <= a && a < range.end)
                    .map(|(_, color)| (*color).into());
                let background = inside(&selected, a).then(|| theme.selection.into());
                let underline = inside(&marked, a).then(|| UnderlineStyle {
                    color: Some(theme.text.into()),
                    thickness: px(1.0),
                    wavy: false,
                });
                (color.is_some() || background.is_some() || underline.is_some()).then(|| {
                    (
                        a..b,
                        HighlightStyle {
                            color,
                            background_color: background,
                            underline,
                            ..Default::default()
                        },
                    )
                })
            })
            .collect()
    }

    fn render_row(
        &mut self,
        ix: usize,
        focused: bool,
        theme: Theme,
        window: &mut Window,
    ) -> AnyElement {
        let text: SharedString = self.buffer.line(ix).to_string().into();
        let highlights = self.row_highlights(ix, theme);
        let (start, end) = self.selection();
        let current = self.kind == Kind::Code && ix == self.head.line && start == end;
        let cursor_x = (focused && ix == self.head.line)
            .then(|| f32::from(self.shaped(ix, window).x_for_index(self.head.col)));
        div()
            .h(px(LINE_HEIGHT))
            .w_full()
            .flex()
            .when(current, |row| row.bg(theme.surface_alt))
            .when(self.kind == Kind::Code, |row| {
                row.child(
                    div()
                        .w(px(GUTTER_WIDTH))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .pr(px(10.0))
                        .text_color(if current {
                            theme.text
                        } else {
                            theme.text_muted
                        })
                        .child((ix + 1).to_string()),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .overflow_hidden()
                    .child(
                        div()
                            .pl(px(TEXT_PAD))
                            .whitespace_nowrap()
                            .child(StyledText::new(text).with_highlights(highlights)),
                    )
                    .children(cursor_x.map(|x| {
                        div()
                            .absolute()
                            .top_0()
                            .left(px(TEXT_PAD + x))
                            .w(px(1.5))
                            .h(px(LINE_HEIGHT))
                            .bg(theme.accent)
                    })),
            )
            .into_any_element()
    }
}

impl Focusable for EditorView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EntityInputHandler for EditorView {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let line = self.input_line();
        let start = self.utf16_to_byte(line, range_utf16.start);
        let end = self.utf16_to_byte(line, range_utf16.end).max(start);
        actual_range.replace(self.byte_to_utf16(line, start)..self.byte_to_utf16(line, end));
        Some(self.buffer.line(line)[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let line = self.input_line();
        let (start, end) = self.selection();
        let (from, to) = if start.line == end.line && start.line == line {
            (start.col, end.col)
        } else {
            (
                self.head.col.min(self.buffer.line(line).len()),
                self.head.col.min(self.buffer.line(line).len()),
            )
        };
        Some(UTF16Selection {
            range: self.byte_to_utf16(line, from)..self.byte_to_utf16(line, to),
            reversed: self.head < self.anchor,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked.as_ref().map(|(line, range)| {
            self.byte_to_utf16(*line, range.start)..self.byte_to_utf16(*line, range.end)
        })
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (start, end) = self.replacement_range(range_utf16);
        self.marked = None;
        self.replace(start, end, new_text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (start, end) = self.replacement_range(range_utf16);
        self.replace(start, end, new_text, cx);
        if new_text.is_empty() || new_text.contains('\n') {
            self.marked = None;
            return;
        }
        let marked = start.col..start.col + new_text.len();
        let caret_in_text = new_selected_range_utf16
            .map(|range| {
                let mut units = 0;
                new_text
                    .char_indices()
                    .find(|(_, ch)| {
                        let found = units >= range.end;
                        units += ch.len_utf16();
                        found
                    })
                    .map_or(new_text.len(), |(index, _)| index)
            })
            .unwrap_or(new_text.len());
        self.head = Pos::new(start.line, start.col + caret_in_text);
        self.anchor = self.head;
        self.marked = Some((start.line, marked));
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.input_line();
        let shaped = self.shaped(line, window);
        let start = self.utf16_to_byte(line, range_utf16.start);
        let end = self.utf16_to_byte(line, range_utf16.end);
        let offset = self.scroll.0.borrow().base_handle.offset();
        let top = bounds.top() + offset.y + px(line as f32 * LINE_HEIGHT);
        let left = bounds.left() + px(self.gutter() + TEXT_PAD);
        Some(Bounds::from_corners(
            point(left + shaped.x_for_index(start), top),
            point(left + shaped.x_for_index(end), top + px(LINE_HEIGHT)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let pos = self.pos_for_point(position, window);
        (pos.line == self.input_line()).then(|| self.byte_to_utf16(pos.line, pos.col))
    }
}

impl EditorView {
    /// The text range an input-method call replaces: the given range on the input line, else
    /// the marked text, else the selection.
    fn replacement_range(&self, range_utf16: Option<Range<usize>>) -> (Pos, Pos) {
        let line = self.input_line();
        match range_utf16 {
            Some(range) => (
                Pos::new(line, self.utf16_to_byte(line, range.start)),
                Pos::new(line, self.utf16_to_byte(line, range.end)),
            ),
            None => match &self.marked {
                Some((line, range)) => (Pos::new(*line, range.start), Pos::new(*line, range.end)),
                None => self.selection(),
            },
        }
    }
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        if let Some(cache) = &mut self.highlight {
            cache.set_dark(theme.is_dark_theme(), self.buffer.line_count());
        }
        let focused = self.focus.is_focused(window);
        let entity = cx.entity();
        let focus = self.focus.clone();
        let bounds_cell = self.bounds.clone();
        let count = self.buffer.line_count();
        let list = uniform_list(
            "editor-lines",
            count,
            cx.processor(move |this, range: Range<usize>, window, cx| {
                this.last_visible = range.clone();
                let focused = this.focus.is_focused(window);
                let theme = Theme::current(cx);
                range
                    .map(|ix| this.render_row(ix, focused, theme, window))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let mut root = div()
            .id("editor")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .border_2()
            .border_color(if focused { theme.accent } else { theme.border })
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(self.mono.clone())
            .text_size(px(FONT_SIZE))
            .line_height(px(LINE_HEIGHT))
            .cursor(gpui::CursorStyle::IBeam)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            );
        root = root
            .on_action(cx.listener(|this, _: &Up, _, cx| this.vertical(-1, false, cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.vertical(1, false, cx)))
            .on_action(cx.listener(|this, _: &SelectUp, _, cx| this.vertical(-1, true, cx)))
            .on_action(cx.listener(|this, _: &SelectDown, _, cx| this.vertical(1, true, cx)))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| {
                let page = this.page();
                this.vertical(-page, false, cx)
            }))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| {
                let page = this.page();
                this.vertical(page, false, cx)
            }))
            .on_action(cx.listener(|this, _: &Left, _, cx| {
                let (start, end) = this.selection();
                let to = if start != end {
                    start
                } else {
                    this.buffer.left(this.head)
                };
                this.move_to(to, false, false, cx)
            }))
            .on_action(cx.listener(|this, _: &Right, _, cx| {
                let (start, end) = this.selection();
                let to = if start != end {
                    end
                } else {
                    this.buffer.right(this.head)
                };
                this.move_to(to, false, false, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectLeft, _, cx| {
                this.move_to(this.buffer.left(this.head), true, false, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectRight, _, cx| {
                this.move_to(this.buffer.right(this.head), true, false, cx)
            }))
            .on_action(cx.listener(|this, _: &WordLeft, _, cx| {
                this.move_to(this.buffer.word_left(this.head), false, false, cx)
            }))
            .on_action(cx.listener(|this, _: &WordRight, _, cx| {
                this.move_to(this.buffer.word_right(this.head), false, false, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectWordLeft, _, cx| {
                this.move_to(this.buffer.word_left(this.head), true, false, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectWordRight, _, cx| {
                this.move_to(this.buffer.word_right(this.head), true, false, cx)
            }))
            .on_action(cx.listener(|this, _: &LineStart, _, cx| {
                this.move_to(Pos::new(this.head.line, 0), false, false, cx)
            }))
            .on_action(cx.listener(|this, _: &LineEnd, _, cx| {
                let end = this.buffer.line(this.head.line).len();
                this.move_to(Pos::new(this.head.line, end), false, false, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectLineStart, _, cx| {
                this.move_to(Pos::new(this.head.line, 0), true, false, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectLineEnd, _, cx| {
                let end = this.buffer.line(this.head.line).len();
                this.move_to(Pos::new(this.head.line, end), true, false, cx)
            }))
            .on_action(cx.listener(|this, _: &DocStart, _, cx| {
                this.move_to(Pos::default(), false, false, cx)
            }))
            .on_action(cx.listener(|this, _: &DocEnd, _, cx| {
                this.move_to(this.buffer.end(), false, false, cx)
            }));
        root = root
            .on_action(cx.listener(|this, _: &Enter, _, cx| {
                let indent: String = if this.kind == Kind::Code {
                    this.buffer
                        .line(this.head.line)
                        .chars()
                        .take_while(|ch| *ch == ' ')
                        .collect()
                } else {
                    String::new()
                };
                this.insert(&format!("\n{indent}"), cx)
            }))
            .on_action(cx.listener(|this, _: &Tab, _, cx| this.insert("    ", cx)))
            .on_action(cx.listener(|this, _: &Backspace, _, cx| this.delete_selection_or(true, cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.delete_selection_or(false, cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all_text(cx)))
            .on_action(cx.listener(|this, _: &Copy, _, cx| {
                if let Some(text) = this.selected_text() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }))
            .on_action(cx.listener(|this, _: &Cut, _, cx| {
                if let Some(text) = this.selected_text() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    this.delete_selection_or(true, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Paste, _, cx| {
                let Some(item) = cx.read_from_clipboard() else {
                    return;
                };
                if let Some(text) = item.text() {
                    this.insert(&text.replace("\r\n", "\n"), cx);
                } else if let Some(image) = item.entries().iter().find_map(|entry| match entry {
                    ClipboardEntry::Image(image) => Some(image.clone()),
                    _ => None,
                }) {
                    this.pasted = Some(Arc::new(image));
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo_edit(cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.redo_edit(cx)));
        match self.error.clone() {
            Some(error) => root
                .items_center()
                .justify_center()
                .gap(px(theme.spacing_sm))
                .child(
                    div()
                        .text_size(px(theme.font_lg))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Could not open the file."),
                )
                .child(
                    div()
                        .text_color(theme.text_muted)
                        .text_size(px(theme.font_sm))
                        .child(error),
                ),
            None => root.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .child(
                        canvas(
                            |bounds, _, _| bounds,
                            move |bounds, _, window, cx| {
                                bounds_cell.set(bounds);
                                window.handle_input(
                                    &focus,
                                    ElementInputHandler::new(bounds, entity),
                                    cx,
                                );
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(crate::scrollbar::scrollbar(
                        crate::scrollbar::Axis::Vertical,
                        self.scroll.clone(),
                        &self.bar,
                        theme,
                        0.0,
                        0.0,
                    )),
            ),
        }
    }
}

/// The two editors behind tabs. Each tab is built when first shown, so opening the panel costs
/// one file.
pub struct EditorPanel {
    tab: Kind,
    plain: Option<Entity<EditorView>>,
    code: Option<Entity<EditorView>>,
}

impl EditorPanel {
    pub fn new(tab: Kind, cx: &mut Context<Self>) -> Self {
        let mut panel = Self {
            tab,
            plain: None,
            code: None,
        };
        panel.ensure(tab, cx);
        panel
    }

    fn ensure(&mut self, tab: Kind, cx: &mut Context<Self>) {
        let slot = match tab {
            Kind::Plain => &mut self.plain,
            Kind::Code => &mut self.code,
        };
        if slot.is_none() {
            *slot = Some(cx.new(|cx| EditorView::open(tab, cx)));
        }
    }

    pub fn select_tab(&mut self, tab: Kind, cx: &mut Context<Self>) {
        self.tab = tab;
        self.ensure(tab, cx);
        cx.notify();
    }

    pub fn current(&self) -> Option<Entity<EditorView>> {
        match self.tab {
            Kind::Plain => self.plain.clone(),
            Kind::Code => self.code.clone(),
        }
    }
}

impl Render for EditorPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let current = self.current();
        let pasted = current
            .as_ref()
            .and_then(|editor| Some((editor.read(cx).pasted_image()?, editor.clone())));
        let status = current.as_ref().map(|editor| {
            let editor = editor.read(cx);
            let cursor = editor.cursor();
            format!(
                "Ln {}, Col {} \u{b7} {} lines",
                crate::format::count(cursor.line + 1),
                cursor.col + 1,
                crate::format::count(editor.line_count())
            )
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            // The same base style as the main window: in the editor window this is the root.
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(cx.global::<Fonts>().sans.clone())
            .text_size(px(theme.font_md * cx.global::<UiState>().zoom()))
            .p(px(theme.spacing_lg))
            .gap(px(theme.spacing_md))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing_sm))
                    .children([Kind::Plain, Kind::Code].into_iter().enumerate().map(
                        |(ix, kind)| {
                            let selected = kind == self.tab;
                            let tab = button(
                                if kind == Kind::Plain {
                                    "tab-plain"
                                } else {
                                    "tab-code"
                                },
                                kind.label(),
                                104.0,
                                1 + ix as isize,
                                theme,
                            )
                            .when(selected, |tab| {
                                tab.bg(theme.selection).font_weight(FontWeight::MEDIUM)
                            });
                            tab.on_click(
                                cx.listener(move |this, _, _, cx| this.select_tab(kind, cx)),
                            )
                        },
                    )),
            )
            .children(pasted.map(|(image, editor)| {
                let label = format!(
                    "{:?} \u{b7} {} KB \u{b7} Shown here, not saved",
                    image.format(),
                    image.bytes().len().div_ceil(1024)
                )
                .to_uppercase();
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(theme.spacing_md))
                    .p(px(theme.spacing_sm))
                    .rounded(px(theme.radius_md))
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.surface)
                    .child(
                        img(image)
                            .w(px(96.0))
                            .h(px(72.0))
                            .rounded(px(theme.radius_md))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .child(div().font_weight(FontWeight::MEDIUM).child("Pasted image"))
                            .child(
                                div()
                                    .text_size(px(theme.font_sm))
                                    .text_color(theme.text_muted)
                                    .child(label),
                            ),
                    )
                    .child(
                        button("pasted-clear", "Clear", 80.0, 3, theme).on_click(cx.listener(
                            move |_, _, _, cx| {
                                editor.update(cx, |editor, cx| editor.clear_pasted_image(cx))
                            },
                        )),
                    )
            }))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(theme.radius_md))
                    .overflow_hidden()
                    .children(current),
            )
            .child(
                div()
                    .h(px(20.0))
                    .text_size(px(theme.font_sm))
                    .text_color(theme.text_muted)
                    .child(status.unwrap_or_default()),
            )
    }
}

#[cfg(test)]
impl EditorView {
    pub fn text(&self) -> String {
        self.buffer.text()
    }

    pub fn new_for_test(kind: Kind, text: &str, cx: &mut Context<Self>) -> Self {
        Self::from_text(kind, text, None, cx)
    }
}
