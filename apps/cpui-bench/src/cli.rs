//! Command line flags shared by every bench app (see docs/test-app.md).

use std::path::PathBuf;

/// Default base URL of the local fixture server (`scripts/http-server.py`).
pub const DEFAULT_HTTP_BASE: &str = "http://127.0.0.1:8787";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    Idle,
    Scroll,
    Multiwindow,
    DbLoad,
    DbSearch,
    DbWrite,
    HttpLoad,
    HttpConcurrent,
    HttpSlow,
    UpdateCheck,
    UpdateInstall,
    TrayAnim,
    TableSort,
    TableResize,
    Routes,
    ThemeSwitch,
    TextareaType,
    EditorOpen,
    EditorType,
    EditorScroll,
    InputLatency,
    LayoutStress,
    Resize,
    Images,
    PanicBg,
    SidebarToggle,
    CsvLoad,
    CsvSort,
    MdLoad,
    MdScroll,
    FileWatch,
    ChartStream,
    ChartInteract,
    TermFlood,
    TermEcho,
    TermResize,
    Webview,
}

impl Scenario {
    pub fn parse(name: &str) -> Option<Scenario> {
        Some(match name {
            "idle" => Scenario::Idle,
            "scroll" => Scenario::Scroll,
            "multiwindow" => Scenario::Multiwindow,
            "db-load" => Scenario::DbLoad,
            "db-search" => Scenario::DbSearch,
            "db-write" => Scenario::DbWrite,
            "http-load" => Scenario::HttpLoad,
            "http-concurrent" => Scenario::HttpConcurrent,
            "http-slow" => Scenario::HttpSlow,
            "update-check" => Scenario::UpdateCheck,
            "update-install" => Scenario::UpdateInstall,
            "tray-anim" => Scenario::TrayAnim,
            "table-sort" => Scenario::TableSort,
            "table-resize" => Scenario::TableResize,
            "routes" => Scenario::Routes,
            "theme-switch" => Scenario::ThemeSwitch,
            "textarea-type" => Scenario::TextareaType,
            "editor-open" => Scenario::EditorOpen,
            "editor-type" => Scenario::EditorType,
            "editor-scroll" => Scenario::EditorScroll,
            "input-latency" => Scenario::InputLatency,
            "layout-stress" => Scenario::LayoutStress,
            "resize" => Scenario::Resize,
            "images" => Scenario::Images,
            "panic-bg" => Scenario::PanicBg,
            "sidebar-toggle" => Scenario::SidebarToggle,
            "csv-load" => Scenario::CsvLoad,
            "csv-sort" => Scenario::CsvSort,
            "md-load" => Scenario::MdLoad,
            "md-scroll" => Scenario::MdScroll,
            "file-watch" => Scenario::FileWatch,
            "chart-stream" => Scenario::ChartStream,
            "chart-interact" => Scenario::ChartInteract,
            "term-flood" => Scenario::TermFlood,
            "term-echo" => Scenario::TermEcho,
            "term-resize" => Scenario::TermResize,
            "webview" => Scenario::Webview,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Scenario::Idle => "idle",
            Scenario::Scroll => "scroll",
            Scenario::Multiwindow => "multiwindow",
            Scenario::DbLoad => "db-load",
            Scenario::DbSearch => "db-search",
            Scenario::DbWrite => "db-write",
            Scenario::HttpLoad => "http-load",
            Scenario::HttpConcurrent => "http-concurrent",
            Scenario::HttpSlow => "http-slow",
            Scenario::UpdateCheck => "update-check",
            Scenario::UpdateInstall => "update-install",
            Scenario::TrayAnim => "tray-anim",
            Scenario::TableSort => "table-sort",
            Scenario::TableResize => "table-resize",
            Scenario::Routes => "routes",
            Scenario::ThemeSwitch => "theme-switch",
            Scenario::TextareaType => "textarea-type",
            Scenario::EditorOpen => "editor-open",
            Scenario::EditorType => "editor-type",
            Scenario::EditorScroll => "editor-scroll",
            Scenario::InputLatency => "input-latency",
            Scenario::LayoutStress => "layout-stress",
            Scenario::Resize => "resize",
            Scenario::Images => "images",
            Scenario::PanicBg => "panic-bg",
            Scenario::SidebarToggle => "sidebar-toggle",
            Scenario::CsvLoad => "csv-load",
            Scenario::CsvSort => "csv-sort",
            Scenario::MdLoad => "md-load",
            Scenario::MdScroll => "md-scroll",
            Scenario::FileWatch => "file-watch",
            Scenario::ChartStream => "chart-stream",
            Scenario::ChartInteract => "chart-interact",
            Scenario::TermFlood => "term-flood",
            Scenario::TermEcho => "term-echo",
            Scenario::TermResize => "term-resize",
            Scenario::Webview => "webview",
        }
    }
}

/// Fixed UI states for screenshots (`--state=<name>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Main,
    MainNative,
    Children,
    Fonts,
    MenuApp,
    MenuFile,
    Tray,
    TrayOnly,
    About,
    Context,
    Editor,
    Layout,
    LayoutRtl,
    Images,
    FilesCsv,
    FilesMd,
    Charts,
    Terminal,
    Webview,
}

