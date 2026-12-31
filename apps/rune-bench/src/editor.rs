//! The editor: a plain textarea and a code editor over the two fixtures from
//! `scripts/editor-fixtures.sh` (10,000 lines each). Both are Rune-kit widgets (`TextArea` and
//! `CodeEditor`, with the `rune-highlights` lexers behind the `syntax` feature); nothing here
//! draws text or edits it. The same content is the Editor window (File > Open Editor) and the
//! Editor route of the main window.

use std::path::{Path, PathBuf};
use std::time::Instant;

use rune::{Color, Cx, El, Family, SharedWindowSpec, TextEdit, TextStyle, Tx, col, el, row};
use rune_kit::{CodeEditor, SegmentedControl, TextArea, TextAreaMetrics};

use crate::app::{State, window_on_key};
use crate::bench;
use crate::theme::{self, Tokens};
use crate::ui::{fmt_count, muted, theme_for, title};

/// Code editor and textarea type: Obel Mono 13 px on a 20 px line.
pub const FONT_PX: f32 = 13.0;
pub const LINE_PX: f32 = 20.0;
/// The language the `sample.rs` fixture is highlighted as.
pub const LANGUAGE: &str = "rust";
/// Height of the tab row, and the room the window keeps around the editor.
const HEADER_H: f32 = 44.0;
const STATUS_H: f32 = 28.0;
/// Height of the pasted image preview.
const PASTED_H: f32 = 72.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Plain,
    Code,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Load {
    Idle,
    Loading,
    Ready,
    Failed(String),
}

pub struct Editor {
    pub plain: TextEdit,
    pub code: TextEdit,
    pub tab: Tab,
    pub load: Load,
    /// Lines of the code fixture, for the header.
    pub lines: usize,
    /// When the load started, and how long the file read, the buffers and the first highlight took.
    pub load_started: Option<Instant>,
    pub done_ms: Option<f64>,
    /// The open Editor window, one at a time.
    pub window_open: bool,
    /// An image pasted into the code editor, shown above it (not saved), with its size in pixels.
    pub pasted: Option<(rune::Image, (u32, u32))>,
}

impl Editor {
    pub fn new() -> Editor {
        Editor {
            plain: TextEdit::default(),
            code: TextEdit::default(),
            tab: Tab::Code,
            load: Load::Idle,
            lines: 0,
            load_started: None,
            done_ms: None,
            window_open: false,
            pasted: None,
        }
    }

    /// The buffer of a tab.
    pub fn edit_mut(&mut self, tab: Tab) -> &mut TextEdit {
        match tab {
            Tab::Plain => &mut self.plain,
            Tab::Code => &mut self.code,
        }
    }

    pub fn current(&self) -> &TextEdit {
        match self.tab {
            Tab::Plain => &self.plain,
            Tab::Code => &self.code,
        }
    }
}

/// The folder that holds `<name>/<marker>`: `given` (`--fixtures`, the `results/tmp` folder), else
/// `<data folder>/<name>`, else the first `results/tmp` found walking up from the working
/// directory or the executable.
pub fn fixture_dir(given: Option<&Path>, name: &str, marker: &str) -> Option<PathBuf> {
    if let Some(dir) = given {
        return Some(dir.join(name));
    }
    if let Some(dir) = crate::FOLDERS
        .get()
        .map(|p| p.data.join(name))
        .filter(|d| d.join(marker).is_file())
    {
        return Some(dir);
    }
    [
        std::env::current_dir().ok(),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf)),
    ]
    .into_iter()
    .flatten()
    .find_map(|start| {
        start
            .ancestors()
            .map(|dir| dir.join("results/tmp").join(name))
            .find(|dir| dir.join(marker).is_file())
    })
}

fn read_fixtures(dir: Option<PathBuf>) -> Result<(String, String), String> {
    let dir = dir.ok_or("Run scripts/editor-fixtures.sh to create the fixtures.")?;
    let read = |name: &str| {
        std::fs::read_to_string(dir.join(name))
            .map_err(|e| format!("{}: {e}", dir.join(name).display()))
    };
    Ok((read("plain.txt")?, read("sample.rs")?))
}

