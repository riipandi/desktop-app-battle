//! SQLite worker: one `std::thread` owns the connection, commands come in over an `mpsc`
//! channel, results go back over another and every message is followed by `Waker::wake()`.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpui::Waker;
use rusqlite::{Connection, params};

use crate::data::Row;

/// Rows in the first chunk sent to the UI, so the first rows show up quickly.
const FIRST_CHUNK: usize = 200;
/// Rows per later chunk.
const CHUNK: usize = 5_000;
/// Rows written by "Insert 10k".
pub const INSERT_ROWS: usize = 10_000;

enum Cmd {
    Query {
        seq: u64,
        pattern: Option<String>,
        limit: Option<usize>,
    },
    Insert,
    Shutdown,
}

#[derive(Debug)]
pub enum Msg {
    /// A chunk of rows of query `seq`; `first` replaces the list, later chunks extend it.
    Rows {
        seq: u64,
        first: bool,
        rows: Vec<Row>,
    },
    QueryDone {
        seq: u64,
        total: usize,
        query_ms: f64,
        /// When the worker finished (before the UI thread saw the message).
        at: Instant,
    },
    Inserted {
        inserted: usize,
        total_rows: i64,
        insert_ms: f64,
        at: Instant,
    },
    Failed(String),
}

pub struct DbHandle {
    commands: Sender<Cmd>,
    latest: Arc<AtomicU64>,
    next_seq: u64,
    thread: Option<JoinHandle<()>>,
}

impl DbHandle {
    /// Starts the worker; its results arrive on the returned receiver.
    pub fn spawn(path: PathBuf, waker: Waker) -> (DbHandle, Receiver<Msg>) {
        let (commands, command_rx) = channel();
        let (out, results) = channel();
        let latest = Arc::new(AtomicU64::new(0));
        let shared = Arc::clone(&latest);
        let thread = std::thread::Builder::new()
            .name("db-worker".into())
            .spawn(move || worker(path, command_rx, out, waker, shared))
            .expect("spawn the database thread");
        let handle = DbHandle {
            commands,
            latest,
            next_seq: 0,
            thread: Some(thread),
        };
        (handle, results)
    }

    /// Queries all items, or those whose name matches `%pattern%`. Cancels the running query.
    /// Returns the sequence number the results carry.
    pub fn query(&mut self, pattern: Option<String>, limit: Option<usize>) -> u64 {
        self.next_seq += 1;
        let seq = self.next_seq;
        self.latest.store(seq, Ordering::SeqCst);
        let _ = self.commands.send(Cmd::Query {
            seq,
            pattern,
            limit,
        });
        seq
    }

    /// Inserts `INSERT_ROWS` rows in one transaction.
    pub fn insert(&self) {
        let _ = self.commands.send(Cmd::Insert);
    }
}

impl Drop for DbHandle {
    fn drop(&mut self) {
        // Cancel a running query, ask the worker to stop and wait for it.
        self.latest.store(u64::MAX, Ordering::SeqCst);
        let _ = self.commands.send(Cmd::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn worker(
    path: PathBuf,
    commands: Receiver<Cmd>,
    out: Sender<Msg>,
    waker: Waker,
    latest: Arc<AtomicU64>,
) {
    let send = |message: Msg| {
        let _ = out.send(message);
        waker.wake();
    };
    let mut connection = Connection::open(&path)
        .and_then(|connection| {
            connection.busy_timeout(Duration::from_secs(5))?;
            Ok(connection)
        })
        .map_err(|error| format!("cannot open {}: {error}", path.display()));
    while let Ok(command) = commands.recv() {
        let connection = match &mut connection {
            Ok(connection) => connection,
            Err(error) => {
                if !matches!(command, Cmd::Shutdown) {
                    send(Msg::Failed(error.clone()));
                    continue;
                }
                break;
            }
        };
        match command {
            Cmd::Query {
                seq,
                pattern,
                limit,
            } => {
                // A newer query was queued behind this one: skip it.
                if latest.load(Ordering::SeqCst) != seq {
                    continue;
                }
                if let Err(error) =
                    stream(connection, seq, pattern.as_deref(), limit, &latest, &send)
                {
                    send(Msg::Failed(error.to_string()));
                }
            }
            Cmd::Insert => match insert(connection) {
                Ok(message) => send(message),
                Err(error) => send(Msg::Failed(error.to_string())),
            },
            Cmd::Shutdown => break,
        }
    }
}

/// Streams `SELECT ... FROM items [WHERE name LIKE ?] ORDER BY id` in chunks. Stops early when a
/// newer query has been issued.
fn stream(
    connection: &Connection,
    seq: u64,
    pattern: Option<&str>,
    limit: Option<usize>,
    latest: &AtomicU64,
    send: &impl Fn(Msg),
) -> rusqlite::Result<()> {
    let started = Instant::now();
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
    let like = pattern.map(|pattern| format!("%{pattern}%"));
    let mut rows = match &like {
        Some(like) => statement.query(params![like])?,
        None => statement.query([])?,
    };
    let mut chunk: Vec<Row> = Vec::with_capacity(FIRST_CHUNK);
    let mut chunk_limit = FIRST_CHUNK;
    let mut first = true;
    let mut total = 0usize;
    while let Some(row) = rows.next()? {
        if latest.load(Ordering::Relaxed) != seq {
            return Ok(());
        }
        chunk.push(Row::new(
            row.get(0)?,
            &row.get::<_, String>(1)?,
            &row.get::<_, String>(2)?,
            row.get(3)?,
            &row.get::<_, String>(4)?,
        ));
        total += 1;
        if chunk.len() >= chunk_limit {
            let full = std::mem::replace(&mut chunk, Vec::with_capacity(CHUNK));
            send(Msg::Rows {
                seq,
                first,
                rows: full,
            });
            first = false;
            chunk_limit = CHUNK;
        }
    }
    if !chunk.is_empty() {
        send(Msg::Rows {
            seq,
            first,
            rows: chunk,
        });
    }
    send(Msg::QueryDone {
        seq,
        total,
        query_ms: started.elapsed().as_secs_f64() * 1000.0,
        at: Instant::now(),
    });
    Ok(())
}

/// Inserts `INSERT_ROWS` rows in one transaction, then counts the table.
fn insert(connection: &mut Connection) -> rusqlite::Result<Msg> {
    let started = Instant::now();
    crate::work::DB.start(INSERT_ROWS as u64);
    let transaction = connection.transaction()?;
    {
        let mut statement = transaction.prepare(
            "INSERT INTO items (name, category, price, created_at) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for index in 0..INSERT_ROWS {
            statement.execute(params![
                format!("inserted-{index:06}"),
                "tools",
                1.0 + (index % 9_990) as f64 / 100.0,
                "2025-01-01 00:00:00",
            ])?;
            if index % 100 == 99 {
                crate::work::DB.set(index as u64 + 1);
            }
        }
    }
    transaction.commit()?;
    let insert_ms = started.elapsed().as_secs_f64() * 1000.0;
    let total_rows = connection.query_row("SELECT count(*) FROM items", [], |row| row.get(0))?;
    Ok(Msg::Inserted {
        inserted: INSERT_ROWS,
        total_rows,
        insert_ms,
        at: Instant::now(),
    })
}
