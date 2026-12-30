//! Talking to the rest of the system: JSON export and import of the rows (file dialogs, a file
//! dropped on the grid, a row dragged out as a file), the confirm dialog before "Delete Row", the
//! export folder picker, an image pasted into the editor, and the notification that "Insert
//! 10,000 Rows" finished. Rune supplies each piece (`Tx::save_file`, `Tx::open_file`,
//! `Tx::open_folder`, `MessageDialog`, `El::on_drop_files`, `El::drag_out`, `ClipboardContent`,
//! `rune-notify`); the app decides what they do.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rune::{ClipboardContent, DragItem, FileDialogOptions, MessageButton, MessageDialog, Tx};

use crate::app::State;
use crate::db::Row;
use crate::ui::{fmt_count, fmt_duration};

/// The rows as a JSON array of objects, in the order given (the grid's order).
pub fn rows_to_json(rows: &[Row], order: Option<&[u32]>) -> String {
    let values: Vec<serde_json::Value> = match order {
        Some(order) => order.iter().map(|&i| rows[i as usize].json()).collect(),
        None => rows.iter().map(Row::json).collect(),
    };
    serde_json::to_string_pretty(&values).unwrap_or_else(|_| "[]".into())
}

/// Reads a JSON array of `{id, name, category, price, created_at}` objects, or one such object.
pub fn rows_from_json(text: &str) -> Result<Vec<Row>, String> {
    let values = match serde_json::from_str(text).map_err(|e| e.to_string())? {
        serde_json::Value::Array(values) => values,
        // One row, as "Copy as JSON" writes it.
        value => vec![value],
    };
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let field = |k: &str| format!("row {}: missing {k}", i + 1);
            Ok(Row {
                id: v["id"].as_i64().ok_or_else(|| field("id"))?,
                name: v["name"].as_str().ok_or_else(|| field("name"))?.into(),
                category: v["category"]
                    .as_str()
                    .ok_or_else(|| field("category"))?
                    .into(),
                price: v["price"].as_f64().ok_or_else(|| field("price"))?,
                created_at: v["created_at"]
                    .as_str()
                    .ok_or_else(|| field("created_at"))?
                    .into(),
            })
        })
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

/// The temp file a dragged row is written to: `<temp>/battle-rune/<name>.json`, with only
/// letters, digits, `-` and `_` kept from the name.
pub fn drag_file(row: &Row) -> PathBuf {
    let name = row.name.replace(
        |c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_',
        "_",
    );
    std::env::temp_dir()
        .join("battle-rune")
        .join(format!("{name}.json"))
}

/// What the confirm dialog before "Delete Row" answers. The native `NSAlert` blocks the UI
/// thread while it runs (Rune has no sheet-style message dialog), so a test swaps this out.
pub type Confirm = fn(&Row) -> bool;

/// A native alert with Cancel and Delete. Where no dialog can show (headless, no `zenity`), the
/// row is not deleted.
pub fn native_confirm(row: &Row) -> bool {
    MessageDialog::warning(format!("Delete “{}”?", row.name))
        .detail("The row is removed from the list. The database is not changed.")
        .button(MessageButton::cancel("Cancel"))
        .button(MessageButton::destructive("Delete"))
        .try_show()
        .clicked()
        == Some(1)
}

/// The state of the system notification permission, for Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Permission {
    Unknown,
    NotBundled,
    Allowed,
    Denied,
    NotAsked,
}

impl Permission {
    pub fn text(&self) -> &'static str {
        match self {
            Permission::Unknown => "Checking…",
            Permission::NotBundled => "Run the bundled app to get notifications.",
            Permission::Allowed => "Allowed",
            Permission::Denied => "Off. Turn them on in System Settings.",
            Permission::NotAsked => "Not asked yet",
        }
    }
}

/// The path a file dialog returned. A dialog that could not open is logged: Rune reports it only
/// here (for example without its `native-file-dialog` feature), and the menu item would do nothing.
pub fn chosen(picked: rune::FileDialogResult) -> Option<PathBuf> {
    picked.unwrap_or_else(|e| {
        log::error!("file dialog failed: {e}");
        None
    })
}

impl State {
    // ---- export and import ------------------------------------------------------------------

