//! System notifications (`cpui-notify`): one when "Insert 10,000 Rows" finishes. A click on it
//! brings the window back and shows Home, which is the "Show" action (cpui-notify has no action
//! buttons). macOS needs an app bundle, so an unbundled run keeps the reason instead.

use std::sync::Arc;

use cpui::Waker;
use cpui_notify::{Notification, Notifications, Permission};

use crate::app::{format_duration, thousands};

const KEY: &str = "insert-done";

/// Title and body of the "insert finished" notification.
pub fn insert_text(inserted: usize, ms: f64) -> (String, String) {
    (
        "Insert finished".to_string(),
        format!(
            "{} rows were added in {}. Click to show the list.",
            thousands(inserted),
            format_duration(ms)
        ),
    )
}

pub struct Alerts {
    inner: Result<Arc<Notifications>, String>,
}

/// Asks for alert, sound and badge, then calls `then` on a thread of the system, whatever the
/// answer. `cpui-notify` asks for alert and sound only, and then macOS hides the Dock badge.
/// Without an earlier answer the user is asked; later calls only add the missing option.
/// Call it only in an app bundle (`Notifications::new` succeeded): the center raises otherwise.
#[cfg(target_os = "macos")]
fn authorize_with_badge(then: impl Fn() + Send + 'static) {
    use objc2::rc::autoreleasepool;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};
    /// `UNAuthorizationOptions`: badge, sound and alert.
    const OPTIONS: usize = (1 << 0) | (1 << 1) | (1 << 2);
    let handler = block2::RcBlock::new(move |_granted: Bool, _error: *mut AnyObject| then());
    // SAFETY: public UNUserNotificationCenter methods; the center copies the block, which owns
    // only `Send` data because it runs on another thread.
    autoreleasepool(|_| unsafe {
        let center: *mut AnyObject =
            msg_send![class!(UNUserNotificationCenter), currentNotificationCenter];
        let _: () = msg_send![
            center,
            requestAuthorizationWithOptions: OPTIONS,
            completionHandler: &*handler
        ];
    });
}

#[cfg(not(target_os = "macos"))]
fn authorize_with_badge(then: impl Fn() + Send + 'static) {
    then();
}

impl Alerts {
    pub fn new(app_name: &str, waker: Waker) -> Alerts {
        let inner = Notifications::new(app_name, waker)
            .map(Arc::new)
            .map_err(|error| error.to_string());
        // Allowed by a version that did not ask for the badge: add it, without a question.
        if let Ok(notifications) = &inner
            && notifications.permission() == Permission::Granted
        {
            authorize_with_badge(|| {});
        }
        Alerts { inner }
    }

    /// Posts the "insert finished" notification. Shown even while the window is in front, so the
    /// run is visible; returns why it was not sent, if so.
    pub fn insert_finished(&self, inserted: usize, ms: f64) -> Result<(), String> {
        let notifications = self.inner.as_ref().map_err(String::clone)?;
        let (title, body) = insert_text(inserted, ms);
        let notification = Notification::new(title).body(body).show_in_front(true);
        if notifications.permission() == Permission::Undetermined {
            let notifications = Arc::clone(notifications);
            authorize_with_badge(move || {
                if let Err(error) = notifications.send(KEY, notification.clone()) {
                    log::error!("notification not sent: {error}");
                }
            });
            return Ok(());
        }
        notifications
            .send(KEY, notification)
            .map_err(|error| error.to_string())
    }

    /// Whether the user clicked a notification since the last call.
    pub fn clicked(&self) -> bool {
        self.inner
            .as_ref()
            .is_ok_and(|notifications| !notifications.clicked().is_empty())
    }

    /// What Settings says about notifications, and whether a button can ask for permission.
    pub fn status(&self) -> (String, bool) {
        match &self.inner {
            Err(_) => ("Run the bundled app to get notifications.".into(), false),
            Ok(notifications) => match notifications.permission() {
                Permission::Granted => ("Allowed".into(), false),
                Permission::Denied => ("Off. Turn them on in System Settings.".into(), false),
                // `Permission` is non-exhaustive: Undetermined and anything new ask first.
                _ => ("Not asked yet".into(), true),
            },
        }
    }

    pub fn request_permission(&self) {
        if let Ok(notifications) = &self.inner {
            // The second request only makes `cpui-notify` read the answer.
            let notifications = Arc::clone(notifications);
            authorize_with_badge(move || notifications.request_permission());
        }
    }
}
