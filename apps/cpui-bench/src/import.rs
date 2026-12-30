//! Importing rows from a `.json` file (dropped on the window): read and parse on a thread, then
//! hand the rows to the UI thread.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Instant;

use cpui::Waker;

use crate::data::Row;

pub enum Msg {
    Done {
        name: String,
        rows: Vec<Row>,
        ms: f64,
    },
    /// The rows were written to `name`.
    Exported { name: String, rows: usize, ms: f64 },
    /// `what` ("import" or "export") failed for `name`.
    Failed {
        what: &'static str,
        name: String,
        error: String,
    },
}

/// The file's name for messages.
pub fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

/// Whether `path` is a `.json` file by its extension.
pub fn is_json(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
}

/// Reads `path` (an array of `{id, name, category, price, created_at}` objects, the shape of
/// `items.json` and of "Copy as JSON") on a thread and sends the rows.
pub fn spawn(path: PathBuf, tx: Sender<Msg>, waker: Waker) {
    std::thread::spawn(move || {
        let started = Instant::now();
        let name = file_name(&path);
        let message = match read(&path) {
            Ok(rows) => Msg::Done {
                name,
                rows,
                ms: started.elapsed().as_secs_f64() * 1000.0,
            },
            Err(error) => Msg::Failed {
                what: "import",
                name,
                error,
            },
        };
        let _ = tx.send(message);
        waker.wake();
    });
}

fn read(path: &Path) -> Result<Vec<Row>, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    // One row (a single "Copy as JSON") is accepted as well as an array.
    match crate::http::parse_items(&bytes) {
        Ok(rows) => Ok(rows),
        Err(array_error) => crate::http::parse_one(&bytes)
            .map(|row| vec![row])
            .map_err(|_| array_error),
    }
}

/// Writes `rows` to `path` as a JSON array (the shape `read` accepts) on a thread.
pub fn spawn_export(path: PathBuf, rows: std::sync::Arc<Vec<Row>>, tx: Sender<Msg>, waker: Waker) {
    std::thread::spawn(move || {
        let started = Instant::now();
        let name = file_name(&path);
        let write = || -> Result<(), String> {
            let file = std::fs::File::create(&path).map_err(|error| error.to_string())?;
            let mut out = std::io::BufWriter::new(file);
            let values: Vec<serde_json::Value> = rows.iter().map(Row::json).collect();
            serde_json::to_writer_pretty(&mut out, &values).map_err(|error| error.to_string())?;
            std::io::Write::flush(&mut out).map_err(|error| error.to_string())
        };
        let message = match write() {
            Ok(()) => Msg::Exported {
                name,
                rows: rows.len(),
                ms: started.elapsed().as_secs_f64() * 1000.0,
            },
            Err(error) => Msg::Failed {
                what: "export",
                name,
                error,
            },
        };
        let _ = tx.send(message);
        waker.wake();
    });
}
