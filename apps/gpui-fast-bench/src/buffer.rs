//! Text buffer of the editor window: lines, positions, edits with undo and redo. No UI types,
//! so it is tested without the framework. GPUI 0.2.2 ships no text buffer or editor, so this
//! and `editor.rs` are hand-built.

use unicode_segmentation::UnicodeSegmentation;

/// A position in the buffer: a line and a byte offset into it (always on a char boundary).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

impl Pos {
    pub fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

/// One replacement: `inserted` took the place of `removed` at `at`.
struct Edit {
    at: Pos,
    removed: String,
    inserted: String,
}

pub struct Buffer {
    lines: Vec<String>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

/// Where the text `text` inserted at `at` ends.
pub fn end_of(at: Pos, text: &str) -> Pos {
    match text.rfind('\n') {
        None => Pos::new(at.line, at.col + text.len()),
        Some(last) => Pos::new(at.line + text.matches('\n').count(), text.len() - last - 1),
    }
}

impl Buffer {
    /// One line per `\n` (a `\r` before it is dropped); a trailing newline does not add a line.
    pub fn from_text(text: &str) -> Self {
        let body = text.strip_suffix('\n').unwrap_or(text);
        let lines: Vec<String> = body
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
            .collect();
        Self {
            lines,
            undo: Vec::new(),
            redo: Vec::new(),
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

    pub fn end(&self) -> Pos {
        let last = self.lines.len() - 1;
        Pos::new(last, self.lines[last].len())
    }

    /// The text between two positions (in either order).
    pub fn text_in(&self, a: Pos, b: Pos) -> String {
        let (start, end) = (a.min(b), a.max(b));
        if start.line == end.line {
            return self.line(start.line)[start.col..end.col].to_string();
        }
        let mut text = self.line(start.line)[start.col..].to_string();
        for line in start.line + 1..end.line {
            text.push('\n');
            text.push_str(self.line(line));
        }
        text.push('\n');
        text.push_str(&self.line(end.line)[..end.col]);
        text
    }

    fn splice(&mut self, start: Pos, end: Pos, text: &str) {
        let head = &self.lines[start.line][..start.col];
        let tail = &self.lines[end.line][end.col..];
        let joined = format!("{head}{text}{tail}");
        let replacement = joined.split('\n').map(str::to_string);
        self.lines.splice(start.line..=end.line, replacement);
    }

    /// Replaces the text between `a` and `b` with `text`, records it for undo and returns the
    /// position after the inserted text. Typing a run of characters on one line is one undo step.
    pub fn edit(&mut self, a: Pos, b: Pos, text: &str) -> Pos {
        let (start, end) = (a.min(b), a.max(b));
        let removed = self.text_in(start, end);
        self.splice(start, end, text);
        self.redo.clear();
        let merged = match self.undo.last_mut() {
            Some(last)
                if removed.is_empty()
                    && last.removed.is_empty()
                    && !text.contains('\n')
                    && !last.inserted.contains('\n')
                    && end_of(last.at, &last.inserted) == start =>
            {
                last.inserted.push_str(text);
                true
            }
            _ => false,
        };
        if !merged {
            self.undo.push(Edit {
                at: start,
                removed,
                inserted: text.to_string(),
            });
        }
        end_of(start, text)
    }

    /// Reverts the last edit; returns the position of the caret afterwards.
    pub fn undo(&mut self) -> Option<Pos> {
        let edit = self.undo.pop()?;
        let end = end_of(edit.at, &edit.inserted);
        self.splice(edit.at, end, &edit.removed);
        let caret = end_of(edit.at, &edit.removed);
        self.redo.push(edit);
        Some(caret)
    }

    pub fn redo(&mut self) -> Option<Pos> {
        let edit = self.redo.pop()?;
        let end = end_of(edit.at, &edit.removed);
        self.splice(edit.at, end, &edit.inserted);
        let caret = end_of(edit.at, &edit.inserted);
        self.undo.push(edit);
        Some(caret)
    }

    pub fn left(&self, pos: Pos) -> Pos {
        if pos.col > 0 {
            let head = &self.lines[pos.line][..pos.col];
            let step = head.graphemes(true).next_back().map_or(0, str::len);
            Pos::new(pos.line, pos.col - step)
        } else if pos.line > 0 {
            Pos::new(pos.line - 1, self.lines[pos.line - 1].len())
        } else {
            pos
        }
    }

    pub fn right(&self, pos: Pos) -> Pos {
        let line = &self.lines[pos.line];
        if pos.col < line.len() {
            let step = line[pos.col..].graphemes(true).next().map_or(0, str::len);
            Pos::new(pos.line, pos.col + step)
        } else if pos.line + 1 < self.lines.len() {
            Pos::new(pos.line + 1, 0)
        } else {
            pos
        }
    }

    /// Start of the previous word (skips spaces and punctuation first).
    pub fn word_left(&self, pos: Pos) -> Pos {
        if pos.col == 0 {
            return self.left(pos);
        }
        let head = &self.lines[pos.line][..pos.col];
        let mut col = pos.col;
        let mut in_word = false;
        for (index, ch) in head.char_indices().rev() {
            let word = ch.is_alphanumeric() || ch == '_';
            if in_word && !word {
                break;
            }
            in_word |= word;
            col = index;
        }
        Pos::new(pos.line, col)
    }

    /// End of the next word (skips spaces and punctuation first).
    pub fn word_right(&self, pos: Pos) -> Pos {
        let line = &self.lines[pos.line];
        if pos.col >= line.len() {
            return self.right(pos);
        }
        let mut col = pos.col;
        let mut in_word = false;
        for (index, ch) in line[pos.col..].char_indices() {
            let word = ch.is_alphanumeric() || ch == '_';
            if in_word && !word {
                break;
            }
            in_word |= word;
            col = pos.col + index + ch.len_utf8();
        }
        Pos::new(pos.line, col)
    }

    /// The byte offset in `line` of the `column`-th char (clamped to the line end).
    pub fn col_for_char(&self, line: usize, column: usize) -> usize {
        let text = self.line(line);
        text.char_indices()
            .nth(column)
            .map_or(text.len(), |(index, _)| index)
    }

    /// The number of chars before byte offset `col` of `line`.
    pub fn chars_before(&self, line: usize, col: usize) -> usize {
        self.line(line)[..col].chars().count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_and_ignores_one_trailing_newline() {
        let buffer = Buffer::from_text("a\r\nbb\n\nccc\n");
        assert_eq!(buffer.line_count(), 4);
        assert_eq!(buffer.line(1), "bb");
        assert_eq!(buffer.text(), "a\nbb\n\nccc");
        assert_eq!(Buffer::from_text("").line_count(), 1);
    }

    #[test]
    fn edits_across_lines_and_undo_redo_restore_the_text() {
        let mut buffer = Buffer::from_text("one\ntwo\nthree");
        let caret = buffer.edit(Pos::new(0, 2), Pos::new(2, 2), "X\nY");
        assert_eq!(buffer.text(), "onX\nYree");
        assert_eq!(caret, Pos::new(1, 1));
        assert_eq!(buffer.undo(), Some(Pos::new(2, 2)));
        assert_eq!(buffer.text(), "one\ntwo\nthree");
        assert_eq!(buffer.redo(), Some(Pos::new(1, 1)));
        assert_eq!(buffer.text(), "onX\nYree");
        assert_eq!(buffer.redo(), None);
    }

    #[test]
    fn typing_a_run_is_one_undo_step_and_a_newline_ends_it() {
        let mut buffer = Buffer::from_text("");
        let mut at = Pos::new(0, 0);
        for ch in "abc".chars() {
            at = buffer.edit(at, at, &ch.to_string());
        }
        at = buffer.edit(at, at, "\n");
        buffer.edit(at, at, "d");
        assert_eq!(buffer.text(), "abc\nd");
        buffer.undo();
        assert_eq!(buffer.text(), "abc\n");
        buffer.undo();
        assert_eq!(buffer.text(), "abc");
        buffer.undo();
        assert_eq!(buffer.text(), "");
    }

    #[test]
    fn select_all_delete_and_undo_round_trip() {
        let text = (0..1000)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut buffer = Buffer::from_text(&text);
        buffer.edit(Pos::new(0, 0), buffer.end(), "");
        assert_eq!(buffer.text(), "");
        buffer.undo();
        assert_eq!(buffer.text(), text);
        assert_eq!(buffer.line_count(), 1000);
    }

    #[test]
    fn movement_by_grapheme_word_and_across_lines() {
        let buffer = Buffer::from_text("ab cd_e  f\n\u{1f1ef}\u{1f1f5}x");
        assert_eq!(buffer.right(Pos::new(0, 10)), Pos::new(1, 0));
        assert_eq!(buffer.left(Pos::new(1, 0)), Pos::new(0, 10));
        // A flag is two chars but one grapheme.
        assert_eq!(buffer.right(Pos::new(1, 0)), Pos::new(1, 8));
        assert_eq!(buffer.word_right(Pos::new(0, 0)), Pos::new(0, 2));
        assert_eq!(buffer.word_right(Pos::new(0, 2)), Pos::new(0, 7));
        assert_eq!(buffer.word_left(Pos::new(0, 10)), Pos::new(0, 9));
        assert_eq!(buffer.word_left(Pos::new(0, 7)), Pos::new(0, 3));
        assert_eq!(buffer.col_for_char(1, 1), 4);
        assert_eq!(buffer.chars_before(1, 8), 2);
    }
}
