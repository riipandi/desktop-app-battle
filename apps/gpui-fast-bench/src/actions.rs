//! Actions, key bindings (with `--keymap` overrides), the application menu and the handlers
//! that work from any window.

use std::collections::HashMap;
use std::path::Path;

use gpui::{
    App, BorrowAppContext as _, Global, KeyBinding, Menu, MenuItem, OsAction, Rgba, SystemMenuType,
    actions,
};

use crate::text_input;
use crate::theme::{Theme, ThemeChoice};
use crate::ui::MainView;

pub const APP_NAME: &str = "Battle GPUI Fast";
pub const DOCUMENTATION_URL: &str = "https://github.com/longbridge/gpui-fast";
/// The data and log folders of this run (`app_log::resolve`).
pub struct AppFolders(pub crate::app_log::AppPaths);

impl Global for AppFolders {}

pub const LIST_CONTEXT: &str = "RowList";
pub const CHILD_CONTEXT: &str = "Child";

actions!(
    bench,
    [
        OpenChild,
        LoadFromDb,
        FetchHttp,
        InsertRows,
        CloseWindow,
        Find,
        ToggleDarkMode,
        ShowFonts,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ToggleFullscreen,
        MinimizeWindow,
        ZoomWindow,
        BringAllToFront,
        About,
        CheckUpdates,
        Settings,
        OpenDocumentation,
        ShowLogFolder,
        HideApp,
        ToggleHideFromDock,
        HideOthers,
        ShowAll,
        Quit,
        Undo,
        Redo,
        Noop,
        SelectNext,
        SelectPrev,
        PageDown,
        PageUp,
        SelectFirst,
        SelectLast,
        OpenRow,
        CopyName,
        CopyJson,
        DeleteRow,
        CloseChild,
        FocusNext,
        FocusPrev,
        NavBack,
        NavForward,
        ThemeSystem,
        ThemeLight,
        ThemeDark,
        ThemeHighContrast,
        OpenEditor,
        ShowLayout,
        ShowImages,
        ShowCharts,
        ShowTerminal,
        ShowWebView,
        ImportFile,
        ExportFile,
        OpenFile,
        ToggleSidebar,
    ]
);

/// Mutable UI state read by every window; changing it refreshes all windows and the menus.
#[derive(Default)]
pub struct UiState {
    /// View > Theme.
    pub theme: ThemeChoice,
    /// Tokens of `--theme-file`, reloaded when the file changes; wins over `theme`.
    pub file_theme: Option<Theme>,
    /// The macOS accent color, when it could be read.
    pub accent: Option<Rgba>,
    /// System setting "Increase contrast".
    pub increase_contrast: bool,
    pub zoom_steps: i32,
    /// The routing sidebar is hidden (View > Hide Sidebar, `--sidebar=collapsed`).
    pub sidebar_collapsed: bool,
    /// Last actions, newest first (File > Recent).
    pub recent: Vec<String>,
    pub writing: bool,
    /// Settings > Export Folder: where the Export dialog starts (not kept between launches).
    pub export_dir: Option<std::path::PathBuf>,
    pub system_dark: bool,
    /// Tray-only mode: Accessory activation policy, no Dock icon, not in Cmd+Tab.
    pub hide_from_dock: bool,
    /// "Keep Running When Closed": closing the main window keeps the process (regular mode).
    pub keep_running: bool,
    /// The app was hidden from the tray or the hotkey (the tray label follows it).
    pub hidden: bool,
}

impl Global for UiState {}

impl UiState {
    pub fn zoom(&self) -> f32 {
        1.1f32.powi(self.zoom_steps.clamp(-4, 8))
    }

    /// Whether the effective theme is dark (the View > Toggle Dark Mode checkmark).
    pub fn is_dark(&self) -> bool {
        match (self.file_theme, self.theme) {
            (Some(theme), _) => theme.is_dark_theme(),
            (None, ThemeChoice::Dark | ThemeChoice::HighContrast) => true,
            (None, ThemeChoice::Light) => false,
            (None, ThemeChoice::System) => self.system_dark || self.increase_contrast,
        }
    }
}

/// `(name in --keymap files, default shortcut, key context, builder)`.
type Entry = (
    &'static str,
    &'static str,
    Option<&'static str>,
    fn(&str, Option<&str>, &App) -> KeyBinding,
);

