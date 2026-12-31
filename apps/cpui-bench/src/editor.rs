//! The text behind the editor window: a line buffer with a caret, a selection and undo, plus
//! syntax highlighting with `syntect`. No cpui types here, so everything is testable without a
//! window. cpui ships a text input and a textarea but no code editor, so this is hand-built; the
//! drawing and input handling are in `editor_ui.rs`.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use syntect::highlighting::{
    HighlightIterator, HighlightState, Highlighter as Theme, Style, ThemeSet,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxSet};

/// A place in the text: line number and byte offset inside the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

/// One undoable change: `removed` text was replaced by `inserted` text at `at`.
#[derive(Debug, Clone)]
struct Edit {
    at: Pos,
    removed: String,
    inserted: String,
    before: (Pos, Pos),
    after: (Pos, Pos),
    /// Consecutive typing is one undo step.
    typing: bool,
}

#[derive(Debug, Clone)]
pub struct Editor {
    lines: Vec<String>,
    pub caret: Pos,
    pub anchor: Pos,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    /// Counts changes: the highlight cache is valid for one version.
    pub version: u64,
    /// First line changed since the highlighter last looked.
    pub dirty_from: Option<usize>,
    /// Column the caret tries to keep while moving up and down.
    goal_col: Option<usize>,
}

impl Editor {
    pub fn new(text: &str) -> Editor {
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        // A trailing newline ends the last line; it does not start another.
        if lines.len() > 1 && lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        for line in &mut lines {
            if line.ends_with('\r') {
                line.pop();
            }
        }
        Editor {
            lines,
            caret: Pos::default(),
            anchor: Pos::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            version: 0,
            dirty_from: None,
            goal_col: None,
        }
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, index: usize) -> &str {
        self.lines.get(index).map_or("", String::as_str)
    }

    #[cfg(test)]
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    /// The selection as (start, end), in text order.
    pub fn selection(&self) -> (Pos, Pos) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn selected_text(&self) -> String {
        let (start, end) = self.selection();
        self.slice(start, end)
    }

    fn slice(&self, start: Pos, end: Pos) -> String {
        if start.line == end.line {
            return self.lines[start.line][start.col..end.col].to_string();
        }
        let mut out = String::from(&self.lines[start.line][start.col..]);
        for line in &self.lines[start.line + 1..end.line] {
            out.push('\n');
            out.push_str(line);
        }
        out.push('\n');
        out.push_str(&self.lines[end.line][..end.col]);
        out
    }

    /// Replaces `start..end` with `text` without recording undo; returns where the text ends.
    fn splice(&mut self, start: Pos, end: Pos, text: &str) -> Pos {
        let tail = self.lines[end.line][end.col..].to_string();
        let head = self.lines[start.line][..start.col].to_string();
        let mut new_lines = text.split('\n').map(str::to_string);
        let first = new_lines.next().unwrap_or_default();
        let mut replacement = vec![format!("{head}{first}")];
        replacement.extend(new_lines);
        let last = replacement.len() - 1;
        let col = replacement[last].len();
        replacement[last].push_str(&tail);
        let new_end = Pos {
            line: start.line + last,
            col,
        };
        self.lines.splice(start.line..=end.line, replacement);
        self.version += 1;
        self.dirty_from = Some(self.dirty_from.map_or(start.line, |d| d.min(start.line)));
        new_end
    }

    /// Replaces `start..end`, records the change and puts the caret after the new text.
    fn replace(&mut self, start: Pos, end: Pos, text: &str, typing: bool) {
        let removed = self.slice(start, end);
        let before = (self.anchor, self.caret);
        let new_end = self.splice(start, end, text);
        self.caret = new_end;
        self.anchor = new_end;
        self.goal_col = None;
        let edit = Edit {
            at: start,
            removed,
            inserted: text.to_string(),
            before,
            after: (new_end, new_end),
            typing,
        };
        self.redo.clear();
        // Typing one character after another on one line joins the previous step.
        if typing
            && let Some(last) = self.undo.last_mut()
            && last.typing
            && last.removed.is_empty()
            && !last.inserted.contains('\n')
            && !text.contains('\n')
            && last.at.line == start.line
            && last.at.col + last.inserted.len() == start.col
        {
            last.inserted.push_str(text);
            last.after = edit.after;
            return;
        }
        self.undo.push(edit);
    }

