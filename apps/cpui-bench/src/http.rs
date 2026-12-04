//! HTTP fetches on a fixed pool of 8 `std::thread` workers with a shared `ureq` agent. Results
//! come back over an `mpsc` channel followed by `Waker::wake()`. Cancellation is cooperative:
//! `ureq` has no abort handle, so a generation counter is checked before each request and
//! between body reads.

use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpui::Waker;
use serde::Deserialize;

use crate::data::Row;

pub const POOL_SIZE: usize = 8;
pub const SMALL_REQUESTS: usize = 100;

#[derive(Debug)]
pub enum Msg {
    Items {
        gen_id: u64,
        rows: Vec<Row>,
        bytes: usize,
        fetch_ms: f64,
        parse_ms: f64,
        /// When the worker finished fetching and parsing.
        at: Instant,
    },
    Small {
        gen_id: u64,
        ok: bool,
        bytes: usize,
        at: Instant,
    },
    Failed {
        gen_id: u64,
        error: String,
    },
}

enum Job {
    Items { gen_id: u64, url: String },
    Small { gen_id: u64, url: String },
}

pub struct HttpHandle {
    jobs: Option<Sender<Job>>,
    generation: Arc<AtomicU64>,
    threads: Vec<std::thread::JoinHandle<()>>,
    base: String,
}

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
        Row::new(
            self.id,
            &self.name,
            &self.category,
            self.price,
            &self.created_at,
        )
    }
}

/// Parses the `items.json` array into rows.
pub fn parse_items(body: &[u8]) -> Result<Vec<Row>, String> {
    let items: Vec<Item> = serde_json::from_slice(body).map_err(|error| error.to_string())?;
    Ok(items.into_iter().map(Item::into_row).collect())
}

pub fn parse_one(body: &[u8]) -> Result<Row, String> {
    let item: Item = serde_json::from_slice(body).map_err(|error| error.to_string())?;
    Ok(item.into_row())
}

impl HttpHandle {
    pub fn spawn(base: String, waker: Waker) -> (HttpHandle, Receiver<Msg>) {
        let (jobs, job_rx) = channel::<Job>();
        let (out, results) = channel();
        let job_rx = Arc::new(Mutex::new(job_rx));
        let generation = Arc::new(AtomicU64::new(0));
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into();
        let threads = (0..POOL_SIZE)
            .map(|index| {
                let (job_rx, out, waker) = (Arc::clone(&job_rx), out.clone(), waker.clone());
                let (generation, agent) = (Arc::clone(&generation), agent.clone());
                std::thread::Builder::new()
                    .name(format!("http-{index}"))
                    .spawn(move || pool_worker(job_rx, out, waker, generation, agent))
                    .expect("spawn an http thread")
            })
            .collect();
        let handle = HttpHandle {
            jobs: Some(jobs),
            generation,
            threads,
            base,
        };
        (handle, results)
    }

    /// Cancels running work: queued jobs are dropped and bodies stop being read.
    pub fn cancel(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Fetches and parses `items.json` (optionally with a server-side delay). Returns the
    /// generation the result carries.
    pub fn fetch_items(&self, delay_ms: Option<u32>) -> u64 {
        let gen_id = self.cancel();
        let query = delay_ms.map_or(String::new(), |delay| format!("?delay_ms={delay}"));
        self.send(Job::Items {
            gen_id,
            url: format!("{}/items.json{query}", self.base),
        });
        gen_id
    }

    /// Fetches `items/1.json` .. `items/<count>.json`.
    pub fn fetch_many(&self, count: usize) -> u64 {
        let gen_id = self.cancel();
        for n in 1..=count {
            self.send(Job::Small {
                gen_id,
                url: format!("{}/items/{n}.json", self.base),
            });
        }
        gen_id
    }

    fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Drop for HttpHandle {
    fn drop(&mut self) {
        self.cancel();
        // Closing the job channel ends the workers once their current request returns. They are
        // not joined: a request blocked in `ureq` cannot be interrupted.
        self.jobs.take();
        self.threads.clear();
    }
}

fn pool_worker(
    jobs: Arc<Mutex<Receiver<Job>>>,
    out: Sender<Msg>,
    waker: Waker,
    generation: Arc<AtomicU64>,
    agent: ureq::Agent,
) {
    loop {
        let job = match jobs.lock() {
            Ok(receiver) => receiver.recv(),
            Err(_) => return,
        };
        let Ok(job) = job else { return };
        let (gen_id, message) = match job {
            Job::Items { gen_id, url } => {
                if generation.load(Ordering::SeqCst) != gen_id {
                    continue;
                }
                (gen_id, run_items(&agent, &generation, gen_id, &url))
            }
            Job::Small { gen_id, url } => {
                if generation.load(Ordering::SeqCst) != gen_id {
                    continue;
                }
                (gen_id, run_small(&agent, &generation, gen_id, &url))
            }
        };
        if generation.load(Ordering::SeqCst) != gen_id {
            continue;
        }
        let _ = out.send(message);
        waker.wake();
    }
}

/// Reads the whole body, stopping early (with `None`) when the generation changes.
fn fetch(
    agent: &ureq::Agent,
    generation: &AtomicU64,
    gen_id: u64,
    url: &str,
    track: bool,
) -> Result<Option<Vec<u8>>, String> {
    let mut response = agent.get(url).call().map_err(|error| error.to_string())?;
    if track {
        crate::work::HTTP.set_total(response.body().content_length().unwrap_or(0));
    }
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .reader();
    let mut body = Vec::new();
    let mut chunk = [0u8; 32 * 1024];
    loop {
        if generation.load(Ordering::SeqCst) != gen_id {
            return Ok(None);
        }
        match reader.read(&mut chunk).map_err(|error| error.to_string())? {
            0 => return Ok(Some(body)),
            n => {
                body.extend_from_slice(&chunk[..n]);
                if track {
                    crate::work::HTTP.add(n as u64);
                }
            }
        }
    }
}

fn run_items(agent: &ureq::Agent, generation: &AtomicU64, gen_id: u64, url: &str) -> Msg {
    let started = Instant::now();
    crate::work::HTTP.start(0);
    let body = match fetch(agent, generation, gen_id, url, true) {
        Ok(Some(body)) => body,
        Ok(None) => {
            return Msg::Failed {
                gen_id,
                error: "cancelled".into(),
            };
        }
        Err(error) => return Msg::Failed { gen_id, error },
    };
    let fetch_ms = started.elapsed().as_secs_f64() * 1000.0;
    let parse_started = Instant::now();
    match parse_items(&body) {
        Ok(rows) => Msg::Items {
            gen_id,
            rows,
            bytes: body.len(),
            fetch_ms,
            parse_ms: parse_started.elapsed().as_secs_f64() * 1000.0,
            at: Instant::now(),
        },
        Err(error) => Msg::Failed { gen_id, error },
    }
}

fn run_small(agent: &ureq::Agent, generation: &AtomicU64, gen_id: u64, url: &str) -> Msg {
    match fetch(agent, generation, gen_id, url, false) {
        Ok(Some(body)) => Msg::Small {
            gen_id,
            ok: parse_one(&body).is_ok(),
            bytes: body.len(),
            at: Instant::now(),
        },
        Ok(None) => Msg::Failed {
            gen_id,
            error: "cancelled".into(),
        },
        Err(error) => Msg::Failed { gen_id, error },
    }
}