macro_rules! entry {
    ($name:literal, $default:literal, $context:expr, $action:expr) => {
        ($name, $default, $context, |keys, context, cx| {
            binding(keys, Box::new($action), context, cx)
        })
    };
}

/// `KeyBinding::new` only takes `&'static str` in gpui-fast; `load` takes the user's text.
fn binding(
    keys: &str,
    action: Box<dyn gpui::Action>,
    context: Option<&str>,
    cx: &App,
) -> KeyBinding {
    let predicate = context.map(|context| {
        std::rc::Rc::new(gpui::KeyBindingContextPredicate::parse(context).expect("key context"))
    });
    KeyBinding::load(keys, action, predicate, false, None, cx).expect("valid keystrokes")
}

fn table() -> Vec<Entry> {
    vec![
        entry!("open_child", "cmd-n", None, OpenChild),
        entry!("open_editor", "cmd-e", None, OpenEditor),
        entry!("load_from_db", "cmd-o", None, LoadFromDb),
        entry!("fetch_http", "shift-cmd-o", None, FetchHttp),
        entry!("close_window", "cmd-w", None, CloseWindow),
        entry!("find", "cmd-f", None, Find),
        entry!("toggle_dark_mode", "cmd-k cmd-t", None, ToggleDarkMode),
        entry!("show_fonts", "", None, ShowFonts),
        entry!("show_layout", "", None, ShowLayout),
        entry!("show_images", "", None, ShowImages),
        entry!("show_charts", "", None, ShowCharts),
        entry!("show_terminal", "ctrl-`", None, ShowTerminal),
        entry!("show_web_view", "shift-cmd-w", None, ShowWebView),
        entry!("toggle_sidebar", "ctrl-cmd-s", None, ToggleSidebar),
        entry!("open_file", "alt-cmd-o", None, OpenFile),
        entry!("import", "", None, ImportFile),
        entry!("export", "", None, ExportFile),
        entry!("theme_system", "", None, ThemeSystem),
        entry!("theme_light", "", None, ThemeLight),
        entry!("theme_dark", "", None, ThemeDark),
        entry!("theme_high_contrast", "", None, ThemeHighContrast),
        entry!("hide_from_dock", "", None, ToggleHideFromDock),
        entry!("zoom_in", "cmd-=", None, ZoomIn),
        entry!("zoom_out", "cmd--", None, ZoomOut),
        entry!("zoom_reset", "cmd-0", None, ZoomReset),
        entry!("toggle_fullscreen", "ctrl-cmd-f", None, ToggleFullscreen),
        entry!("minimize", "cmd-m", None, MinimizeWindow),
        entry!("settings", "cmd-,", None, Settings),
        entry!("hide_app", "cmd-h", None, HideApp),
        entry!("hide_others", "alt-cmd-h", None, HideOthers),
        entry!("quit", "cmd-q", None, Quit),
        entry!("undo", "cmd-z", None, Undo),
        entry!("redo", "shift-cmd-z", None, Redo),
        entry!("nav_back", "cmd-[", None, NavBack),
        entry!("nav_forward", "cmd-]", None, NavForward),
        entry!("focus_next", "tab", None, FocusNext),
        entry!("focus_prev", "shift-tab", None, FocusPrev),
        entry!("select_next", "down", Some(LIST_CONTEXT), SelectNext),
        entry!("select_prev", "up", Some(LIST_CONTEXT), SelectPrev),
        entry!("page_down", "pagedown", Some(LIST_CONTEXT), PageDown),
        entry!("page_up", "pageup", Some(LIST_CONTEXT), PageUp),
        entry!("select_first", "home", Some(LIST_CONTEXT), SelectFirst),
        entry!("select_last", "end", Some(LIST_CONTEXT), SelectLast),
        entry!("open_row", "enter", Some(LIST_CONTEXT), OpenRow),
        entry!("copy_row", "cmd-c", Some(LIST_CONTEXT), text_input::Copy),
        entry!("close_child", "escape", Some(CHILD_CONTEXT), CloseChild),
    ]
}

/// Shortcut text for the current platform: `cmd` becomes `ctrl` outside macOS and the
/// full-screen shortcut is F11.
fn platform_keys(keys: &str) -> String {
    if cfg!(target_os = "macos") {
        keys.to_string()
    } else if keys == "ctrl-cmd-f" {
        "f11".to_string()
    } else if keys == "ctrl-cmd-s" {
        "ctrl-alt-s".to_string()
    } else {
        keys.replace("cmd", "ctrl")
    }
}