    /// Typed or pasted text replaces the selection.
    pub fn insert(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let (start, end) = self.selection();
        let typing = !self.has_selection() && text.chars().count() == 1 && text != "\n";
        self.replace(start, end, &text, typing);
        // The version counts characters: one pass can bring two keys, and each is timed.
        self.version += text.chars().count() as u64 - 1;
    }

    /// Enter: a new line with the indentation of the current one.
    pub fn newline(&mut self) {
        let indent: String = self
            .line(self.caret.min(self.anchor).line)
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        self.insert(&format!("\n{indent}"));
    }

    pub fn backspace(&mut self) {
        if self.has_selection() {
            let (start, end) = self.selection();
            self.replace(start, end, "", false);
        } else {
            let end = self.caret;
            let start = self.step_left(end);
            if start != end {
                self.replace(start, end, "", false);
            }
        }
    }

    pub fn delete(&mut self) {
        if self.has_selection() {
            let (start, end) = self.selection();
            self.replace(start, end, "", false);
        } else {
            let start = self.caret;
            let end = self.step_right(start);
            if start != end {
                self.replace(start, end, "", false);
            }
        }
    }

    pub fn cut(&mut self) -> String {
        let text = self.selected_text();
        self.backspace();
        text
    }

    pub fn select_all(&mut self) {
        self.anchor = Pos::default();
        let last = self.lines.len() - 1;
        self.caret = Pos {
            line: last,
            col: self.lines[last].len(),
        };
    }

    pub fn undo(&mut self) -> bool {
        let Some(edit) = self.undo.pop() else {
            return false;
        };
        let end = self.end_of(edit.at, &edit.inserted);
        self.splice(edit.at, end, &edit.removed);
        (self.anchor, self.caret) = edit.before;
        self.goal_col = None;
        self.redo.push(edit);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(edit) = self.redo.pop() else {
            return false;
        };
        let end = self.end_of(edit.at, &edit.removed);
        self.splice(edit.at, end, &edit.inserted);
        (self.anchor, self.caret) = edit.after;
        self.goal_col = None;
        self.undo.push(edit);
        true
    }

    /// Where text of `text` starting at `at` ends.
    fn end_of(&self, at: Pos, text: &str) -> Pos {
        let mut parts = text.split('\n');
        let first = parts.next().unwrap_or("");
        match parts.next_back() {
            None => Pos {
                line: at.line,
                col: at.col + first.len(),
            },
            Some(last) => Pos {
                line: at.line + text.matches('\n').count(),
                col: last.len(),
            },
        }
    }

    // ---- movement ---------------------------------------------------------------------------

    fn step_left(&self, pos: Pos) -> Pos {
        if pos.col > 0 {
            let line = &self.lines[pos.line];
            let col = line[..pos.col]
                .char_indices()
                .next_back()
                .map_or(0, |(at, _)| at);
            Pos { col, ..pos }
        } else if pos.line > 0 {
            Pos {
                line: pos.line - 1,
                col: self.lines[pos.line - 1].len(),
            }
        } else {
            pos
        }
    }

    fn step_right(&self, pos: Pos) -> Pos {
        let line = &self.lines[pos.line];
        if pos.col < line.len() {
            let width = line[pos.col..].chars().next().map_or(0, char::len_utf8);
            Pos {
                col: pos.col + width,
                ..pos
            }
        } else if pos.line + 1 < self.lines.len() {
            Pos {
                line: pos.line + 1,
                col: 0,
            }
        } else {
            pos
        }
    }

    fn word_left(&self, mut pos: Pos) -> Pos {
        loop {
            let before = self.step_left(pos);
            if before == pos {
                return pos;
            }
            pos = before;
            if pos.col < self.lines[pos.line].len() {
                let c = self.lines[pos.line][pos.col..]
                    .chars()
                    .next()
                    .unwrap_or(' ');
                if c.is_alphanumeric() || c == '_' {
                    break;
                }
            }
        }
        while pos.col > 0 {
            let before = self.step_left(pos);
            let c = self.lines[before.line][before.col..]
                .chars()
                .next()
                .unwrap_or(' ');
            if !(c.is_alphanumeric() || c == '_') {
                break;
            }
            pos = before;
        }
        pos
    }