impl State {
    /// Reads both fixtures on a task thread and builds the two buffers (the first time only).
    /// `open_done_ms` ends when the buffers are built and the code's first highlight is made.
    pub fn ensure_editor(&mut self) {
        if self.editor.load != Load::Idle {
            return;
        }
        let dir = fixture_dir(self.cfg.fixtures.as_deref(), "editor", "sample.rs");
        self.editor.load = Load::Loading;
        let started = Instant::now();
        self.editor.load_started = Some(started);
        let Some(handle) = self.handle.clone() else {
            // Headless tests have no event loop to hand a result back: read here.
            let result = read_fixtures(dir);
            self.finish_editor(result, started);
            return;
        };
        let spawned = rune::task::spawn("editor-open", move || {
            let result = read_fixtures(dir);
            handle.update(move |s, tx| {
                tx.instant();
                s.finish_editor(result, started);
                bench::mark_rows_landed();
            });
        });
        if let Err(e) = spawned {
            self.editor.load = Load::Failed(format!("Could not start the task: {e}"));
        }
    }

    fn finish_editor(&mut self, result: Result<(String, String), String>, started: Instant) {
        match result {
            Ok((plain, code)) => {
                self.editor.lines = code.lines().count();
                // The lexers colour the first 128 KiB; run them now so the first frame does not.
                let _ = rune_kit::syntax::Highlighter::builtin().highlight(Some(LANGUAGE), &code);
                self.editor.plain = TextEdit::new(plain);
                self.editor.code = TextEdit::new(code);
                self.editor.plain.set_caret(0);
                self.editor.code.set_caret(0);
                self.editor.load = Load::Ready;
            }
            Err(e) => self.editor.load = Load::Failed(e),
        }
        self.editor.done_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
    }

    /// File > Open Editor (Cmd+E): the Editor window, one at a time.
    pub fn open_editor(&mut self, tx: &mut Tx) {
        self.ensure_editor();
        if self.editor.window_open {
            if let Some(w) = &self.editor_window {
                crate::platform::focus(w);
            }
            return;
        }
        self.editor.window_open = true;
        let spec = SharedWindowSpec::new("editor", "Editor", (900.0, 640.0), editor_view)
            .min_size((480.0, 320.0))
            .chrome(rune::Chrome {
                full_size_content: false,
                ..rune::Chrome::DEFAULT
            })
            .on_key(window_on_key)
            .on_ready(bench::announce_window)
            .on_close(|s: &mut State, _| {
                s.editor.window_open = false;
                s.editor_window = None;
                s.sync_policy();
            });
        self.editor_window = Some(tx.open_shared_window(spec));
    }
}

/// The Editor window.
pub fn editor_view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    let accent = t.accent_or(cx.accent());
    let height = (cx.window_size().1 - HEADER_H - STATUS_H).max(LINE_PX * 4.0);
    col()
        .w_full()
        .h_full()
        .fill(t.background)
        .child(content(s, t, accent, s.zoom, height))
}