/// Loads `{"action_name": "shortcut"}`. An empty shortcut removes the default binding.
pub fn load_keymap(path: &Path) -> Result<HashMap<String, String>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// Binds the defaults and the text-input bindings, applying `overrides`. Menus read the same
/// keymap, so they show the overridden shortcuts without further work.
pub fn bind_keys(cx: &mut App, overrides: &HashMap<String, String>) {
    let known: Vec<&str> = table().iter().map(|entry| entry.0).collect();
    for name in overrides.keys() {
        if !known.contains(&name.as_str()) {
            log::warn!("keymap: unknown action '{name}'");
        }
    }
    cx.clear_key_bindings();
    cx.bind_keys(text_input::key_bindings());
    cx.bind_keys(crate::editor::key_bindings());
    cx.bind_keys(crate::terminal::key_bindings());
    let bindings: Vec<KeyBinding> = table()
        .into_iter()
        .filter_map(|(name, default, context, build)| {
            let keys = overrides.get(name).map_or(default, String::as_str);
            (!keys.is_empty()).then(|| build(&platform_keys(keys), context, cx))
        })
        .collect();
    cx.bind_keys(bindings);
}

fn menu_item(name: impl Into<gpui::SharedString>, action: impl gpui::Action) -> MenuItem {
    MenuItem::action(name, action)
}

/// A File > Recent entry (a label `note_recent` stored): choosing it runs the action again.
fn recent_item(label: &str) -> MenuItem {
    let name = label.to_string();
    match label {
        "New Window" => menu_item(name, OpenChild),
        "Open Editor" => menu_item(name, OpenEditor),
        "Open File" => menu_item(name, OpenFile),
        "Import" => menu_item(name, ImportFile),
        "Export" => menu_item(name, ExportFile),
        "Load from DB" => menu_item(name, LoadFromDb),
        "Fetch from HTTP" => menu_item(name, FetchHttp),
        "Check for Updates" => menu_item(name, CheckUpdates),
        _ => menu_item(name, Noop).disabled(true),
    }
}

