//! Syntax highlighting of the code editor with `syntect` (pure-Rust regex engine). GPUI 0.2.2
//! ships no highlighter. The parser state is saved every `STRIDE` lines and the colored runs of
//! a line are cached, so scrolling and typing only parse the lines that are drawn and the few
//! before them. An edit drops the cache from its line on.

use std::ops::Range;
use std::sync::{Arc, OnceLock};

use gpui::{Rgba, rgb};
use syntect::highlighting::{
    HighlightState, Highlighter, RangedHighlightIterator, Theme, ThemeSet,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

use crate::buffer::Buffer;

/// Lines between saved parser states.
const STRIDE: usize = 8;

pub type Runs = Arc<Vec<(Range<usize>, Rgba)>>;

struct Engine {
    syntaxes: SyntaxSet,
    dark: Theme,
    light: Theme,
}

fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let themes = ThemeSet::load_defaults();
        Engine {
            syntaxes: SyntaxSet::load_defaults_newlines(),
            dark: themes.themes["base16-ocean.dark"].clone(),
            light: themes.themes["InspiredGitHub"].clone(),
        }
    })
}

type Checkpoint = (ParseState, HighlightState);

pub struct HighlightCache {
    dark: bool,
    syntax: &'static SyntaxReference,
    runs: Vec<Option<Runs>>,
    /// State at the start of line `k * STRIDE`.
    checkpoints: Vec<Option<Checkpoint>>,
}

impl HighlightCache {
    /// A cache for Rust source. Loading the syntaxes and themes is part of the first call.
    pub fn new(dark: bool, lines: usize) -> Self {
        let engine = engine();
        let syntax = engine
            .syntaxes
            .find_syntax_by_extension("rs")
            .unwrap_or_else(|| engine.syntaxes.find_syntax_plain_text());
        let mut cache = Self {
            dark,
            syntax,
            runs: Vec::new(),
            checkpoints: Vec::new(),
        };
        cache.reset(lines);
        cache
    }

    fn theme(&self) -> &'static Theme {
        if self.dark {
            &engine().dark
        } else {
            &engine().light
        }
    }

    fn reset(&mut self, lines: usize) {
        let highlighter = Highlighter::new(self.theme());
        let first = (
            ParseState::new(self.syntax),
            HighlightState::new(&highlighter, ScopeStack::new()),
        );
        self.runs = vec![None; lines];
        self.checkpoints = vec![None; lines / STRIDE + 1];
        self.checkpoints[0] = Some(first);
    }

    /// Switches between the dark and the light theme (drops everything cached).
    pub fn set_dark(&mut self, dark: bool, lines: usize) {
        if self.dark != dark {
            self.dark = dark;
            self.reset(lines);
        }
    }

    /// Drops what an edit starting at `line` may have changed; `lines` is the new line count.
    pub fn invalidate_from(&mut self, line: usize, lines: usize) {
        self.runs.truncate(line);
        self.runs.resize(lines, None);
        self.checkpoints.truncate(line / STRIDE + 1);
        self.checkpoints.resize(lines / STRIDE + 1, None);
    }

    /// Colored ranges (byte ranges of the line) of `line`, parsing from the nearest saved state.
    pub fn runs(&mut self, buffer: &Buffer, line: usize) -> Runs {
        if let Some(Some(runs)) = self.runs.get(line) {
            return runs.clone();
        }
        let engine = engine();
        let theme = self.theme();
        let highlighter = Highlighter::new(theme);
        let mut block = (line / STRIDE).min(self.checkpoints.len() - 1);
        while self.checkpoints[block].is_none() {
            block -= 1;
        }
        let (mut parse, mut state) = self.checkpoints[block].clone().expect("checked above");
        let mut result = Arc::new(Vec::new());
        for current in block * STRIDE..=line.min(buffer.line_count() - 1) {
            if current % STRIDE == 0 && self.checkpoints[current / STRIDE].is_none() {
                self.checkpoints[current / STRIDE] = Some((parse.clone(), state.clone()));
            }
            let text = format!("{}\n", buffer.line(current));
            let ops = parse
                .parse_line(&text, &engine.syntaxes)
                .unwrap_or_default();
            let length = text.len() - 1;
            let runs: Vec<(Range<usize>, Rgba)> =
                RangedHighlightIterator::new(&mut state, &ops, &text, &highlighter)
                    .filter_map(|(style, _, range)| {
                        let range = range.start..range.end.min(length);
                        let color = style.foreground;
                        (range.start < range.end).then(|| {
                            (
                                range,
                                rgb(u32::from_be_bytes([0, color.r, color.g, color.b])),
                            )
                        })
                    })
                    .collect();
            let runs = Arc::new(runs);
            if current < self.runs.len() {
                self.runs[current] = Some(runs.clone());
            }
            result = runs;
        }
        result
    }
}

