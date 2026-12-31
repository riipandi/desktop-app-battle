//! GPUI benchmark app. See docs/test-app.md for the behavior shared by all apps and
//! docs/research/gpui.md ("Bench app implementation") for the measurement definitions.

mod about;
mod actions;
mod app_log;
mod bench;
mod buffer;
mod charts;
mod crash;
mod db;
mod editor;
mod filedata;
mod files;
mod fonts;
mod format;
mod grid;
mod highlight;
mod images;
mod integration;
mod launch_events;
mod layout_demo;
mod markdown;
mod motion;
mod net;
mod notify;
mod ops;
mod platform;
mod router;
mod routes;
mod scatter_view;
mod scenario;
mod scrollbar;
mod settings;
mod sidebar;
mod swipe;
mod term;
mod term_input;
mod terminal;
mod text_input;
mod theme;
mod theme_file;
mod transfer;
mod tray;
mod ui;
mod webview;
mod workload;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::time::Instant;

use gpui::{App, AppContext as _, BorrowAppContext as _, WindowHandle};

use crate::bench::{ms, since_process_start_ms};
use crate::fonts::Fonts;
use crate::net::Fetcher;
use crate::router::Route;
use crate::scenario::{FirstFrame, Scenario};
use crate::theme::ThemeChoice;
use crate::tray::TrayCommand;
use crate::ui::{Endpoints, Shared, frame_presented, open_main_window};

const DEFAULT_HTTP_BASE: &str = "http://127.0.0.1:8787";
const USAGE: &str = "usage: gpui-bench [--exit-after-first-frame] \
[--scenario=<idle|scroll|multiwindow|db-load|db-search|db-write|table-sort|table-resize|http-load|http-concurrent|http-slow|update-check|update-install|tray-anim|routes|panic-bg|images|sidebar-toggle|csv-load|csv-sort|md-load|md-scroll|file-watch|chart-stream|chart-interact|term-flood|term-echo|term-resize|webview>] \
[--duration=<seconds>] [--db=<path>] [--http-base=<url>] [--http-client=ureq|native] \
[--update-url=<url>] [--update-pubkey=<base64>] [--no-embedded-fonts] [--native-titlebar] [--tray-only] [--keep-running] [--route=<path>] [--sidebar=collapsed|expanded] [--fixtures=<dir>] [--keymap=<file.json>] [--state=<editor|webview|terminal|charts|files-csv|files-md|layout|images|main|main-native|children|fonts|menu-app|menu-file|tray|context|about>] [--theme=system|light|dark|high-contrast] [--theme-file=<file.json>]";

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClientKind {
    Ureq,
    Native,
}

struct Cli {
    exit_after_first_frame: bool,
    scenario: Option<Scenario>,
    duration_seconds: Option<f64>,
    db: Option<PathBuf>,
    http_base: String,
    client: ClientKind,
    update_url: Option<String>,
    update_pubkey: Option<String>,
    embedded_fonts: bool,
    native_titlebar: bool,
    tray_only: bool,
    keep_running: bool,
    keymap: Option<PathBuf>,
    route: Route,
    sidebar_collapsed: bool,
    fixtures: Option<PathBuf>,
    state: Option<String>,
    theme: Option<ThemeChoice>,
    theme_file: Option<PathBuf>,
    /// A `battle-gpui://` link given on the command line (what the system passes a second launch).
    open_url: Option<String>,
}