/// Builds the menu bar. The dark-mode and theme state are native checkmarks; the menu is rebuilt
/// whenever the state changes.
pub fn menus(state: &UiState) -> Vec<Menu> {
    let mut app_menu = vec![
        menu_item(format!("About {APP_NAME}"), About),
        menu_item("Check for Updates\u{2026}", CheckUpdates),
        MenuItem::separator(),
        menu_item("Settings\u{2026}", Settings),
        MenuItem::separator(),
        MenuItem::os_submenu("Services", SystemMenuType::Services),
        MenuItem::separator(),
        menu_item(format!("Hide {APP_NAME}"), HideApp),
        menu_item("Hide Others", HideOthers),
        menu_item("Show All", ShowAll),
        MenuItem::separator(),
        menu_item(format!("Quit {APP_NAME}"), Quit),
    ];
    let mut file = vec![
        menu_item("New Window", OpenChild),
        menu_item("Open Editor", OpenEditor),
        menu_item("Open File\u{2026}", OpenFile),
        menu_item("Load from DB", LoadFromDb),
        menu_item("Fetch from HTTP", FetchHttp),
        // Disabled while a write runs; the global handler below keeps it enabled otherwise,
        // whichever element has the focus.
        menu_item("Insert 10k", InsertRows).disabled(state.writing),
        menu_item("Import\u{2026}", ImportFile),
        menu_item("Export\u{2026}", ExportFile),
        MenuItem::separator(),
        MenuItem::submenu(Menu {
            name: "Recent".into(),
            disabled: false,
            items: if state.recent.is_empty() {
                vec![menu_item("(none)", Noop).disabled(true)]
            } else {
                state
                    .recent
                    .iter()
                    .map(|label| recent_item(label))
                    .collect()
            },
        }),
        MenuItem::separator(),
        menu_item("Close Window", CloseWindow),
    ];
    let mut help = vec![
        menu_item("Documentation", OpenDocumentation),
        menu_item("Show Log Folder", ShowLogFolder),
    ];
    if !cfg!(target_os = "macos") {
        file.push(MenuItem::separator());
        file.push(menu_item("Settings\u{2026}", Settings));
        file.push(menu_item("Exit", Quit));
        help.push(MenuItem::separator());
        help.push(menu_item(format!("About {APP_NAME}"), About));
        help.push(menu_item("Check for Updates\u{2026}", CheckUpdates));
        app_menu.clear();
    }
    // Native checkmarks (gpui-fast `MenuItem::checked`). A theme file leaves all four unchecked.
    let theme_items = ThemeChoice::ALL
        .into_iter()
        .map(|choice| {
            let checked = state.file_theme.is_none() && state.theme == choice;
            let label = choice.label();
            match choice {
                ThemeChoice::System => menu_item(label, ThemeSystem),
                ThemeChoice::Light => menu_item(label, ThemeLight),
                ThemeChoice::Dark => menu_item(label, ThemeDark),
                ThemeChoice::HighContrast => menu_item(label, ThemeHighContrast),
            }
            .checked(checked)
        })
        .collect();
    let dark_item = menu_item("Toggle Dark Mode", ToggleDarkMode).checked(state.is_dark());
    let dock_item = menu_item("Hide from Dock", ToggleHideFromDock).checked(state.hide_from_dock);
    let mut menus = Vec::new();
    if cfg!(target_os = "macos") {
        menus.push(Menu {
            name: APP_NAME.into(),
            disabled: false,
            items: app_menu,
        });
    }
    menus.extend([
        Menu {
            name: "File".into(),
            disabled: false,
            items: file,
        },
        Menu {
            name: "Edit".into(),
            disabled: false,
            items: vec![
                MenuItem::os_action("Undo", Undo, OsAction::Undo),
                MenuItem::os_action("Redo", Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", text_input::Cut, OsAction::Cut),
                MenuItem::os_action("Copy", text_input::Copy, OsAction::Copy),
                MenuItem::os_action("Paste", text_input::Paste, OsAction::Paste),
                MenuItem::os_action("Select All", text_input::SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                menu_item("Find", Find),
            ],
        },
        Menu {
            name: "View".into(),
            disabled: false,
            items: vec![
                menu_item(
                    if state.sidebar_collapsed {
                        "Show Sidebar"
                    } else {
                        "Hide Sidebar"
                    },
                    ToggleSidebar,
                ),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    name: "Theme".into(),
                    disabled: false,
                    items: theme_items,
                }),
                dark_item,
                dock_item,
                menu_item("Show Fonts Window", ShowFonts),
                menu_item("Layout Demo", ShowLayout),
                menu_item("Images", ShowImages),
                menu_item("Charts", ShowCharts),
                menu_item("Terminal", ShowTerminal),
                menu_item("Web View", ShowWebView),
                MenuItem::separator(),
                menu_item("Zoom In", ZoomIn),
                menu_item("Zoom Out", ZoomOut),
                menu_item("Actual Size", ZoomReset),
            ]
            .into_iter()
            .chain(fullscreen_menu_items())
            .collect(),
        },
        // GPUI marks the menu named "Window" as NSApp's windows menu (window list).
        Menu {
            name: "Window".into(),
            disabled: false,
            items: vec![
                menu_item("Minimize", MinimizeWindow),
                menu_item("Zoom", ZoomWindow),
                MenuItem::separator(),
                menu_item("Bring All to Front", BringAllToFront),
            ],
        },
        Menu {
            name: "Help".into(),
            disabled: false,
            items: help,
        },
    ]);
    menus
}

/// Rebuilds the menu bar from the current state.
pub fn apply_menus(cx: &mut App) {
    let menus = menus(cx.global::<UiState>());
    cx.set_menus(menus);
    crate::platform::refresh_windows_menu();
}

/// Records a user-visible action in File > Recent and refreshes the menus.
pub fn note_recent(cx: &mut App, label: &str) {
    cx.update_global::<UiState, _>(|state, _| {
        state.recent.retain(|entry| entry != label);
        state.recent.insert(0, label.to_string());
        state.recent.truncate(3);
    });
    apply_menus(cx);
}

