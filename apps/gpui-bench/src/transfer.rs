//! Moving rows in and out of the app: import from a dropped JSON file, and dragging a row out
//! as a file. (Clipboard copies live in `ui.rs`, pasted images in `editor.rs`.)

use std::path::{Path, PathBuf};

use gpui::{Context, MouseMoveEvent, Pixels, Point, Window};

use crate::db::{self, Row};
use crate::format;
use crate::ui::MainView;

/// Pointer travel (px) after a press on a row before the row starts a drag.
const DRAG_THRESHOLD: f32 = 6.0;

/// Writes `row` as `<name>.json` in a temp folder and returns the path: the file a row
/// becomes when it is dragged out.
pub fn write_drag_file(row: &Row) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join("battle-gpui-drag");
    std::fs::create_dir_all(&dir)?;
    let name: String = row
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(format!("{name}.json"));
    std::fs::write(&path, db::rows_to_json(std::iter::once(row)))?;
    Ok(path)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

impl MainView {
    /// Imports the rows of a JSON file (drop on the list, File > Import): read and parsed on the
    /// background executor, then appended to the grid. The status bar says what happened.
    pub fn import_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = file_name(&path);
        if !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        {
            self.status =
                format!("Could not import \u{201c}{name}\u{201d}: it is not a JSON file.").into();
            cx.notify();
            return;
        }
        self.status = format!("Importing \u{201c}{name}\u{201d}\u{2026}").into();
        cx.notify();
        self.import_task = Some(cx.spawn_in(window, async move |this, cx| {
            let parsed = cx
                .background_executor()
                .spawn(async move {
                    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    db::rows_from_json(&text)
                })
                .await;
            this.update(cx, |view, cx| {
                match parsed {
                    Ok(rows) => {
                        let count = rows.len();
                        view.append_rows(rows);
                        view.status = format!(
                            "{} rows imported from \u{201c}{name}\u{201d} \u{b7} The list now has {} rows",
                            format::count(count),
                            format::count(view.row_count())
                        )
                        .into();
                    }
                    Err(error) => {
                        view.status =
                            format!("Could not import \u{201c}{name}\u{201d}: {error}.").into();
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Remembers where the pointer went down on row `ix`: moving away from there drags it out.
    pub(crate) fn press_row(&mut self, ix: usize, position: Point<Pixels>) {
        self.drag_from = Some((ix, position));
    }

    /// Called for every pointer move: starts the file drag once the pointer moved far enough
    /// from the press with the left button still down.
    pub(crate) fn maybe_drag_row(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((ix, origin)) = self.drag_from else {
            return;
        };
        if event.pressed_button != Some(gpui::MouseButton::Left) {
            self.drag_from = None;
            return;
        }
        let moved = (event.position.x - origin.x)
            .abs()
            .max((event.position.y - origin.y).abs());
        if moved < gpui::px(DRAG_THRESHOLD) {
            return;
        }
        self.drag_from = None;
        let Some(row) = self.row_at(ix).cloned() else {
            return;
        };
        match write_drag_file(&row) {
            Ok(path) => {
                if !crate::platform::drag_file(window, &path, event.position) {
                    self.status = "Dragging a row out is not available here.".into();
                    cx.notify();
                }
            }
            Err(error) => {
                self.status = format!("Could not prepare the file to drag: {error}.").into();
                cx.notify();
            }
        }
    }
}
