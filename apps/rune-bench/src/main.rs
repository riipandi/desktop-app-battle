//! Rune benchmark app. Same behavior and CLI as the other `apps/*-bench` crates; see
//! docs/test-app.md and docs/research/rune.md ("Bench app implementation").

mod about;
mod app;
mod app_log;
mod bench;
mod bench_charts;
mod bench_editor;
mod bench_files;
mod bench_images;
mod bench_layout;
mod bench_term;
mod bench_web;
mod charts;
mod crash;
mod db;
mod deep_link;
mod dock;
mod editor;
mod files;
mod http;
mod images;
mod interop;
mod keymap;
mod launch_events;
mod layout;
mod motion;
mod platform;
mod router;
mod scatter_view;
mod secure;
mod settings;
mod sidebar;
mod swipe;
mod term_input;
mod terminal;
mod terminal_ui;
#[cfg(test)]
mod tests;
mod theme;
mod theme_file;
mod tray;
mod ui;
mod update;
mod web;
mod web_ui;
mod workload;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::AppSpec;

use app::{Config, State};
use bench::Scenario;

/// Allo (sans) and Obel Mono (mono), embedded in the binary. Allo's static weights are CFF
/// `.otf` files; Rune loads them (see docs/research/rune.md).
pub static EMBEDDED_FONTS: &[&[u8]] = &[
    include_bytes!("../../../assets/fonts/allo/Allo-Regular.otf"),
    include_bytes!("../../../assets/fonts/allo/Allo-Medium.otf"),
    include_bytes!("../../../assets/fonts/allo/Allo-Bold.otf"),
    include_bytes!("../../../assets/fonts/obel-mono/ObelMono-Regular.ttf"),
    include_bytes!("../../../assets/fonts/obel-mono/ObelMono-Medium.ttf"),
    include_bytes!("../../../assets/fonts/obel-mono/ObelMono-Bold.ttf"),
];

struct Cli {
    config: Config,
    exit_after_first_frame: bool,
    scenario: Option<Scenario>,
    /// `--scenario=update-install`: windowless, handled in `main` before the event loop starts.
    update_install: bool,
    embedded_fonts: bool,
    /// `--dev-open-windows`: debugging aid, opens a child and the Fonts window after the first
    /// frame and keeps running (used for screenshots).
    dev_open_windows: bool,
    state: Option<String>,
    theme: Option<theme::ThemeChoice>,
    theme_file: Option<PathBuf>,
}

fn parse_cli() -> Result<Cli, String> {
    let mut cli = Cli {
        config: Config::default(),
        exit_after_first_frame: false,
        scenario: None,
        update_install: false,
        embedded_fonts: true,
        dev_open_windows: false,
        state: None,
        theme: None,
        theme_file: None,
    };
    for arg in std::env::args().skip(1) {
        // A link (`battle-rune://row/42`) is for `App::on_open_url`, not a flag.
        if arg.starts_with(&format!("{}://", deep_link::SCHEME)) {
            continue;
        }
        let (flag, value) = match arg.split_once('=') {
            Some((f, v)) => (f.to_string(), Some(v.to_string())),
            None => (arg.clone(), None),
        };
        let need = |v: Option<String>| v.ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--exit-after-first-frame" => cli.exit_after_first_frame = true,
            "--no-embedded-fonts" => cli.embedded_fonts = false,
            "--state" => {
                let name = need(value)?;
                if !bench::STATES.contains(&name.as_str()) {
                    return Err(format!(
                        "unknown state '{name}' ({})",
                        bench::STATES.join(", ")
                    ));
                }
                if name == "main-native" {
                    cli.config.native_titlebar = true;
                }
                cli.state = Some(name);
            }
            "--theme" => {
                cli.theme = Some(match need(value)?.as_str() {
                    "light" => theme::ThemeChoice::Light,
                    "dark" => theme::ThemeChoice::Dark,
                    other => return Err(format!("--theme needs light or dark (got '{other}')")),
                });
            }
            "--sidebar" => {
                cli.config.sidebar_collapsed = match need(value)?.as_str() {
                    "collapsed" => true,
                    "expanded" => false,
                    other => {
                        return Err(format!(
                            "--sidebar needs collapsed or expanded (got '{other}')"
                        ));
                    }
                };
            }
            "--theme-file" => cli.theme_file = Some(PathBuf::from(need(value)?)),
            "--route" => {
                let path = need(value)?;
                cli.config.route = router::Route::parse(&path)
                    .ok_or_else(|| format!("unknown route '{path}' (/, /data, /files, /editor, /settings, /about, /item/<id>)"))?;
            }
            "--dev-open-windows" => cli.dev_open_windows = true,
            "--native-titlebar" => cli.config.native_titlebar = true,
            "--tray-only" => cli.config.tray_only = true,
            "--keep-running" => cli.config.keep_running = true,
            "--scenario" if value.as_deref() == Some("update-install") => cli.update_install = true,
            "--scenario" => {
                let name = need(value)?;
                cli.scenario = Some(Scenario::parse(&name).ok_or_else(|| {
                    format!(
                        "unknown scenario '{name}' (idle, scroll, multiwindow, db-load, db-search, \
                         db-write, http-load, http-concurrent, http-slow, update-check, update-install, table-sort, table-resize, tray-anim, routes, theme-switch, \
                         textarea-type, editor-open, editor-type, editor-scroll, input-latency, \
                         layout-stress, resize, images, panic-bg, sidebar-toggle, csv-load, csv-sort, \
                         md-load, md-scroll, file-watch, chart-stream, chart-interact, term-flood, term-echo, term-resize, webview)"
                    )
                })?);
            }
            "--keymap" => {
                let path = PathBuf::from(need(value)?);
                keymap::install(keymap::Keymap::from_file(&path)?);
            }
            "--fixtures" => cli.config.fixtures = Some(PathBuf::from(need(value)?)),
            "--db" => cli.config.db = Some(PathBuf::from(need(value)?)),
            "--http-base" => cli.config.http_base = Some(need(value)?),
            "--update-url" => cli.config.update_url = Some(need(value)?),
            "--update-pubkey" => cli.config.update_pubkey = need(value)?,
            "--duration" => {
                let v = need(value)?;
                cli.config.duration_s = v
                    .parse::<f64>()
                    .ok()
                    .filter(|d| *d > 0.0)
                    .ok_or_else(|| format!("--duration needs a positive number (got '{v}')"))?;
            }
            _ => return Err(format!("unknown argument '{arg}'")),
        }
    }
    Ok(cli)
}