/// Registers the handlers that must work whatever window has focus.
pub fn register_global_handlers(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| crate::ui::quit_app(cx));
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &OpenDocumentation, cx| cx.open_url(DOCUMENTATION_URL));
    cx.on_action(|_: &ShowLogFolder, cx| {
        if let Some(folders) = cx.try_global::<AppFolders>() {
            // `open <dir>` shows the folder in Finder (xdg-open elsewhere).
            let opener = if cfg!(target_os = "macos") {
                "open"
            } else {
                "xdg-open"
            };
            if let Err(error) = std::process::Command::new(opener)
                .arg(&folders.0.logs)
                .spawn()
            {
                log::error!("cannot open the log folder: {error}");
            }
        }
    });
    cx.on_action(|_: &BringAllToFront, _| crate::platform::bring_all_to_front());
    cx.on_action(|_: &Noop, _| {});

    cx.on_action(|_: &ToggleDarkMode, cx| {
        let dark = cx.global::<UiState>().is_dark();
        set_theme(
            cx,
            if dark {
                ThemeChoice::Light
            } else {
                ThemeChoice::Dark
            },
        );
    });
    cx.on_action(|_: &ThemeSystem, cx| set_theme(cx, ThemeChoice::System));
    cx.on_action(|_: &ThemeLight, cx| set_theme(cx, ThemeChoice::Light));
    cx.on_action(|_: &ThemeDark, cx| set_theme(cx, ThemeChoice::Dark));
    cx.on_action(|_: &ThemeHighContrast, cx| set_theme(cx, ThemeChoice::HighContrast));
    cx.on_action(|_: &ToggleHideFromDock, cx| toggle_hide_from_dock(cx));
    cx.on_action(|_: &ZoomIn, cx| change_zoom(cx, |steps| steps + 1));
    cx.on_action(|_: &ZoomOut, cx| change_zoom(cx, |steps| steps - 1));
    cx.on_action(|_: &ZoomReset, cx| change_zoom(cx, |_| 0));

    cx.on_action(|_: &FocusNext, cx| on_active(cx, |window, cx| window.focus_next(cx)));
    cx.on_action(|_: &FocusPrev, cx| on_active(cx, |window, cx| window.focus_prev(cx)));
    cx.on_action(|_: &CloseWindow, cx| on_active(cx, |window, _| window.remove_window()));
    cx.on_action(|_: &MinimizeWindow, cx| on_active(cx, |window, _| window.minimize_window()));
    cx.on_action(|_: &ZoomWindow, cx| on_active(cx, |window, _| window.zoom_window()));
    cx.on_action(|_: &ToggleFullscreen, cx| on_active(cx, |window, _| window.toggle_fullscreen()));

    cx.on_action(move |_: &OpenChild, cx| {
        on_main(cx, |view, _, cx| {
            view.open_child(cx);
        });
        note_recent(cx, "New Window");
    });
    // Opt+click (or Opt+menu key) opens the standard macOS panel, a plain click the custom one.
    cx.on_action(move |_: &About, cx| {
        if crate::platform::option_key_down() {
            crate::platform::show_about_panel();
        } else {
            on_main(cx, |view, _, cx| view.open_about(cx));
        }
    });
    cx.on_action(move |_: &OpenEditor, cx| {
        on_main(cx, |view, _, cx| {
            view.open_editor_window(crate::editor::Kind::Plain, cx)
        });
        note_recent(cx, "Open Editor");
    });
    cx.on_action(move |_: &ShowLayout, cx| {
        on_main(cx, |view, _, cx| view.open_layout_window(false, cx));
    });
    cx.on_action(move |_: &ToggleSidebar, cx| {
        on_main(cx, |view, _, cx| view.toggle_sidebar(cx));
    });
    cx.on_action(move |_: &OpenFile, cx| {
        on_main(cx, |view, window, cx| view.choose_file(window, cx));
        note_recent(cx, "Open File");
    });
    cx.on_action(move |_: &ImportFile, cx| {
        on_main(cx, |view, window, cx| view.choose_import(window, cx));
        note_recent(cx, "Import");
    });
    cx.on_action(move |_: &ExportFile, cx| {
        on_main(cx, |view, window, cx| view.choose_export(window, cx));
        note_recent(cx, "Export");
    });
    cx.on_action(move |_: &ShowImages, cx| {
        on_main(cx, |view, _, cx| view.open_images_window(cx));
    });
    cx.on_action(move |_: &ShowWebView, cx| {
        on_main(cx, |view, _, cx| view.open_webview_window(cx));
    });
    cx.on_action(move |_: &ShowTerminal, cx| {
        on_main(cx, |view, _, cx| view.open_terminal_window(None, cx));
    });
    cx.on_action(move |_: &ShowCharts, cx| {
        on_main(cx, |view, _, cx| view.open_charts_window(cx));
    });
    cx.on_action(move |_: &ShowFonts, cx| {
        on_main(cx, |view, _, cx| view.open_fonts(cx));
    });
    cx.on_action(move |_: &LoadFromDb, cx| {
        on_main(cx, |view, window, cx| view.start_load(window, cx));
        note_recent(cx, "Load from DB");
    });
    cx.on_action(move |_: &InsertRows, cx| {
        if !cx.global::<UiState>().writing {
            on_main(cx, |view, window, cx| view.start_insert(window, cx));
        }
    });
    cx.on_action(move |_: &FetchHttp, cx| {
        on_main(cx, |view, window, cx| {
            view.start_http_fetch(None, window, cx)
        });
        note_recent(cx, "Fetch from HTTP");
    });
    cx.on_action(move |_: &CheckUpdates, cx| {
        on_main(cx, |view, window, cx| view.start_update_check(window, cx));
        note_recent(cx, "Check for Updates");
    });
    cx.on_action(move |_: &Settings, cx| {
        on_main(cx, |view, window, cx| {
            view.navigate(crate::router::Route::Settings, window, cx)
        });
    });
    cx.on_action(move |_: &NavBack, cx| {
        on_main(cx, |view, window, cx| view.go_back(window, cx));
    });
    cx.on_action(move |_: &NavForward, cx| {
        on_main(cx, |view, window, cx| view.go_forward(window, cx));
    });
    cx.on_action(move |_: &Find, cx| {
        cx.activate(true);
        on_main(cx, |view, window, cx| {
            // The search box filters the Home list, so Find shows Home first.
            view.navigate(crate::router::Route::Home, window, cx);
            window.activate_window();
            let handle = view.search.read(cx).focus_handle_ref().clone();
            window.focus(&handle, cx);
        });
    });
}

