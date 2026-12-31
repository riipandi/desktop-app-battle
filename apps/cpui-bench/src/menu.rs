//! Native application menu bar through `muda` (the crate behind `tray-icon`; cpui has no
//! native menu API, only an in-window `Ui::menu_bar`). macOS only: on Windows and Linux `muda`
//! needs a window handle (`init_for_hwnd` / a GTK window) that cpui does not expose.

#[cfg(not(target_os = "macos"))]
use cpui::Keymap;

/// What the menu shows besides its fixed structure.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuState {
    pub insert_enabled: bool,
    pub dark: bool,
    pub dock_hidden: bool,
    /// The routing sidebar is shown: the View item says "Hide Sidebar", else "Show Sidebar".
    pub sidebar_open: bool,
    /// The checked View > Theme item; none while a `--theme-file` theme is active.
    pub theme: Option<crate::theme::ThemeChoice>,
    pub recent: Vec<String>,
}

#[cfg(target_os = "macos")]
pub use mac::AppMenu;

#[cfg(not(target_os = "macos"))]
pub struct AppMenu;

#[cfg(not(target_os = "macos"))]
impl AppMenu {
    pub fn install(_keymap: &Keymap) -> Result<AppMenu, String> {
        Err("the native menu bar is only wired up on macOS".into())
    }
    pub fn sync(&self, _state: &MenuState) {}
}

#[cfg(target_os = "macos")]
mod mac {
    use cpui::Keymap;
    use tray_icon::menu::accelerator::Accelerator;
    use tray_icon::menu::{
        CheckMenuItem, IsMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu,
    };

    use super::MenuState;
    use crate::cmd::{Command, accelerator};
    use crate::theme::ThemeChoice;

    pub struct AppMenu {
        menu: Menu,
        insert: MenuItem,
        dark: CheckMenuItem,
        hide_dock: CheckMenuItem,
        sidebar: MenuItem,
        themes: Vec<(ThemeChoice, CheckMenuItem)>,
        recent: [MenuItem; 3],
        shown: std::cell::RefCell<MenuState>,
    }

    fn item(id: &str, text: &str, keymap: &Keymap, action: Option<Command>) -> MenuItem {
        let accel = action
            .and_then(|action| accelerator(keymap, action))
            .and_then(|text| text.parse::<Accelerator>().ok());
        MenuItem::with_id(MenuId::new(id), text, true, accel)
    }

    fn submenu(title: &str, items: &[&dyn IsMenuItem]) -> Result<Submenu, String> {
        Submenu::with_items(title, true, items).map_err(|error| error.to_string())
    }