static REPORTED: AtomicBool = AtomicBool::new(false);

/// Prints `FIRST_FRAME_MS=<n>` once.
fn report_first_frame(ms: f64) -> bool {
    if REPORTED.swap(true, Ordering::SeqCst) {
        return false;
    }
    bench::set_first_frame(ms);
    println!("FIRST_FRAME_MS={ms:.1}");
    let _ = std::io::stdout().flush();
    true
}

/// Ctrl+Opt+Cmd+; (rebindable) shows or hides the main window while the app is in the
/// background: Rune's built-in global shortcuts (Carbon hot keys on macOS).
/// Shows the main window and brings the app to the front, also in tray-only mode.
pub fn show_window(handle: &rune::AppHandle<State>) {
    let opener = handle.clone();
    handle.update(move |s, _| {
        s.set_main_shown(true);
        // Before `open`, which activates the app: an accessory app must be a regular one by then.
        s.sync_policy();
        opener.open();
        if s.hide_dock {
            platform::activate();
        }
    });
}

fn register_global_hotkey(handle: &rune::AppHandle<State>) {
    let spec = keymap::spec("global_hotkey");
    if spec.is_empty() {
        return;
    }
    let shortcut = match spec.parse::<rune::Shortcut>() {
        Ok(s) => s,
        Err(e) => return log::error!("bad global hotkey '{spec}': {e}"),
    };
    let toggle = handle.clone();
    if let Err(e) = handle.register_shortcut(shortcut, move |_, _| {
        let hide = toggle.is_visible();
        if hide {
            toggle.hide();
        } else {
            show_window(&toggle);
        }
        toggle.update(move |s, _| s.set_main_shown(!hide));
    }) {
        log::error!("global hotkey unavailable: {e}");
    }
}

/// The data and log folders: `APP_DATA_DIR` and `APP_LOG_DIR`, else Rune's `AppDirs`.
fn init_logging() {
    let builtin = rune::dirs::AppDirs::new(deep_link::APP_ID).map(|d| app_log::AppPaths {
        data: d.data().to_path_buf(),
        logs: d.logs().to_path_buf(),
    });
    let paths = app_log::resolve(deep_link::APP_ID, builtin);
    match app_log::init(&paths, "rune-bench", "rune_bench") {
        Ok(file) => {
            log::info!(
                "start: rune-bench {} (rune {}) pid {} args {:?} data {} logs {} log file {}",
                env!("CARGO_PKG_VERSION"),
                env!("BENCH_RUNE_REV"),
                std::process::id(),
                std::env::args().skip(1).collect::<Vec<_>>(),
                paths.data.display(),
                paths.logs.display(),
                file.display()
            );
        }
        Err(e) => eprintln!("rune-bench: log file: {e}"),
    }
    let _ = FOLDERS.set(paths);
}