    fn word_right(&self, mut pos: Pos) -> Pos {
        loop {
            let after = self.step_right(pos);
            if after == pos {
                return pos;
            }
            let c = self.lines[pos.line][pos.col..]
                .chars()
                .next()
                .unwrap_or(' ');
            let word = c.is_alphanumeric() || c == '_';
            pos = after;
            if word {
                break;
            }
        }
        while pos.col < self.lines[pos.line].len() {
            let c = self.lines[pos.line][pos.col..]
                .chars()
                .next()
                .unwrap_or(' ');
            if !(c.is_alphanumeric() || c == '_') {
                break;
            }
            pos = self.step_right(pos);
        }
        pos
    }

    /// `extend` keeps the anchor (Shift held). Without it a selection collapses first.
    fn move_to(&mut self, pos: Pos, extend: bool, keep_goal: bool) {
        self.caret = pos;
        if !extend {
            self.anchor = pos;
        }
        if !keep_goal {
            self.goal_col = None;
        }
    }

    pub fn left(&mut self, extend: bool, word: bool) {
        if self.has_selection() && !extend {
            let (start, _) = self.selection();
            return self.move_to(start, false, false);
        }
        let target = if word {
            self.word_left(self.caret)
        } else {
            self.step_left(self.caret)
        };
        self.move_to(target, extend, false);
    }

    pub fn right(&mut self, extend: bool, word: bool) {
        if self.has_selection() && !extend {
            let (_, end) = self.selection();
            return self.move_to(end, false, false);
        }
        let target = if word {
            self.word_right(self.caret)
        } else {
            self.step_right(self.caret)
        };
        self.move_to(target, extend, false);
    }

    /// Up (`rows` < 0) or down; the column is kept in characters.
    pub fn vertical(&mut self, rows: isize, extend: bool) {
        let line_chars = |line: &str, col: usize| line[..col].chars().count();
        let goal = self
            .goal_col
            .unwrap_or_else(|| line_chars(&self.lines[self.caret.line], self.caret.col));
        let line =
            (self.caret.line as isize + rows).clamp(0, self.lines.len() as isize - 1) as usize;
        let text = &self.lines[line];
        let col = text
            .char_indices()
            .nth(goal)
            .map_or(text.len(), |(at, _)| at);
        let target = if rows < 0 && self.caret.line == 0 {
            Pos::default()
        } else if rows > 0 && self.caret.line + 1 == self.lines.len() {
            Pos {
                line,
                col: self.lines[line].len(),
            }
        } else {
            Pos { line, col }
        };
        self.move_to(target, extend, true);
        self.goal_col = Some(goal);
    }

    pub fn home(&mut self, extend: bool) {
        // First press goes to the first non-blank character, the next one to column 0.
        let line = &self.lines[self.caret.line];
        let indent = line.len() - line.trim_start().len();
        let col = if self.caret.col == indent { 0 } else { indent };
        self.move_to(Pos { col, ..self.caret }, extend, false);
    }

    pub fn end(&mut self, extend: bool) {
        let col = self.lines[self.caret.line].len();
        self.move_to(Pos { col, ..self.caret }, extend, false);
    }

    /// Puts the caret at `pos` (clamped to the text), for a mouse click or drag.
    pub fn place(&mut self, pos: Pos, extend: bool) {
        let line = pos.line.min(self.lines.len() - 1);
        let mut col = pos.col.min(self.lines[line].len());
        while !self.lines[line].is_char_boundary(col) {
            col -= 1;
        }
        self.move_to(Pos { line, col }, extend, false);
    }

    /// Selects the word at the caret (double click).
    pub fn select_word(&mut self) {
        let line = &self.lines[self.caret.line];
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut start = self.caret.col;
        while let Some((at, c)) = line[..start].char_indices().next_back() {
            if !word(c) {
                break;
            }
            start = at;
        }
        let mut end = self.caret.col;
        while let Some(c) = line[end..].chars().next() {
            if !word(c) {
                break;
            }
            end += c.len_utf8();
        }
        self.anchor = Pos {
            col: start,
            ..self.caret
        };
        self.caret = Pos {
            col: end,
            ..self.caret
        };
    }
}