    impl AppMenu {
        /// Builds the menu and makes it the application menu. Main thread, event loop running.
        pub fn install(keymap: &Keymap) -> Result<AppMenu, String> {
            let name = crate::about::APP_NAME;
            // Opens the custom About window; Opt+click opens the standard panel (see `cmd`).
            let about = item("about", &format!("About {name}"), keymap, None);
            let check = item("update", "Check for Updates\u{2026}", keymap, None);
            let settings = item(
                "settings",
                "Settings\u{2026}",
                keymap,
                Some(Command::Settings),
            );
            let separator = PredefinedMenuItem::separator;
            let app_menu = submenu(
                name,
                &[
                    &about,
                    &separator(),
                    &check,
                    &separator(),
                    &settings,
                    &separator(),
                    &PredefinedMenuItem::services(None),
                    &separator(),
                    &PredefinedMenuItem::hide(Some(&format!("Hide {name}"))),
                    &PredefinedMenuItem::hide_others(None),
                    &PredefinedMenuItem::show_all(None),
                    &separator(),
                    // Not the predefined item: it calls `terminate:`, which cannot be intercepted.
                    &MenuItem::with_id(
                        MenuId::new("app_quit"),
                        format!("Quit {name}"),
                        true,
                        "cmd+q".parse::<Accelerator>().ok(),
                    ),
                ],
            )?;

            let new_child = item("child", "New Window", keymap, Some(Command::NewChild));
            let load = item("load", "Load from DB", keymap, Some(Command::LoadDb));
            let fetch = item("fetch", "Fetch from HTTP", keymap, Some(Command::FetchHttp));
            let insert = item("insert", "Insert 10k", keymap, None);
            let editor = item("editor", "Open Editor", keymap, Some(Command::OpenEditor));
            let open_file = item(
                "open_file",
                "Open File\u{2026}",
                keymap,
                Some(Command::OpenFile),
            );
            let export = item("export", "Export\u{2026}", keymap, None);
            let import = item("import", "Import\u{2026}", keymap, None);
            // Not the predefined item: `performClose:` only closes windows with a native close
            // button, and the child windows have none.
            let close = item("close", "Close Window", keymap, Some(Command::CloseWindow));
            let recent = [0, 1, 2]
                .map(|n| MenuItem::with_id(MenuId::new(format!("recent{n}")), "-", false, None));
            let recent_menu = submenu("Recent", &[&recent[0], &recent[1], &recent[2]])?;
            let file = submenu(
                "File",
                &[
                    &new_child,
                    &editor,
                    &open_file,
                    &load,
                    &fetch,
                    &insert,
                    &import,
                    &export,
                    &separator(),
                    &recent_menu,
                    &separator(),
                    &close,
                ],
            )?;

            let find = item("find", "Find", keymap, Some(Command::Find));
            let edit = submenu(
                "Edit",
                &[
                    &PredefinedMenuItem::undo(None),
                    &PredefinedMenuItem::redo(None),
                    &separator(),
                    &PredefinedMenuItem::cut(None),
                    &PredefinedMenuItem::copy(None),
                    &PredefinedMenuItem::paste(None),
                    &PredefinedMenuItem::select_all(None),
                    &separator(),
                    &find,
                ],
            )?;

            let dark =
                CheckMenuItem::with_id(MenuId::new("dark"), "Toggle Dark Mode", true, false, None);
            let fonts = item("fonts", "Show Fonts Window", keymap, None);
            let layout = item("layout", "Layout Demo", keymap, None);
            let images = item("images", "Images", keymap, None);
            let charts = item("charts", "Charts", keymap, None);
            let webview = item("webview", "Web View", keymap, Some(Command::OpenWebView));
            let terminal = item("terminal", "Terminal", keymap, Some(Command::OpenTerminal));
            let sidebar = item(
                "sidebar",
                "Hide Sidebar",
                keymap,
                Some(Command::ToggleSidebar),
            );
            let hide_dock = CheckMenuItem::with_id(
                MenuId::new("hide_dock"),
                "Hide from Dock",
                true,
                false,
                None,
            );
            let zoom_in = item("zoom_in", "Zoom In", keymap, Some(Command::ZoomIn));
            let zoom_out = item("zoom_out", "Zoom Out", keymap, Some(Command::ZoomOut));
            let zoom_reset = item(
                "zoom_reset",
                "Actual Size",
                keymap,
                Some(Command::ZoomReset),
            );
            // Radio items: `muda` has no radio kind, so `sync` keeps exactly one checked.
            let themes: Vec<(ThemeChoice, CheckMenuItem)> = ThemeChoice::ALL
                .into_iter()
                .map(|choice| {
                    let item = CheckMenuItem::with_id(
                        MenuId::new(choice.id()),
                        choice.label(),
                        true,
                        false,
                        None,
                    );
                    (choice, item)
                })
                .collect();
            let theme_items: Vec<&dyn IsMenuItem> = themes
                .iter()
                .map(|(_, item)| item as &dyn IsMenuItem)
                .collect();
            let theme_menu = submenu("Theme", &theme_items)?;
            let view = submenu(
                "View",
                &[
                    &theme_menu,
                    &sidebar,
                    &dark,
                    &fonts,
                    &layout,
                    &images,
                    &charts,
                    &terminal,
                    &webview,
                    &hide_dock,
                    &separator(),
                    &zoom_in,
                    &zoom_out,
                    &zoom_reset,
                    &separator(),
                    &PredefinedMenuItem::fullscreen(Some("Enter Full Screen")),
                ],
            )?;

            let window = submenu(
                "Window",
                &[
                    &PredefinedMenuItem::minimize(None),
                    &PredefinedMenuItem::maximize(Some("Zoom")),
                    &separator(),
                    &PredefinedMenuItem::bring_all_to_front(None),
                ],
            )?;
            let docs = item("docs", "Documentation", keymap, Some(Command::Docs));
            let logs = item("logs", "Show Log Folder", keymap, None);
            let help = submenu("Help", &[&docs, &logs])?;

            let menu = Menu::new();
            menu.append_items(&[&app_menu, &file, &edit, &view, &window, &help])
                .map_err(|error| error.to_string())?;
            menu.init_for_nsapp();
            window.set_as_windows_menu_for_nsapp();
            help.set_as_help_menu_for_nsapp();
            Ok(AppMenu {
                menu,
                insert,
                dark,
                hide_dock,
                sidebar,
                themes,
                recent,
                shown: std::cell::RefCell::new(MenuState::default()),
            })
        }

        /// Dynamic state: enabled, checked and relabelled items.
        pub fn sync(&self, state: &MenuState) {
            // A click toggles a check item by itself, so the radio state is pushed every time.
            for (choice, item) in &self.themes {
                item.set_checked(state.theme == Some(*choice));
            }
            if *self.shown.borrow() == *state {
                return;
            }
            self.insert.set_enabled(state.insert_enabled);
            self.dark.set_checked(state.dark);
            self.hide_dock.set_checked(state.dock_hidden);
            self.sidebar.set_text(if state.sidebar_open {
                "Hide Sidebar"
            } else {
                "Show Sidebar"
            });
            for (n, entry) in self.recent.iter().enumerate() {
                match state.recent.get(n) {
                    Some(label) => {
                        entry.set_text(label);
                        entry.set_enabled(true);
                    }
                    None => {
                        entry.set_text("-");
                        entry.set_enabled(false);
                    }
                }
            }
            *self.shown.borrow_mut() = state.clone();
            let _ = &self.menu;
        }
    }
}