/// Runs `f` on the main view after the current update has finished. Menu items and key
/// bindings dispatch their action from inside an update of the active window, and
/// `WindowHandle::update` on that same window cannot nest (it returns an error, so the action
/// would silently do nothing while the main window has focus).
/// On macOS AppKit adds its own "Enter Full Screen" to the View menu, so the app adds none
/// (the spec asks for exactly one); elsewhere the app provides it.
fn fullscreen_menu_items() -> Vec<MenuItem> {
    if cfg!(target_os = "macos") {
        Vec::new()
    } else {
        vec![
            MenuItem::separator(),
            menu_item("Enter Full Screen", ToggleFullscreen),
        ]
    }
}

/// Runs `f` on the window with the keyboard focus once the current event is done: an action that reached a global
/// handler through a window is still inside that window's update, where updating it again fails.
fn on_active(cx: &mut App, f: impl FnOnce(&mut gpui::Window, &mut App) + 'static) {
    cx.defer(move |cx| {
        // `App::active_window` is AppKit's main window, which a frameless child window never is.
        let focused = cx.windows().into_iter().find(|handle| {
            handle
                .update(cx, |_, window, _| window.is_window_active())
                .unwrap_or(false)
        });
        if let Some(window) = focused.or_else(|| cx.active_window()) {
            window.update(cx, |_, window, cx| f(window, cx)).ok();
        }
    });
}

fn on_main(
    cx: &mut App,
    f: impl FnOnce(&mut MainView, &mut gpui::Window, &mut gpui::Context<MainView>) + 'static,
) {
    cx.defer(move |cx| {
        crate::ui::main_handle(cx).update(cx, f).ok();
    });
}

/// Switches between a regular app and a tray-only app (no Dock icon, not in Cmd+Tab), then
/// refreshes the View menu and the tray checkbox so both show the new state.
pub fn toggle_hide_from_dock(cx: &mut App) {
    let hide = !cx.global::<UiState>().hide_from_dock;
    set_hide_from_dock(cx, hide);
}

/// Tray-only means "no Dock icon and no menu bar while no window is open": the policy is
/// Accessory only when Hide from Dock is on and no window is open.
pub fn wants_accessory(hide_from_dock: bool, open_windows: usize) -> bool {
    hide_from_dock && open_windows == 0
}

