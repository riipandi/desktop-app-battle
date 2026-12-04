//! Secure storage: Settings keeps a dummy API token in the macOS Keychain and reads it back. Rune
//! has no secret store, so this is `security-framework` (the generic-password calls); Windows
//! Credential Manager and the Linux Secret Service are not wired. The calls block (the Keychain can
//! ask the person for access), so they run on a task thread.

use crate::app::State;

pub const SERVICE: &str = "dev.battle.rune";
pub const ACCOUNT: &str = "api-token";
/// What "Save Token" stores: not a real credential.
pub const DUMMY_TOKEN: &str = "battle-rune-dummy-token-7f3a9c21";

/// Where the secret lives. The Keychain in the app, a map in tests.
pub trait Store {
    fn set(&self, token: &str) -> Result<(), String>;
    fn get(&self) -> Result<Option<String>, String>;
    fn delete(&self) -> Result<(), String>;
}

/// The login keychain, under `service` and `account`.
pub struct Keychain {
    pub service: String,
}

impl Keychain {
    pub fn app() -> Keychain {
        Keychain {
            service: SERVICE.into(),
        }
    }
}

/// errSecItemNotFound.
#[cfg(target_os = "macos")]
const NOT_FOUND: i32 = -25300;

#[cfg(target_os = "macos")]
impl Store for Keychain {
    fn set(&self, token: &str) -> Result<(), String> {
        security_framework::passwords::set_generic_password(
            &self.service,
            ACCOUNT,
            token.as_bytes(),
        )
        .map_err(|e| e.to_string())
    }

    fn get(&self) -> Result<Option<String>, String> {
        match security_framework::passwords::get_generic_password(&self.service, ACCOUNT) {
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(e) if e.code() == NOT_FOUND => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn delete(&self) -> Result<(), String> {
        match security_framework::passwords::delete_generic_password(&self.service, ACCOUNT) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == NOT_FOUND => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl Store for Keychain {
    fn set(&self, _: &str) -> Result<(), String> {
        Err("Secure storage is only wired up on macOS.".into())
    }
    fn get(&self) -> Result<Option<String>, String> {
        Err("Secure storage is only wired up on macOS.".into())
    }
    fn delete(&self) -> Result<(), String> {
        Err("Secure storage is only wired up on macOS.".into())
    }
}

/// The store a `State` starts with: the Keychain, and in tests a map in memory, so no test reads or
/// writes the real one.
pub fn default_store() -> Box<dyn Store> {
    #[cfg(test)]
    return Box::<tests::Memory>::default();
    #[cfg(not(test))]
    Box::new(Keychain::app())
}

/// What Settings shows about the token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Secret {
    /// Not read yet.
    Unknown,
    /// Nothing stored.
    Empty,
    /// Read back from the store: the token, never shown in full.
    Stored(String),
    Failed(String),
}

impl Secret {
    /// `Stored in the Keychain (••••9c21)`: the last four characters only.
    pub fn text(&self) -> String {
        match self {
            Secret::Unknown => "Checking…".into(),
            Secret::Empty => "Not stored".into(),
            Secret::Stored(t) => {
                let tail: String = t
                    .chars()
                    .rev()
                    .take(4)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                format!("Stored in the Keychain (\u{2022}\u{2022}\u{2022}\u{2022}{tail})")
            }
            Secret::Failed(e) => e.clone(),
        }
    }
}

enum Op {
    Read,
    Save,
    Remove,
}

/// Runs `op` against `store`; a save reads the token back to show it was stored.
fn run(store: &dyn Store, op: Op) -> Secret {
    let result = match op {
        Op::Read => store.get(),
        Op::Save => store.set(DUMMY_TOKEN).and_then(|()| store.get()),
        Op::Remove => store.delete().map(|()| None),
    };
    match result {
        Ok(Some(token)) => Secret::Stored(token),
        Ok(None) => Secret::Empty,
        Err(e) => Secret::Failed(e),
    }
}

impl State {
    fn secret_op(&mut self, op: Op) {
        let Some(handle) = self.handle.clone() else {
            self.secret = run(&*self.secret_store, op);
            return;
        };
        let _ = rune::task::spawn("secret", move || {
            let result = run(&Keychain::app(), op);
            handle.update(move |s, _| s.secret = result);
        });
    }

    /// Reads the token for Settings.
    pub fn read_secret(&mut self) {
        self.secret_op(Op::Read);
    }

    /// "Save Token": stores the dummy token and reads it back.
    pub fn save_secret(&mut self) {
        self.secret_op(Op::Save);
    }

    /// "Remove Token".
    pub fn remove_secret(&mut self) {
        self.secret_op(Op::Remove);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A secret store in memory (the headless tests never touch the real Keychain).
    #[derive(Default)]
    pub struct Memory(pub RefCell<Option<String>>);

    impl Store for Memory {
        fn set(&self, token: &str) -> Result<(), String> {
            *self.0.borrow_mut() = Some(token.into());
            Ok(())
        }
        fn get(&self) -> Result<Option<String>, String> {
            Ok(self.0.borrow().clone())
        }
        fn delete(&self) -> Result<(), String> {
            *self.0.borrow_mut() = None;
            Ok(())
        }
    }

    #[test]
    fn the_token_is_masked_to_its_last_four_characters() {
        let shown = Secret::Stored(DUMMY_TOKEN.into()).text();
        assert!(shown.ends_with("9c21)"), "{shown}");
        assert!(!shown.contains("dummy"), "{shown}");
        assert_eq!(Secret::Empty.text(), "Not stored");
    }

    #[test]
    fn save_reads_the_token_back_and_remove_clears_it() {
        let store = Memory::default();
        assert_eq!(run(&store, Op::Read), Secret::Empty);
        assert_eq!(run(&store, Op::Save), Secret::Stored(DUMMY_TOKEN.into()));
        assert_eq!(run(&store, Op::Read), Secret::Stored(DUMMY_TOKEN.into()));
        assert_eq!(run(&store, Op::Remove), Secret::Empty);
        assert_eq!(run(&store, Op::Remove), Secret::Empty, "idempotent");
    }

    #[test]
    #[ignore = "writes to the login keychain; run with --ignored on a Mac you can answer prompts on"]
    fn the_real_keychain_round_trips_a_token() {
        let store = Keychain {
            service: "dev.battle.rune.test".into(),
        };
        let _ = store.delete();
        assert_eq!(store.get().unwrap(), None);
        store.set("round-trip").unwrap();
        assert_eq!(store.get().unwrap().as_deref(), Some("round-trip"));
        store.delete().unwrap();
        assert_eq!(store.get().unwrap(), None);
    }
}
