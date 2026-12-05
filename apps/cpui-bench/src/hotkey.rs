//! Global hotkey Ctrl+Opt+Cmd+; (semicolon) (works while the app is in the background) through the
//! `global-hotkey` crate; cpui has no global shortcut API (roadmap item).

use std::sync::mpsc::Sender;

use cpui::Waker;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::cmd::Cmd;

pub struct Hotkey {
    _manager: GlobalHotKeyManager,
}

impl Hotkey {
    /// Registers the hotkey. Main thread, event loop running (macOS).
    pub fn register(commands: Sender<Cmd>, waker: Waker) -> Result<Hotkey, String> {
        let manager = GlobalHotKeyManager::new().map_err(|error| error.to_string())?;
        let hotkey = HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::META),
            Code::Semicolon,
        );
        let id = hotkey.id();
        manager
            .register(hotkey)
            .map_err(|error| error.to_string())?;
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.id == id && event.state == HotKeyState::Pressed {
                let _ = commands.send(Cmd::ToggleMain);
                waker.wake();
            }
        }));
        log::info!("global hotkey registered: Ctrl+Opt+Cmd+;");
        Ok(Hotkey { _manager: manager })
    }
}