// ---- highlighting ---------------------------------------------------------------------------

/// Lines between two saved parser states.
const CHECKPOINT: usize = 64;

/// A colored piece of one line: byte range and 0xRRGGBB color.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub rgb: u32,
}

/// Highlights lines of a buffer on demand. It keeps the parser state every `CHECKPOINT` lines,
/// so the lines on screen cost a few dozen lines of parsing wherever they are.
pub struct Highlighter {
    syntaxes: Arc<SyntaxSet>,
    themes: Arc<ThemeSet>,
    syntax: usize,
    /// Name of the syntect theme in use.
    theme: String,
    /// State before line `k * CHECKPOINT`.
    states: Vec<(ParseState, HighlightState)>,
    cache: Vec<Option<Vec<Span>>>,
    /// Version of the buffer the cache belongs to.
    version: u64,
}

pub const LIGHT_THEME: &str = "InspiredGitHub";
pub const DARK_THEME: &str = "base16-ocean.dark";

impl Highlighter {
    /// Loads syntect's bundled syntaxes and themes; slow (tens of ms), so do it off the UI thread.
    pub fn new(extension: &str, lines: usize, dark: bool) -> Highlighter {
        let syntaxes = SyntaxSet::load_defaults_nonewlines();
        let syntax = syntaxes
            .find_syntax_by_extension(extension)
            .and_then(|s| syntaxes.syntaxes().iter().position(|t| t.name == s.name))
            .unwrap_or(0);
        let mut highlighter = Highlighter {
            syntaxes: Arc::new(syntaxes),
            themes: Arc::new(ThemeSet::load_defaults()),
            syntax,
            theme: String::new(),
            states: Vec::new(),
            cache: vec![None; lines],
            version: 0,
        };
        highlighter.set_theme(dark);
        highlighter
    }

    /// The theme for a light or dark UI. Drops what was highlighted with the other one.
    pub fn set_theme(&mut self, dark: bool) {
        let name = if dark { DARK_THEME } else { LIGHT_THEME };
        if self.theme != name {
            self.theme = name.to_string();
            self.reset();
        }
    }

    fn reset(&mut self) {
        self.states.clear();
        self.cache.iter_mut().for_each(|line| *line = None);
    }

    #[cfg(test)]
    fn syntax_name(&self) -> &str {
        &self.syntaxes.syntaxes()[self.syntax].name
    }

    /// Foreground of the theme (used for text without a span) as 0xRRGGBB.
    pub fn foreground(&self) -> Option<u32> {
        let theme = self.themes.themes.get(&self.theme)?;
        theme.settings.foreground.map(|c| rgb(c.r, c.g, c.b))
    }

    /// Tells the highlighter the buffer changed from `editor.dirty_from` on.
    pub fn sync(&mut self, editor: &mut Editor) {
        if self.version == editor.version {
            return;
        }
        self.version = editor.version;
        let from = editor.dirty_from.take().unwrap_or(0);
        self.cache.resize(editor.line_count(), None);
        for line in self.cache.iter_mut().skip(from) {
            *line = None;
        }
        // Saved states after the change are stale (checkpoint k is the state before line k*64).
        self.states.truncate(from / CHECKPOINT + 1);
    }