/// Tabs, the line count, and the active editor, in `height` points of editor.
pub fn content(s: &State, t: &Tokens, accent: Color, z: f32, height: f32) -> El {
    let kit = theme::kit(t, accent);
    let index = match s.editor.tab {
        Tab::Plain => 0,
        Tab::Code => 1,
    };
    let tabs = SegmentedControl::new(&["Plain Text", "Code"], Some(index))
        .label("Editor")
        .as_tabs()
        .fit()
        .on_pick(|s: &mut State, i: usize, _tx: &mut Tx| {
            s.editor.tab = if i == 0 { Tab::Plain } else { Tab::Code };
        })
        .build(&kit);
    let status = match &s.editor.load {
        Load::Ready => {
            let edit = match s.editor.tab {
                Tab::Plain => &s.editor.plain,
                Tab::Code => &s.editor.code,
            };
            let (line, column) = caret(&edit.text, edit.focus);
            format!(
                "Ln {}, Col {} · {} lines",
                fmt_count(line),
                fmt_count(column),
                fmt_count(s.editor.lines)
            )
        }
        Load::Loading => "Opening…".to_string(),
        _ => String::new(),
    };
    let header = row()
        .key("editor-header")
        .w_full()
        .h(HEADER_H)
        .items_center()
        .gap(t.space_md)
        .px(t.space_lg)
        .child(tabs.key("editor-tabs"));
    // A pasted image takes a strip above the editor.
    let strip = s.editor.pasted.as_ref().map(|(image, (w, h))| {
        let preview = el()
            .key("pasted-image")
            .role("image")
            .label("Pasted image")
            .size(PASTED_H * 1.5, PASTED_H)
            .radius(t.radius_md)
            .fill(t.surface_alt)
            .pixels_fit(image.pixels(), rune::SurfaceFit::Fit);
        row()
            .key("pasted")
            .w_full()
            .h(PASTED_H + t.space_sm)
            .items_center()
            .gap(t.space_md)
            .child(preview)
            .child(muted(t, z, format!("Pasted image · {w} × {h} px")))
            .child(el().grow(1.0))
            .child(
                crate::ui::button(t, accent, z, "pasted-clear", "Remove Image", true)
                    .on_press(|s: &mut State| s.editor.pasted = None),
            )
    });
    let height = height - strip.as_ref().map_or(0.0, |_| PASTED_H + t.space_sm);
    let body = match &s.editor.load {
        Load::Ready => editor_body(s, t, &kit, height),
        Load::Failed(e) => message(t, z, "Could not open the fixtures", e, true),
        _ => message(
            t,
            z,
            "Opening the editor…",
            "Reading the two 10,000-line files.",
            false,
        ),
    };
    col()
        .key("editor")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(header)
        .child(el().px(t.space_lg).children(strip))
        .child(el().px(t.space_lg).child(body))
        .child(
            row()
                .key("editor-status")
                .h(STATUS_H)
                .items_center()
                .px(t.space_lg)
                .child(muted(t, z, status)),
        )
}

/// Line and column (from 1, in characters) of the byte offset `at`.
fn caret(text: &str, at: usize) -> (usize, usize) {
    let before = &text[..text.floor_char_boundary(at)];
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
    (line, before[start..].chars().count() + 1)
}

fn message(t: &Tokens, z: f32, head: &str, line: &str, error: bool) -> El {
    col()
        .w_full()
        .h(240.0)
        .center()
        .gap(t.space_sm)
        .child(title(t, z, head))
        .child(muted(t, z, line).color(if error { t.danger } else { t.text_muted }))
}

fn editor_body(s: &State, t: &Tokens, kit: &rune_kit::Kit, height: f32) -> El {
    let style = TextStyle::new(FONT_PX, 400.0)
        .family(Family::Mono)
        .lh(LINE_PX);
    let rows = ((height / LINE_PX) as usize).max(4);
    match s.editor.tab {
        Tab::Plain => {
            crate::bench_editor::view_doc_len(s.editor.plain.text.len());
            let mut k = kit.clone();
            k.metrics.text_area = Some(TextAreaMetrics {
                style,
                padding: t.space_sm,
            });
            TextArea::new(&s.editor.plain)
                .label("Plain text")
                .width(None)
                .rows(rows)
                .max_height(height)
                .scroll_bar_styled(theme::scrollbar(t, &k))
                .on_edit(|s: &mut State| &mut s.editor.plain)
                .build(&k)
        }
        Tab::Code => {
            crate::bench_editor::view_doc_len(s.editor.code.text.len());
            CodeEditor::new(&s.editor.code)
                .label("Code")
                .language(LANGUAGE)
                .style(style)
                .height(height)
                .scroll_bar_styled(theme::scrollbar(t, kit))
                .on_edit(|s: &mut State| &mut s.editor.code)
                // An image on the clipboard is shown above the editor instead of inserted.
                .on_input_paste(|s: &mut State, content, _tx| s.paste_image(content))
                .build(kit)
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_caret_position_counts_lines_and_characters_from_one() {
        assert_eq!(super::caret("", 0), (1, 1));
        assert_eq!(super::caret("ab\ncd", 2), (1, 3));
        assert_eq!(super::caret("ab\ncd", 3), (2, 1));
        assert_eq!(super::caret("é\néx", 5), (2, 2));
        assert_eq!(super::caret("ab", 9), (1, 3), "past the end");
    }
}
