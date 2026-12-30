//! Moving rows in and out of the app: import from a dropped JSON file, and dragging a row out
//! as a file. (Clipboard copies live in `ui.rs`, pasted images in `editor.rs`.)

use std::path::{Path, PathBuf};

use gpui::{
    Context, MouseMoveEvent, PathPromptOptions, Pixels, Point, PromptButton, PromptLevel, Window,
};

use crate::actions::UiState;
use crate::db::{self, Row};
use crate::format;
use crate::ui::MainView;

/// Pointer travel (px) after a press on a row before the row starts a drag.
const DRAG_THRESHOLD: f32 = 6.0;

/// Writes `row` as `<name>.json` in a temp folder and returns the path: the file a row
/// becomes when it is dragged out.
pub fn write_drag_file(row: &Row) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join("battle-gpui-fast-drag");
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
            self.status = format!("Could not read rows from {name}.").into();
            cx.notify();
            return;
        }
        self.status = format!("Importing {name}\u{2026}").into();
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
                            "{} rows \u{b7} Imported {} from {name}",
                            format::count(view.row_count()),
                            format::count(count)
                        )
                        .into();
                    }
                    Err(error) => {
                        view.status = {
                            log::error!("import {name}: {error}");
                            format!("Could not read rows from {name}.").into()
                        };
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Rows in the order the grid shows them (a sort permutes the display).
    pub(crate) fn rows_in_display_order(&self) -> Vec<Row> {
        (0..self.row_count())
            .filter_map(|ix| self.row_at(ix).cloned())
            .collect()
    }

    /// File > Import: the native open panel, then `import_file`. The panel cannot filter by
    /// type in GPUI Fast, so another file type is refused after it is chosen.
    pub fn choose_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_task.is_some() {
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        self.dialog_task = Some(cx.spawn_in(window, async move |this, cx| {
            let picked = chosen.await;
            this.update_in(cx, |view, window, cx| {
                view.dialog_task = None;
                if let Ok(Ok(Some(paths))) = picked
                    && let Some(path) = paths.into_iter().next()
                {
                    view.import_file(path, window, cx);
                }
            })
            .ok();
        }));
    }

    /// File > Export: the native save panel (starting in the Settings export folder), then the
    /// rows as a JSON array, serialized and written on the background executor.
    pub fn choose_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_task.is_some() {
            return;
        }
        let start = cx
            .global::<UiState>()
            .export_dir
            .clone()
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join("Documents"))
                    .unwrap_or_else(std::env::temp_dir)
            });
        let chosen = cx.prompt_for_new_path(&start, Some("items.json"));
        self.dialog_task = Some(cx.spawn_in(window, async move |this, cx| {
            let picked = chosen.await;
            let Ok(Ok(Some(path))) = picked else {
                this.update(cx, |view, _| view.dialog_task = None).ok();
                return;
            };
            let name = file_name(&path);
            // `dialog_task` stays set until the write ends: clearing it here would drop this task.
            let Ok(rows) = this.update(cx, |view, cx| {
                let rows = view.rows_in_display_order();
                view.status =
                    format!("Exporting {} rows\u{2026}", format::count(rows.len())).into();
                cx.notify();
                rows
            }) else {
                return;
            };
            let count = rows.len();
            let written = cx
                .background_executor()
                .spawn(async move {
                    let started = std::time::Instant::now();
                    std::fs::write(&path, db::rows_to_json(rows.iter()))
                        .map(|()| crate::bench::ms(started.elapsed()))
                        .map_err(|error| error.to_string())
                })
                .await;
            this.update(cx, |view, cx| {
                view.dialog_task = None;
                view.status = match written {
                    Ok(ms) => format!(
                        "{} rows \u{b7} Exported to {name} in {}",
                        format::count(count),
                        format::duration(ms)
                    ),
                    Err(error) => {
                        log::error!("export {name}: {error}");
                        format!("Could not write {name}.")
                    }
                }
                .into();
                cx.notify();
            })
            .ok();
        }));
    }

    /// Context menu > Delete Row: a native confirmation first (Cancel is the default button and
    /// answers Escape); the row leaves the list only, the database is not changed.
    pub fn confirm_delete_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.selected.filter(|ix| *ix < self.row_count()) else {
            return;
        };
        if self.dialog_task.is_some() {
            return;
        }
        let Some(row) = self.row_at(ix) else { return };
        let (id, name) = (row.id, row.name.clone());
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete \u{201c}{name}\u{201d}?"),
            Some("The row is removed from the list. The database is not changed."),
            &[
                PromptButton::Cancel("Cancel".into()),
                PromptButton::Ok("Delete".into()),
            ],
            cx,
        );
        self.dialog_task = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |view, cx| {
                view.dialog_task = None;
                // Only the row that was asked about, and only on "Delete".
                if answer == Ok(1)
                    && view.selected == Some(ix)
                    && view.row_at(ix).map(|r| r.id) == Some(id)
                {
                    view.delete_row(cx);
                }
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
