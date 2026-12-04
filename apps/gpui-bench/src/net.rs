//! Blocking HTTP and update-check work. Runs on background threads (`ureq` is synchronous).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cargo_packager_updater::{Config, UpdaterBuilder};
use futures::io::AsyncReadExt;
use gpui::http_client::{AsyncBody, HttpClient};
use serde::Deserialize;

use crate::db::{QueryMessage, Row, format_row};

/// Fixed pool size for "Fetch 100" (same in every app).
pub const HTTP_THREADS: usize = 8;
pub const CONCURRENT_REQUESTS: usize = 100;
/// Delay the fixture server applies for the slow-fetch scenario.
pub const SLOW_DELAY_MS: u32 = 2_000;

/// Public key of the test keypair generated for the fixture manifest (see
/// docs/research/gpui.md). `check()` does not use it; it is needed to download and install.
pub const UPDATE_PUBKEY: &str = include_str!("update-test.pub");

#[derive(Deserialize)]
struct Item {
    id: i64,
    name: String,
    category: String,
    price: f64,
    created_at: String,
}

impl Item {
    fn into_row(self) -> Row {
        format_row(
            self.id,
            &self.name,
            &self.category,
            self.price,
            &self.created_at,
        )
    }
}

/// HTTP client used by the fetches: `ureq` (the shared baseline) or the client that GPUI
/// exposes through `App::http_client()`.
#[derive(Clone)]
pub enum Fetcher {
    Ureq(ureq::Agent),
    Native(Arc<dyn HttpClient>),
}

impl Fetcher {
    pub fn ureq() -> Self {
        Fetcher::Ureq(
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(30)))
                .build()
                .into(),
        )
    }

    pub fn name(&self) -> &'static str {
        match self {
            Fetcher::Ureq(_) => "ureq",
            Fetcher::Native(_) => "native",
        }
    }

    /// Blocking GET, called on a background thread.
    fn get_text(&self, url: &str) -> Result<String, String> {
        match self {
            Fetcher::Ureq(agent) => {
                let mut response = agent.get(url).call().map_err(|error| error.to_string())?;
                response
                    .body_mut()
                    .read_to_string()
                    .map_err(|error| error.to_string())
            }
            Fetcher::Native(client) => futures::executor::block_on(async {
                let mut response = client
                    .get(url, AsyncBody::default(), true)
                    .await
                    .map_err(|error| format!("{error:#}"))?;
                let mut body = String::new();
                response
                    .body_mut()
                    .read_to_string(&mut body)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(body)
            }),
        }
    }
}

/// GET `items.json`, parse it and stream the rows to the UI (first chunk, then the rest).
pub fn fetch_items(
    fetcher: &Fetcher,
    base: &str,
    delay_ms: Option<u32>,
    cancel: &AtomicBool,
    sender: &async_channel::Sender<QueryMessage>,
) {
    let started = Instant::now();
    let url = match delay_ms {
        Some(delay) => format!("{base}/items.json?delay_ms={delay}"),
        None => format!("{base}/items.json"),
    };
    let result = (|| -> Result<usize, String> {
        let body = fetcher.get_text(&url)?;
        if cancel.load(Ordering::Relaxed) {
            return Ok(0);
        }
        let items: Vec<Item> = serde_json::from_str(&body).map_err(|error| error.to_string())?;
        let total = items.len();
        let mut rows: Vec<Row> = items.into_iter().map(Item::into_row).collect();
        let rest = rows.split_off(rows.len().min(200));
        sender.send_blocking(QueryMessage::Rows(rows)).ok();
        if !rest.is_empty() {
            sender.send_blocking(QueryMessage::Rows(rest)).ok();
        }
        Ok(total)
    })();
    let work_ms = started.elapsed().as_secs_f64() * 1000.0;
    let message = match result {
        Ok(total) => QueryMessage::Done { total, work_ms },
        Err(error) => QueryMessage::Failed(error),
    };
    sender.send_blocking(message).ok();
}

/// 100 small GETs (`items/<n>.json`) on a fixed pool of `HTTP_THREADS` threads. Sends a
/// progress message after every completed request.
pub fn fetch_many(
    fetcher: &Fetcher,
    base: &str,
    cancel: &AtomicBool,
    sender: &async_channel::Sender<QueryMessage>,
) {
    let started = Instant::now();
    let next = AtomicUsize::new(1);
    let completed = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..HTTP_THREADS {
            scope.spawn(|| {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    if number > CONCURRENT_REQUESTS || cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let outcome = fetcher
                        .get_text(&format!("{base}/items/{number}.json"))
                        .and_then(|body| {
                            serde_json::from_str::<Item>(&body).map_err(|error| error.to_string())
                        });
                    if outcome.is_err() {
                        failed.fetch_add(1, Ordering::Relaxed);
                    }
                    let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                    sender.send_blocking(QueryMessage::Progress(done)).ok();
                }
            });
        }
    });
    let work_ms = started.elapsed().as_secs_f64() * 1000.0;
    let message = match failed.load(Ordering::Relaxed) {
        0 => QueryMessage::Done {
            total: completed.load(Ordering::Relaxed),
            work_ms,
        },
        count => QueryMessage::Failed(format!("{count} of {CONCURRENT_REQUESTS} requests failed")),
    };
    sender.send_blocking(message).ok();
}

pub struct UpdateCheck {
    pub available: Option<String>,
    pub check_ms: f64,
}

/// Fetches and parses the update manifest with `cargo-packager-updater`.
pub fn check_update(url: &str, pubkey: &str) -> Result<UpdateCheck, String> {
    let started = Instant::now();
    let current = env!("CARGO_PKG_VERSION")
        .parse()
        .map_err(|error: cargo_packager_updater::semver::Error| error.to_string())?;
    let config = Config {
        endpoints: vec![
            url.parse()
                .map_err(|error| format!("invalid update url: {error}"))?,
        ],
        pubkey: pubkey.trim().to_string(),
        windows: None,
    };
    let updater = UpdaterBuilder::new(current, config)
        .build()
        .map_err(|error| error.to_string())?;
    let update = updater.check().map_err(|error| error.to_string())?;
    Ok(UpdateCheck {
        available: update.map(|update| update.version),
        check_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}
