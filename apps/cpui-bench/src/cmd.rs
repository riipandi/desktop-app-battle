//! Commands: one list of things the user can ask for, reachable from buttons, the native menu,
//! the tray, keyboard shortcuts (cpui actions) and the global hotkey.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use cpui::{Keymap, Waker};
use tray_icon::menu::MenuEvent;

use crate::theme::ThemeChoice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Show,
    Hide,
    /// Global hotkey: show the main window when hidden, hide it when shown.
    ToggleMain,
    OpenChild,
    CheckUpdate,
    /// "Install and Relaunch" after a verified update was found.
    InstallUpdate,
    Quit,
    /// The app menu's Quit (Cmd+Q): tray-only mode closes the windows and keeps running.
    QuitApp,
    /// Help > Show Log Folder.
    ShowLogs,
    /// A left click on the tray icon itself.
    IconClicked,
    Settings,
    LoadDb,
    FetchHttp,
    FetchMany,
    InsertRows,
    Find,
    ToggleDark,
    ShowFonts,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Docs,
    /// Open the custom About window.
    About,
    /// Open the standard macOS About panel (Opt+click on the About item).
    AboutPanel,
    /// "Hide from Dock": switch between a regular app and a tray-only (accessory) app.
    ToggleDock,
    /// The "Keep Running When Closed" checkbox (tray menu).
    ToggleKeepRunning,
    /// The n-th entry of the File > Recent submenu.
    Recent(usize),
    /// A View > Theme radio item.
    Theme(ThemeChoice),
    /// File > Open Editor.
    OpenEditor,
    /// View > Layout Demo.
    ShowLayout,
    /// View > Images.
    ShowImages,
    /// View > Charts.
    ShowCharts,
    /// View > Terminal (Ctrl+Backquote).
    ShowTerminal,
    /// View > Web View (Cmd+Shift+W).
    ShowWebView,
    /// File > Open File…: choose a CSV or Markdown file for the Files page.
    OpenFile,
    /// File > Export: save the loaded rows as JSON (save dialog).
    Export,
    /// File > Import: read rows from a JSON file (open dialog).
    Import,
    /// File > Close Window (Cmd+W): the window with the keyboard focus.
    CloseWindow,
    /// View > Hide Sidebar / Show Sidebar, the titlebar button, and Ctrl+Cmd+S.
    ToggleSidebar,
}

impl Cmd {
    pub fn from_id(id: &str) -> Option<Cmd> {
        Some(match id {
            "show" => Cmd::Show,
            "hide" => Cmd::Hide,
            "toggle" => Cmd::ToggleMain,
            "child" => Cmd::OpenChild,
            "update" => Cmd::CheckUpdate,
            "quit" => Cmd::Quit,
            "logs" => Cmd::ShowLogs,
            "app_quit" => Cmd::QuitApp,
            "settings" => Cmd::Settings,
            "close" => Cmd::CloseWindow,
            "load" => Cmd::LoadDb,
            "fetch" => Cmd::FetchHttp,
            "fetch_many" => Cmd::FetchMany,
            "insert" => Cmd::InsertRows,
            "find" => Cmd::Find,
            "dark" => Cmd::ToggleDark,
            "fonts" => Cmd::ShowFonts,
            "zoom_in" => Cmd::ZoomIn,
            "zoom_out" => Cmd::ZoomOut,
            "zoom_reset" => Cmd::ZoomReset,
            "docs" => Cmd::Docs,
            "hide_dock" => Cmd::ToggleDock,
            "keep_running" => Cmd::ToggleKeepRunning,
            "about" => Cmd::About,
            "editor" => Cmd::OpenEditor,
            "layout" => Cmd::ShowLayout,
            "images" => Cmd::ShowImages,
            "charts" => Cmd::ShowCharts,
            "terminal" => Cmd::ShowTerminal,
            "webview" => Cmd::ShowWebView,
            "open_file" => Cmd::OpenFile,
            "export" => Cmd::Export,
            "import" => Cmd::Import,
            "sidebar" => Cmd::ToggleSidebar,
            other if ThemeChoice::from_id(other).is_some() => {
                Cmd::Theme(ThemeChoice::from_id(other)?)
            }
            other => Cmd::Recent(other.strip_prefix("recent")?.parse().ok()?),
        })
    }
}

// Keyboard actions. Each can be rebound with `--keymap=<file.json>`; the ones that also have a
// menu item show the effective key there.
cpui::actions! {
    /// Actions with a key binding.
    pub enum Command {
        ListUp = "list_up",
        ListDown = "list_down",
        ListPageUp = "list_page_up",
        ListPageDown = "list_page_down",
        ListHome = "list_home",
        ListEnd = "list_end",
        OpenRow = "open_row",
        CopyRow = "copy_row",
        CloseChild = "close_child",
        /// Close the focused window (the About window; the menu item does it elsewhere).
        CloseWindow = "close_window",
        NewChild = "new_child",
        LoadDb = "load_db",
        FetchHttp = "fetch_http",
        Settings = "settings",
        Find = "find",
        ZoomIn = "zoom_in",
        ZoomOut = "zoom_out",
        ZoomReset = "zoom_reset",
        /// First half of the chord `mod-k mod-t`.
        ChordPrefix = "chord_prefix",
        /// Second half of the chord; only enabled while the prefix is pending.
        ChordDark = "chord_dark",
        Docs = "docs",
        OpenEditor = "open_editor",
        /// Choose a file for the Files page (`mod-alt-o`).
        OpenFile = "open_file",
        /// Show the Terminal window (`ctrl-`` `).
        OpenTerminal = "open_terminal",
        /// Show the Web View window (`mod-shift-w`).
        OpenWebView = "open_web_view",
        /// Back in the route history (`mod-[`).
        GoBack = "go_back",
        /// Forward in the route history (`mod-]`).
        GoForward = "go_forward",
        /// Show or hide the routing sidebar (`mod-ctrl-s`).
        ToggleSidebar = "toggle_sidebar",
    }
}

