//! System notifications: when "Insert 10,000 Rows" finishes, a notification with a `Show`
//! action brings the main window to the front. GPUI Fast's `App::show_system_notification` does
//! nothing outside an app bundle, so this is the `notify-rust` crate (macOS:
//! `NSUserNotificationCenter`, which works unbundled and has no permission prompt; other platforms
//! are not wired).

use std::sync::Arc;

use gpui::{App, Global};

use crate::actions::APP_NAME;
use crate::format;

/// Sends a notification when a write finishes. A global, so tests can swap the sender and
/// scenarios can leave it out (they must not post a notification per run).
#[derive(Clone)]
pub struct Notifier {
    /// `(rows inserted, milliseconds, rows in the table now)`.
    inserted: Arc<dyn Fn(usize, f64, i64) + Send + Sync>,
}

impl Global for Notifier {}

impl Notifier {
    /// The real notifier: each notification waits for the user on its own thread, and a click
    /// on `Show` (or on the body) sends a message on `show`.
    pub fn system(show: async_channel::Sender<()>) -> Self {
        Self {
            inserted: Arc::new(move |rows, ms, total| {
                let show = show.clone();
                let body = body(rows, ms, total);
                std::thread::spawn(move || deliver(&body, &show));
            }),
        }
    }

    #[cfg(test)]
    pub fn recording(calls: Arc<std::sync::Mutex<Vec<(usize, f64, i64)>>>) -> Self {
        Self {
            inserted: Arc::new(move |rows, ms, total| {
                calls.lock().unwrap().push((rows, ms, total))
            }),
        }
    }
}

/// Tells the user that the insert is done (no-op without a `Notifier`).
pub fn inserted(cx: &App, rows: usize, ms: f64, total: i64) {
    if let Some(notifier) = cx.try_global::<Notifier>() {
        (notifier.inserted)(rows, ms, total);
    }
}

pub fn body(rows: usize, ms: f64, total: i64) -> String {
    format!(
        "{} rows inserted in {}. The table now has {} rows.",
        format::count(rows),
        format::duration(ms),
        format::count(total.max(0) as usize)
    )
}

/// Which responses mean "show the window": the `Show` button, or a click on the body.
#[cfg(target_os = "macos")]
fn wants_window(response: &notify_rust::NotificationResponse) -> bool {
    use notify_rust::NotificationResponse::{Action, Default};
    matches!(response, Default)
        || matches!(response, Action(label) if label.eq_ignore_ascii_case("show"))
}

/// The identity notifications go out under. `notify-rust` looks the app up by name when none is
/// set and then asks the user to locate it ("Where is use_default?"), which an unbundled binary
/// cannot answer: from a bundle the app's own id is used, otherwise Finder's (so the banner
/// carries Finder's name and icon until the app is packaged).
#[cfg(target_os = "macos")]
fn sender_identity() -> &'static str {
    let bundled = std::env::current_exe()
        .is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"));
    if bundled {
        "dev.battle.gpui-fast"
    } else {
        "com.apple.Finder"
    }
}

#[cfg(target_os = "macos")]
fn deliver(body: &str, show: &async_channel::Sender<()>) {
    static IDENTITY: std::sync::Once = std::sync::Once::new();
    IDENTITY.call_once(|| {
        if let Err(error) = notify_rust::set_application(sender_identity()) {
            log::warn!("notification identity: {error}");
        }
    });
    let shown = notify_rust::Notification::new()
        .summary(APP_NAME)
        .body(body)
        .action("show", "Show")
        .show();
    match shown {
        Ok(handle) => {
            let result =
                handle.wait_for_response(|response: &notify_rust::NotificationResponse| {
                    if wants_window(response) {
                        show.try_send(()).ok();
                    }
                });
            if let Err(error) = result {
                log::warn!("notification: {error}");
            }
        }
        Err(error) => log::warn!("notification not shown: {error}"),
    }
}

#[cfg(not(target_os = "macos"))]
fn deliver(_body: &str, _show: &async_channel::Sender<()>) {
    eprintln!("notifications are only wired on macOS");
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use notify_rust::{CloseReason, NotificationResponse};

    #[test]
    fn the_show_button_and_a_body_click_show_the_window_but_a_dismissal_does_not() {
        assert!(wants_window(&NotificationResponse::Action("Show".into())));
        assert!(wants_window(&NotificationResponse::Default));
        assert!(!wants_window(&NotificationResponse::Action("Other".into())));
        assert!(!wants_window(&NotificationResponse::Closed(
            CloseReason::Dismissed
        )));
    }

    #[test]
    fn the_message_says_how_many_rows_and_how_long() {
        assert_eq!(
            body(10_000, 1234.0, 110_000),
            "10,000 rows inserted in 1.2 s. The table now has 110,000 rows."
        );
    }
}