fn parse_cli() -> Result<Cli, String> {
    let mut cli = Cli {
        exit_after_first_frame: false,
        scenario: None,
        duration_seconds: None,
        db: None,
        http_base: DEFAULT_HTTP_BASE.to_string(),
        client: ClientKind::Ureq,
        update_url: None,
        update_pubkey: None,
        embedded_fonts: true,
        native_titlebar: false,
        tray_only: false,
        keep_running: false,
        keymap: None,
        route: Route::Home,
        sidebar_collapsed: false,
        fixtures: None,
        state: None,
        theme: None,
        theme_file: None,
        open_url: None,
    };
    for argument in std::env::args().skip(1) {
        match argument.split_once('=') {
            None if argument == "--exit-after-first-frame" => cli.exit_after_first_frame = true,
            None if argument == "--no-embedded-fonts" => cli.embedded_fonts = false,
            None if argument == "--native-titlebar" => cli.native_titlebar = true,
            None if argument == "--tray-only" => cli.tray_only = true,
            None if argument == "--keep-running" => cli.keep_running = true,
            None if argument.starts_with("battle-gpui://") => cli.open_url = Some(argument.clone()),
            Some(("--scenario", name)) => {
                cli.scenario = Some(
                    Scenario::parse(name).ok_or_else(|| format!("unknown scenario '{name}'"))?,
                )
            }
            Some(("--duration", value)) => {
                cli.duration_seconds = Some(
                    value
                        .parse::<f64>()
                        .ok()
                        .filter(|seconds| *seconds > 0.0)
                        .ok_or_else(|| format!("invalid --duration '{value}'"))?,
                )
            }
            Some(("--db", path)) => cli.db = Some(PathBuf::from(path)),
            Some(("--http-base", base)) => cli.http_base = base.trim_end_matches('/').to_string(),
            Some(("--http-client", "ureq")) => cli.client = ClientKind::Ureq,
            Some(("--http-client", "native")) => cli.client = ClientKind::Native,
            Some(("--update-url", url)) => cli.update_url = Some(url.to_string()),
            Some(("--update-pubkey", key)) => cli.update_pubkey = Some(key.to_string()),
            Some(("--keymap", path)) => cli.keymap = Some(PathBuf::from(path)),
            Some(("--fixtures", dir)) => cli.fixtures = Some(PathBuf::from(dir)),
            Some(("--sidebar", "collapsed")) => cli.sidebar_collapsed = true,
            Some(("--sidebar", "expanded")) => cli.sidebar_collapsed = false,
            Some(("--route", path)) => {
                cli.route = Route::parse(path).ok_or_else(|| format!("unknown route '{path}'"))?
            }
            Some(("--state", name)) if scenario::STATES.contains(&name) => {
                cli.state = Some(name.to_string())
            }
            Some(("--theme", name)) => {
                cli.theme = Some(
                    ThemeChoice::parse(name).ok_or_else(|| format!("unknown theme '{name}'"))?,
                )
            }
            Some(("--theme-file", path)) => cli.theme_file = Some(PathBuf::from(path)),
            _ => return Err(format!("unknown argument '{argument}'")),
        }
    }
    if cli.state.as_deref() == Some("main-native") {
        cli.native_titlebar = true;
    }
    if let Some(scenario) = cli.scenario
        && scenario.needs_db()
        && cli.db.is_none()
    {
        return Err(format!("--scenario={} needs --db=<path>", scenario.name()));
    }
    Ok(cli)
}

enum Startup {
    Interactive,
    ExitAfterFirstFrame,
    Scenario(Scenario, f64),
    State(String),
}

