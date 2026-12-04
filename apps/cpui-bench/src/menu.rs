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
        AboutMetadata, CheckMenuItem, IsMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem,
        Submenu,
    };

    use super::MenuState;
    use crate::cmd::{Command, accelerator};

    pub struct AppMenu {
        menu: Menu,
        insert: MenuItem,
        dark: CheckMenuItem,
        hide_dock: CheckMenuItem,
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
            let name = "cpui-bench";
            let about = PredefinedMenuItem::about(
                None,
                Some(AboutMetadata {
                    name: Some(name.into()),
                    version: Some(env!("CARGO_PKG_VERSION").into()),
                    copyright: Some("desktop-app-battle".into()),
                    ..AboutMetadata::default()
                }),
            );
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
                    &PredefinedMenuItem::hide(None),
                    &PredefinedMenuItem::hide_others(None),
                    &PredefinedMenuItem::show_all(None),
                    &separator(),
                    &PredefinedMenuItem::quit(None),
                ],
            )?;

            let new_child = item("child", "Open child", keymap, Some(Command::NewChild));
            let load = item("load", "Load from DB", keymap, Some(Command::LoadDb));
            let fetch = item("fetch", "Fetch from HTTP", keymap, Some(Command::FetchHttp));
            let insert = item("insert", "Insert 10k rows", keymap, None);
            let recent = [0, 1, 2]
                .map(|n| MenuItem::with_id(MenuId::new(format!("recent{n}")), "-", false, None));
            let recent_menu = submenu("Recent", &[&recent[0], &recent[1], &recent[2]])?;
            let file = submenu(
                "File",
                &[
                    &new_child,
                    &load,
                    &fetch,
                    &insert,
                    &recent_menu,
                    &separator(),
                    &PredefinedMenuItem::close_window(None),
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

            let dark = CheckMenuItem::with_id(MenuId::new("dark"), "Dark Mode", true, false, None);
            let fonts = item("fonts", "Show Fonts Window", keymap, None);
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
            let view = submenu(
                "View",
                &[
                    &dark,
                    &fonts,
                    &hide_dock,
                    &separator(),
                    &zoom_in,
                    &zoom_out,
                    &zoom_reset,
                    &separator(),
                    &PredefinedMenuItem::fullscreen(None),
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
            let help = submenu("Help", &[&docs])?;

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
                recent,
                shown: std::cell::RefCell::new(MenuState::default()),
            })
        }

        /// Dynamic state: enabled, checked and relabelled items.
        pub fn sync(&self, state: &MenuState) {
            if *self.shown.borrow() == *state {
                return;
            }
            self.insert.set_enabled(state.insert_enabled);
            self.dark.set_checked(state.dark);
            self.hide_dock.set_checked(state.dock_hidden);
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
