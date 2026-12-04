//! Blocking SQLite work. Every function here runs on a background thread and
//! never touches UI types except `SharedString` (a plain `Arc<str>`).

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use gpui::SharedString;

use crate::bench::ms;
use rusqlite::{Connection, OpenFlags, params};

/// Rows in the first chunk sent to the UI, so the first rows show up quickly.
const FIRST_CHUNK: usize = 200;
/// Rows per later chunk.
const CHUNK: usize = 5_000;
/// Rows written by "Insert 10k".
pub const INSERT_ROWS: usize = 10_000;

/// One grid row. Typed values, so the grid can sort on them; the cells are formatted when a row
/// is drawn.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: i64,
    pub name: SharedString,
    pub category: SharedString,
    pub price: f64,
    pub created_at: SharedString,
}

impl Row {
    pub fn price_text(&self) -> String {
        format!("{:.2}", self.price)
    }

    /// Tab-separated, as copied by Cmd+C.
    pub fn tab_separated(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}",
            self.id,
            self.name,
            self.category,
            self.price_text(),
            self.created_at
        )
    }

    pub fn json(&self) -> String {
        serde_json::json!({
            "id": self.id,
            "name": self.name.as_ref(),
            "category": self.category.as_ref(),
            "price": self.price,
            "created_at": self.created_at.as_ref(),
        })
        .to_string()
    }
}

/// Rows as a JSON array of the objects `Row::json` writes (the Export format). A single object
/// is accepted too. Fields: `id` (integer), `name`, `category`, `price` (number), and
/// `created_at` (text, may be missing).
pub fn rows_from_json(text: &str) -> Result<Vec<Row>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let items = match value {
        serde_json::Value::Array(items) => items,
        object @ serde_json::Value::Object(_) => vec![object],
        _ => return Err("expected a list of items".into()),
    };
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let missing = |field: &str| format!("item {} has no valid \"{field}\"", index + 1);
            let text = |field: &str| item.get(field).and_then(|v| v.as_str());
            Ok(format_row(
                item.get("id")
                    .and_then(|v| v.as_i64())
                    .ok_or_else(|| missing("id"))?,
                text("name").ok_or_else(|| missing("name"))?,
                text("category").ok_or_else(|| missing("category"))?,
                item.get("price")
                    .and_then(|v| v.as_f64())
                    .ok_or_else(|| missing("price"))?,
                text("created_at").unwrap_or(""),
            ))
        })
        .collect()
}

/// The Export format: a pretty-printed JSON array of `Row::json` objects.
pub fn rows_to_json<'a>(rows: impl Iterator<Item = &'a Row>) -> String {
    let items: Vec<serde_json::Value> = rows
        .map(|row| serde_json::from_str(&row.json()).unwrap_or_default())
        .collect();
    serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".into())
}

pub enum QueryMessage {
    Rows(Vec<Row>),
    Progress(usize),
    /// `done_at` is taken on the background thread, before any UI work.
    Done {
        total: usize,
        work_ms: f64,
        done_at: Instant,
    },
    Failed(String),
}

pub fn format_row(id: i64, name: &str, category: &str, price: f64, created_at: &str) -> Row {
    Row {
        id,
        name: name.to_string().into(),
        category: category.to_string().into(),
        price,
        created_at: created_at.to_string().into(),
    }
}

/// One row of `items` by id (the `/item/<id>` page when the grid does not hold it).
pub fn item_by_id(path: &Path, id: i64) -> Option<Row> {
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    connection
        .query_row(
            "SELECT id, name, category, price, created_at FROM items WHERE id = ?1",
            params![id],
            |row| {
                Ok(format_row(
                    row.get::<_, i64>(0)?,
                    &row.get::<_, String>(1)?,
                    &row.get::<_, String>(2)?,
                    row.get::<_, f64>(3)?,
                    &row.get::<_, String>(4)?,
                ))
            },
        )
        .ok()
}