fn main() {
    let entry = Instant::now();
    let cli = match parse_cli() {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("gpui-bench: {message}\n{USAGE}");
            std::process::exit(2);
        }
    };
    println!("PID={}", std::process::id());
    crash::install_hook();
    // GPUI has no folder API and installs no logger: both come from app_log.
    let folders = app_log::resolve("dev.battle.gpui", None);
    match app_log::init(&folders, "gpui-bench", "gpui_bench") {
        Ok(path) => log::info!(
            "gpui-bench {} (gpui =0.3.0) pid={} args={:?} data={} logs={} file={}",
            env!("CARGO_PKG_VERSION"),
            std::process::id(),
            std::env::args().skip(1).collect::<Vec<_>>(),
            folders.data.display(),
            folders.logs.display(),
            path.display()
        ),
        Err(error) => eprintln!("gpui-bench: logging is off: {error}"),
    }
    editor::set_data_dir(folders.data.clone());
    let mut cli = cli;
    // Without --db, an interactive run or a screenshot state opens the installed database.
    // Scenarios and the first-frame run keep exactly the paths they were given.
    let installed = folders.data.join("battle.db");
    if cli.db.is_none()
        && cli.scenario.is_none()
        && !cli.exit_after_first_frame
        && installed.is_file()
    {
        cli.db = Some(installed);
    }

    if cli.scenario == Some(Scenario::UpdateInstall) {
        // No window: the flow replaces this bundle and relaunches it (net::run_update_install).
        let url = cli
            .update_url
            .clone()
            .unwrap_or_else(|| format!("{}/update/latest.json", cli.http_base));
        let pubkey = cli
            .update_pubkey
            .clone()
            .unwrap_or_else(|| net::UPDATE_PUBKEY.trim().to_string());
        std::process::exit(net::run_update_install(&url, &pubkey));
    }
    let startup = match (cli.scenario, cli.exit_after_first_frame, cli.state.clone()) {
        (Some(scenario), _, _) => Startup::Scenario(
            scenario,
            cli.duration_seconds
                .unwrap_or_else(|| scenario.default_duration()),
        ),
        (None, true, _) => Startup::ExitAfterFirstFrame,
        (None, false, Some(state)) => Startup::State(state),
        (None, false, None) => Startup::Interactive,
    };
    // Single instance and deep links only for a normal launch: scenarios and screenshots must
    // not find, or talk to, a running app.
    let (message_tx, message_rx) = async_channel::unbounded::<String>();
    if matches!(startup, Startup::Interactive) {
        let first = cli.open_url.clone().unwrap_or_else(|| "focus".into());
        match integration::claim_instance(&integration::socket_path(), &first) {
            Ok(integration::Instance::Secondary) => {
                // The system may have started this copy for a link or a file: pass it on.
                for item in launch_events::take() {
                    if let Err(error) =
                        integration::claim_instance(&integration::socket_path(), &item.url)
                    {
                        log::warn!("cannot pass on {}: {error}", item.url);
                    }
                }
                println!("ALREADY_RUNNING: told the running instance");
                return;
            }
            Ok(integration::Instance::Primary(listener)) => {
                integration::listen(listener, message_tx.clone());
                if let Some(url) = cli.open_url.clone() {
                    message_tx.try_send(url).ok();
                }
            }
            Err(error) => log::warn!("single instance is off: {error}"),
        }
    }
    let app = gpui_platform::application();
    let url_tx = message_tx.clone();
    // macOS hands URLs of the registered scheme (a bundle's Info.plist) to the running app.
    app.on_open_urls(move |urls| {
        for url in urls {
            url_tx.try_send(url).ok();
        }
    });
    // A click on the Dock icon with no window open (Keep Running When Closed) opens main again.
    app.on_reopen(|cx| {
        log::info!("reopen (Dock icon click)");
        if !cx.has_global::<ui::MainWindow>() {
            return;
        }
        ui::ensure_main(cx, |main, cx| {
            cx.activate(true);
            main.update(cx, |_, window, _| window.activate_window())
                .ok();
        });
    });
    app.run(move |cx: &mut App| {
        #[cfg(feature = "hotpatch")]
        install_hotpatch(cx);
        launch(cx, cli, startup, entry, message_rx, folders)
    });
}

