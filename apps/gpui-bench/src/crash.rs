//! Crash handling: a panic on a background thread is caught by a panic hook, which reports it
//! to the UI instead of letting it vanish. The UI thread keeps running (a panic on another
//! thread never unwinds into it) and shows an error banner. A panic on the main thread is left
//! to the default hook (the app quits). GPUI 0.2.2 has no crash reporter of its own.

use std::sync::OnceLock;

pub struct PanicReport {
    pub thread: String,
    pub message: String,
}

static CHANNEL: OnceLock<(
    async_channel::Sender<PanicReport>,
    async_channel::Receiver<PanicReport>,
)> = OnceLock::new();

fn channel() -> &'static (
    async_channel::Sender<PanicReport>,
    async_channel::Receiver<PanicReport>,
) {
    CHANNEL.get_or_init(async_channel::unbounded)
}

/// The reports of panics on threads other than the main thread.
pub fn reports() -> async_channel::Receiver<PanicReport> {
    channel().1.clone()
}

/// Installs the hook; the previous hook (the standard message on stderr) still runs.
pub fn install_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let current = std::thread::current();
        if current.name() == Some("main") {
            return;
        }
        let message = match info.payload().downcast_ref::<&str>() {
            Some(text) => (*text).to_string(),
            None => info
                .payload()
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_else(|| "unknown panic".to_string()),
        };
        channel()
            .0
            .try_send(PanicReport {
                thread: current.name().unwrap_or("unnamed").to_string(),
                message,
            })
            .ok();
    }));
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
    fn a_background_panic_is_reported_and_the_caller_survives() {
        install_hook();
        let reports = reports();
        panic_in_background("boom on purpose");
        let report = reports
            .recv_blocking()
            .expect("the hook reports the background panic");
        assert_eq!(report.message, "boom on purpose");
        assert_eq!(report.thread, "battle-worker");
    }
}