/// Streams `SELECT ... FROM items [WHERE name LIKE ?] ORDER BY id [LIMIT n]` to `sender` in
/// chunks. `pattern` is the full LIKE pattern (for example `%alpha%`).
pub fn stream_items(
    path: &Path,
    pattern: Option<&str>,
    limit: Option<usize>,
    cancel: &AtomicBool,
    sender: &async_channel::Sender<QueryMessage>,
) {
    let started = Instant::now();
    let result = (|| -> rusqlite::Result<usize> {
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let mut sql = if pattern.is_some() {
            "SELECT id, name, category, price, created_at FROM items WHERE name LIKE ?1 ORDER BY id"
        } else {
            "SELECT id, name, category, price, created_at FROM items ORDER BY id"
        }
        .to_string();
        if let Some(limit) = limit {
            sql.push_str(&format!(" LIMIT {limit}"));
        }
        let mut statement = connection.prepare(&sql)?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<Row> {
            Ok(format_row(
                row.get::<_, i64>(0)?,
                &row.get::<_, String>(1)?,
                &row.get::<_, String>(2)?,
                row.get::<_, f64>(3)?,
                &row.get::<_, String>(4)?,
            ))
        };
        let mut rows = match pattern {
            Some(pattern) => statement.query(params![pattern])?,
            None => statement.query([])?,
        };
        let mut chunk: Vec<Row> = Vec::with_capacity(FIRST_CHUNK);
        let mut limit = FIRST_CHUNK;
        let mut total = 0usize;
        while let Some(row) = rows.next()? {
            if cancel.load(Ordering::Relaxed) {
                return Ok(total);
            }
            chunk.push(map_row(row)?);
            total += 1;
            if chunk.len() >= limit {
                let full = std::mem::replace(&mut chunk, Vec::with_capacity(CHUNK));
                if sender.send_blocking(QueryMessage::Rows(full)).is_err() {
                    return Ok(total);
                }
                limit = CHUNK;
            }
        }
        if !chunk.is_empty() {
            sender.send_blocking(QueryMessage::Rows(chunk)).ok();
        }
        Ok(total)
    })();
    let done_at = Instant::now();
    let work_ms = ms(done_at.duration_since(started));
    let message = match result {
        Ok(total) => QueryMessage::Done {
            total,
            work_ms,
            done_at,
        },
        Err(error) => QueryMessage::Failed(error.to_string()),
    };
    sender.send_blocking(message).ok();
}

pub struct InsertReport {
    /// Taken right after the commit, on the background thread.
    pub done_at: Instant,
    pub inserted: usize,
    pub total_rows: i64,
    pub insert_ms: f64,
}

/// Inserts `INSERT_ROWS` rows in a single transaction, then counts the table.
/// `progress` receives the percentage done (for the tray title).
pub fn insert_items(path: &Path, progress: &AtomicU8) -> Result<InsertReport, String> {
    let run = || -> rusqlite::Result<InsertReport> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        let started = Instant::now();
        let transaction = connection.transaction()?;
        {
            let mut statement = transaction.prepare(
                "INSERT INTO items (name, category, price, created_at) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for index in 0..INSERT_ROWS {
                if index % 100 == 0 {
                    progress.store((index * 100 / INSERT_ROWS) as u8, Ordering::Relaxed);
                }
                statement.execute(params![
                    format!("inserted-{index:06}"),
                    "tools",
                    1.0 + (index % 9_990) as f64 / 100.0,
                    "2025-01-01 00:00:00",
                ])?;
            }
        }
        transaction.commit()?;
        progress.store(100, Ordering::Relaxed);
        let done_at = Instant::now();
        let insert_ms = ms(done_at.duration_since(started));
        let total_rows =
            connection.query_row("SELECT count(*) FROM items", [], |row| row.get(0))?;
        Ok(InsertReport {
            done_at,
            inserted: INSERT_ROWS,
            total_rows,
            insert_ms,
        })
    };
    run().map_err(|error| error.to_string())
}