fn launch(
    cx: &mut App,
    cli: Cli,
    startup: Startup,
    entry: Instant,
    messages: async_channel::Receiver<String>,
    folders: app_log::AppPaths,
) {
    let fonts = if cli.embedded_fonts {
        match fonts::load_embedded(cx) {
            Ok(_) => Fonts::embedded(),
            Err(error) => {
                log::error!("embedded fonts failed to load: {error:#}; using system fonts");
                Fonts::system()
            }
        }
    } else {
        Fonts::system()
    };
    cx.set_global(fonts);
    cx.set_global(actions::AppFolders(folders));
    let file_theme = cli.theme_file.as_ref().map(|path| {
        theme_file::load_file(path).unwrap_or_else(|error| {
            eprintln!("gpui-bench: theme file {}: {error}", path.display());
            std::process::exit(2);
        })
    });
    cx.set_global(actions::UiState {
        theme: cli.theme.unwrap_or_default(),
        file_theme,
        hide_from_dock: cli.tray_only,
        // The flag turns it on for this run; otherwise the saved setting decides.
        keep_running: cli.keep_running
            || settings::read_keep_running(&settings::path(
                &cx.global::<actions::AppFolders>().0.data,
            )),
        sidebar_collapsed: cli.sidebar_collapsed,
        ..Default::default()
    });
    if let Some(dir) = cli.fixtures.clone() {
        editor::set_fixtures_dir(dir);
    }
    let overrides = match &cli.keymap {
        Some(path) => actions::load_keymap(path).unwrap_or_else(|error| {
            log::warn!("keymap {}: {error}", path.display());
            Default::default()
        }),
        None => Default::default(),
    };
    actions::bind_keys(cx, &overrides);

    let fetcher = match cli.client {
        ClientKind::Ureq => Fetcher::ureq(),
        ClientKind::Native => Fetcher::Native(cx.http_client()),
    };
    let update_url = cli
        .update_url
        .unwrap_or_else(|| format!("{}/update/latest.json", cli.http_base));
    let has_db = cli.db.is_some();
    let endpoints = Endpoints {
        db: cli.db,
        http_base: cli.http_base,
        fetcher,
        update_url,
        update_pubkey: cli
            .update_pubkey
            .unwrap_or_else(|| net::UPDATE_PUBKEY.trim().to_string()),
        native_titlebar: cli.native_titlebar,
        start_route: cli.route,
    };

    let shared = cx.new(|_| Shared::default());
    // GPUI 0.3 opens windows a turn of the main loop later: the rest of the startup runs once
    // the main window exists.
    let rest = Launch {
        tray_only: cli.tray_only,
        theme_file: cli.theme_file,
        startup,
        has_db,
        entry,
        messages,
    };
    open_main_window(cx, shared, endpoints, move |result, cx| match result {
        Ok(main) => finish_launch(cx, main, rest),
        Err(error) => {
            log::error!("failed to open the main window: {error:#}");
            eprintln!("failed to open the main window: {error:#}");
            std::process::exit(1);
        }
    });
}

/// What `launch` hands to `finish_launch`.
struct Launch {
    tray_only: bool,
    theme_file: Option<PathBuf>,
    startup: Startup,
    has_db: bool,
    entry: Instant,
    messages: async_channel::Receiver<String>,
}