    /// Spans of lines `range`, from the cache or parsed now.
    pub fn spans(&mut self, editor: &Editor, range: Range<usize>) -> Vec<Vec<Span>> {
        let end = range.end.min(editor.line_count());
        if range.start >= end {
            return Vec::new();
        }
        let themes = Arc::clone(&self.themes);
        let syntaxes = Arc::clone(&self.syntaxes);
        let Some(theme) = themes.themes.get(&self.theme) else {
            return vec![Vec::new(); end - range.start];
        };
        let highlighter = Theme::new(theme);
        let syntax = &syntaxes.syntaxes()[self.syntax];
        if self.states.is_empty() {
            self.states.push((
                ParseState::new(syntax),
                HighlightState::new(&highlighter, ScopeStack::new()),
            ));
        }
        // Start from the last saved state at or before the first wanted line.
        let checkpoint = (range.start / CHECKPOINT).min(self.states.len() - 1);
        let (mut parse, mut state) = self.states[checkpoint].clone();
        let mut line = checkpoint * CHECKPOINT;
        let mut out = Vec::with_capacity(end - range.start);
        while line < end {
            let text = editor.line(line);
            let ops = parse.parse_line(text, &syntaxes).unwrap_or_default();
            if line >= range.start {
                let cached = self.cache.get(line).and_then(Option::as_ref);
                match cached {
                    Some(spans) => out.push(spans.clone()),
                    None => {
                        let spans = line_spans(text, &ops, &mut state, &highlighter);
                        if let Some(slot) = self.cache.get_mut(line) {
                            *slot = Some(spans.clone());
                        }
                        out.push(spans);
                    }
                }
            } else {
                // Only advance the highlight state through lines before the screen.
                let _ = HighlightIterator::new(&mut state, &ops, text, &highlighter).count();
            }
            line += 1;
            if line.is_multiple_of(CHECKPOINT) && line / CHECKPOINT == self.states.len() {
                self.states.push((parse.clone(), state.clone()));
            }
        }
        out
    }
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

fn line_spans(
    text: &str,
    ops: &[(usize, syntect::parsing::ScopeStackOp)],
    state: &mut HighlightState,
    highlighter: &Theme<'_>,
) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut at = 0;
    for (style, piece) in HighlightIterator::new(state, ops, text, highlighter) {
        let Style { foreground, .. } = style;
        spans.push(Span {
            range: at..at + piece.len(),
            rgb: rgb(foreground.r, foreground.g, foreground.b),
        });
        at += piece.len();
    }
    spans
}

// ---- fixtures -------------------------------------------------------------------------------

static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Tells the fixture lookup where the app's data folder is.
pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
}

/// The directory with `plain.txt` and `sample.rs` (`scripts/editor-fixtures.sh` writes it to
/// `results/tmp/editor`): `--editor-dir`, or the first `results/tmp/editor` found walking up
/// from the working directory and from the executable.
pub fn fixture_dir(given: Option<&Path>) -> Option<PathBuf> {
    find_fixture(given, "editor", "sample.rs")
}

