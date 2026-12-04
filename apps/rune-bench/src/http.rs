//! HTTP fetches with `ureq` (default rustls TLS), blocking, on Rune task threads. Rune ships no
//! HTTP client, so this is the shared bench client: one `ureq::Agent`, a fixed pool of 8
//! workers for the concurrent case.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use serde::Deserialize;

use crate::db::Row;

/// Workers used by "Fetch 100".
pub const WORKERS: usize = 8;
/// Requests issued by "Fetch 100".
pub const MANY: usize = 100;

#[derive(Deserialize)]
struct Item {
    id: i64,
    name: String,
    category: String,
    price: f64,
    created_at: String,
}

impl From<Item> for Row {
    fn from(i: Item) -> Row {
        Row {
            id: i.id,
            name: i.name,
            category: i.category,
            price: i.price,
            created_at: i.created_at,
        }
    }
}

pub fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .build();
    ureq::Agent::new_with_config(config)
}

fn get_bytes(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, String> {
    get_bytes_with(agent, url, &|_| {})
}

/// Like `get_bytes`, reporting the fraction received when the server sent a `Content-Length`.
fn get_bytes_with(
    agent: &ureq::Agent,
    url: &str,
    progress: &dyn Fn(f32),
) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok());
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .reader();
    let mut bytes = Vec::with_capacity(total.unwrap_or(0));
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
        if let Some(total) = total.filter(|t| *t > 0) {
            progress((bytes.len() as f32 / total as f32).min(1.0));
        }
    }
    Ok(bytes)
}

/// GET `<base>/items.json[?delay_ms=n]` and parse the 10,000 rows.
pub fn fetch_items(
    base: &str,
    delay_ms: Option<u32>,
    progress: &dyn Fn(f32),
) -> Result<Vec<Row>, String> {
    let url = match delay_ms {
        Some(ms) => format!("{base}/items.json?delay_ms={ms}"),
        None => format!("{base}/items.json"),
    };
    let bytes = get_bytes_with(&agent(), &url, progress)?;
    let items: Vec<Item> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok(items.into_iter().map(Row::from).collect())
}

/// Progress of a "Fetch 100" run.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub done: usize,
    pub ok: usize,
    pub errors: usize,
    pub cancelled: bool,
    pub finished: bool,
}

struct Shared {
    next: AtomicUsize,
    done: AtomicUsize,
    ok: AtomicUsize,
    errors: AtomicUsize,
    alive: AtomicUsize,
}

/// Fetches `<base>/items/1.json` .. `<base>/items/<count>.json` on [`WORKERS`] task threads.
/// `on_progress` runs on the worker threads after every request, and once more with
/// `finished = true` when the last worker exits. Workers stop taking new requests once `cancel`
/// is set.
pub fn fetch_many(
    base: String,
    count: usize,
    cancel: Arc<AtomicBool>,
    on_progress: Arc<dyn Fn(Progress) + Send + Sync>,
) {
    let shared = Arc::new(Shared {
        next: AtomicUsize::new(0),
        done: AtomicUsize::new(0),
        ok: AtomicUsize::new(0),
        errors: AtomicUsize::new(0),
        alive: AtomicUsize::new(WORKERS),
    });
    let agent = agent();
    for _ in 0..WORKERS {
        let outer = shared.clone();
        let (shared, agent, base, cancel, on_progress) = (
            shared.clone(),
            agent.clone(),
            base.clone(),
            cancel.clone(),
            on_progress.clone(),
        );
        let spawned = rune::task::spawn("http-worker", move || {
            let snapshot = |finished: bool, cancel: &AtomicBool| Progress {
                done: shared.done.load(Ordering::Relaxed),
                ok: shared.ok.load(Ordering::Relaxed),
                errors: shared.errors.load(Ordering::Relaxed),
                cancelled: cancel.load(Ordering::Relaxed),
                finished,
            };
            loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let n = shared.next.fetch_add(1, Ordering::Relaxed) + 1;
                if n > count {
                    break;
                }
                let url = format!("{base}/items/{n}.json");
                let outcome = get_bytes(&agent, &url)
                    .and_then(|b| serde_json::from_slice::<Item>(&b).map_err(|e| e.to_string()));
                match outcome {
                    Ok(_) => shared.ok.fetch_add(1, Ordering::Relaxed),
                    Err(_) => shared.errors.fetch_add(1, Ordering::Relaxed),
                };
                shared.done.fetch_add(1, Ordering::Relaxed);
                on_progress(snapshot(false, &cancel));
            }
            if shared.alive.fetch_sub(1, Ordering::AcqRel) == 1 {
                on_progress(snapshot(true, &cancel));
            }
        });
        if spawned.is_err() {
            outer.alive.fetch_sub(1, Ordering::AcqRel);
        }
    }
}