fn finish_launch(cx: &mut App, main: WindowHandle<ui::MainView>, launch: Launch) {
    let Launch {
        tray_only,
        theme_file,
        startup,
        has_db,
        entry,
        messages,
    } = launch;
    cx.activate(true);
    if tray_only {
        // Started tray-only with the main window shown: Regular until it closes.
        platform::announce_activation_policy();
    }

    let dark = main
        .update(cx, |_, window, _| {
            ui::Theme::is_dark_appearance(window.appearance())
        })
        .unwrap_or(false);
    actions::sync_system_appearance(cx, dark);
    actions::refresh_system_settings(cx);
    if let Some(path) = theme_file
        && let Err(error) = theme_file::watch(cx, path, None)
    {
        log::warn!("theme file is not watched: {error}");
    }
    actions::register_global_handlers(cx);
    // A second launch or a `battle-gpui://` link: focus the window, then open what the link names.
    cx.spawn(async move |cx| {
        while let Ok(message) = messages.recv().await {
            log::info!("link or second launch: {message}");
            cx.update(|cx| {
                cx.activate(true);
                ui::ensure_main(cx, move |main, cx| {
                    main.update(cx, |view, window, cx| {
                        window.activate_window();
                        if let Some(link) = integration::parse_deep_link(&message) {
                            view.open_deep_link(link, window, cx);
                        } else if let Some(path) = integration::file_from_url(&message) {
                            view.open_in_files(path, window, cx);
                        }
                        // For scripts: what the link or file did.
                        println!("OPENED={message} ROUTE={}", view.router.current().path());
                    })
                    .ok();
                });
            });
        }
    })
    .detach();
    // Dock menu (right-click on the Dock icon): the same action as File > Open child.
    cx.set_dock_menu(vec![gpui::MenuItem::action(
        "Open Window",
        actions::OpenChild,
    )]);
    actions::apply_menus(cx);
    platform::set_help_menu();

    setup_tray(cx, tray_only);
    // Scenarios must not post a notification per run.
    if matches!(startup, Startup::Interactive) {
        setup_notifications(cx);
    }
    let reports = crash::reports();
    cx.spawn(async move |cx| {
        while let Ok(report) = reports.recv().await {
            cx.update(|cx| {
                ui::main_handle(cx)
                    .update(cx, |view, _, cx| view.show_crash(report, cx))
                    .ok();
            });
        }
    })
    .detach();

    main.update(cx, |view, window, cx| {
        let presented = frame_presented(window);
        view.startup_task = Some(cx.spawn_in(window, async move |this, cx| {
            let Ok(at) = presented.recv().await else {
                return;
            };
            let first_frame = first_frame_ms(at, entry);
            match startup {
                Startup::Interactive => {
                    // Nothing to show: the first-frame time is for the scripts, not the UI.
                    let _ = first_frame;
                }
                Startup::ExitAfterFirstFrame => {
                    println!("FIRST_FRAME_MS={:.2}", first_frame.ms);
                    log::info!("first frame in {:.2} ms; exiting", first_frame.ms);
                    cx.update(|_, cx| cx.quit()).ok();
                }
                Startup::State(name) => {
                    match scenario::prepare_state(&name, has_db, this, cx).await {
                        Ok(()) => println!("STATE_READY"),
                        Err(error) => {
                            eprintln!("state {name} failed: {error:#}");
                            std::process::exit(1);
                        }
                    }
                }
                Startup::Scenario(scenario, duration) => {
                    match scenario::run(scenario, duration, first_frame, this, cx).await {
                        Ok(json) => {
                            println!("{json}");
                            log::info!("scenario {} finished; exiting", scenario.name());
                            cx.update(|_, cx| cx.quit()).ok();
                        }
                        Err(error) => {
                            eprintln!("scenario {} failed: {error:#}", scenario.name());
                            std::process::exit(1);
                        }
                    }
                }
            }
        }));
    })
    .ok();
}

/// FIRST_FRAME_MS: from process creation to the first presented frame. `at` is the instant
/// the second next-frame callback ran (see `frame_presented`). Falls back to the `main()`
/// entry time where the process start time is not available.
fn first_frame_ms(at: Instant, entry: Instant) -> FirstFrame {
    match since_process_start_ms() {
        Some(since_start) => FirstFrame {
            ms: since_start - ms(at.elapsed()),
            origin: "process_start",
        },
        None => FirstFrame {
            ms: ms(at.duration_since(entry)),
            origin: "main_entry",
        },
    }
}

/// Notifications are on in interactive runs: the `Show` action raises the main window.
fn setup_notifications(cx: &mut App) {
    let (sender, receiver) = async_channel::unbounded();
    cx.set_global(notify::Notifier::system(sender));
    cx.spawn(async move |cx| {
        while receiver.recv().await.is_ok() {
            cx.update(|cx| {
                cx.activate(true);
                ui::ensure_main(cx, |main, cx| {
                    main.update(cx, |_, window, _| window.activate_window())
                        .ok();
                });
            });
        }
    })
    .detach();
}