impl State {
    pub fn parse(name: &str) -> Option<State> {
        Some(match name {
            "main" => State::Main,
            "main-native" => State::MainNative,
            "children" => State::Children,
            "fonts" => State::Fonts,
            "menu-app" => State::MenuApp,
            "menu-file" => State::MenuFile,
            "tray" => State::Tray,
            "tray-only" => State::TrayOnly,
            "about" => State::About,
            "context" => State::Context,
            "editor" => State::Editor,
            "layout" => State::Layout,
            "layout-rtl" => State::LayoutRtl,
            "images" => State::Images,
            "files-csv" => State::FilesCsv,
            "files-md" => State::FilesMd,
            "charts" => State::Charts,
            "terminal" => State::Terminal,
            "webview" => State::Webview,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub state: Option<State>,
    /// `Some(true)` for `--theme=dark`, `Some(false)` for `--theme=light`.
    pub dark: Option<bool>,
    pub exit_after_first_frame: bool,
    pub scenario: Option<Scenario>,
    pub db: Option<PathBuf>,
    pub no_embedded_fonts: bool,
    /// Keep the standard window title bar instead of the custom one.
    pub native_titlebar: bool,
    /// JSON file of key binding overrides: `{"action": "shortcut"}`.
    pub keymap: Option<PathBuf>,
    /// Route the main window starts on (`--route=/data`).
    pub route: Option<crate::router::Route>,
    /// Design tokens loaded at start and reloaded when the file changes (`--theme-file`).
    pub theme_file: Option<PathBuf>,
    /// Directory with `plain.txt` and `sample.rs` (default: `results/tmp/editor`).
    pub editor_dir: Option<PathBuf>,
    /// Directory with the `thumb_*.png` files (default: `results/tmp/images`).
    pub images_dir: Option<PathBuf>,
    /// Directory with `data.csv` and `doc.md` (default: `results/tmp/files`).
    pub files_dir: Option<PathBuf>,
    /// A CSV or Markdown file to open in the Files view at start (`--open=<path>`).
    pub open: Option<PathBuf>,
    /// Draw the live chart's lines decimated to one segment pair per pixel column (default: every
    /// segment, the stress case).
    pub chart_decimate: bool,
    /// A `battle-cpui://` link given on the command line, for the running instance to open.
    pub open_url: Option<String>,
    /// `--no-single-instance`: do not look for a running instance.
    pub no_single_instance: bool,
    /// `--reduce-motion`: behave as if System Settings had Reduce Motion on (to measure the cost
    /// of the animations).
    pub reduce_motion: bool,
    /// Start with the routing sidebar collapsed (`--sidebar=collapsed`).
    pub sidebar_collapsed: bool,
    /// Take the reports of the panic hook (`crash.rs`). On for the app; the hook's queue is
    /// process-wide, so unit tests keep it off unless they test it.
    pub watch_panics: bool,
    pub http_base: String,
    pub update_url: Option<String>,
    /// Base64 minisign public key (the content of the `.pub` file, base64 encoded), as
    /// `cargo-packager-updater` expects it. Extra flag: the fixture key is generated per machine.
    pub update_pubkey: Option<String>,
    /// Seconds that `idle`, `scroll` and `tray-anim` run.
    pub duration: f64,
    /// `--duration` was given (`tray-anim` defaults to 60 s, the others to 10 s).
    pub duration_given: bool,
    /// Create the tray icon (off in unit tests).
    pub tray: bool,
    /// Start hidden from the Dock and the app switcher (`--tray-only`).
    pub tray_only: bool,
    /// Closing the main window keeps the app running (`--keep-running`, or the saved setting).
    pub keep_running: bool,
    /// Where `settings.json` is saved (the app's data folder); none in unit tests.
    pub data_dir: Option<PathBuf>,
    /// Show 10,000 generated rows until data is loaded: for runs without a database that still
    /// need a full list (scenarios, unit tests). Otherwise the grid starts empty.
    pub placeholder: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            state: None,
            dark: None,
            exit_after_first_frame: false,
            scenario: None,
            db: None,
            no_embedded_fonts: false,
            native_titlebar: false,
            keymap: None,
            route: None,
            theme_file: None,
            editor_dir: None,
            images_dir: None,
            files_dir: None,
            open: None,
            chart_decimate: false,
            open_url: None,
            no_single_instance: false,
            reduce_motion: false,
            sidebar_collapsed: false,
            watch_panics: false,
            http_base: DEFAULT_HTTP_BASE.to_string(),
            update_url: None,
            update_pubkey: None,
            duration: 10.0,
            duration_given: false,
            tray: true,
            tray_only: false,
            keep_running: false,
            data_dir: None,
            placeholder: false,
        }
    }
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Config, String> {
    let mut config = Config {
        watch_panics: true,
        ..Config::default()
    };
    for arg in args {
        let (flag, value) = match arg.split_once('=') {
            Some((flag, value)) => (flag.to_string(), Some(value.to_string())),
            None => (arg.clone(), None),
        };
        let need = |value: Option<String>| value.ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--exit-after-first-frame" => config.exit_after_first_frame = true,
            "--no-embedded-fonts" => config.no_embedded_fonts = true,
            "--native-titlebar" => config.native_titlebar = true,
            "--tray-only" => config.tray_only = true,
            "--keep-running" => config.keep_running = true,
            "--keymap" => config.keymap = Some(PathBuf::from(need(value)?)),
            "--editor-dir" => config.editor_dir = Some(PathBuf::from(need(value)?)),
            "--images-dir" => config.images_dir = Some(PathBuf::from(need(value)?)),
            "--files-dir" => config.files_dir = Some(PathBuf::from(need(value)?)),
            "--chart-decimate" => config.chart_decimate = true,
            "--no-single-instance" => config.no_single_instance = true,
            "--reduce-motion" => config.reduce_motion = true,
            _ if arg.starts_with("battle-cpui://") => config.open_url = Some(arg.clone()),
            "--open" => config.open = Some(PathBuf::from(need(value)?)),
            "--sidebar" => {
                config.sidebar_collapsed = match need(value)?.as_str() {
                    "collapsed" => true,
                    "expanded" => false,
                    other => {
                        return Err(format!(
                            "--sidebar must be collapsed or expanded, not {other}"
                        ));
                    }
                }
            }
            "--theme-file" => config.theme_file = Some(PathBuf::from(need(value)?)),
            "--route" => {
                let path = need(value)?;
                config.route = Some(
                    crate::router::Route::parse(&path).ok_or(format!("unknown route '{path}'"))?,
                );
            }
            "--scenario" => {
                let name = need(value)?;
                config.scenario =
                    Some(Scenario::parse(&name).ok_or(format!("unknown scenario '{name}'"))?);
            }
            "--state" => {
                let name = need(value)?;
                config.state = Some(State::parse(&name).ok_or(format!("unknown state '{name}'"))?);
            }
            "--theme" => {
                config.dark = match need(value)?.as_str() {
                    "dark" => Some(true),
                    "light" => Some(false),
                    other => return Err(format!("--theme must be light or dark (got '{other}')")),
                };
            }
            "--db" => config.db = Some(PathBuf::from(need(value)?)),
            "--http-base" => config.http_base = need(value)?.trim_end_matches('/').to_string(),
            "--update-url" => config.update_url = Some(need(value)?),
            "--update-pubkey" => config.update_pubkey = Some(need(value)?),
            "--duration" => {
                config.duration_given = true;
                let text = need(value)?;
                config.duration = text
                    .parse::<f64>()
                    .ok()
                    .filter(|seconds| *seconds > 0.0)
                    .ok_or(format!(
                        "--duration must be a positive number (got '{text}')"
                    ))?;
            }
            _ => return Err(format!("unknown argument '{arg}'")),
        }
    }
    if config.state == Some(State::MainNative) {
        config.native_titlebar = true;
    }
    config.placeholder = config.scenario.is_some() && config.db.is_none();
    if config.state == Some(State::TrayOnly) {
        config.tray_only = true;
    }
    // The file scenarios and states are about the Files route: start there, so the first frame
    // is not a Home page that the measured window then replaces.
    let files_run = matches!(
        config.scenario,
        Some(
            Scenario::CsvLoad
                | Scenario::CsvSort
                | Scenario::MdLoad
                | Scenario::MdScroll
                | Scenario::FileWatch
        )
    ) || matches!(config.state, Some(State::FilesCsv | State::FilesMd))
        || config.open.is_some();
    if files_run && config.route.is_none() {
        config.route = Some(crate::router::Route::Files);
    }
    Ok(config)
}

impl Config {
    /// A normal launch looks for a running instance; scenarios, states and the first-frame probe
    /// never do (they must be able to run next to the app and next to each other).
    pub fn single_instance(&self) -> bool {
        !self.no_single_instance
            && self.scenario.is_none()
            && self.state.is_none()
            && !self.exit_after_first_frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn parses_every_flag() {
        let config = parse(args(&[
            "--scenario=db-search",
            "--db=/tmp/x.db",
            "--duration=2.5",
            "--http-base=http://127.0.0.1:8788/",
            "--no-embedded-fonts",
            "--update-url=http://x/latest.json",
            "--tray-only",
            "--keep-running",
            "--sidebar=collapsed",
        ]))
        .unwrap();
        assert!(config.tray_only && config.sidebar_collapsed && config.keep_running);
        assert!(parse(args(&["--sidebar=sideways"])).is_err());
        assert_eq!(config.scenario, Some(Scenario::DbSearch));
        assert_eq!(config.db, Some(PathBuf::from("/tmp/x.db")));
        assert_eq!(config.duration, 2.5);
        assert_eq!(config.http_base, "http://127.0.0.1:8788");
        assert!(config.no_embedded_fonts);
        assert!(!config.exit_after_first_frame);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse(args(&["--scenario=nope"])).is_err());
        assert!(parse(args(&["--duration=0"])).is_err());
        assert!(parse(args(&["--bogus"])).is_err());
    }

    #[test]
    fn scenario_names_round_trip() {
        for name in [
            "idle",
            "scroll",
            "multiwindow",
            "db-load",
            "db-search",
            "db-write",
            "http-load",
            "http-concurrent",
            "http-slow",
            "update-check",
            "update-install",
            "tray-anim",
            "table-sort",
            "table-resize",
            "routes",
            "theme-switch",
            "textarea-type",
            "editor-open",
            "editor-type",
            "editor-scroll",
            "input-latency",
            "layout-stress",
            "resize",
            "images",
            "panic-bg",
            "sidebar-toggle",
            "csv-load",
            "csv-sort",
            "md-load",
            "md-scroll",
            "file-watch",
            "chart-stream",
            "chart-interact",
            "term-flood",
            "term-echo",
            "term-resize",
            "webview",
        ] {
            assert_eq!(Scenario::parse(name).unwrap().name(), name);
        }
    }
}
