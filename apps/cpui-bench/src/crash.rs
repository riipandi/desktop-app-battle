//! Crash handling: a panic on a background thread is caught by a panic hook, which reports it to
//! the UI instead of letting it vanish. The UI thread keeps running (a panic on another thread
//! never unwinds into it) and shows an error banner. A panic on the main thread is left to the
//! default hook (the app quits). cpui has no crash reporter of its own.

use std::any::Any;
use std::sync::{Mutex, Once};

use cpui::Waker;

pub struct PanicReport {
    pub thread: String,
    pub message: String,
}

static REPORTS: Mutex<Vec<PanicReport>> = Mutex::new(Vec::new());
/// Wakes the event loop when a report arrives (cpui draws on demand).
static WAKER: Mutex<Option<Waker>> = Mutex::new(None);
static INSTALL: Once = Once::new();

/// The text of a panic payload (`&str` or `String`).
pub fn payload_text(payload: &dyn Any) -> String {
    match payload.downcast_ref::<&str>() {
        Some(text) => (*text).to_string(),
        None => payload
            .downcast_ref::<String>()
            .cloned()
            .unwrap_or_else(|| "unknown panic".to_string()),
    }
}

/// Installs the hook once; the previous hook (the standard message on stderr) still runs.
pub fn install_hook() {
    INSTALL.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            previous(info);
            let current = std::thread::current();
            if current.name() == Some("main") {
                return;
            }
            let report = PanicReport {
                thread: current.name().unwrap_or("unnamed").to_string(),
                message: payload_text(info.payload()),
            };
            if let Ok(mut reports) = REPORTS.lock() {
                reports.push(report);
            }
            if let Ok(waker) = WAKER.lock()
                && let Some(waker) = waker.as_ref()
            {
                waker.wake();
            }
        }));
    });
}

/// Where the hook wakes the loop (set once the window exists).
pub fn set_waker(waker: Waker) {
    if let Ok(mut slot) = WAKER.lock() {
        *slot = Some(waker);
    }
}

/// The reports of panics on threads other than the main thread, since the last call.
pub fn take_reports() -> Vec<PanicReport> {
    REPORTS
        .lock()
        .map(|mut reports| std::mem::take(&mut *reports))
        .unwrap_or_default()
}

/// Runs a task that panics on a new thread (the `panic-bg` scenario and the test).
pub fn panic_in_background(message: &'static str) {
    std::thread::Builder::new()
        .name("battle-worker".into())
        .spawn(move || panic!("{message}"))
        .expect("spawn the worker thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_payload_text_covers_str_string_and_other_payloads() {
        assert_eq!(payload_text(&"plain"), "plain");
        assert_eq!(payload_text(&String::from("formatted 7")), "formatted 7");
        assert_eq!(payload_text(&7_u32), "unknown panic");
    }
}
