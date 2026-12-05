//! The Dock and login items: a badge with the number of open child windows
//! (`WindowHandle::set_taskbar`, shown on the Dock icon), a Dock menu with "Open Window"
//! (`set_jump_list`: on macOS a pick arrives as a `battle-rune://` link, the same path as a deep link), and
//! the "Launch at Login" switch in Settings (`rune::login_item`, which blocks, so it runs on a task
//! thread). An unbundled run cannot register a login item: the status reads `NotFound` and the
//! switch is disabled with the reason.

use rune::{JumpItem, JumpList, LoginItemStatus, Taskbar};

use crate::app::State;

/// The Dock menu entry's argument (handled in `deep_link.rs`).
pub const OPEN_WINDOW_LINK: &str = "battle-rune://action/open-window";

/// What Settings knows about the login item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Login {
    /// Not read yet.
    Unknown,
    Status(LoginItemStatus),
    Failed(String),
}

impl Login {
    pub fn text(&self) -> String {
        match self {
            Login::Unknown => "Checking…".into(),
            Login::Status(LoginItemStatus::Enabled) => "On".into(),
            Login::Status(LoginItemStatus::Disabled) => "Off".into(),
            Login::Status(LoginItemStatus::RequiresApproval) => {
                "Waiting for approval in System Settings".into()
            }
            Login::Status(LoginItemStatus::NotFound) => "Needs the installed app".into(),
            Login::Status(LoginItemStatus::Unsupported) => "Not available here".into(),
            Login::Failed(e) => e.clone(),
        }
    }

    pub fn is_on(&self) -> bool {
        matches!(self, Login::Status(LoginItemStatus::Enabled))
    }

    /// The switch works when the platform can register this app.
    pub fn can_toggle(&self) -> bool {
        matches!(
            self,
            Login::Status(
                LoginItemStatus::Enabled
                    | LoginItemStatus::Disabled
                    | LoginItemStatus::RequiresApproval
            )
        )
    }
}

impl State {
    /// The Dock badge: one per open child window, none at zero.
    pub fn dock_badge_wanted(&self) -> u32 {
        self.children.len() as u32
    }

    /// Per frame, from `poll`: puts the badge on the Dock icon when the number changed.
    pub fn sync_dock(&mut self) {
        let wanted = self.dock_badge_wanted();
        if wanted == self.dock_badge {
            return;
        }
        let Some(window) = &self.web.main else { return };
        self.dock_badge = wanted;
        window.set_taskbar(Taskbar::new().badge(wanted, format!("{wanted} windows open")));
    }

    /// The Dock menu: one task, "Open Window". Call on the UI thread, once the app is running.
    pub fn set_dock_menu() {
        rune::set_jump_list(JumpList::new().task(JumpItem::new("Open Window", OPEN_WINDOW_LINK)));
    }

    /// Reads whether the app launches at login (Settings), off the UI thread.
    pub fn read_login_status(&mut self) {
        let Some(handle) = self.handle.clone() else {
            self.login = Login::Status(rune::login_item_status());
            return;
        };
        let _ = rune::task::spawn("login-status", move || {
            let status = rune::login_item_status();
            handle.update(move |s, _| s.login = Login::Status(status));
        });
    }

    /// The "Launch at Login" switch: registers or removes the login item, off the UI thread.
    pub fn set_launch_at_login(&mut self, on: bool) {
        let apply = move || match rune::set_login_item(on) {
            Ok(status) => Login::Status(status),
            Err(e) => Login::Failed(e.to_string()),
        };
        let Some(handle) = self.handle.clone() else {
            self.login = apply();
            return;
        };
        let _ = rune::task::spawn("login-item", move || {
            let result = apply();
            handle.update(move |s, _| s.login = result);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_reads_as_a_sentence_and_only_a_registrable_app_can_toggle() {
        assert_eq!(Login::Status(LoginItemStatus::Enabled).text(), "On");
        assert_eq!(Login::Status(LoginItemStatus::Disabled).text(), "Off");
        assert!(Login::Status(LoginItemStatus::Enabled).is_on());
        assert!(Login::Status(LoginItemStatus::Disabled).can_toggle());
        assert!(!Login::Status(LoginItemStatus::NotFound).can_toggle());
        assert!(!Login::Unknown.can_toggle());
    }

    #[test]
    fn the_badge_counts_the_open_child_windows() {
        let mut s = State::new(std::sync::Arc::default(), None);
        assert_eq!(s.dock_badge_wanted(), 0);
        let mut tx = rune::Tx::default();
        s.open_child(&mut tx);
        s.open_child(&mut tx);
        assert_eq!(s.dock_badge_wanted(), 2);
    }
}