/// `results/tmp/<name>` (the folder a fixture script writes): `given`, `<data>/<name>`, or the
/// first one that holds `marker`, walking up from the working directory and from the executable.
pub fn find_fixture(given: Option<&Path>, name: &str, marker: &str) -> Option<PathBuf> {
    if let Some(dir) = given {
        return Some(dir.to_path_buf());
    }
    // The app's data folder (`make install-data`) comes before the repository walk-up.
    if let Some(dir) = DATA_DIR.get().map(|data| data.join(name))
        && dir.join(marker).is_file()
    {
        return Some(dir);
    }
    let starts = [
        std::env::current_dir().ok(),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf)),
    ];
    starts.into_iter().flatten().find_map(|start| {
        start
            .ancestors()
            .map(|dir| dir.join("results/tmp").join(name))
            .find(|dir| dir.join(marker).is_file())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(text: &str) -> Editor {
        Editor::new(text)
    }

    #[test]
    fn typing_joins_into_one_undo_step_and_newlines_do_not() {
        let mut e = editor("");
        for c in "hello".chars() {
            e.insert(&c.to_string());
        }
        assert_eq!(e.text(), "hello");
        e.insert("\n");
        e.insert("x");
        assert_eq!(e.text(), "hello\nx");
        assert_eq!(e.version, 7, "one per character");
        assert!(e.undo());
        assert_eq!(e.text(), "hello\n");
        assert!(e.undo());
        assert_eq!(e.text(), "hello");
        assert!(e.undo());
        assert_eq!(e.text(), "");
        assert!(!e.undo());
        assert!(e.redo() && e.redo() && e.redo());
        assert_eq!(e.text(), "hello\nx");
    }

    #[test]
    fn select_all_delete_and_undo_restore_every_line() {
        let text: String = (0..10_000).map(|i| format!("line {i}\n")).collect();
        let mut e = editor(&text);
        assert_eq!(e.line_count(), 10_000);
        e.select_all();
        e.backspace();
        assert_eq!(e.text(), "");
        assert_eq!(e.line_count(), 1);
        assert!(e.undo());
        assert_eq!(e.line_count(), 10_000);
        assert_eq!(e.line(9_999), "line 9999");
        assert!(e.has_selection(), "undo brings the selection back");
    }

    #[test]
    fn selection_across_lines_copies_and_replaces() {
        let mut e = editor("abc\ndef\nghi");
        e.place(Pos { line: 0, col: 1 }, false);
        e.place(Pos { line: 2, col: 2 }, true);
        assert_eq!(e.selected_text(), "bc\ndef\ngh");
        e.insert("X");
        assert_eq!(e.text(), "aXi");
        e.undo();
        assert_eq!(e.text(), "abc\ndef\nghi");
        e.redo();
        assert_eq!(e.text(), "aXi");
    }

    #[test]
    fn movement_keeps_the_column_and_handles_multibyte_text() {
        let mut e = editor("héllo wörld\nab\nlonger line here");
        e.place(Pos { line: 0, col: 7 }, false);
        e.vertical(1, false);
        assert_eq!(e.caret, Pos { line: 1, col: 2 });
        e.vertical(1, false);
        assert_eq!(e.caret.line, 2);
        assert_eq!(
            e.line(2)[..e.caret.col].chars().count(),
            6,
            "goal column kept"
        );
        e.place(Pos { line: 0, col: 0 }, false);
        e.right(false, true);
        assert_eq!(e.caret.col, "héllo".len());
        e.right(false, true);
        assert_eq!(e.caret.col, "héllo wörld".len());
        e.left(false, true);
        assert_eq!(e.caret.col, "héllo ".len());
        e.end(false);
        e.backspace();
        assert_eq!(e.line(0), "héllo wörl");
    }

    #[test]
    fn newline_keeps_the_indentation() {
        let mut e = editor("    foo");
        e.end(false);
        e.newline();
        assert_eq!(e.text(), "    foo\n    ");
        assert_eq!(e.caret, Pos { line: 1, col: 4 });
    }

    #[test]
    fn home_goes_to_the_indent_then_to_column_zero() {
        let mut e = editor("    foo");
        e.end(false);
        e.home(false);
        assert_eq!(e.caret.col, 4);
        e.home(false);
        assert_eq!(e.caret.col, 0);
    }

    #[test]
    fn a_trailing_newline_does_not_add_a_line() {
        assert_eq!(editor("a\nb\n").line_count(), 2);
        assert_eq!(editor("").line_count(), 1);
        assert_eq!(editor("a\r\nb").line(0), "a");
    }

    #[test]
    fn rust_source_is_highlighted_and_edits_invalidate_the_cache() {
        let text = "fn main() {\n    let x = 1; // note\n}\n";
        let mut e = editor(text);
        let mut h = Highlighter::new("rs", e.line_count(), false);
        assert_eq!(h.syntax_name(), "Rust");
        h.sync(&mut e);
        let spans = h.spans(&e, 0..3);
        assert_eq!(spans.len(), 3);
        // The line is covered by spans, and a keyword and a comment get different colors.
        let covered: usize = spans[1].iter().map(|s| s.range.len()).sum();
        assert_eq!(covered, e.line(1).len());
        let colors: std::collections::HashSet<u32> = spans[1].iter().map(|s| s.rgb).collect();
        assert!(colors.len() >= 3, "{colors:?}");
        // Editing line 1 changes its spans and leaves the others.
        e.place(Pos { line: 1, col: 0 }, false);
        e.insert("/");
        e.insert("/");
        h.sync(&mut e);
        let after = h.spans(&e, 0..3);
        assert_eq!(after[0], spans[0]);
        assert_ne!(after[1], spans[1]);
        // A far-away window uses checkpoints and agrees with parsing from the top.
        let long: String = (0..500)
            .map(|i| format!("let v{i} = {i}; // c\n"))
            .collect();
        let mut e = editor(&long);
        let mut h = Highlighter::new("rs", e.line_count(), true);
        h.sync(&mut e);
        let window = h.spans(&e, 300..310);
        let mut fresh = Highlighter::new("rs", e.line_count(), true);
        let all = fresh.spans(&e, 0..500);
        assert_eq!(window, all[300..310].to_vec());
    }
}
