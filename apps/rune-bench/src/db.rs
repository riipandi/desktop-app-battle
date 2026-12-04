//! Blocking SQLite work. Every function here runs on a Rune task thread (`rune::task::spawn`)
//! or a `rune::Latest` worker; none of them touches UI types.

use std::path::Path;
use std::time::Instant;

use rusqlite::{Connection, OpenFlags, params};

/// Rows in the first chunk sent to the UI, so the first rows show up quickly.
pub const FIRST_CHUNK: usize = 200;
/// Rows per later chunk.
pub const CHUNK: usize = 5_000;
/// Rows written by "Insert 10k".
pub const INSERT_ROWS: usize = 10_000;

/// One list row. The id column is drawn in Obel Mono, the label in Allo.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i64,
    pub text: String,
}

impl Row {
    pub fn from_columns(id: i64, name: &str, category: &str, price: f64, created_at: &str) -> Row {
        Row {
            id,
            text: format!("{name:<16}  {category:<10}  {price:>8.2}  {created_at}"),
        }
    }
}

fn map_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok(Row::from_columns(
        row.get::<_, i64>(0)?,
        &row.get::<_, String>(1)?,
        &row.get::<_, String>(2)?,
        row.get::<_, f64>(3)?,
        &row.get::<_, String>(4)?,
    ))
}

const SELECT_ALL: &str = "SELECT id, name, category, price, created_at FROM items ORDER BY id";
const SELECT_LIKE: &str =
    "SELECT id, name, category, price, created_at FROM items WHERE name LIKE ?1 ORDER BY id";

/// Streams every row of `items` to `sink` in chunks (the first one small). `sink` returns
/// false to stop early. Returns the number of rows read.
pub fn stream_items(path: &Path, mut sink: impl FnMut(Vec<Row>) -> bool) -> Result<usize, String> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(SELECT_ALL).map_err(|e| e.to_string())?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    let mut chunk = Vec::with_capacity(FIRST_CHUNK);
    let mut limit = FIRST_CHUNK;
    let mut total = 0;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        chunk.push(map_row(row).map_err(|e| e.to_string())?);
        if chunk.len() >= limit {
            total += chunk.len();
            let full = std::mem::replace(&mut chunk, Vec::with_capacity(CHUNK));
            if !sink(full) {
                return Ok(total);
            }
            limit = CHUNK;
        }
    }
    total += chunk.len();
    if !chunk.is_empty() {
        sink(chunk);
    }
    Ok(total)
}

/// `name LIKE '%query%'` over the whole table, in id order.
pub fn search(path: &Path, query: &str) -> Result<Vec<Row>, String> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(SELECT_LIKE).map_err(|e| e.to_string())?;
    let pattern = format!("%{query}%");
    let rows = stmt
        .query_map(params![pattern], map_row)
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

/// What an "Insert 10k" run did.
#[derive(Debug, Clone, Copy)]
pub struct Inserted {
    pub rows: usize,
    pub total: u64,
    pub write_ms: f64,
}

/// Inserts [`INSERT_ROWS`] rows in one transaction and returns the new row count. `progress` gets
/// the number of rows inserted so far, every 500 rows.
pub fn insert_rows(path: &Path, progress: &dyn Fn(usize)) -> Result<Inserted, String> {
    let started = Instant::now();
    let mut conn = Connection::open(path).map_err(|e| e.to_string())?;
    let first: i64 = conn
        .query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM items", [], |r| {
            r.get(0)
        })
        .map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    {
        let mut stmt = tx
            .prepare_cached(
                "INSERT INTO items (id, name, category, price, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            )
            .map_err(|e| e.to_string())?;
        for i in 0..INSERT_ROWS as i64 {
            let id = first + i;
            stmt.execute(params![
                id,
                format!("rune-{id:06}"),
                "inserted",
                1.0 + (id % 9_990) as f64 / 100.0,
                "2025-01-01 00:00:00",
            ])
            .map_err(|e| e.to_string())?;
            if (i + 1) % 500 == 0 {
                progress(i as usize + 1);
            }
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    let total: i64 = conn
        .query_row("SELECT count(*) FROM items", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    Ok(Inserted {
        rows: INSERT_ROWS,
        total: total as u64,
        write_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

/// Row count of `items` (used by the tests).
#[cfg(test)]
pub fn count(path: &Path) -> Result<u64, String> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;
    conn.query_row("SELECT count(*) FROM items", [], |r| r.get::<_, i64>(0))
        .map(|n| n as u64)
        .map_err(|e| e.to_string())
}