/// The built-in bindings.
pub fn default_keymap() -> Keymap {
    Keymap::new()
        .bind("up", Command::ListUp)
        .bind("down", Command::ListDown)
        .bind("pageup", Command::ListPageUp)
        .bind("pagedown", Command::ListPageDown)
        .bind("home", Command::ListHome)
        .bind("end", Command::ListEnd)
        .bind("enter", Command::OpenRow)
        .bind("mod-c", Command::CopyRow)
        .bind("escape", Command::CloseChild)
        .bind("mod-w", Command::CloseWindow)
        .bind("mod-n", Command::NewChild)
        .bind("mod-o", Command::LoadDb)
        .bind("mod-shift-o", Command::FetchHttp)
        .bind("mod-,", Command::Settings)
        .bind("mod-f", Command::Find)
        .bind("mod-e", Command::OpenEditor)
        .bind("mod-alt-o", Command::OpenFile)
        .bind("ctrl-`", Command::OpenTerminal)
        .bind("mod-shift-w", Command::OpenWebView)
        .bind("mod-=", Command::ZoomIn)
        .bind("mod--", Command::ZoomOut)
        .bind("mod-0", Command::ZoomReset)
        .bind("mod-k", Command::ChordPrefix)
        .bind("mod-t", Command::ChordDark)
        .bind("mod-[", Command::GoBack)
        .bind("mod-]", Command::GoForward)
        .bind("mod-ctrl-s", Command::ToggleSidebar)
}

/// Converts `{"action": "shortcut"}` (or `{"action": ["a", "b"]}`) into the line format of
/// `Keymap::with_overrides` and applies it on top of the defaults. Returns the keymap and the
/// problems found, as text.
pub fn keymap_from_json(json: &str) -> Result<(Keymap, Vec<String>), String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let object = value
        .as_object()
        .ok_or("the keymap must be a JSON object")?;
    let mut text = String::new();
    for (action, keys) in object {
        let keys = match keys {
            serde_json::Value::String(key) => key.clone(),
            serde_json::Value::Array(keys) => keys
                .iter()
                .filter_map(|key| key.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            _ => {
                return Err(format!(
                    "`{action}` must map to a string or an array of strings"
                ));
            }
        };
        text.push_str(&format!("{action} = {keys}\n"));
    }
    let (keymap, problems) = default_keymap().with_overrides::<Command>(&text);
    Ok((keymap, problems.iter().map(|p| format!("{p:?}")).collect()))
}

/// The first key of `action` as a `muda` accelerator string such as `CmdOrCtrl+Shift+O`.
pub fn accelerator(keymap: &Keymap, action: Command) -> Option<String> {
    let spec = keymap.to_text::<Command>().lines().find_map(|line| {
        let (name, keys) = line.split_once('=')?;
        (name.trim() == cpui::Action::name(action)).then(|| keys.trim().to_string())
    })?;
    let first = spec.split(',').next()?.trim();
    if first.is_empty() {
        return None;
    }
    // "mod-shift-o" -> "CmdOrCtrl+Shift+O"; a trailing "--" or "-=" keeps the key character.
    let (mods, key) = match first.strip_suffix("--") {
        Some(mods) => (mods.trim_end_matches('-'), "-"),
        None => first.rsplit_once('-').unwrap_or(("", first)),
    };
    let mut parts: Vec<String> = mods
        .split('-')
        .filter(|part| !part.is_empty())
        .map(|part| match part {
            "mod" => "CmdOrCtrl".to_string(),
            "cmd" => "Cmd".to_string(),
            "ctrl" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => "Shift".to_string(),
            other => other.to_string(),
        })
        .collect();
    parts.push(match key {
        "up" => "ArrowUp".into(),
        "down" => "ArrowDown".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        "enter" => "Enter".into(),
        "escape" => "Escape".into(),
        "`" => "Backquote".into(),
        single if single.chars().count() == 1 => single.to_uppercase(),
        other => other.to_string(),
    });
    Some(parts.join("+"))
}

/// Installs the process-wide menu event handler (shared by the tray menu and the native menu
/// bar, since `muda` keeps one handler) and returns both ends of the command channel.
pub fn install(waker: Waker) -> (Sender<Cmd>, Receiver<Cmd>) {
    let (commands, receiver) = channel();
    let sender = commands.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if let Some(command) = Cmd::from_id(event.id.0.as_str()) {
            // Opt+click on "About" opens the standard panel instead of the custom window. The
            // handler runs inside the menu action, so the modifier is still held.
            let command = if command == Cmd::About && crate::platform::option_key_down() {
                Cmd::AboutPanel
            } else {
                command
            };
            let _ = sender.send(command);
            waker.wake();
        }
    })));
    (commands, receiver)
}