fn setup_hotkey(sender: async_channel::Sender<TrayCommand>) {
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

    let manager = match GlobalHotKeyManager::new() {
        Ok(manager) => manager,
        Err(error) => {
            log::warn!("global hotkey unavailable: {error}");
            return;
        }
    };
    let hotkey = HotKey::new(
        Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::META),
        Code::Semicolon,
    );
    if let Err(error) = manager.register(hotkey) {
        log::warn!("global hotkey Ctrl+Opt+Cmd+; not registered: {error}");
        return;
    }
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.id == hotkey.id() && event.state == HotKeyState::Pressed {
            sender.try_send(TrayCommand::ToggleVisibility).ok();
        }
    }));
    // The registration lives as long as the manager; the app runs until it quits.
    std::mem::forget(manager);
}

fn setup_tray(cx: &mut App, hide_from_dock: bool) {
    let keep_running = cx.global::<actions::UiState>().keep_running;
    let (sender, receiver) = async_channel::unbounded();
    setup_hotkey(sender.clone());
    match tray::create(sender, hide_from_dock, keep_running) {
        Ok(tray) => cx.set_global(tray),
        Err(error) => {
            log::warn!("tray unavailable: {error}");
            return;
        }
    }
    cx.spawn(async move |cx| {
        while let Ok(command) = receiver.recv().await {
            cx.update(|cx| handle_tray_command(cx, command));
        }
    })
    .detach();
}

fn handle_tray_command(cx: &mut App, command: TrayCommand) {
    let main = ui::main_handle(cx);
    match command {
        TrayCommand::OpenChild => {
            ui::ensure_main(cx, |main, cx| {
                main.update(cx, |view, _, cx| {
                    view.open_child(cx);
                })
                .ok();
            });
        }
        TrayCommand::CheckUpdates => {
            ui::ensure_main(cx, |main, cx| {
                main.update(cx, |view, window, cx| view.start_update_check(window, cx))
                    .ok();
            });
        }
        TrayCommand::ToggleHideFromDock => actions::toggle_hide_from_dock(cx),
        TrayCommand::ToggleKeepRunning => actions::toggle_keep_running(cx),
        TrayCommand::Clicked => {
            main.update(cx, |view, _, cx| {
                view.shared.update(cx, |shared, cx| {
                    shared.tray_clicks += 1;
                    cx.notify();
                });
            })
            .ok();
        }
        TrayCommand::ToggleVisibility => {
            // Tray-only mode closed main: Show opens it again.
            let open = cx
                .windows()
                .iter()
                .any(|window| window.window_id() == main.window_id());
            if !open {
                // Tray-only mode closed main: Show opens it (and brings it forward).
                ui::ensure_main(cx, |_, cx| cx.activate(true));
                return;
            }
            let hide = !cx.global::<actions::UiState>().hidden;
            cx.update_global::<actions::UiState, _>(|state, _| state.hidden = hide);
            if let Some(tray) = cx.try_global::<tray::Tray>() {
                tray.set_hidden(hide);
            }
            if hide {
                // GPUI has no hide/show for a single window: macOS hides the whole app,
                // other platforms can only minimize.
                #[cfg(target_os = "macos")]
                cx.hide();
                #[cfg(not(target_os = "macos"))]
                main.update(cx, |_, window, _| window.minimize_window())
                    .ok();
            } else {
                cx.activate(true);
                main.update(cx, |_, window, _| window.activate_window())
                    .ok();
            }
        }
        TrayCommand::Quit => {
            log::info!("quit: tray menu");
            cx.quit()
        }
    }
}

/// Connects to `dx serve --hotpatch` and redraws every window after a patch is applied.
#[cfg(feature = "hotpatch")]
fn install_hotpatch(cx: &mut App) {
    let (sender, receiver) = async_channel::unbounded();
    subsecond::register_handler(std::sync::Arc::new(move || {
        sender.try_send(()).ok();
    }));
    dioxus_devtools::connect_subsecond();
    cx.spawn(async move |cx| {
        while receiver.recv().await.is_ok() {
            cx.update(|cx| cx.refresh_windows());
        }
    })
    .detach();
}
