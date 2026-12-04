//! Crash handling for work off the UI thread. Rune's task pool already keeps a panicking task
//! from taking its thread or the UI down (`rune-core/src/task/pool.rs` catches the unwind), but
//! it tells nobody: the work just never reports back. A panic hook closes that gap: it still
//! runs the previous hook (the message on stderr), then posts the report to the UI with
//! `AppHandle::update`, which shows a banner, and appends the report to a crash log. A panic on
//! the main thread is left to the default hook (Rune's opt-in `App::recover_panics` covers view
//! and handler panics; the app does not turn it on, to keep it out of the measurements).

use std::path::PathBuf;
use std::sync::Mutex;

use rune::AppHandle;

use crate::app::State;

static HANDLE: Mutex<Option<AppHandle<State>>> = Mutex::new(None);

/// One panic on a thread that is not the main thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub thread: String,
    pub message: String,
    pub location: String,
}

impl Report {
    /// The banner text: `A background task (<thread>) failed: <message>`.
    pub fn banner(&self) -> String {
        format!(
            "A background task ({}) failed: {}",
            self.thread, self.message
        )
    }
}

/// Where reports are appended: `<temp>/battle-rune/crash.log`.
pub fn log_path() -> PathBuf {
    std::env::temp_dir().join("battle-rune").join("crash.log")
}

fn report_of(thread: Option<&str>, info: &std::panic::PanicHookInfo<'_>) -> Report {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".into());
    Report {
        thread: thread.unwrap_or("task").to_string(),
        message,
        location: info
            .location()
            .map_or_else(String::new, |l| format!("{}:{}", l.file(), l.line())),
    }
}

fn append_log(report: &Report) {
    use std::io::Write;
    let path = log_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(
            file,
            "thread={} location={} message={}",
            report.thread, report.location, report.message
        );
    }
}

/// Installs the hook (once, first thing in `main`). It chains to the hook that was there.
pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let current = std::thread::current();
        if current.name() == Some("main") {
            return;
        }
        let report = report_of(current.name(), info);
        let handle = HANDLE.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(handle) = handle {
            let shown = report.clone();
            handle.update(move |s, tx| {
                tx.instant();
                s.show_crash(shown);
            });
        }
        append_log(&report);
    }));
}

/// The app is up: reports can reach the UI.
pub fn set_handle(handle: AppHandle<State>) {
    *HANDLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
}

/// Runs `work` on a Rune task thread and panics there on purpose (`--scenario=panic-bg`).
pub fn panic_in_background() {
    let _ = rune::task::spawn("panic-bg", || {
        panic!("the background task panicked on purpose");
    });
}

impl State {
    /// A background task panicked: show it (and arm the scenario's "error on screen" mark).
    pub fn show_crash(&mut self, report: Report) {
        self.crash = Some(report);
        crate::bench::mark_rows_landed();
    }
}