    /// File > Export…: a save dialog, then the rows as JSON in the grid's order, written on a
    /// task thread.
    pub fn export_items(&mut self, tx: &mut Tx) {
        let mut options = FileDialogOptions::new().filter("JSON", &["json"]);
        options.title = "Export Items".into();
        options.file_name = Some("items.json".into());
        options.directory = self.export_dir.clone();
        tx.save_file(options, |s: &mut State, picked, _tx: &mut Tx| {
            if let Some(path) = crate::interop::chosen(picked) {
                s.write_export(path);
            }
        });
    }

    fn write_export(&mut self, path: PathBuf) {
        let rows = self.base().clone();
        let order = self.order.clone();
        let write = move || {
            let started = std::time::Instant::now();
            let json = rows_to_json(&rows, order.as_deref());
            let result = std::fs::write(&path, json);
            let took = started.elapsed().as_secs_f64() * 1000.0;
            match result {
                Ok(()) => format!(
                    "{} rows · Exported to {} in {}",
                    fmt_count(rows.len()),
                    file_name(&path),
                    fmt_duration(took)
                ),
                Err(_) => format!("Could not write {}.", file_name(&path)),
            }
        };
        let Some(handle) = self.handle.clone() else {
            // Headless tests have no event loop to hand a result back: write here.
            self.status = write();
            return;
        };
        self.status = format!("Exporting {} rows…", fmt_count(self.base().len()));
        let spawned = rune::task::spawn("export", move || {
            let status = write();
            handle.update(move |s, tx| {
                tx.instant();
                s.status = status;
            });
        });
        if let Err(e) = spawned {
            self.status = format!("Could not start the task: {e}");
        }
    }

    /// File > Import…: an open dialog for a JSON file of rows.
    pub fn import_items_dialog(&mut self, tx: &mut Tx) {
        let mut options = FileDialogOptions::new().filter("JSON", &["json"]);
        options.title = "Import Items".into();
        options.directory = self.export_dir.clone();
        tx.open_file(options, |s: &mut State, picked, _tx: &mut Tx| {
            if let Some(path) = crate::interop::chosen(picked) {
                s.import_path(path);
            }
        });
    }

