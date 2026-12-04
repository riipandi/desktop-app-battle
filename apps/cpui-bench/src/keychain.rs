//! Secure storage: Settings keeps a dummy API token in the macOS Keychain and reads it back, with
//! `security-framework` (cpui has no secret storage). The calls run on a worker thread: reading an
//! item written by an older build of an ad-hoc signed binary makes the system ask the user for
//! permission, which blocks the calling thread until answered.

use std::sync::mpsc::{Receiver, Sender, channel};

use cpui::Waker;
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

/// The Keychain item: service and account.
pub const SERVICE: &str = "dev.battle.cpui";
pub const ACCOUNT: &str = "api-token";
/// errSecItemNotFound.
const NOT_FOUND: i32 = -25300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Save,
    Read,
    Delete,
}

/// What an action found out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Saved,
    Read(Option<String>),
    Deleted,
    Failed(String),
}

fn failure(error: security_framework::base::Error) -> Outcome {
    Outcome::Failed(format!("{} (code {})", error, error.code()))
}

/// Runs one action on `service`'s item.
pub fn run(service: &str, action: Action, secret: &str) -> Outcome {
    match action {
        Action::Save => match set_generic_password(service, ACCOUNT, secret.as_bytes()) {
            Ok(()) => Outcome::Saved,
            Err(error) => failure(error),
        },
        Action::Read => match get_generic_password(service, ACCOUNT) {
            Ok(bytes) => Outcome::Read(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(error) if error.code() == NOT_FOUND => Outcome::Read(None),
            Err(error) => failure(error),
        },
        Action::Delete => match delete_generic_password(service, ACCOUNT) {
            Ok(()) => Outcome::Deleted,
            Err(error) if error.code() == NOT_FOUND => Outcome::Deleted,
            Err(error) => failure(error),
        },
    }
}

/// The token Settings stores: dummy, different on each save.
pub fn dummy_token() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("battle-dummy-token-{seconds}")
}

/// The Settings section's state: the last result, and what is running.
pub struct TokenState {
    service: String,
    tx: Sender<(Action, Outcome)>,
    rx: Receiver<(Action, Outcome)>,
    /// The token the app saved in this run, to compare a read with.
    pub saved: Option<String>,
    pub busy: bool,
    pub status: String,
}

impl TokenState {
    pub fn new(service: &str) -> TokenState {
        let (tx, rx) = channel();
        TokenState {
            service: service.to_string(),
            tx,
            rx,
            saved: None,
            busy: false,
            status: "Nothing was saved in this run.".into(),
        }
    }

    pub fn start(&mut self, action: Action, waker: Option<Waker>) {
        if self.busy {
            return;
        }
        self.busy = true;
        let secret = match action {
            Action::Save => {
                let token = dummy_token();
                self.saved = Some(token.clone());
                token
            }
            _ => String::new(),
        };
        let (service, tx) = (self.service.clone(), self.tx.clone());
        let spawned = std::thread::Builder::new()
            .name("keychain".into())
            .spawn(move || {
                let _ = tx.send((action, run(&service, action, &secret)));
                if let Some(waker) = waker {
                    waker.wake();
                }
            });
        if let Err(error) = spawned {
            self.busy = false;
            self.status = format!("Could not start the Keychain call: {error}");
        }
    }

    /// Takes the result of a finished action.
    pub fn drain(&mut self) {
        while let Ok((action, outcome)) = self.rx.try_recv() {
            self.busy = false;
            self.status = match (action, outcome) {
                (_, Outcome::Failed(error)) => format!("The Keychain said: {error}"),
                (_, Outcome::Saved) => "Saved to the Keychain.".into(),
                (_, Outcome::Deleted) => {
                    self.saved = None;
                    "Removed from the Keychain.".into()
                }
                (_, Outcome::Read(None)) => "The Keychain holds no token.".into(),
                (_, Outcome::Read(Some(token))) => match &self.saved {
                    Some(saved) if *saved == token => {
                        format!("Read back: {token}. It matches what was saved.")
                    }
                    _ => format!("Read back: {token}. Saved by an earlier run."),
                },
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_saved_read_back_replaced_and_deleted() {
        let service = format!("dev.battle.cpui.test.{}", std::process::id());
        assert_eq!(run(&service, Action::Read, ""), Outcome::Read(None));
        assert_eq!(run(&service, Action::Save, "first"), Outcome::Saved);
        assert_eq!(
            run(&service, Action::Read, ""),
            Outcome::Read(Some("first".into()))
        );
        // Saving again replaces the item instead of failing as a duplicate.
        assert_eq!(run(&service, Action::Save, "second"), Outcome::Saved);
        assert_eq!(
            run(&service, Action::Read, ""),
            Outcome::Read(Some("second".into()))
        );
        assert_eq!(run(&service, Action::Delete, ""), Outcome::Deleted);
        assert_eq!(run(&service, Action::Read, ""), Outcome::Read(None));
        // Deleting what is not there is fine.
        assert_eq!(run(&service, Action::Delete, ""), Outcome::Deleted);
    }

    #[test]
    fn the_state_compares_a_read_with_what_the_run_saved() {
        let service = format!("dev.battle.cpui.test-state.{}", std::process::id());
        let mut state = TokenState::new(&service);
        state.start(Action::Save, None);
        while state.busy {
            std::thread::sleep(std::time::Duration::from_millis(5));
            state.drain();
        }
        assert_eq!(state.status, "Saved to the Keychain.");
        state.start(Action::Read, None);
        while state.busy {
            std::thread::sleep(std::time::Duration::from_millis(5));
            state.drain();
        }
        assert!(
            state.status.contains("matches what was saved"),
            "{}",
            state.status
        );
        state.start(Action::Delete, None);
        while state.busy {
            std::thread::sleep(std::time::Duration::from_millis(5));
            state.drain();
        }
        assert_eq!(state.status, "Removed from the Keychain.");
        assert!(state.saved.is_none());
    }
}
