//! System notifications (`cpui-notify`): one when "Insert 10,000 Rows" finishes. A click on it
//! brings the window back and shows Home, which is the "Show" action (cpui-notify has no action
//! buttons). macOS needs an app bundle, so an unbundled run keeps the reason instead.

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
    inner: Result<Notifications, String>,
}

impl Alerts {
    pub fn new(app_name: &str, waker: Waker) -> Alerts {
        Alerts {
            inner: Notifications::new(app_name, waker).map_err(|error| error.to_string()),
        }
    }

    /// Posts the "insert finished" notification. Shown even while the window is in front, so the
    /// run is visible; returns why it was not sent, if so.
    pub fn insert_finished(&self, inserted: usize, ms: f64) -> Result<(), String> {
        let notifications = self.inner.as_ref().map_err(String::clone)?;
        let (title, body) = insert_text(inserted, ms);
        notifications
            .send(KEY, Notification::new(title).body(body).show_in_front(true))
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
            notifications.request_permission();
        }
    }
}
