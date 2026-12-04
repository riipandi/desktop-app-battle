//! Blocking SQLite work. Every function here runs on a Rune task thread (`rune::task::spawn`)
//! or a `rune::Latest` worker; none of them touches UI types.

use std::path::Path;
use std::time::Instant;

use rusqlite::{Connection, OpenFlags, params};

/// Rows in the grid at start.
pub const INITIAL_ROWS: usize = 10_000;
/// Rows in the first chunk sent to the UI, so the first rows show up quickly.
pub const FIRST_CHUNK: usize = 200;
/// Rows per later chunk.
pub const CHUNK: usize = 5_000;
/// Rows written by "Insert 10k".
pub const INSERT_ROWS: usize = 10_000;

/// One grid row: the `items` columns. The grid formats them (design.md "Formatting").
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub price: f64,
    pub created_at: String,
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

impl Row {
    pub fn price_text(&self) -> String {
        format!("{:.2}", self.price)
    }

    /// `2024-01-01 02:11:59` as `Jan 1, 2024, 02:11` (en-US `MMM d, yyyy, HH:mm`); a value in
    /// another shape is shown as stored.
    pub fn created_text(&self) -> String {
        let t = self.created_at.as_str();
        let parts = (|| {
            let (date, time) = t.split_once(' ')?;
            let mut d = date.split('-');
            let (y, m, day) = (d.next()?, d.next()?.parse::<usize>().ok()?, d.next()?);
            let hm = time.get(..5)?;
            Some(format!(
                "{} {}, {y}, {hm}",
                MONTHS.get(m.checked_sub(1)?)?,
                day.parse::<u32>().ok()?
            ))
        })();
        parts.unwrap_or_else(|| t.to_string())
    }

    /// The row as the "Copy as JSON" and Cmd+C text.
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id, "name": self.name, "category": self.category,
            "price": self.price, "created_at": self.created_at,
        })
    }
}

fn map_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok(Row {
        id: row.get::<_, i64>(0)?,
        name: row.get::<_, String>(1)?,
        category: row.get::<_, String>(2)?,
        price: row.get::<_, f64>(3)?,
        created_at: row.get::<_, String>(4)?,
    })
}

const SELECT_ALL: &str = "SELECT id, name, category, price, created_at FROM items ORDER BY id";
const SELECT_LIKE: &str =
    "SELECT id, name, category, price, created_at FROM items WHERE name LIKE ?1 ORDER BY id";

/// The first `limit` rows of `items` by id (the grid's initial data set).
pub fn first_rows(path: &Path, limit: usize) -> Result<Vec<Row>, String> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, name, category, price, created_at FROM items ORDER BY id LIMIT ?1")
        .map_err(|e| e.to_string())?;
    stmt.query_map(params![limit as i64], map_row)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

/// One row of `items` by id (the `/item/<id>` page when the row is not loaded).
pub fn item_by_id(path: &Path, id: i64) -> Option<Row> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    conn.query_row(
        "SELECT id, name, category, price, created_at FROM items WHERE id = ?1",
        params![id],
        map_row,
    )
    .ok()
}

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

/// Rows of `metrics` per series (20,000 points, `t` = 0..19999).
pub const METRIC_POINTS: usize = 20_000;

/// Item count per category, in category order.
pub fn category_counts(path: &Path) -> Result<Vec<(String, u32)>, String> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT category, COUNT(*) FROM items GROUP BY category ORDER BY category")
        .map_err(|e| e.to_string())?;
    stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

fn open_ro(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())
}

/// The four series of `metrics`, 20,000 values each, in `t` order.
pub fn metrics(path: &Path) -> Result<Vec<Vec<f32>>, String> {
    let conn = open_ro(path)?;
    let mut series: Vec<Vec<f32>> = (0..4).map(|_| Vec::with_capacity(METRIC_POINTS)).collect();
    let mut stmt = conn
        .prepare("SELECT series, value FROM metrics ORDER BY series, t")
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    while let Some(r) = rows.next().map_err(|e| e.to_string())? {
        let index = r.get::<_, i64>(0).map_err(|e| e.to_string())? as usize;
        if let Some(values) = series.get_mut(index) {
            values.push(r.get::<_, f64>(1).map_err(|e| e.to_string())? as f32);
        }
    }
    if series.iter().any(|m| m.len() != METRIC_POINTS) {
        return Err("The metrics table is missing or short.".into());
    }
    Ok(series)
}

/// The 100,000 rows of `points`.
pub fn scatter(path: &Path) -> Result<crate::charts::Scatter, String> {
    let conn = open_ro(path)?;
    let mut categories: Vec<String> = Vec::new();
    let mut points = Vec::with_capacity(100_000);
    let mut category = Vec::with_capacity(100_000);
    let mut stmt = conn
        .prepare("SELECT x, y, category FROM points ORDER BY id")
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    while let Some(r) = rows.next().map_err(|e| e.to_string())? {
        let name: String = r.get(2).map_err(|e| e.to_string())?;
        let index = categories
            .iter()
            .position(|c| *c == name)
            .unwrap_or_else(|| {
                categories.push(name);
                categories.len() - 1
            });
        points.push([
            r.get::<_, f64>(0).map_err(|e| e.to_string())? as f32,
            r.get::<_, f64>(1).map_err(|e| e.to_string())? as f32,
        ]);
        category.push(index as u8);
    }
    if points.is_empty() {
        return Err("The points table is missing or empty.".into());
    }
    Ok(crate::charts::Scatter {
        points,
        category,
        categories,
    })
}