/// Applies `wants_accessory` to AppKit and logs a switch with its reason. `open_windows` is the
/// number of windows that are open once the event that called this is done.
pub fn sync_activation_policy(cx: &mut App, open_windows: usize, reason: &str) {
    let hide = cx
        .try_global::<UiState>()
        .is_some_and(|state| state.hide_from_dock);
    let accessory = wants_accessory(hide, open_windows);
    if crate::platform::is_hidden_from_dock() == accessory {
        return;
    }
    crate::platform::set_hide_from_dock(cx, accessory);
    if crate::platform::is_hidden_from_dock() != accessory
        && cfg!(target_os = "macos")
        && !cfg!(test)
    {
        log::warn!("the activation policy did not change");
    }
    log::info!(
        "activation policy: {} ({reason})",
        if accessory { "accessory" } else { "regular" }
    );
    // Read back from AppKit so scripts can see what the system accepted.
    crate::platform::announce_activation_policy();
    if !accessory {
        // AppKit shows the menu bar of the active app only.
        cx.activate(true);
    }
}

pub fn set_hide_from_dock(cx: &mut App, hide: bool) {
    log::info!("hide from dock: {hide}");
    cx.update_global::<UiState, _>(|state, _| state.hide_from_dock = hide);
    // Switching on with a window open stays Regular until the last window closes.
    let open = cx.windows().len();
    sync_activation_policy(cx, open, "hide from dock changed");
    apply_menus(cx);
    if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
        tray.set_hide_from_dock(hide);
    }
}

/// Switches "Keep Running When Closed" (tray menu or Settings): saves it to `settings.json`,
/// updates the tray checkbox and redraws the windows so Settings shows the new state.
pub fn set_keep_running(cx: &mut App, on: bool) {
    log::info!("keep running when closed: {on}");
    cx.update_global::<UiState, _>(|state, _| state.keep_running = on);
    if let Some(folders) = cx.try_global::<AppFolders>() {
        let file = crate::settings::path(&folders.0.data);
        if let Err(error) = crate::settings::write_keep_running(&file, on) {
            log::error!("settings {}: {error}", file.display());
        }
    }
    if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
        tray.set_keep_running(on);
    }
    cx.refresh_windows();
}

pub fn toggle_keep_running(cx: &mut App) {
    let on = !cx.global::<UiState>().keep_running;
    set_keep_running(cx, on);
}

fn change_zoom(cx: &mut App, change: impl FnOnce(i32) -> i32) {
    let steps = change(cx.global::<UiState>().zoom_steps);
    set_zoom(cx, steps);
}

/// Sets the text size (steps of 10 %, clamped) and redraws every window.
pub fn set_zoom(cx: &mut App, steps: i32) {
    cx.update_global::<UiState, _>(|state, _| state.zoom_steps = steps.clamp(-4, 8));
    cx.refresh_windows();
}

/// Picks a theme from View > Theme: drops a loaded theme file, refreshes the menus (the check
/// marks) and redraws every window, so they all switch together.
pub fn set_theme(cx: &mut App, choice: ThemeChoice) {
    cx.update_global::<UiState, _>(|state, _| {
        state.theme = choice;
        state.file_theme = None;
    });
    apply_menus(cx);
    cx.refresh_windows();
}

/// Re-reads the macOS accent color and the "Increase contrast" setting (there is no change
/// notification without blocks, so this runs at launch, on appearance changes and when a
/// window becomes active) and redraws when either changed.
pub fn refresh_system_settings(cx: &mut App) {
    let accent = crate::platform::system_accent();
    let contrast = crate::platform::increase_contrast();
    let changed = cx.update_global::<UiState, _>(|state, _| {
        let changed = state.accent != accent || state.increase_contrast != contrast;
        state.accent = accent;
        state.increase_contrast = contrast;
        changed
    });
    if changed {
        apply_menus(cx);
        cx.refresh_windows();
    }
}

/// Keeps `UiState::system_dark` in sync with the window appearance. The `bool` result says
/// whether the effective theme may have changed.
pub fn sync_system_appearance(cx: &mut App, dark: bool) {
    let changed = cx.update_global::<UiState, _>(|state, _| {
        let changed = state.system_dark != dark;
        state.system_dark = dark;
        changed
    });
    if changed {
        apply_menus(cx);
    }
}