/// The folders resolved at startup (unset in unit tests, which then never touch them).
pub static FOLDERS: std::sync::OnceLock<app_log::AppPaths> = std::sync::OnceLock::new();

fn main() -> ExitCode {
    // Time before main (dyld, loader) from the process start time, then a monotonic clock.
    crash::install();
    init_logging();
    let age = rune::process_age().unwrap_or_default();
    let t0 = rune::time::now();
    println!("PID={}", std::process::id());
    let _ = std::io::stdout().flush();

    let cli = match parse_cli() {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("rune-bench: {e}");
            return ExitCode::from(2);
        }
    };
    if cli.update_install {
        let (Some(url), pubkey) = (&cli.config.update_url, &cli.config.update_pubkey) else {
            eprintln!("rune-bench: update-install needs --update-url=<manifest url>");
            return ExitCode::from(2);
        };
        return ExitCode::from(update::install_scenario(url, pubkey) as u8);
    }
    let mut config = cli.config;
    // Without --db the installed app reads `battle.db` from its data folder, if there is one.
    if config.db.is_none()
        && let Some(db) = FOLDERS
            .get()
            .map(|p| p.data.join("battle.db"))
            .filter(|p| p.is_file())
    {
        log::info!("database: {}", db.display());
        config.db = Some(db);
    }
    if !config.keep_running
        && let Some(file) = settings::path()
    {
        config.keep_running = settings::read_keep_running(&file);
    }
    let config = Arc::new(config);
    let (exit_after, scenario) = (cli.exit_after_first_frame, cli.scenario);
    // Only the real app is a single instance: a second launch hands its links (`battle-rune://...`) to
    // the first and exits. Scenarios and screenshot states run side by side with it.
    if scenario.is_none() && !exit_after && cli.state.is_none() {
        rune::url_schemes([deep_link::SCHEME]);
        if platform::activate_other_instance(deep_link::APP_ID) {
            return ExitCode::SUCCESS;
        }
        if !rune::single_instance(deep_link::APP_ID) {
            return ExitCode::SUCCESS;
        }
    }
    let startup = Startup {
        exit_after,
        scenario,
        dev_open: cli.dev_open_windows,
        state: cli.state.clone(),
    };
    let theme = cli.theme;
    let theme_file = cli.theme_file;
    // A theme file that does not parse stops the start with the reason, like a bad flag.
    let file_tokens = match &theme_file {
        Some(path) => match theme_file::load(path) {
            Ok(tokens) => Some(std::sync::Arc::new(tokens)),
            Err(e) => {
                eprintln!("rune-bench: --theme-file {}: {e}", path.display());
                return ExitCode::from(2);
            }
        },
        None => None,
    };

    let spec = AppSpec::<State> {
        fonts: if cli.embedded_fonts {
            EMBEDDED_FONTS
        } else {
            &[]
        },
        families: if cli.embedded_fonts {
            ("Allo", "Obel Mono")
        } else {
            ("Helvetica Neue", "Menlo")
        },
        setup: Some(|s: &mut State, waker| {
            s.search.set_waker(waker.clone());
            s.web.waker = Some(waker.clone());
            s.images.waker = Some(waker);
        }),
        poll: Some(app::poll),
        on_key: Some(app::main_on_key),
        min_size: Some((640.0, 420.0)),
        ..AppSpec::new(
            "Battle Rune",
            (1024.0, 768.0),
            || State::new(Arc::default(), None),
            app::view,
        )
    };

    // Rune parses no flags in release builds, but a debug build would try to parse ours.
    let mut application = rune::App::new(spec).args(std::iter::empty::<String>());
    application = if config.native_titlebar {
        // Standard titlebar: content starts below it (Rune's default is a full-size content view).
        application.chrome(rune::Chrome {
            full_size_content: false,
            ..rune::Chrome::DEFAULT
        })
    } else {
        // Custom 40 px bar; macOS keeps and centres its traffic lights in it.
        application.titlebar(rune::Titlebar::new(app::TITLEBAR_H))
    };
    if let Some(tokens) = &file_tokens {
        application = application.color_scheme(if tokens.dark {
            rune::ColorScheme::Dark
        } else {
            rune::ColorScheme::Light
        });
    } else if let Some(theme) = theme {
        application = application.color_scheme(theme.scheme());
    }
    // `--tray-only` does not use `Application::accessory`: Rune then never builds its default menus
    // (Hide, Quit, Window). The app starts with a window, so it is regular anyway; `sync_policy`
    // makes it an accessory app when the last window closes.
    let handle = application.handle();

    for item in app::menu_items(
        false,
        false,
        config.tray_only,
        &[],
        Some(theme::ThemeChoice::System),
        !config.sidebar_collapsed,
    ) {
        application = application.menu_item(item);
    }

    let init_handle = handle.clone();
    let init_cfg = config.clone();
    let presented_handle = handle.clone();
    let ready_handle = handle.clone();
    let tray_only = config.tray_only;
    let keep_running = config.keep_running;
    // Only the real app notifies: scenarios and screenshot states post nothing and ask nothing.
    let notify = scenario.is_none() && !exit_after && cli.state.is_none();
    let (startup_a, startup_b) = (startup.clone(), startup);

    application
        .init(move || {
            let mut state = State::new(init_cfg, Some(init_handle));
            state.notify_enabled = notify;
            if let Some(tokens) = file_tokens.clone() {
                state.scheme = if tokens.dark {
                    rune::ColorScheme::Dark
                } else {
                    rune::ColorScheme::Light
                };
                state.file_theme = Some(tokens);
            } else if let Some(theme) = theme {
                state.theme = theme;
                state.scheme = theme.scheme();
            }
            state
        })
        .keep_running()
        .on_quit(|_, _| log::info!("quit: {:?}", rune::quit_reason()))
        .on_close(app::on_main_close)
        .on_reopen(app::on_reopen)
        .on_quit_request_with_reason(app::on_quit_request)
        .on_placement(app::on_main_placement)
        .on_ime(terminal_ui::terminal_ime)
        .on_open_url(deep_link::open_url)
        .on_open_files(deep_link::open_files)
        .on_frame_encoded(bench::on_encoded)
        .on_frame_presented(move |p| {
            if bench::on_presented(p) {
                presented_handle.wake();
            }
            // The first frame that really reached the screen.
            if let Some(at) = p.presented_at()
                && report_first_frame(
                    (age + at.saturating_duration_since(t0)).as_secs_f64() * 1000.0,
                )
            {
                start_after_first_frame(&presented_handle, &startup_a);
            }
        })
        .on_ready(move |window| {
            bench::announce_window(window);
            // The web view of the `webview` scenario is a child of this window.
            let main = window.clone();
            ready_handle.update(move |s, _| s.web.main = Some(main));
            // Fallback when the platform reports no presentation timestamps: first-frame-ready.
            let ms = (age + t0.elapsed()).as_secs_f64() * 1000.0;
            let handle = ready_handle.clone();
            let _ = rune::task::spawn("first-frame-fallback", {
                let handle = ready_handle.clone();
                let startup = startup_b.clone();
                move || {
                    std::thread::sleep(Duration::from_millis(1000));
                    let h2 = handle.clone();
                    handle.update(move |_, _| {
                        if report_first_frame(ms) {
                            start_after_first_frame(&h2, &startup);
                        }
                    });
                }
            });
            register_global_hotkey(&handle);
            State::set_dock_menu();
            crash::set_handle(handle.clone());
            if notify {
                // A click on the notification or its Show button brings the list back.
                let shown = handle.clone();
                rune_notify::on_click(move |_| {
                    let shown = shown.clone();
                    shown.clone().update(move |s, tx| {
                        s.navigate(router::Route::Home, tx);
                        show_window(&shown);
                    });
                });
            }
            if let Some(path) = &theme_file
                && let Err(e) = theme_file::watch(path.clone(), handle.clone())
            {
                log::error!("cannot watch {}: {e}", path.display());
            }
            tray::create(handle, tray_only, keep_running);
        })
        .run();
    ExitCode::SUCCESS
}

#[derive(Clone)]
struct Startup {
    exit_after: bool,
    scenario: Option<Scenario>,
    dev_open: bool,
    state: Option<String>,
}

fn start_after_first_frame(handle: &rune::AppHandle<State>, startup: &Startup) {
    if startup.dev_open {
        handle.update(|s, tx| {
            s.open_child(tx);
            s.open_fonts(tx);
        });
    }
    if startup.exit_after {
        handle.quit();
    } else if let Some(scenario) = startup.scenario {
        handle.update(move |s, tx| bench::begin(s, tx, scenario));
    } else if let Some(name) = startup.state.clone() {
        handle.update(move |s, tx| bench::begin_state(s, tx, &name));
    }
}
