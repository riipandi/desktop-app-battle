//! Progress of the running background work, read by the tray animation for its title text.
//! Workers write, the main thread reads; nothing here needs ordering beyond relaxed atomics.

use std::sync::atomic::{AtomicU64, Ordering};

pub struct Prog {
    done: AtomicU64,
    total: AtomicU64,
}

impl Prog {
    pub const fn new() -> Prog {
        Prog {
            done: AtomicU64::new(0),
            total: AtomicU64::new(0),
        }
    }

    /// Starts a new piece of work of `total` units (0 when the size is not known).
    pub fn start(&self, total: u64) {
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    pub fn set_total(&self, total: u64) {
        self.total.store(total, Ordering::Relaxed);
    }

    pub fn set(&self, done: u64) {
        self.done.store(done, Ordering::Relaxed);
    }

    pub fn add(&self, units: u64) {
        self.done.fetch_add(units, Ordering::Relaxed);
    }

    /// Percent done, or `None` while the size is unknown.
    pub fn percent(&self) -> Option<u8> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.done.load(Ordering::Relaxed) * 100 / total).min(100) as u8)
    }
}

/// The 10,000-row insert: rows written so far.
pub static DB: Prog = Prog::new();
/// The `items.json` download: body bytes read so far, out of `Content-Length`.
pub static HTTP: Prog = Prog::new();