/// Colored ranges of one code line for both themes: `(byte range, dark color, light color)`.
pub type DualRuns = Vec<(Range<usize>, Rgba, Rgba)>;

/// Highlights a fenced code block for the Markdown view. `token` is the info string of the
/// fence (`rust`, `py`, `bash`); an unknown or empty one gives plain lines. Both themes are
/// computed from one parse, so the view can switch appearance without parsing again. Returns
/// one entry per line (without its newline).
pub fn highlight_code(token: &str, code: &str) -> Vec<(String, DualRuns)> {
    let engine = engine();
    let syntax = engine
        .syntaxes
        .find_syntax_by_token(token.trim())
        .unwrap_or_else(|| engine.syntaxes.find_syntax_plain_text());
    let (dark, light) = (
        Highlighter::new(&engine.dark),
        Highlighter::new(&engine.light),
    );
    let mut parse = ParseState::new(syntax);
    let mut dark_state = HighlightState::new(&dark, ScopeStack::new());
    let mut light_state = HighlightState::new(&light, ScopeStack::new());
    let color = |style: syntect::highlighting::Style| {
        rgb(u32::from_be_bytes([
            0,
            style.foreground.r,
            style.foreground.g,
            style.foreground.b,
        ]))
    };
    code.split_inclusive('\n')
        .map(|line| {
            let ops = parse.parse_line(line, &engine.syntaxes).unwrap_or_default();
            let length = line.trim_end_matches(['\n', '\r']).len();
            let dark_runs = RangedHighlightIterator::new(&mut dark_state, &ops, line, &dark);
            let light_runs = RangedHighlightIterator::new(&mut light_state, &ops, line, &light);
            // Both iterators split the line at the same operations, so they pair up.
            let runs = dark_runs
                .zip(light_runs)
                .filter_map(|((dark_style, _, range), (light_style, _, _))| {
                    let range = range.start..range.end.min(length);
                    (range.start < range.end)
                        .then(|| (range, color(dark_style), color(light_style)))
                })
                .collect();
            (line.trim_end_matches(['\n', '\r']).to_string(), runs)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str =
        "fn main() {\n    let x = \"a\\nb\"; // note\n}\n/* open\nstill comment */\nlet y = 1;\n";

    #[test]
    fn rust_lines_get_colored_runs_inside_the_line() {
        let buffer = Buffer::from_text(SOURCE);
        let mut cache = HighlightCache::new(true, buffer.line_count());
        for line in 0..buffer.line_count() {
            let runs = cache.runs(&buffer, line);
            assert!(!runs.is_empty(), "line {line} has runs");
            assert!(
                runs.iter()
                    .all(|(range, _)| range.end <= buffer.line(line).len())
            );
        }
        // Several distinct colors on the line with a string and a comment.
        let runs = cache.runs(&buffer, 1);
        let mut colors: Vec<_> = runs.iter().map(|(_, color)| format!("{color:?}")).collect();
        colors.sort();
        colors.dedup();
        assert!(colors.len() >= 3, "{colors:?}");
    }

    #[test]
    fn a_block_comment_colors_the_line_after_it_and_edits_invalidate() {
        let mut buffer = Buffer::from_text(SOURCE);
        let mut cache = HighlightCache::new(true, buffer.line_count());
        let inside = cache.runs(&buffer, 4);
        assert_eq!(inside.first().map(|run| run.0.start), Some(0));
        let comment_color = inside[0].1;
        // Close the comment on line 3: line 4 is code again and no longer a comment color.
        let at = crate::buffer::Pos::new(3, 7);
        buffer.edit(at, at, "*/ ");
        cache.invalidate_from(3, buffer.line_count());
        let after = cache.runs(&buffer, 4);
        assert_ne!(after[0].1, comment_color);
    }

    #[test]
    fn switching_the_theme_changes_the_colors() {
        let buffer = Buffer::from_text("let x = 1;");
        let mut cache = HighlightCache::new(true, 1);
        let dark = cache.runs(&buffer, 0);
        cache.set_dark(false, 1);
        let light = cache.runs(&buffer, 0);
        assert_ne!(dark[0].1, light[0].1);
    }

    #[test]
    fn code_blocks_get_runs_for_both_themes_and_unknown_languages_stay_plain() {
        let lines = highlight_code("rust", "fn main() {}\nlet s = \"x\";\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].0, "fn main() {}");
        assert!(
            lines[0]
                .1
                .iter()
                .all(|(range, _, _)| range.end <= lines[0].0.len())
        );
        // The same token is a different color in the two themes.
        assert!(lines[0].1.iter().any(|(_, dark, light)| dark != light));
        let plain = highlight_code("no-such-language", "a b\n");
        assert_eq!(plain[0].0, "a b");
    }
}