    /// Reads a JSON file of rows on a task thread and adds them to the list. Without an event
    /// loop (headless tests) it reads right here.
    pub fn import_path(&mut self, path: PathBuf) {
        let Some(handle) = self.handle.clone() else {
            let result = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| rows_from_json(&text));
            self.finish_import(&path, result);
            return;
        };
        self.status = format!("Importing {}…", file_name(&path));
        let spawned = rune::task::spawn("import", move || {
            let result = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| rows_from_json(&text));
            handle.update(move |s, tx| {
                tx.instant();
                s.finish_import(&path, result);
            });
        });
        if let Err(e) = spawned {
            self.status = format!("Could not start the task: {e}");
        }
    }

    fn finish_import(&mut self, path: &Path, result: Result<Vec<Row>, String>) {
        match result {
            Ok(rows) => {
                let n = rows.len();
                Arc::make_mut(&mut self.source).extend(rows);
                self.filtered = None;
                self.order = None;
                self.version += 1;
                self.resort();
                self.status = format!(
                    "{} rows · Imported {} from {}",
                    fmt_count(self.source.len()),
                    fmt_count(n),
                    file_name(path)
                );
            }
            Err(_) => self.status = format!("Could not read rows from {}.", file_name(path)),
        }
    }

    /// Files dropped on the grid: the first `.json` one is imported.
    pub fn import_dropped(&mut self, files: &[PathBuf]) {
        if let Some(path) = files.iter().find(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        }) {
            self.import_path(path.clone());
        }
    }

    // ---- delete with a confirmation ---------------------------------------------------------

    /// Context menu > Delete Row: ask first.
    pub fn request_delete(&mut self, id: i64) {
        let Some(row) = self.row_by_id(id) else {
            return;
        };
        if (self.confirm)(&row) {
            self.delete_row(id);
        }
    }

    // ---- export folder ----------------------------------------------------------------------

    /// Settings > Choose Folder…: where the Export and Import dialogs start.
    pub fn choose_export_folder(&mut self, tx: &mut Tx) {
        let mut options = FileDialogOptions::new();
        options.title = "Choose Export Folder".into();
        options.directory = self.export_dir.clone();
        tx.open_folder(options, |s: &mut State, picked, _tx: &mut Tx| {
            if let Some(path) = crate::interop::chosen(picked) {
                s.export_dir = Some(path);
            }
        });
    }

    // ---- paste ------------------------------------------------------------------------------

    /// A paste into the code editor: an image on the clipboard is shown above the editor (not
    /// saved, not inserted). True when it took the paste.
    pub fn paste_image(&mut self, content: &ClipboardContent) -> bool {
        let Some(image) = content.image() else {
            return false;
        };
        let size = image.size();
        let Some(cache) = self.cache() else {
            return false;
        };
        self.editor.pasted = Some((cache.load(image.png().to_vec()), size));
        true
    }

    // ---- drag out ---------------------------------------------------------------------------

    /// The item a row drag carries: the row as a `.json` file in the temp folder.
    pub fn row_drag_item(&self, id: i64) -> Option<DragItem> {
        let row = self.row_by_id(id)?;
        let path = drag_file(&row);
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, rows_to_json(std::slice::from_ref(&row), None)).ok()?;
        Some(DragItem::new().file(&path))
    }

    // ---- notifications ----------------------------------------------------------------------

    /// "Insert 10,000 Rows" finished: one notification with a Show button (a click on the banner
    /// shows the list too). Only a bundled app can post on macOS, and only the real app asks.
    pub fn notify_insert_done(&self, rows: usize, write_ms: f64) {
        if !self.notify_enabled {
            return;
        }
        let note = rune_notify::Notification::new("insert-done", "Insert finished")
            .body(format!(
                "{} rows were added in {}.",
                fmt_count(rows),
                fmt_duration(write_ms)
            ))
            .action("show", "Show");
        rune_notify::post(&note);
    }

    /// Settings > Notifications: ask for permission (macOS asks once).
    pub fn ask_notification_permission(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        rune_notify::request_permission(move |p| {
            handle.update(move |s, _| s.notify_permission = map_permission(p));
        });
    }

    /// Reads the permission once for Settings.
    pub fn read_notification_permission(&mut self) {
        if !rune_notify::available() {
            self.notify_permission = Permission::NotBundled;
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        rune_notify::permission(move |p| {
            handle.update(move |s, _| s.notify_permission = map_permission(p));
        });
    }
}

fn map_permission(p: rune_notify::Permission) -> Permission {
    use rune_notify::Permission as P;
    match p {
        P::Allowed | P::Provisional => Permission::Allowed,
        P::Denied => Permission::Denied,
        P::NotDetermined => Permission::NotAsked,
        P::Unavailable => Permission::NotBundled,
        _ => Permission::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: i64) -> Row {
        Row {
            id,
            name: format!("bravo-{id:06}"),
            category: "books".into(),
            price: 9.5,
            created_at: "2024-01-01 00:00:00".into(),
        }
    }

    #[test]
    fn rows_round_trip_through_json_in_the_given_order() {
        let rows = vec![row(1), row(2), row(3)];
        let json = rows_to_json(&rows, Some(&[2, 0, 1]));
        let back = rows_from_json(&json).expect("valid");
        assert_eq!(back.iter().map(|r| r.id).collect::<Vec<_>>(), [3, 1, 2]);
        assert_eq!(back[0], rows[2]);
        assert_eq!(rows_from_json(&rows_to_json(&rows, None)).unwrap(), rows);
    }

    #[test]
    fn a_file_that_is_not_rows_is_an_error_naming_the_field() {
        assert!(rows_from_json("not json").is_err());
        assert!(rows_from_json("{}").is_err());
        let err = rows_from_json(r#"[{"id": 1, "name": "x"}]"#).expect_err("missing category");
        assert!(err.contains("row 1") && err.contains("category"), "{err}");
    }

    #[test]
    fn a_dragged_row_is_a_json_file_with_the_row() {
        let mut s = State::new(Arc::default(), None);
        s.source = Arc::new(vec![row(7)]);
        assert!(s.row_drag_item(7).is_some());
        let written = std::fs::read_to_string(drag_file(&row(7))).expect("file");
        assert_eq!(rows_from_json(&written).unwrap(), [row(7)]);
        assert!(s.row_drag_item(8).is_none());
    }
}
