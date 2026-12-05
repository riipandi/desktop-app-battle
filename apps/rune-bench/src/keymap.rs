//! Key bindings. One table (`action -> shortcut text`) feeds the native menu accelerators and the
//! in-app key handlers, and `--keymap=<file.json>` (`{"action": "shortcut"}`) overrides it at
//! startup, so a menu always shows the shortcut that is really bound.
//!
//! Shortcuts are Rune strings: `mod` is Cmd on macOS and Ctrl elsewhere, `alt` is Option.
//! A chord (sequence) is several shortcuts separated by spaces, for example `mod+k mod+t`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use rune::Keybind;

/// Action name, default shortcut ("" = unbound).
pub const DEFAULTS: &[(&str, &str)] = &[
    // Native menu accelerators.
    ("settings", "mod+,"),
    ("check_updates", ""),
    ("open_child", "mod+n"),
    ("open_editor", "mod+e"),
    ("open_file", "alt+mod+o"),
    ("export", ""),
    ("import", ""),
    ("load", "mod+o"),
    ("fetch", "mod+shift+o"),
    ("close_window", "mod+w"),
    ("find", "mod+f"),
    ("toggle_dark", ""),
    ("show_fonts", ""),
    ("show_layout", ""),
    ("toggle_sidebar", "ctrl+mod+s"),
    ("show_images", ""),
    ("show_charts", ""),
    ("show_terminal", "ctrl+`"),
    ("show_web", "shift+mod+w"),
    ("zoom_in", "mod+="),
    ("zoom_out", "mod+-"),
    ("zoom_reset", "mod+0"),
    #[cfg(target_os = "macos")]
    ("fullscreen", "ctrl+mod+f"),
    #[cfg(not(target_os = "macos"))]
    ("fullscreen", "f11"),
    // In-app key handlers (not in a menu).
    ("list_up", "up"),
    ("list_down", "down"),
    ("list_page_up", "pageup"),
    ("list_page_down", "pagedown"),
    ("list_home", "home"),
    ("list_end", "end"),
    ("open_row", "enter"),
    ("copy_row", "mod+c"),
    ("nav_back", "mod+["),
    ("nav_forward", "mod+]"),
    ("close_child", "escape"),
    ("dark_chord", "mod+k mod+t"),
    // Global (system-wide) hotkey.
    ("global_hotkey", "ctrl+alt+super+semicolon"),
];

#[derive(Debug, Default)]
pub struct Keymap {
    overrides: HashMap<String, String>,
}

static KEYMAP: OnceLock<Keymap> = OnceLock::new();

impl Keymap {
    /// Reads `{"action": "shortcut"}`. Unknown actions and unparsable shortcuts are errors, so a
    /// typo does not silently keep the default.
    pub fn from_file(path: &Path) -> Result<Keymap, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let map: HashMap<String, String> =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for (action, shortcut) in &map {
            if !DEFAULTS.iter().any(|(a, _)| a == action) {
                return Err(format!("keymap: unknown action '{action}'"));
            }
            if !shortcut.is_empty() {
                check(shortcut).map_err(|e| format!("keymap: {action}: {e}"))?;
            }
        }
        Ok(Keymap { overrides: map })
    }

    pub fn spec(&self, action: &str) -> String {
        self.overrides.get(action).cloned().unwrap_or_else(|| {
            DEFAULTS
                .iter()
                .find(|(a, _)| *a == action)
                .map(|(_, s)| s.to_string())
                .unwrap_or_default()
        })
    }
}

fn check(spec: &str) -> Result<(), String> {
    for step in spec.split_whitespace() {
        // In-app bindings parse as `Keybind` (where a comma separates alternatives, so "mod+,"
        // is not valid), menu accelerators as `Shortcut`; either is accepted.
        if step.parse::<Keybind>().is_err() {
            step.parse::<rune::Shortcut>().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn install(map: Keymap) {
    let _ = KEYMAP.set(map);
}

pub fn spec(action: &str) -> String {
    match KEYMAP.get() {
        Some(map) => map.spec(action),
        None => Keymap::default().spec(action),
    }
}

/// The in-app binding for `action` (first step of a chord): None when unbound.
pub fn keybind(action: &str) -> Option<Keybind> {
    step(action, 0)
}

/// Step `n` of a (possibly multi-step) binding.
pub fn step(action: &str, n: usize) -> Option<Keybind> {
    spec(action).split_whitespace().nth(n)?.parse().ok()
}

/// The menu accelerator of `action`, None when unbound or not expressible as a menu shortcut.
pub fn shortcut(action: &str) -> Option<rune::Shortcut> {
    let spec = spec(action);
    let first = spec.split_whitespace().next()?;
    first.parse().ok()
}
