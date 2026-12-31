//! The bench app: state, `App` implementation and the three kinds of window.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use cpui::{
    Align, App, AppControl, Appearance, Color, FontWeight, Frame, IconName, Keymap, Motion,
    Options, Rect, Sizing, Sort, TableColumn, TextScale, Ui, Waker, Window,
};

use crate::about;
use crate::alerts::Alerts;
use crate::charts::{self, ChartsState};
use crate::charts_ui;
use crate::cli::Config;
use crate::cmd::{self, Cmd, Command};
use crate::crash::{self, PanicReport};
use crate::data::{Row, Source};
use crate::db::{self, DbHandle};
use crate::dock;
use crate::editor_ui::{self, EditorState};
use crate::files::FilesState;
use crate::files_ui;
use crate::fonts::{self, HELVETICA_NEUE, MENLO};
use crate::grid;
use crate::hotkey::Hotkey;
use crate::http::{self, HttpHandle};
use crate::images::{self, ImagesState};
use crate::import;
use crate::instance::{self, Link};
use crate::keychain::{self, TokenState};
use crate::layout_ui;
use crate::login;
use crate::menu::{AppMenu, MenuState};
use crate::metrics::{self, FrameRecorder};
use crate::motion::{self, Tokens};
use crate::platform;
use crate::router::{Route, Router, SIDEBAR};
use crate::scenario::Run;
use crate::terminal_ui::{self, TerminalState};
use crate::theme::{self, ThemeChoice};
use crate::tray::Tray;
use crate::tray_anim::{Anim, Ticker};
use crate::update;
use crate::webview::WebState;
use crate::webview_ui;

pub const MAX_CHILDREN: u32 = 5;
pub const ROW_HEIGHT: u32 = 28;
/// Rows the grid shows at start when there is a database ("Load" brings in all of them).
/// Rows of the `items` table in the seed database (what "Load from Database" brings in).
const FULL_ROWS: usize = 100_000;
const INITIAL_ROWS: usize = 10_000;
/// Width of the search field in the title bar (docs/design.md: 240 to 420 px).
const SEARCH_WIDTH: f32 = 340.0;
const STATUS_HEIGHT: f32 = 28.0;
/// Tag of the heartbeat area whose `paint` callback marks each presented frame.
const HEARTBEAT: u32 = 0;
/// Tag of the 1x1 marker in child window `n` (`CHILD_TAG + n - 1`): its `paint` callback is the
/// child's first presented frame.
const CHILD_TAG: u32 = 100;
/// Width of the route sidebar (docs/design.md).
const SIDEBAR_WIDTH: f32 = 200.0;
/// Dragging the divider below this width collapses the sidebar; the widest it can be dragged.
const SIDEBAR_MIN: f32 = 120.0;
const SIDEBAR_MAX: f32 = 360.0;
/// Seconds the sidebar takes to open or close (none with Reduce Motion).
pub const SIDEBAR_SECONDS: f32 = 0.2;
/// Frames the Home grid keeps a stand-in selection while its scroll position is restored.
const RESTORE_FRAMES: u8 = 4;
/// Height the pasted-image strip takes under the editor.
const PASTE_STRIP: f32 = 150.0;
/// Rows moved by PageUp / PageDown.
const PAGE_ROWS: usize = 20;

pub fn child_window(n: u32) -> Window {
    Window::named(("child", n))
}

/// Window title of child `n`: also how the platform helpers find its `NSWindow`.
pub fn child_title(n: u32) -> String {
    format!("Window {n}")
}

pub fn fonts_window() -> Window {
    Window::named("fonts")
}

fn child_number(window: Window) -> Option<u32> {
    (1..=MAX_CHILDREN).find(|n| child_window(*n) == window)
}

/// The lowest child number that is not open, if fewer than five are.
pub fn next_free_child(is_open: impl Fn(Window) -> bool) -> Option<u32> {
    (1..=MAX_CHILDREN).find(|n| !is_open(child_window(*n)))
}

/// `font_size.lg` of the tokens: window and section titles.
const FONT_LG: f32 = 18.0;
pub const MAIN_TITLE: &str = about::APP_NAME;

pub fn editor_window() -> Window {
    Window::named("editor")
}

pub fn editor_options() -> Options {
    Options::new("Editor").size(900, 640).min_size(480, 320)
}

pub fn layout_window() -> Window {
    Window::named("layout")
}

pub fn layout_options() -> Options {
    Options::new("Layout Demo")
        .size(900, 680)
        .min_size(480, 360)
}

pub const WEB_TITLE: &str = "Web View";

pub fn web_window() -> Window {
    Window::named("webview")
}

pub fn web_options() -> Options {
    Options::new(WEB_TITLE).size(1000, 720).min_size(640, 420)
}

pub fn terminal_window() -> Window {
    Window::named("terminal")
}

pub fn terminal_options() -> Options {
    Options::new("Terminal").size(900, 600).min_size(480, 300)
}

pub fn charts_window() -> Window {
    Window::named("charts")
}

pub fn charts_options() -> Options {
    Options::new("Charts").size(980, 760).min_size(640, 560)
}

pub fn images_window() -> Window {
    Window::named("images")
}

pub fn images_options() -> Options {
    Options::new("Images").size(900, 640).min_size(480, 360)
}

/// What the latest presented frame of the main window was built from: when its first pass began,
/// the window size and whether the stress tree was in it.
#[derive(Debug, Clone, Copy)]
pub struct FrameInfo {
    pub started: Instant,
    /// `App::paint` of the heartbeat, while the frame is drawn (before it is presented).
    pub drawn: Instant,
    /// Start of the next frame of the main window, once this one has been presented.
    pub presented: Instant,
    pub size: (f32, f32),
    pub stress: bool,
    pub leaf: u64,
}

pub fn about_window() -> Window {
    Window::named("about")
}

pub fn about_options() -> Options {
    Options::new(about::WINDOW_TITLE)
        .size(460, 580)
        .resizable(false)
}

pub fn main_options(config: &Config, keymap: &Keymap) -> Options {
    let custom = config
        .theme_file
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok());
    let palette = theme::palette(
        ThemeChoice::System,
        custom.as_deref(),
        platform::system_accent(),
    );
    let (light, dark) = (palette.light, palette.dark);
    Options {
        fonts: fonts::font_set(!config.no_embedded_fonts),
        keymap: keymap.clone(),
        // The appearance follows the system and switches live (the default, `Appearance::System`).
        integrated_title_bar: !config.native_titlebar,
        ..Options::new(MAIN_TITLE)
            .size(1024, 768)
            .min_size(800, 560)
            .themes(light, dark)
    }
}

/// Children are frameless and transparent: custom buttons, rounded corners, translucent fill.
pub fn child_options(n: u32) -> Options {
    let options = Options::new(child_title(n))
        .size(400, 300)
        .decorations(false)
        .transparent(true);
    match platform::cascade(MAIN_TITLE, n, 400.0, 300.0) {
        Some((x, y)) => options.position(x as f32, y as f32),
        None => options,
    }
}

pub fn fonts_options() -> Options {
    Options::new("Fonts").size(720, 560)
}

/// Where a command can open windows: `App::update` (collects requests) or a frame (`Ui`).
pub trait Host {
    fn is_open(&self, window: Window) -> bool;
    fn open(&mut self, window: Window, options: Options);
    fn quit(&mut self);
}

impl Host for Ui<'_> {
    fn is_open(&self, window: Window) -> bool {
        self.is_window_open(window)
    }
    fn open(&mut self, window: Window, options: Options) {
        self.open_window(window, options);
    }
    fn quit(&mut self) {
        Ui::quit(self);
    }
}

struct UpdateHost<'a> {
    windows: &'a [Window],
    outcome: &'a mut Outcome,
}

impl Host for UpdateHost<'_> {
    fn is_open(&self, window: Window) -> bool {
        self.windows.contains(&window)
    }
    fn open(&mut self, window: Window, options: Options) {
        self.outcome.open.push((window, options));
    }
    fn quit(&mut self) {
        self.outcome.quit = true;
    }
}

enum RowAction {
    CopyName,
    CopyJson,
    Delete,
}

/// A system file dialog that a command asks the main window to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    Export,
    Import,
    Folder,
    /// Choose a CSV or Markdown file for the Files page.
    OpenFile,
}

/// What `App::update` asks the framework to do.
#[derive(Default)]
pub struct Outcome {
    pub quit: bool,
    pub open: Vec<(Window, Options)>,
    pub close: Vec<Window>,
}

/// Timing of the latest list query (load or search).
#[derive(Debug)]
pub struct QueryTrack {
    pub seq: u64,
    pub requested: Instant,
    /// Rows the query is expected to return (the limit or the whole table), when known.
    pub expected: Option<usize>,
    /// First chunk applied to the list.
    pub first_update: Option<Instant>,
    /// The worker finished: (when, rows, worker query time). Stamped on the worker thread.
    pub done: Option<(Instant, usize, f64)>,
    /// First painted frame after the first chunk was applied.
    pub visible: Option<Instant>,
    /// First painted frame after the last chunk was applied.
    pub done_visible: Option<Instant>,
}

#[derive(Debug)]
pub struct HttpTrack {
    pub gen_id: u64,
    pub requested: Instant,
    pub applied: Option<Instant>,
    /// The worker finished fetching and parsing (stamped on the worker thread).
    pub done_at: Option<Instant>,
    pub visible: Option<Instant>,
    pub fetch_ms: f64,
    pub parse_ms: f64,
    pub bytes: usize,
    pub rows: usize,
}

#[derive(Debug, Default)]
pub struct Progress {
    pub gen_id: u64,
    pub total: usize,
    pub done: usize,
    pub failed: usize,
    pub bytes: usize,
    pub started: Option<Instant>,
    /// When the worker answered the last request.
    pub last_at: Option<Instant>,
    pub finished: Option<Instant>,
    /// First painted frame after the last answer was applied.
    pub visible: Option<Instant>,
}

/// Timing of the latest grid sort.
#[derive(Debug)]
pub struct SortTrack {
    pub seq: u64,
    pub requested: Instant,
    pub column: usize,
    pub rows: usize,
    /// When the sort thread finished.
    pub done_at: Option<Instant>,
    /// First painted frame after the new order was applied.
    pub visible: Option<Instant>,
}

#[derive(Debug)]
pub struct InsertDone {
    /// When the worker finished the transaction.
    pub at: Instant,
    pub inserted: usize,
    pub insert_ms: f64,
    /// First painted frame after the result was applied.
    pub visible: Option<Instant>,
}

/// Timing of the latest navigation: from the call to the first presented frame of the new route.
#[derive(Debug)]
pub struct NavTrack {
    pub requested: Instant,
    pub route: Route,
    /// A pass of the main window drew the new route (set while building the frame).
    pub built: bool,
    pub visible: Option<Instant>,
}

/// A sidebar toggle in flight (the `sidebar-toggle` scenario): from the command to the first
/// presented frame that shows the width changing.
#[derive(Debug, Clone, Copy)]
pub struct SidebarProbe {
    pub sent: Instant,
    pub from_px: f32,
    pub visible: Option<Instant>,
}

/// A theme change in flight: from the trigger until every window has presented a frame that
/// was drawn with the new background (the `theme-switch` scenario).
#[derive(Debug)]
pub struct ThemeTrack {
    pub requested: Instant,
    /// The background before the change: a frame with another one has started to change.
    pub from: Option<Color>,
    pub expected: Color,
    /// First presented frame per window that differs from `from`: cpui fades the theme in.
    pub started: [Option<Instant>; 1 + MAX_CHILDREN as usize],
    pub seen: [Option<Instant>; 1 + MAX_CHILDREN as usize],
}

/// A synthetic click or keystroke of the `input-latency` scenario, timed until a frame shows it.
#[derive(Debug, Clone, Copy)]
pub struct InputProbe {
    pub sent: Instant,
    pub effect: InputEffect,
    pub visible: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
pub enum InputEffect {
    /// The grid's selection is this row.
    Row(usize),
    /// The search text is at least this long.
    SearchLen(usize),
}

/// State of the Settings page. Created on each visit and dropped when the user leaves: the page
/// is rebuilt, unlike Home, which keeps its search text, selection and scroll position.
#[derive(Debug, Default)]
pub struct SettingsPage {
    pub note: String,
    /// "Launch at login" as the LaunchAgent folder had it when the page was built.
    pub launch: Option<bool>,
    /// What the last toggle said went wrong.
    pub launch_error: Option<String>,
}

pub struct Bench {
    pub cfg: Config,
    started: bool,
    pub first_frame_ms: Option<f64>,
    pub search: String,
    pub source: Source,
    pub source_version: u64,
    pub table_rows: Option<i64>,
    pub waker: Option<Waker>,

    db: Option<DbHandle>,
    db_rx: Option<Receiver<db::Msg>>,
    pub db_status: String,
    /// What the status bar says when nothing is running: the last operation and its time.
    pub last_op: String,
    pub track: Option<QueryTrack>,
    pub insert_requested: Option<Instant>,
    pub insert_done: Option<InsertDone>,

    http: Option<HttpHandle>,
    http_rx: Option<Receiver<http::Msg>>,
    pub http_status: String,
    pub http_track: Option<HttpTrack>,
    pub progress: Progress,
    pub http_error: Option<String>,

    update_tx: Sender<update::Report>,
    update_rx: Receiver<update::Report>,
    install_tx: Sender<update::InstallResult>,
    install_rx: Receiver<update::InstallResult>,
    /// A verified download that "Install and Relaunch" can install.
    update_pending: Option<update::Pending>,
    update_installing: bool,
    pub update_status: String,
    pub update_requested: Option<Instant>,
    pub update_report: Option<(Instant, update::Report)>,
    pub update_visible: Option<Instant>,

    tray: Option<Tray>,
    tray_anim: Anim,
    ticker: Option<Ticker>,
    /// Times the tray image was replaced (the `tray-anim` scenario counts these).
    pub tray_icon_updates: usize,
    /// The `tray-anim` scenario's stand-in for a long task, and its progress.
    pub synthetic_work: bool,
    pub synthetic_pct: u8,
    menu: Option<AppMenu>,
    hotkey: Option<Hotkey>,
    pub keymap: Keymap,
    pub cmd_tx: Sender<Cmd>,
    cmd_rx: Receiver<Cmd>,
    pub router: Router,
    pub ed: EditorState,
    pub images: ImagesState,
    pub charts: ChartsState,
    pub charts_seen: bool,
    pub terminal: TerminalState,
    pub terminal_seen: bool,
    pub web: WebState,
    pub web_seen: bool,
    pub files: FilesState,
    import_tx: Sender<import::Msg>,
    import_rx: Receiver<import::Msg>,
    /// An image pasted into the editor window (shown, never saved).
    pub pasted: Option<cpui::Bitmap>,
    /// A dialog a command asked for: the next main-window frame shows it.
    pub dialog_request: Option<DialogKind>,
    /// The routing sidebar: shown or hidden, its width when shown, the width to come back to after
    /// a drag collapsed it, and the width the latest frame drew (it animates).
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    sidebar_restore: f32,
    pub sidebar_px: f32,
    pub sidebar_probe: Option<SidebarProbe>,
    reduce_motion: Option<bool>,
    /// "Increase contrast" in System Settings: the System theme then shows High Contrast.
    increase_contrast: bool,
    was_focused: bool,
    /// The motion tokens of the theme in effect, and the Reduce Motion state the themes were last
    /// built for.
    pub motion: Tokens,
    /// `Theme::motion` of the themes handed to cpui (0 with Reduce Motion).
    pub widget_motion: f32,
    reduce_applied: bool,
    /// The banner on screen (its text) and when it appeared; rows that appeared after an empty list.
    banner_since: Option<(String, Instant)>,
    rows_fade: Option<Instant>,
    crash_at: Option<Instant>,
    had_rows: bool,
    /// Presented-frame count when Reduce Motion was last read from the system.
    reduce_polled: u64,
    /// A panic on a background thread, shown as a banner until dismissed (`crash.rs`).
    pub crash: Option<PanicReport>,
    /// The first presented frame that drew the banner, and the one before drawing it.
    pub crash_visible: Option<Instant>,
    crash_drawn: bool,
    /// System notifications; none in scenarios (they would add a permission prompt and the cost
    /// of a notification to the numbers) and in unit tests.
    alerts: Option<Alerts>,
    /// The row (of the sorted view) and its name that the "Delete Row" confirmation is about.
    pub pending_delete: Option<(usize, String)>,
    /// Folder chosen in Settings: where the Export dialog starts.
    pub export_dir: Option<std::path::PathBuf>,
    pub images_seen: bool,
    pub layout_rtl: bool,
    pub layout_seen: bool,
    /// The 5,000-node tree of `layout-stress` while it is shown, with its first leaf's number.
    pub stress: Option<u64>,
    pass: Option<(Instant, (f32, f32), bool, u64)>,
    pub last_frame: Option<FrameInfo>,
    pub frame_count: u64,
    /// The latest `main_ui` pass is the first of its frame (set before `scenario_step`).
    pub new_frame: bool,
    pub input_probes: Vec<InputProbe>,
    /// The grid's rectangle in the latest Home pass, the selection it drew and the search text.
    pub table_rect: Option<Rect>,
    selected_seen: Option<usize>,
    search_seen: usize,
    pub settings: Option<SettingsPage>,
    /// Where the "Launch at login" agent file goes (a temporary folder in tests).
    pub login_dir: std::path::PathBuf,
    /// The child window count the Dock badge shows.
    badge_shown: usize,
    pub dock_menu: bool,
    /// The dummy API token in the Keychain (Settings).
    pub token: TokenState,
    pub nav: Option<NavTrack>,
    /// The last row the Home grid built in its latest frame, and the value kept while another
    /// route is shown (cpui drops the scroll state of a grid that is not drawn).
    home_rows: Option<usize>,
    home_saved: Option<usize>,
    /// Frames left that the grid shows a stand-in selection, and the real selection to return to.
    home_restore: Option<(u8, Option<usize>)>,
    /// Horizontal scroll collected for a trackpad swipe, and when it last grew.
    swipe: f32,
    swipe_at: Option<Instant>,
    swiped: bool,
    pub recent: Vec<(String, Cmd)>,
    /// The selected row of the grid, as a row of the sorted view.
    pub selected: Option<usize>,
    /// The grid's sort (header clicks) and the order the sort thread produced for it.
    pub sort: Option<Sort>,
    pub order: Option<Vec<u32>>,
    sort_seq: u64,
    sort_tx: Sender<grid::Sorted>,
    sort_rx: Receiver<grid::Sorted>,
    pub sort_track: Option<SortTrack>,
    /// A new order arrived: the next frame scrolls the list to its first row.
    sorted_to_top: bool,
    /// Widths of the resizable columns (negative: the declared width).
    pub col_widths: Vec<f32>,
    chord: Option<Instant>,
    focus_search: bool,
    pending_theme: Option<ThemeChoice>,
    pub theme_choice: ThemeChoice,
    /// Tokens of the `--theme-file`, while they are the active theme.
    custom_theme: Option<String>,
    theme_watch: Option<theme::FileWatch>,
    theme_dirty: bool,
    accent: Option<Color>,
    /// The background each window's latest pass drew with: main, then children 1 to 5.
    pub window_bg: [Option<Color>; 1 + MAX_CHILDREN as usize],
    pub theme_track: Option<ThemeTrack>,
    pub is_dark: bool,
    pub zoom: f32,
    applied_zoom: f32,
    pub child_rows: [Option<(i64, String)>; MAX_CHILDREN as usize],
    child_ui_calls: [u32; MAX_CHILDREN as usize],
    pub vibrancy: [bool; MAX_CHILDREN as usize],
    announced: Vec<Window>,
    pub fonts_seen: bool,
    pub about_seen: bool,
    pub editor_seen: bool,
    about_icon: Option<cpui::Bitmap>,
    pub state_run: Option<crate::scenario::StateRun>,
    pub tray_error: Option<String>,
    pub tray_clicks: u32,
    pub hidden_by_tray: bool,
    /// Hidden from the Dock and the app switcher (accessory activation policy).
    pub dock_hidden: bool,
    /// "Keep Running When Closed": closing the main window keeps the process and tray.
    pub keep_running: bool,
    /// The activation policy now in force: accessory (no Dock icon, no menu bar) or regular.
    applied_accessory: bool,

    pub frames: FrameRecorder,
    /// Start time of the frame the latest main-window `ui` pass belongs to (`Ui::elapsed`).
    frame_stamp: std::time::Duration,
    counted_stamp: Option<std::time::Duration>,
    /// Paint times of the frames (main and children) drawn since the main window's last frame
    /// began: their marks become presented-frame times when the next main frame starts.
    drawn_stamps: Vec<Instant>,
    /// Display-link ticks, recorded while a scenario that times frames runs.
    vsync: Option<metrics::Vsync>,
    pub refresh_ms: f64,
    pub child_first_ui: [Option<Instant>; MAX_CHILDREN as usize],
    /// First presented frame of each child window.
    pub child_presented: [Option<Instant>; MAX_CHILDREN as usize],
    child_requested: [Option<Instant>; MAX_CHILDREN as usize],
    pub scenario: Option<Run>,
    pub want_quit: bool,
    /// The app menu's Quit in tray-only mode: close every window, keep the process.
    close_all: bool,
    heartbeat: Instant,
}

/// Open child windows once `outcome` is applied: `windows` is the list from before the pass.
pub fn children_after(windows: &[Window], outcome: &Outcome) -> usize {
    (1..=MAX_CHILDREN)
        .map(child_window)
        .filter(|child| windows.contains(child) || outcome.open.iter().any(|(w, _)| w == child))
        .filter(|child| !outcome.close.contains(child))
        .count()
}

impl Bench {
    pub fn new(cfg: Config, keymap: Keymap) -> Bench {
        let source = if cfg.placeholder {
            Source::Placeholder
        } else {
            Source::rows(Vec::new())
        };
        let keep_running = cfg.keep_running;
        let (update_tx, update_rx) = channel();
        let (install_tx, install_rx) = channel();
        let (cmd_tx, cmd_rx) = channel();
        let (sort_tx, sort_rx) = channel();
        let (import_tx, import_rx) = channel();
        let start_route = cfg.route.unwrap_or(Route::Home);
        let editor_dir = cfg.editor_dir.clone();
        let images_dir = cfg.images_dir.clone();
        let files_dir = cfg.files_dir.clone();
        let charts_db = cfg.db.clone();
        let chart_decimate = cfg.chart_decimate;
        let cfg_sidebar_collapsed = cfg.sidebar_collapsed;
        Bench {
            cfg,
            started: false,
            first_frame_ms: None,
            search: String::new(),
            source,
            source_version: 0,
            table_rows: None,
            waker: None,
            db: None,
            db_rx: None,
            db_status: "database: idle".into(),
            last_op: String::new(),
            track: None,
            insert_requested: None,
            insert_done: None,
            http: None,
            http_rx: None,
            http_status: "http: idle".into(),
            http_track: None,
            progress: Progress::default(),
            http_error: None,
            update_tx,
            update_rx,
            install_tx,
            install_rx,
            update_pending: None,
            update_installing: false,
            update_status: "updates: not checked".into(),
            update_requested: None,
            update_report: None,
            update_visible: None,
            tray: None,
            tray_anim: Anim::default(),
            ticker: None,
            tray_icon_updates: 0,
            synthetic_work: false,
            synthetic_pct: 0,
            menu: None,
            hotkey: None,
            keymap,
            cmd_tx,
            cmd_rx,
            router: Router::new(start_route),
            ed: EditorState::new(editor_dir),
            images: ImagesState::new(images_dir),
            charts: ChartsState::new(charts_db, chart_decimate),
            charts_seen: false,
            terminal: TerminalState::new(),
            terminal_seen: false,
            web: WebState::new(),
            web_seen: false,
            files: FilesState::new(files_dir),
            images_seen: false,
            import_tx,
            import_rx,
            pasted: None,
            dialog_request: None,
            sidebar_open: !cfg_sidebar_collapsed,
            sidebar_width: SIDEBAR_WIDTH,
            sidebar_restore: SIDEBAR_WIDTH,
            sidebar_px: if cfg_sidebar_collapsed {
                0.0
            } else {
                SIDEBAR_WIDTH
            },
            sidebar_probe: None,
            reduce_motion: None,
            increase_contrast: false,
            was_focused: false,
            motion: Tokens::from_json(theme::LIGHT),
            widget_motion: cpui::Theme::light().motion,
            reduce_applied: false,
            banner_since: None,
            rows_fade: None,
            crash_at: None,
            had_rows: false,
            reduce_polled: 0,
            crash: None,
            crash_visible: None,
            crash_drawn: false,
            alerts: None,
            pending_delete: None,
            export_dir: None,
            layout_rtl: false,
            layout_seen: false,
            stress: None,
            pass: None,
            last_frame: None,
            frame_count: 0,
            new_frame: false,
            input_probes: Vec::new(),
            table_rect: None,
            selected_seen: None,
            search_seen: 0,
            settings: (start_route == Route::Settings).then(SettingsPage::default),
            login_dir: login::agents_dir(),
            badge_shown: 0,
            dock_menu: false,
            token: TokenState::new(keychain::SERVICE),
            nav: None,
            home_rows: None,
            home_saved: None,
            home_restore: None,
            swipe: 0.0,
            swipe_at: None,
            swiped: false,
            recent: Vec::new(),
            selected: Some(0),
            sort: None,
            order: None,
            sort_seq: 0,
            sort_tx,
            sort_rx,
            sort_track: None,
            sorted_to_top: false,
            col_widths: Vec::new(),
            chord: None,
            focus_search: false,
            pending_theme: None,
            theme_choice: ThemeChoice::System,
            custom_theme: None,
            theme_watch: None,
            theme_dirty: false,
            accent: None,
            window_bg: [None; 1 + MAX_CHILDREN as usize],
            theme_track: None,
            is_dark: false,
            zoom: 1.0,
            applied_zoom: 1.0,
            child_rows: Default::default(),
            child_ui_calls: [0; MAX_CHILDREN as usize],
            vibrancy: [false; MAX_CHILDREN as usize],
            announced: Vec::new(),
            fonts_seen: false,
            about_seen: false,
            editor_seen: false,
            about_icon: None,
            state_run: None,
            tray_error: None,
            tray_clicks: 0,
            hidden_by_tray: false,
            dock_hidden: false,
            keep_running,
            applied_accessory: false,
            frames: FrameRecorder::default(),
            frame_stamp: std::time::Duration::ZERO,
            counted_stamp: None,
            drawn_stamps: Vec::new(),
            vsync: None,
            refresh_ms: 1000.0 / 60.0,
            child_first_ui: Default::default(),
            child_presented: Default::default(),
            child_requested: Default::default(),
            scenario: None,
            want_quit: false,
            close_all: false,
            heartbeat: Instant::now(),
        }
    }

    // ---- update ---------------------------------------------------------------------------

    /// The body of `App::update`, free of `AppControl` so tests can call it.
    pub fn update_core(&mut self, windows: &[Window], waker: &Waker, reopened: bool) -> Outcome {
        let mut outcome = Outcome::default();
        if !self.started {
            self.started = true;
            // Taken first: the first frame is already presented when the first `update` runs.
            let first_frame_ms = metrics::since_process_start_ms();
            self.first_frame_ms = Some(first_frame_ms);
            if self.cfg.exit_after_first_frame {
                println!("FIRST_FRAME_MS={first_frame_ms:.1}");
                crate::flush_stdout();
                outcome.quit = true;
                return outcome;
            }
            self.waker = Some(waker.clone());
            crash::set_waker(waker.clone());
            instance::set_waker(waker.clone());
            if let Some(path) = self.cfg.theme_file.clone() {
                self.use_theme_file(&path);
            }
            // cpui draws on demand: after a hot patch, ask for a frame so the new code runs.
            #[cfg(feature = "hot-reload")]
            {
                let waker = waker.clone();
                subsecond::register_handler(std::sync::Arc::new(move || waker.wake()));
            }
            if self.cfg.tray {
                self.create_desktop_integration(waker);
                if self.cfg.scenario.is_none() {
                    self.alerts = Some(Alerts::new(about::APP_NAME, waker.clone()));
                }
            }
            self.dock_hidden = self.cfg.tray_only;
            self.refresh_ms = metrics::refresh_interval_ms();
            self.begin_scenario();
            self.begin_state();
            if let Some(path) = self.cfg.open.clone() {
                self.files.set_waker(waker.clone());
                self.files.open(path);
            }
            // The grid starts with the first rows of the database, in scenarios too (as in the
            // other apps, so all measure the same screen); screenshot states load their own.
            if self.cfg.db.is_some() && self.cfg.state.is_none() {
                self.start_query_limit(None, Some(INITIAL_ROWS));
            }
        }

        for window in self.announced.iter().filter(|w| !windows.contains(w)) {
            log::info!("window closed: {window:?}");
        }
        self.announced.retain(|window| windows.contains(window));
        // Closing the Web View window drops the native view.
        if self.web.has_view() && !self.web.in_main && !windows.contains(&web_window()) {
            self.web = WebState::new();
            self.web_seen = false;
        }
        // Closing the Terminal window ends its shell.
        if self.terminal.term.is_some()
            && !self.terminal.in_main
            && !windows.contains(&terminal_window())
        {
            self.terminal = TerminalState::new();
            self.terminal_seen = false;
        }
        self.drain();
        self.idle_step();
        self.tray_anim_step();

        let main_open = windows.contains(&Window::MAIN);
        let commands: Vec<Cmd> = self.cmd_rx.try_iter().collect();
        for command in commands {
            match command {
                Cmd::Show => self.show_main(main_open, &mut outcome),
                Cmd::Hide => self.hide_main(main_open, &mut outcome),
                Cmd::ToggleMain if main_open => self.hide_main(main_open, &mut outcome),
                Cmd::ToggleMain => self.show_main(main_open, &mut outcome),
                other => {
                    let mut host = UpdateHost {
                        windows,
                        outcome: &mut outcome,
                    };
                    self.apply_cmd(other, &mut host);
                }
            }
        }
        self.apply_pending_links(main_open, &mut outcome);
        // A click on the "insert finished" notification is "Show": the window and the list.
        if self.alerts.as_ref().is_some_and(Alerts::clicked) {
            self.navigate(Route::Home);
            self.show_main(main_open, &mut outcome);
        }
        if reopened && !main_open {
            self.show_main(main_open, &mut outcome);
        }
        // `windows` is the list from before this update: count what the commands just opened or
        // closed, or "Show" from the tray would quit the app (it sees no main window, not hidden).
        let main_after = (main_open && !outcome.close.contains(&Window::MAIN))
            || outcome
                .open
                .iter()
                .any(|(window, _)| *window == Window::MAIN);
        // Tray-only mode: the main window closed by the user (button, Cmd+W) or Quit from the
        // app menu closes the other windows too, and the app stays in the tray as if hidden.
        let stay = self.dock_hidden || self.keep_running;
        if self.close_all || (stay && !main_after && !self.hidden_by_tray) {
            for window in windows {
                if !outcome.close.contains(window) {
                    outcome.close.push(*window);
                }
            }
            self.hidden_by_tray = true;
        }
        self.close_all = false;
        if self.cfg.tray {
            let open = windows.len()
                + outcome
                    .open
                    .iter()
                    .filter(|(window, _)| !windows.contains(window))
                    .count();
            let accessory = want_accessory(self.dock_hidden, open);
            if accessory != self.applied_accessory {
                self.apply_dock_policy(accessory);
            }
        }
        if self.cfg.tray && self.cfg.scenario.is_none() {
            let open = children_after(windows, &outcome);
            if open != self.badge_shown {
                self.badge_shown = open;
                dock::set_badge(open);
                if std::env::var_os("CPUI_BENCH_TRACE").is_some() {
                    eprintln!("dock badge: {:?}", dock::badge());
                }
            }
        }
        let children_left = next_free_child(|window| windows.contains(&window)).is_some();
        let busy = self.busy();
        let percent = self.work_percent();
        if let Some(tray) = &self.tray {
            if let Some(look) = self.tray_anim.step(Instant::now(), busy, percent)
                && tray.show(&look)
            {
                self.tray_icon_updates += 1;
            }
            tray.set_window_state(
                !self.hidden_by_tray,
                children_left,
                !self.tray_anim.active(),
            );
            tray.set_dock_hidden(self.dock_hidden);
            tray.set_keep_running(self.keep_running);
            if let Some(ticker) = &mut self.ticker {
                ticker.set(self.tray_anim.active());
            }
        }
        if let Some(menu) = &self.menu {
            menu.sync(&MenuState {
                insert_enabled: !self.insert_busy(),
                dark: self.is_dark,
                theme: self.menu_theme(),
                dock_hidden: self.dock_hidden,
                sidebar_open: self.sidebar_open,
                recent: self.recent.iter().map(|(label, _)| label.clone()).collect(),
            });
        }
        let after: &[Window] = if main_after { &[Window::MAIN] } else { &[] };
        if should_quit(
            after,
            self.hidden_by_tray,
            self.dock_hidden || self.keep_running,
        ) || self.want_quit
        {
            log::info!(
                "quit: {}",
                if self.want_quit {
                    "requested (scenario finished or update installed)"
                } else {
                    "the main window closed"
                }
            );
            outcome.quit = true;
        }
        outcome
    }

    /// Switches the activation policy. Windows, the tray icon and the global hotkey are untouched
    /// by the change; a regular app is also brought forward so its menu bar shows.
    fn apply_dock_policy(&mut self, accessory: bool) {
        let reason = match (accessory, self.dock_hidden) {
            (true, _) => "Hide from Dock is on and the last window closed",
            (false, true) => {
                "a window is open in tray-only mode (the menu bar needs a regular app)"
            }
            (false, false) => "Hide from Dock is off",
        };
        // Whatever the system says, do not retry on every update.
        self.applied_accessory = accessory;
        if platform::set_dock_hidden(accessory) {
            log::info!(
                "activation policy: {}: {reason}",
                if accessory { "accessory" } else { "regular" }
            );
            if !accessory {
                platform::activate();
            }
        } else {
            log::error!("the system refused the activation policy change ({reason})");
        }
    }

    fn show_main(&mut self, main_open: bool, outcome: &mut Outcome) {
        // An accessory app becomes a regular one in this same update and is activated then;
        // activating it before that change makes macOS drop the second request.
        if self.cfg.tray && !self.applied_accessory {
            platform::activate();
        }
        if !main_open {
            outcome
                .open
                .push((Window::MAIN, main_options(&self.cfg, &self.keymap)));
        }
        self.hidden_by_tray = false;
    }

    /// Handles what the second launch and the system's URL events queued: bring the main window
    /// forward, then follow a `battle-cpui://` link (the row's page, or a route).
    fn apply_pending_links(&mut self, main_open: bool, outcome: &mut Outcome) {
        self.apply_links(instance::take_pending(), main_open, outcome);
    }

    pub fn apply_links(&mut self, lines: Vec<String>, main_open: bool, outcome: &mut Outcome) {
        for line in lines {
            self.show_main(main_open, outcome);
            // A file the system asked this app to open (Finder, `open -a`, the Dock icon).
            log::info!("system request: {line}");
            if let Some(path) = line.strip_prefix("file ") {
                self.open_file_event(std::path::PathBuf::from(path));
                continue;
            }
            let Some(link) = line.strip_prefix("open ").and_then(instance::parse_link) else {
                continue;
            };
            match link {
                Link::Row(id) => {
                    // A row that is not loaded yet: load the list so the page can show it.
                    if self.find_row(id).is_none() && self.cfg.db.is_some() {
                        self.start_query(None);
                    }
                    self.navigate(Route::Item(id));
                }
                Link::Route(route) => self.navigate(route),
            }
            println!(
                "LINK_OPENED={} ROUTE={}",
                line.trim_start_matches("open "),
                self.router.current().path()
            );
            crate::flush_stdout();
        }
    }

    /// Shows a CSV or Markdown file in the Files route.
    fn open_file_event(&mut self, path: std::path::PathBuf) {
        println!("FILE_OPENED={}", path.display());
        crate::flush_stdout();
        self.show_file(path);
    }

    /// Opens `path` on the Files page (File > Open File…, a drop, the Finder).
    fn show_file(&mut self, path: std::path::PathBuf) {
        if let Some(waker) = self.waker.clone() {
            self.files.set_waker(waker);
        }
        self.navigate(Route::Files);
        self.files.open(path);
    }

    fn hide_main(&mut self, main_open: bool, outcome: &mut Outcome) {
        if main_open {
            outcome.close.push(Window::MAIN);
            self.hidden_by_tray = true;
        }
    }

    pub fn set_appearance(&mut self, appearance: Appearance) {
        self.pending_theme = Some(match appearance {
            Appearance::Light => ThemeChoice::Light,
            Appearance::Dark => ThemeChoice::Dark,
            _ => ThemeChoice::System,
        });
    }

    /// Switches to a View > Theme choice (applied at the start of the next main-window pass).
    pub fn set_theme(&mut self, choice: ThemeChoice) {
        self.pending_theme = Some(choice);
        self.nudge();
    }

    /// Changes "Keep Running When Closed" and saves it to `settings.json` in the data folder.
    pub fn set_keep_running(&mut self, on: bool) {
        self.keep_running = on;
        match &self.cfg.data_dir {
            Some(dir) => match crate::settings::save_keep_running(dir, on) {
                Ok(()) => log::info!("setting keep_running = {on} saved"),
                Err(error) => log::error!("could not save settings.json: {error}"),
            },
            None => log::info!("setting keep_running = {on} (not saved)"),
        }
        self.nudge();
    }

    /// Starts reading and watching `path` as the active theme.
    pub fn use_theme_file(&mut self, path: &std::path::Path) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        match theme::FileWatch::start(path, waker) {
            Ok(watch) => self.theme_watch = Some(watch),
            Err(error) => log::error!("cannot watch {}: {error}", path.display()),
        }
        self.reload_theme_file(path);
    }

    fn reload_theme_file(&mut self, path: &std::path::Path) {
        match std::fs::read_to_string(path) {
            Ok(text) if serde_json::from_str::<serde_json::Value>(&text).is_ok() => {
                self.custom_theme = Some(text);
                self.theme_dirty = true;
                self.nudge();
            }
            // A half-written file: keep the current theme, the next change event retries.
            Ok(_) => {}
            Err(error) => log::error!("cannot read {}: {error}", path.display()),
        }
    }

    fn drain_theme_file(&mut self) {
        let Some(watch) = &self.theme_watch else {
            return;
        };
        if watch.changes.try_iter().count() > 0 {
            let path = watch.path.clone();
            self.reload_theme_file(&path);
        }
    }

    /// Applies a pending theme change, a reloaded token file or a new system accent to cpui. The
    /// theme is shared by every window, so this runs once, from the main window's pass.
    fn apply_theme(&mut self, ui: &mut Ui<'_>) {
        if let Some(choice) = self.pending_theme.take() {
            self.theme_choice = choice;
            self.custom_theme = None;
            self.theme_dirty = true;
            self.nudge();
        }
        // The accent can change in System Settings while the app runs; cpui gets no event for it.
        if self.cfg.tray {
            let accent = platform::system_accent();
            if accent != self.accent {
                self.accent = accent;
                self.theme_dirty = true;
            }
        }
        // Reduce Motion, Increase contrast and Show scroll bars have no event here: read them about
        // every half second while frames are drawn, and when the window becomes active.
        let focused = ui.window_focused();
        let activated = focused && !self.was_focused;
        self.was_focused = focused;
        if activated || self.frame_count >= self.reduce_polled + 30 {
            self.reduce_polled = self.frame_count;
            self.reduce_motion = None;
            if self.cfg.tray {
                crate::scrollbar::set_legacy(platform::scrollers_always_visible());
                let contrast = platform::increase_contrast();
                if contrast != self.increase_contrast {
                    self.increase_contrast = contrast;
                    self.theme_dirty = true;
                }
            }
        }
        let reduce = self.reduce_now();
        if reduce != self.reduce_applied {
            self.reduce_applied = reduce;
            self.theme_dirty = true;
        }
        if std::mem::take(&mut self.theme_dirty) {
            let choice = self.theme_choice.shown(self.increase_contrast);
            let mut palette = theme::palette(choice, self.custom_theme.as_deref(), self.accent);
            self.motion = Tokens::from_json(self.custom_theme.as_deref().unwrap_or(
                match (choice, palette.appearance) {
                    (ThemeChoice::HighContrast, _) => theme::HIGH_CONTRAST,
                    (_, Appearance::Dark) => theme::DARK,
                    _ => theme::LIGHT,
                },
            ));
            // cpui animates its widgets over `Theme::motion`; 0 turns every one of them off.
            if reduce {
                palette.light.motion = 0.0;
                palette.dark.motion = 0.0;
            }
            self.widget_motion = palette.light.motion;
            ui.set_themes(palette.light, palette.dark);
            ui.set_appearance(palette.appearance);
        }
    }

    /// Reduce Motion is on (System Settings, or `--reduce-motion`).
    pub fn reduce_now(&mut self) -> bool {
        self.cfg.reduce_motion
            || *self
                .reduce_motion
                .get_or_insert_with(platform::reduce_motion)
    }

    /// The checked View > Theme item: none while a token file is the active theme.
    pub fn menu_theme(&self) -> Option<ThemeChoice> {
        self.custom_theme.is_none().then_some(self.theme_choice)
    }

    /// A database write or an HTTP fetch is running (the tray shows its busy icon).
    pub fn busy(&self) -> bool {
        let fetching = self
            .http_track
            .as_ref()
            .is_some_and(|track| track.applied.is_none() && self.http_error.is_none());
        let many = self.progress.total > 0 && self.progress.finished.is_none();
        self.insert_busy() || fetching || many || self.synthetic_work
    }

    /// Progress of the running work in percent, when it is known: rows written, bytes read,
    /// requests answered, or the `tray-anim` scenario's linear stand-in.
    fn work_percent(&self) -> Option<u8> {
        if self.synthetic_work {
            return Some(self.synthetic_pct);
        }
        if self.insert_busy() {
            return crate::work::DB.percent();
        }
        if self.progress.total > 0 && self.progress.finished.is_none() {
            let answered = self.progress.done + self.progress.failed;
            return Some((answered * 100 / self.progress.total).min(100) as u8);
        }
        if self.busy() {
            return crate::work::HTTP.percent();
        }
        None
    }

    /// The status bar's text: counts, then what is running or the last operation.
    fn status_text(&self) -> String {
        let rows = format!("{} rows", thousands(self.source.len()));
        let loading = self.track.as_ref().filter(|track| track.done.is_none());
        let fetching = self
            .http_track
            .as_ref()
            .is_some_and(|track| track.applied.is_none() && self.http_error.is_none());
        let tail = if let Some(track) = loading {
            match track.expected {
                Some(expected) => format!("Loading {} rows…", thousands(expected)),
                None => "Searching…".to_string(),
            }
        } else if self.insert_busy() {
            "Inserting 10,000 rows…".to_string()
        } else if fetching {
            "Fetching items…".to_string()
        } else if self.progress.total > 0 && self.progress.finished.is_none() {
            format!(
                "Fetching {} requests… {} done",
                self.progress.total,
                self.progress.done + self.progress.failed
            )
        } else {
            self.last_op.clone()
        };
        if tail.is_empty() {
            rows
        } else {
            format!("{rows} · {tail}")
        }
    }

    /// Progress of what the status bar shows, 0 to 1, when something with a known size runs.
    fn work_fraction(&self) -> Option<f64> {
        if let Some(track) = self.track.as_ref().filter(|track| track.done.is_none())
            && let Some(expected) = track.expected
        {
            return Some((self.source.len() as f64 / expected.max(1) as f64).min(1.0));
        }
        self.work_percent()
            .map(|percent| f64::from(percent) / 100.0)
    }

    /// An error message and the label of its button, shown above the grid.
    fn banner(&self) -> Option<(String, &'static str)> {
        if self.db_status.starts_with("database error") {
            return Some(("Could not open the database.".into(), "Choose Database…"));
        }
        self.http_error
            .as_ref()
            .map(|_| ("Could not reach the server.".into(), "Try Again"))
    }

    /// The empty state that replaces the grid: its title, description and whether it offers the
    /// two load buttons.
    fn empty_state(&self) -> Option<(String, Option<String>, bool)> {
        let Source::Rows(rows) = &self.source else {
            return None;
        };
        let loading = self
            .track
            .as_ref()
            .is_some_and(|track| track.done.is_none());
        if !rows.is_empty() || loading {
            return None;
        }
        if !self.search.is_empty() {
            return Some((format!("No items match “{}”.", self.search), None, false));
        }
        Some((
            "No data loaded".into(),
            Some("Load items from the database or fetch them from the server.".into()),
            true,
        ))
    }

    /// Switches to another database file and reloads the first rows.
    pub fn use_database(&mut self, path: std::path::PathBuf) {
        self.charts.set_db(path.clone());
        self.cfg.db = Some(path);
        self.db = None;
        self.db_rx = None;
        self.db_status = "database: idle".into();
        self.start_query_limit(None, Some(INITIAL_ROWS));
    }

    // ---- routing ---------------------------------------------------------------------------

    /// Goes to `route` and records the call time for the `routes` scenario.
    pub fn navigate(&mut self, route: Route) {
        let from = self.router.current();
        if self.router.navigate(route) {
            self.route_changed(from);
        }
    }

    pub fn go_back(&mut self) {
        let from = self.router.current();
        if self.router.back() {
            self.route_changed(from);
        }
    }

    pub fn go_forward(&mut self) {
        let from = self.router.current();
        if self.router.forward() {
            self.route_changed(from);
        }
    }

    fn route_changed(&mut self, from: Route) {
        let to = self.router.current();
        self.nav = Some(NavTrack {
            requested: Instant::now(),
            route: to,
            built: false,
            visible: None,
        });
        if from == Route::Home {
            // The grid is not drawn on other routes, so cpui forgets where it was scrolled.
            self.home_saved = self.home_rows.take();
            self.home_restore = None;
        }
        if to == Route::Home && self.home_saved.is_some() {
            self.home_restore = Some((RESTORE_FRAMES, self.selected));
        }
        if to == Route::Settings {
            self.settings = Some(SettingsPage::default());
        } else if from == Route::Settings {
            self.settings = None;
        }
        self.nudge();
    }

    /// A two-finger horizontal swipe on the trackpad arrives as horizontal scroll (cpui gets no
    /// swipe gesture and no mouse back/forward buttons): enough of it goes back or forward, once
    /// per swipe, because the system keeps sending inertia events after the fingers lift.
    fn swipe_step(&mut self, ui: &Ui<'_>) {
        const THRESHOLD: f32 = 120.0;
        const QUIET: Duration = Duration::from_millis(250);
        let input = ui.input();
        let dx = if input.shift { 0.0 } else { input.scroll_x };
        let now = Instant::now();
        if dx != 0.0 {
            if self.swipe_at.is_none_or(|at| at.elapsed() > QUIET) {
                (self.swipe, self.swiped) = (0.0, false);
            }
            self.swipe_at = Some(now);
            if !self.swiped {
                self.swipe += dx;
                // Fingers moving right give a negative delta: back, as in Safari.
                if self.swipe <= -THRESHOLD {
                    (self.swiped, self.swipe) = (true, 0.0);
                    self.go_back();
                } else if self.swipe >= THRESHOLD {
                    (self.swiped, self.swipe) = (true, 0.0);
                    self.go_forward();
                }
            }
        }
    }

    /// Marks the request to open child `n`: its open time runs from here to its first frame.
    pub fn note_child_open(&mut self, n: u32) {
        let slot = n as usize - 1;
        self.child_requested[slot] = Some(Instant::now());
        self.child_presented[slot] = None;
    }

    /// Wakes the loop so `update` can refresh state that depends on a just-started action.
    fn nudge(&self) {
        if let Some(waker) = &self.waker {
            waker.wake();
        }
    }

    /// Focuses the search box on the next pass.
    pub fn request_search_focus(&mut self) {
        self.focus_search = true;
    }

    pub fn insert_busy(&self) -> bool {
        self.insert_requested.is_some() && self.insert_done.is_none()
    }

    pub(crate) fn note_recent(&mut self, label: &str, command: Cmd) {
        self.recent.retain(|(_, existing)| *existing != command);
        self.recent.insert(0, (label.to_string(), command));
        self.recent.truncate(3);
    }

    /// Runs a command from any source (button, menu, tray, key, hotkey).
    pub fn apply_cmd(&mut self, command: Cmd, host: &mut dyn Host) {
        match command {
            Cmd::OpenChild => {
                if let Some(n) = next_free_child(|window| host.is_open(window)) {
                    self.note_child_open(n);
                    host.open(child_window(n), child_options(n));
                    self.note_recent("New Window", command);
                }
            }
            Cmd::CheckUpdate => {
                self.start_update_check();
                self.note_recent("Check for Updates", command);
            }
            Cmd::InstallUpdate => self.start_update_install(),
            Cmd::Quit => {
                log::info!("quit: tray menu");
                host.quit();
            }
            Cmd::QuitApp if self.dock_hidden => {
                log::info!("app menu Quit in tray-only mode: windows close, the app keeps running");
                self.close_all = true;
            }
            Cmd::QuitApp => {
                log::info!("quit: app menu");
                host.quit();
            }
            Cmd::Settings => self.navigate(Route::Settings),
            Cmd::LoadDb => {
                self.start_query(None);
                self.note_recent("Load from DB", command);
            }
            Cmd::FetchMany => {
                self.start_http_many();
                self.note_recent("Fetch 100 Requests", command);
            }
            Cmd::FetchHttp => {
                self.start_http_items(None);
                self.note_recent("Fetch from HTTP", command);
            }
            Cmd::InsertRows => {
                if !self.insert_busy() {
                    self.start_insert();
                    self.note_recent("Insert 10k", command);
                }
            }
            Cmd::Find => self.focus_search = true,
            Cmd::ToggleDark => {
                self.set_appearance(if self.is_dark {
                    Appearance::Light
                } else {
                    Appearance::Dark
                });
            }
            Cmd::ShowFonts => host.open(fonts_window(), fonts_options()),
            Cmd::ShowLayout => host.open(layout_window(), layout_options()),
            Cmd::ShowImages => host.open(images_window(), images_options()),
            Cmd::ShowCharts => host.open(charts_window(), charts_options()),
            Cmd::ShowTerminal => host.open(terminal_window(), terminal_options()),
            Cmd::ShowWebView => host.open(web_window(), web_options()),
            Cmd::ToggleSidebar => self.toggle_sidebar(),
            Cmd::OpenFile => {
                self.dialog_request = Some(DialogKind::OpenFile);
                self.nudge();
            }
            Cmd::Export => {
                self.dialog_request = Some(DialogKind::Export);
                self.nudge();
            }
            Cmd::Import => {
                self.dialog_request = Some(DialogKind::Import);
                self.nudge();
            }
            Cmd::OpenEditor => {
                host.open(editor_window(), editor_options());
                self.note_recent("Open Editor", command);
            }
            // Opening an open window raises it, so a second click focuses the first.
            Cmd::About => host.open(about_window(), about_options()),
            Cmd::AboutPanel => platform::show_standard_about(),
            Cmd::CloseWindow => platform::close_key_window(),
            Cmd::Theme(choice) => self.set_theme(choice),
            Cmd::ToggleDock => self.dock_hidden = !self.dock_hidden,
            Cmd::ToggleKeepRunning => self.set_keep_running(!self.keep_running),
            Cmd::ZoomIn => self.zoom = (self.zoom + 0.1).min(2.0),
            Cmd::ZoomOut => self.zoom = (self.zoom - 0.1).max(0.6),
            Cmd::ZoomReset => self.zoom = 1.0,
            Cmd::Docs => {
                let _ = std::process::Command::new("open")
                    .arg("https://cpui.io")
                    .spawn();
            }
            Cmd::ShowLogs => {
                let dir = crate::app_log::resolve("dev.battle.cpui", None).logs;
                log::info!("show log folder: {}", dir.display());
                let _ = std::process::Command::new("open").arg(dir).spawn();
            }
            Cmd::Recent(n) => {
                if let Some((_, original)) = self.recent.get(n).cloned() {
                    self.apply_cmd(original, host);
                }
            }
            Cmd::IconClicked => self.tray_clicks += 1,
            // Opening and closing the main window needs `App::update`.
            Cmd::Show | Cmd::Hide | Cmd::ToggleMain => {}
        }
    }

    pub fn tray_screen_rect(&self) -> Option<(f64, f64, f64, f64)> {
        self.tray.as_ref().and_then(Tray::screen_rect)
    }

    /// Tray icon, native menu bar and global hotkey. Main thread, inside the first `update`.
    fn create_desktop_integration(&mut self, waker: &Waker) {
        let (commands, receiver) = cmd::install(waker.clone());
        self.cmd_tx = commands.clone();
        self.cmd_rx = receiver;
        match Tray::create(waker.clone(), commands.clone()) {
            Ok(tray) => {
                self.ticker = Some(Ticker::spawn(waker.clone()));
                if std::env::var_os("CPUI_BENCH_TRACE").is_some() {
                    eprintln!("tray: status item screen rect {:?}", tray.screen_rect());
                }
                self.tray = Some(tray);
            }
            Err(error) => {
                log::error!("tray unavailable: {error}");
                self.tray_error = Some(error);
            }
        }
        match AppMenu::install(&self.keymap) {
            Ok(menu) => self.menu = Some(menu),
            Err(error) => log::error!("native menu unavailable: {error}"),
        }
        let edit_actions = platform::install_edit_actions(MAIN_TITLE);
        if std::env::var_os("CPUI_BENCH_TRACE").is_some() {
            eprintln!("edit actions answered by the content view: {edit_actions} of 6");
        }
        self.dock_menu = dock::install_menu(commands.clone(), waker.clone());
        if std::env::var_os("CPUI_BENCH_TRACE").is_some() {
            eprintln!("dock menu: {:?}", dock::menu_titles());
        }
        match Hotkey::register(commands, waker.clone()) {
            Ok(hotkey) => self.hotkey = Some(hotkey),
            Err(error) => log::error!("global hotkey unavailable: {error}"),
        }
    }

    /// Applies everything the worker threads sent since the last call.
    pub fn drain(&mut self) {
        let now = Instant::now();
        self.drain_theme_file();
        self.ed.drain();
        self.images.drain();
        self.files.drain();
        self.charts.drain();
        self.token.drain();
        if self.cfg.watch_panics
            && let Some(report) = crash::take_reports().pop()
        {
            self.crash = Some(report);
            self.crash_visible = None;
        }
        if let Some(rx) = &self.db_rx {
            let messages: Vec<db::Msg> = rx.try_iter().collect();
            for message in messages {
                self.apply_db(message, now);
            }
        }
        if let Some(rx) = &self.http_rx {
            let messages: Vec<http::Msg> = rx.try_iter().collect();
            for message in messages {
                self.apply_http(message, now);
            }
        }
        let sorted: Vec<grid::Sorted> = self.sort_rx.try_iter().collect();
        for sorted in sorted {
            self.apply_sorted(sorted);
        }
        let imports: Vec<import::Msg> = self.import_rx.try_iter().collect();
        for message in imports {
            self.apply_import(message);
        }
        let reports: Vec<update::Report> = self.update_rx.try_iter().collect();
        for report in reports {
            match &report.status {
                update::Status::Failed(error) => log::error!("update check failed: {error}"),
                status => log::info!(
                    "update check: {}, manifest {:.0} ms, verify {:?} ms",
                    status.label(),
                    report.manifest_ms,
                    report.verify_ms
                ),
            }
            self.update_pending = report.pending.clone();
            self.update_status = report.status.label();
            self.last_op = report.status.message();
            self.update_visible = None;
            self.update_report = Some((now, report));
        }
        let installs: Vec<update::InstallResult> = self.install_rx.try_iter().collect();
        for result in installs {
            self.update_installing = false;
            match result {
                // The new app starts when this process has exited.
                Ok(()) => {
                    log::info!("update installed: relaunching");
                    self.want_quit = true;
                }
                Err(error) => {
                    log::error!("update install failed: {error}");
                    self.update_status = format!("update install failed: {error}");
                    self.last_op = "Could not install the update.".into();
                }
            }
        }
    }

    /// Reads rows from a `.json` file on a thread (dropped on the window).
    pub fn start_import(&mut self, path: std::path::PathBuf) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        self.last_op = format!("Importing {}…", import::file_name(&path));
        import::spawn(path, self.import_tx.clone(), waker);
    }

    /// Shows or hides the routing sidebar (button, View menu, Ctrl+Cmd+S).
    pub fn toggle_sidebar(&mut self) {
        self.reduce_motion = None;
        self.sidebar_probe = Some(SidebarProbe {
            sent: Instant::now(),
            from_px: self.sidebar_px,
            visible: None,
        });
        if self.sidebar_open {
            self.sidebar_open = false;
        } else {
            // A drag below the minimum collapsed it: come back at the width before that drag.
            if self.sidebar_width < SIDEBAR_MIN {
                self.sidebar_width = self.sidebar_restore;
            }
            self.sidebar_open = true;
        }
        self.nudge();
    }

    /// Writes the rows in the grid to `path` as JSON, on a thread.
    pub fn start_export(&mut self, path: std::path::PathBuf) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        // The order of the grid, as shown.
        let rows: Vec<Row> = (0..self.source.len())
            .filter_map(|view| self.row_at(view))
            .collect();
        self.last_op = format!("Exporting {} rows…", thousands(rows.len()));
        import::spawn_export(path, Arc::new(rows), self.import_tx.clone(), waker);
    }

    fn apply_import(&mut self, message: import::Msg) {
        match message {
            import::Msg::Done { name, rows, ms } => {
                let count = rows.len();
                match &mut self.source {
                    Source::Rows(existing) => Arc::make_mut(existing).extend(rows),
                    Source::Placeholder => self.source = Source::rows(rows),
                }
                self.order = None;
                self.source_version += 1;
                if self.sort.is_some() {
                    self.start_sort();
                }
                log::info!("import: {count} rows from {name} in {ms:.0} ms");
                self.last_op = format!("Imported {} from {name}", thousands(count));
            }
            import::Msg::Exported { name, rows, ms } => {
                log::info!("export: {rows} rows to {name} in {ms:.0} ms");
                self.last_op = format!("Exported to {name} in {}", format_duration(ms));
            }
            import::Msg::Failed { what, name, error } => {
                log::error!("could not {what} {name}: {error}");
                self.last_op = match what {
                    "export" => format!("Could not write {name}."),
                    _ => format!("Could not read rows from {name}."),
                };
            }
        }
    }

    fn apply_db(&mut self, message: db::Msg, now: Instant) {
        match message {
            db::Msg::Rows { seq, first, rows } => {
                let Some(track) = self.track.as_mut().filter(|track| track.seq == seq) else {
                    return;
                };
                track.first_update.get_or_insert(now);
                match (&mut self.source, first) {
                    (Source::Rows(existing), false) => Arc::make_mut(existing).extend(rows),
                    _ => {
                        self.source = Source::rows(rows);
                        self.order = None;
                    }
                }
                self.source_version += 1;
            }
            db::Msg::QueryDone {
                seq,
                total,
                query_ms,
                at,
            } => {
                let Some(track) = self.track.as_mut().filter(|track| track.seq == seq) else {
                    return;
                };
                let requested = track.requested;
                track.done = Some((at, total, query_ms));
                if total == 0 {
                    track.first_update.get_or_insert(now);
                    self.source = Source::rows(Vec::new());
                    self.order = None;
                    self.source_version += 1;
                }
                // The rows are complete: bring them into the order the header shows.
                if self.sort.is_some() {
                    self.start_sort();
                }
                log::info!(
                    "db query: {total} rows, query {query_ms:.0} ms, to the list {:.0} ms",
                    at.saturating_duration_since(requested).as_secs_f64() * 1000.0
                );
                self.db_status = format!("database: {total} rows in {query_ms:.0} ms");
                self.last_op = format!(
                    "Loaded from SQLite in {}",
                    format_duration(at.saturating_duration_since(requested).as_secs_f64() * 1000.0)
                );
            }
            db::Msg::Inserted {
                inserted,
                total_rows,
                insert_ms,
                at,
            } => {
                self.table_rows = Some(total_rows);
                self.insert_done = Some(InsertDone {
                    at,
                    inserted,
                    insert_ms,
                    visible: None,
                });
                log::info!(
                    "db insert: {inserted} rows in {insert_ms:.0} ms, table has {total_rows}"
                );
                self.db_status = format!(
                    "database: inserted {inserted} rows in {insert_ms:.0} ms, table has {total_rows}"
                );
                self.last_op = format!(
                    "Inserted {} rows in {}",
                    thousands(inserted),
                    format_duration(insert_ms)
                );
                if let Some(alerts) = &self.alerts
                    && let Err(error) = alerts.insert_finished(inserted, insert_ms)
                {
                    log::error!("notification not sent: {error}");
                }
            }
            db::Msg::Failed(error) => {
                log::error!("db: {error}");
                self.db_status = format!("database error: {error}");
                // The query ends here: the status bar and the empty state stop waiting for rows.
                self.track = None;
                self.insert_requested = None;
                self.last_op = "Could not open the database.".into();
            }
        }
    }

    fn apply_http(&mut self, message: http::Msg, now: Instant) {
        match message {
            http::Msg::Items {
                gen_id,
                rows,
                bytes,
                fetch_ms,
                parse_ms,
                at,
            } => {
                let Some(track) = self
                    .http_track
                    .as_mut()
                    .filter(|track| track.gen_id == gen_id)
                else {
                    return;
                };
                log::info!(
                    "http items: {} rows, {bytes} bytes, fetch {fetch_ms:.0} ms, parse {parse_ms:.0} ms",
                    rows.len()
                );
                track.applied = Some(now);
                track.done_at = Some(at);
                track.fetch_ms = fetch_ms;
                track.parse_ms = parse_ms;
                track.bytes = bytes;
                track.rows = rows.len();
                self.http_status = format!(
                    "http: {} rows, {bytes} bytes, fetch {fetch_ms:.0} ms, parse {parse_ms:.0} ms",
                    rows.len()
                );
                self.last_op = format!(
                    "Loaded from the server in {}",
                    format_duration(fetch_ms + parse_ms)
                );
                self.source = Source::rows(rows);
                self.order = None;
                self.source_version += 1;
                if self.sort.is_some() {
                    self.start_sort();
                }
            }
            http::Msg::Small {
                gen_id,
                ok,
                bytes,
                at,
            } => {
                if gen_id != self.progress.gen_id {
                    return;
                }
                self.progress.last_at = Some(self.progress.last_at.map_or(at, |last| last.max(at)));
                if ok {
                    self.progress.done += 1;
                } else {
                    self.progress.failed += 1;
                }
                self.progress.bytes += bytes;
                self.finish_progress(now);
            }
            http::Msg::Failed { gen_id, error } => {
                log::error!("http: {error}");
                if self
                    .http_track
                    .as_ref()
                    .is_some_and(|track| track.gen_id == gen_id)
                {
                    self.http_error = Some(error.clone());
                    self.http_status = format!("http error: {error}");
                } else if gen_id == self.progress.gen_id {
                    self.progress.failed += 1;
                    self.http_error = Some(error);
                    self.finish_progress(now);
                }
            }
        }
    }

    fn finish_progress(&mut self, now: Instant) {
        let progress = &mut self.progress;
        self.http_status = format!(
            "http: {}/{} requests done, {} failed",
            progress.done, progress.total, progress.failed
        );
        if progress.done + progress.failed >= progress.total {
            progress.finished = Some(progress.last_at.unwrap_or(now));
            let took = progress
                .started
                .zip(progress.finished)
                .map_or(0.0, |(start, end)| {
                    end.saturating_duration_since(start).as_secs_f64()
                });
            log::info!(
                "http small requests: {} done, {} failed, {:.0} ms",
                progress.done,
                progress.failed,
                took * 1000.0
            );
            self.last_op = format!(
                "Fetched {} requests in {}",
                progress.total,
                format_duration(took * 1000.0)
            );
        }
    }

    // ---- actions --------------------------------------------------------------------------

    fn db_handle(&mut self) -> Option<&mut DbHandle> {
        if self.db.is_none() {
            let path = self.cfg.db.clone()?;
            let waker = self.waker.clone()?;
            let (handle, rx) = DbHandle::spawn(path, waker);
            self.db = Some(handle);
            self.db_rx = Some(rx);
        }
        self.db.as_mut()
    }

    /// Queries all rows (`None`) or the rows whose name contains `pattern`.
    pub fn start_query(&mut self, pattern: Option<String>) {
        self.start_query_limit(pattern, None);
    }

    /// Like [`Bench::start_query`], stopping after `limit` rows.
    pub fn start_query_limit(&mut self, pattern: Option<String>, limit: Option<usize>) {
        let now = Instant::now();
        let pattern_is_none = pattern.is_none();
        let Some(db) = self.db_handle() else {
            self.db_status = "database: pass --db=<path> to use SQLite".into();
            return;
        };
        log::info!("db query started: pattern {pattern:?}, limit {limit:?}");
        let seq = db.query(pattern, limit);
        self.track = Some(QueryTrack {
            seq,
            requested: now,
            expected: pattern_is_none.then(|| limit.unwrap_or(FULL_ROWS)),
            first_update: None,
            done: None,
            visible: None,
            done_visible: None,
        });
        self.db_status = "database: querying...".into();
    }

    pub fn on_search_changed(&mut self) {
        let pattern = (!self.search.is_empty()).then(|| self.search.clone());
        self.start_query(pattern);
    }

    pub fn start_insert(&mut self) {
        let now = Instant::now();
        let Some(db) = self.db_handle() else {
            self.db_status = "database: pass --db=<path> to use SQLite".into();
            return;
        };
        log::info!("db insert started: 10000 rows");
        db.insert();
        self.insert_requested = Some(now);
        self.insert_done = None;
        self.db_status = "database: inserting 10000 rows...".into();
        self.nudge();
    }

    fn http_handle(&mut self) -> Option<&HttpHandle> {
        if self.http.is_none() {
            let waker = self.waker.clone()?;
            let (handle, rx) = HttpHandle::spawn(self.cfg.http_base.clone(), waker);
            self.http = Some(handle);
            self.http_rx = Some(rx);
        }
        self.http.as_ref()
    }

    pub fn start_http_items(&mut self, delay_ms: Option<u32>) {
        let now = Instant::now();
        let Some(http) = self.http_handle() else {
            return;
        };
        log::info!("http fetch started: items.json, delay {delay_ms:?} ms");
        let gen_id = http.fetch_items(delay_ms);
        self.http_error = None;
        self.http_track = Some(HttpTrack {
            gen_id,
            requested: now,
            applied: None,
            done_at: None,
            visible: None,
            fetch_ms: 0.0,
            parse_ms: 0.0,
            bytes: 0,
            rows: 0,
        });
        self.http_status = "http: fetching items.json...".into();
        self.nudge();
    }

    pub fn start_http_many(&mut self) {
        let now = Instant::now();
        let Some(http) = self.http_handle() else {
            return;
        };
        log::info!(
            "http fetch started: {} small requests",
            http::SMALL_REQUESTS
        );
        let gen_id = http.fetch_many(http::SMALL_REQUESTS);
        self.http_error = None;
        self.http_track = None;
        self.progress = Progress {
            gen_id,
            total: http::SMALL_REQUESTS,
            started: Some(now),
            ..Progress::default()
        };
        self.http_status = format!("http: 0/{} requests done", http::SMALL_REQUESTS);
        self.nudge();
    }

    /// Installs the verified download over this app and relaunches it.
    pub fn start_update_install(&mut self) {
        let (Some(pending), Some(waker)) = (self.update_pending.clone(), self.waker.clone()) else {
            return;
        };
        if self.update_installing {
            return;
        }
        log::info!("update install started");
        self.update_installing = true;
        self.update_status = "updates: installing...".into();
        self.last_op = "Installing the update\u{2026}".into();
        if let Err(error) = update::spawn_install(pending, self.install_tx.clone(), waker) {
            self.update_installing = false;
            self.update_status = format!("update install could not start: {error}");
        }
    }

    pub fn start_update_check(&mut self) {
        let Some(url) = self.cfg.update_url.clone() else {
            self.update_status = "updates: pass --update-url=<url>".into();
            return;
        };
        let Some(waker) = self.waker.clone() else {
            return;
        };
        let pubkey = self.cfg.update_pubkey.clone().unwrap_or_default();
        log::info!("update check started: {url}");
        self.update_requested = Some(Instant::now());
        self.update_report = None;
        self.update_status = "updates: checking...".into();
        if let Err(error) = update::spawn_check(url, pubkey, self.update_tx.clone(), waker) {
            log::error!("update check could not start: {error}");
            self.update_status = format!("update check could not start: {error}");
        }
    }

    // ---- ui -------------------------------------------------------------------------------

    /// Keyboard actions of the main window. Keys the focused widget handles (typing, Home/End in
    /// the search box) never reach here: cpui gives them to the widget first.
    fn main_actions(&mut self, ui: &mut Ui<'_>) {
        if ui.action(Command::GoBack) {
            self.go_back();
        }
        if ui.action(Command::GoForward) {
            self.go_forward();
        }
        self.swipe_step(ui);
        for (action, command) in [
            (Command::NewChild, Cmd::OpenChild),
            (Command::ToggleSidebar, Cmd::ToggleSidebar),
            (Command::LoadDb, Cmd::LoadDb),
            (Command::FetchHttp, Cmd::FetchHttp),
            (Command::Settings, Cmd::Settings),
            (Command::Find, Cmd::Find),
            (Command::ZoomIn, Cmd::ZoomIn),
            (Command::ZoomOut, Cmd::ZoomOut),
            (Command::ZoomReset, Cmd::ZoomReset),
            (Command::Docs, Cmd::Docs),
            (Command::OpenFile, Cmd::OpenFile),
            (Command::OpenTerminal, Cmd::ShowTerminal),
            (Command::OpenWebView, Cmd::ShowWebView),
        ] {
            if ui.action(action) {
                self.apply_cmd(command, ui);
            }
        }
        // Chord: mod-k, then mod-t within two seconds.
        if ui.action(Command::ChordPrefix) {
            self.chord = Some(Instant::now());
        }
        let pending = self
            .chord
            .is_some_and(|at| at.elapsed() < Duration::from_secs(2));
        ui.set_action_enabled(Command::ChordDark, pending);
        if ui.action(Command::ChordDark) && pending {
            self.chord = None;
            self.apply_cmd(Cmd::ToggleDark, ui);
        }
        if !pending {
            self.chord = None;
        }
        // Grid navigation (the table handles the same keys itself while it has focus).
        if self.router.current() != Route::Home {
            return;
        }
        let last = self.source.len().saturating_sub(1);
        let current = self.selected.unwrap_or(0);
        let mut moved = None;
        for (action, target) in [
            (Command::ListUp, current.saturating_sub(1)),
            (Command::ListDown, (current + 1).min(last)),
            (Command::ListPageUp, current.saturating_sub(PAGE_ROWS)),
            (Command::ListPageDown, (current + PAGE_ROWS).min(last)),
            (Command::ListHome, 0),
            (Command::ListEnd, last),
        ] {
            if ui.action(action) {
                moved = Some(target);
            }
        }
        // The table scrolls a changed selection into view.
        if let Some(target) = moved {
            self.selected = Some(target);
        }
        if ui.action(Command::OpenRow) {
            self.open_selected_row(ui);
        }
        if ui.action(Command::CopyRow)
            && let Some(row) = self.selected.and_then(|view| self.row_at(view))
        {
            ui.copy_text(row.line());
        }
    }

    /// The row of the data behind row `view` of the sorted view.
    fn data_index(&self, view: usize) -> usize {
        match &self.order {
            Some(order) if order.len() == self.source.len() => {
                order.get(view).map_or(view, |row| *row as usize)
            }
            _ => view,
        }
    }

    pub fn row_at(&self, view: usize) -> Option<Row> {
        self.source
            .row(self.data_index(view))
            .map(std::borrow::Cow::into_owned)
    }

    /// Sorts the loaded rows for the header's sort on a thread, or restores the loaded order
    /// when the sort is cleared. The grid keeps showing the old order until the result arrives.
    pub fn start_sort(&mut self) {
        let Some(sort) = self.sort else {
            self.order = None;
            self.sort_track = None;
            return;
        };
        let Source::Rows(rows) = &self.source else {
            return;
        };
        let (Some(waker), true) = (self.waker.clone(), !rows.is_empty()) else {
            return;
        };
        self.sort_seq += 1;
        self.sort_track = Some(SortTrack {
            seq: self.sort_seq,
            requested: Instant::now(),
            column: sort.column,
            rows: rows.len(),
            done_at: None,
            visible: None,
        });
        grid::spawn_sort(
            Arc::clone(rows),
            sort,
            self.sort_seq,
            self.sort_tx.clone(),
            waker,
        );
    }

    fn apply_sorted(&mut self, sorted: grid::Sorted) {
        let Some(track) = self.sort_track.as_mut().filter(|t| t.seq == sorted.seq) else {
            return;
        };
        track.done_at = Some(sorted.at);
        self.order = Some(sorted.order);
        self.sorted_to_top = true;
    }

    /// Opens the selected row in the first free child window.
    pub fn open_selected_row(&mut self, host: &mut dyn Host) {
        let Some(row) = self.selected.and_then(|view| self.row_at(view)) else {
            return;
        };
        if let Some(n) = next_free_child(|window| host.is_open(window)) {
            self.child_rows[n as usize - 1] = Some((row.id, row.line()));
            self.note_child_open(n);
            host.open(child_window(n), child_options(n));
        }
    }

    fn delete_row(&mut self, view: usize) {
        if matches!(self.source, Source::Placeholder) {
            let rows = (0..crate::data::PLACEHOLDER_ROWS)
                .map(crate::data::placeholder_row)
                .collect();
            self.source = Source::rows(rows);
        }
        let data = self.data_index(view);
        if let Source::Rows(rows) = &mut self.source
            && data < rows.len()
        {
            Arc::make_mut(rows).remove(data);
            self.order = None;
            self.source_version += 1;
            let last = rows.len().saturating_sub(1);
            self.selected = self.selected.map(|selected| selected.min(last));
            if self.sort.is_some() {
                self.start_sort();
            }
        }
    }

    fn main_ui(&mut self, ui: &mut Ui<'_>) {
        let new_frame = self.frame_stamp != ui.elapsed();
        self.frame_stamp = ui.elapsed();
        self.new_frame = new_frame;
        if new_frame {
            if self.vsync.is_none()
                && self.scenario.as_ref().is_some_and(|run| {
                    !matches!(
                        run.kind,
                        crate::cli::Scenario::Idle | crate::cli::Scenario::TrayAnim
                    )
                })
            {
                self.vsync = metrics::Vsync::start();
            }
            self.restamp_presented(Instant::now());
            self.pass = Some((
                Instant::now(),
                ui.window_size(),
                self.stress.is_some(),
                self.stress.unwrap_or(0),
            ));
            let dark = ui.theme().is_dark();
            if dark != self.is_dark {
                // `update` pushes the checkmark state to the menu; nothing else would run it.
                self.is_dark = dark;
                self.nudge();
            }
            self.apply_theme(ui);
            if (self.zoom - self.applied_zoom).abs() > f32::EPSILON {
                ui.set_text_scale(TextScale::Fixed(self.zoom));
                self.applied_zoom = self.zoom;
            }
            if !self.cfg.native_titlebar {
                platform::fit_traffic_lights(MAIN_TITLE, platform::TITLE_BAR_HEIGHT);
            }
        }
        // The Files page takes its own drops (`files_ui`).
        if new_frame && self.router.current() != Route::Files {
            let home = self.router.current() == Route::Home;
            for path in ui.dropped_files().to_vec() {
                if home && import::is_json(&path) {
                    self.start_import(path);
                } else {
                    self.show_file(path);
                    break;
                }
            }
        }
        self.main_actions(ui);
        self.scenario_step(ui);
        self.state_step(ui);
        let current = self.router.current();
        if let Some(nav) = self.nav.as_mut().filter(|nav| nav.route == current) {
            nav.built = true;
        }
        let mut go_to: Option<Route> = None;
        let free_child = next_free_child(|window| ui.is_window_open(window));
        let update_ready = self.update_pending.is_some();
        let update_installing = self.update_installing;
        let insets = ui.title_bar_insets();
        let insert_busy = self.insert_busy();
        let busy = self.busy();
        let theme = ui.theme();
        let mut row_action: Option<(usize, RowAction)> = None;
        let mut sort_clicked = false;
        let mut activated_row: Option<usize> = None;
        let mut detail_row: Option<usize> = None;
        let mut commands: Vec<Cmd> = Vec::new();
        let mut retry = false;
        let mut choose_database = false;
        let sidebar_open = self.sidebar_open;
        let sidebar_target = if sidebar_open { 1.0 } else { 0.0 };
        // Reduce Motion is read once and again after each toggle, not on every pass.
        let reduce_motion = *self
            .reduce_motion
            .get_or_insert_with(platform::reduce_motion);
        let motion = Motion::new(if reduce_motion { 0.0 } else { SIDEBAR_SECONDS })
            .easing(motion::TOKEN_CURVE);
        let slide = ui.animate_with("sidebar", sidebar_target, motion);
        if (slide - sidebar_target).abs() > 0.001 {
            ui.request_repaint();
        }
        let sidebar_full = self.sidebar_width;
        let mut sidebar_drawn = sidebar_full * slide;
        let sidebar_before = sidebar_drawn;
        self.sidebar_px = sidebar_drawn;
        let status = if ui.files_hovering() && current == Route::Home {
            "Release to import rows from a JSON file".to_string()
        } else {
            self.status_text()
        };
        let fraction = if busy { self.work_fraction() } else { None };
        let banner = self.banner();
        let empty = self.empty_state();
        // The page is as wide as the window leaves it (a wider toolbar is cut, not allowed to widen
        // the page), and the grid needs about 800 px before it scrolls sideways.
        let content_w = (ui.window_size().0 - sidebar_before - 5.0).max(200.0);
        let grid_w = content_w.max(780.0);
        // Animations of this pass (docs/design.md "Motion"): a banner slides down and fades in,
        // rows fade in when a list replaces the empty state. Reduce Motion drops the slide and
        // keeps a short fade.
        let reduce = self.reduce_now();
        let slide_px = if reduce { 0.0 } else { 8.0 };
        let fade_s = if reduce {
            self.motion.fast
        } else {
            self.motion.normal
        };
        match (&banner, &self.banner_since) {
            (Some((message, _)), Some((shown, _))) if message == shown => {}
            (Some((message, _)), _) => self.banner_since = Some((message.clone(), Instant::now())),
            (None, _) => self.banner_since = None,
        }
        let banner_t = self
            .banner_since
            .as_ref()
            .map_or(1.0, |(_, at)| motion::progress(*at, fade_s, false));
        let showing_rows = empty.is_none();
        if showing_rows && !self.had_rows && self.source.len() > 0 {
            self.rows_fade = Some(Instant::now());
        }
        self.had_rows = showing_rows;
        let rows_t = self
            .rows_fade
            .map_or(1.0, |at| motion::progress(at, fade_s, false));
        if banner_t < 1.0 || rows_t < 1.0 {
            ui.request_repaint();
        }
        let work_progress = fraction.map(|fraction| {
            ui.animate_with(
                "work-progress",
                fraction as f32,
                Motion::new(self.motion.normal).easing(motion::TOKEN_CURVE),
            )
        });
        ui.column().fill().children(|ui| {
            // Title bar (40 px): the native one is hidden and its area belongs to the content.
            // The traffic lights sit in the left inset; the bar drags the window and a double
            // click zooms it. Equal flexible sides keep the search field centered.
            ui.row()
                .w_fill()
                .h(platform::TITLE_BAR_HEIGHT as f32)
                .pl(insets.left.max(12.0))
                .pr(16)
                .gap(12)
                .items_center()
                .bg_surface()
                .drag_window()
                .children(|ui| {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        let label = if sidebar_open {
                            "Hide Sidebar"
                        } else {
                            "Show Sidebar"
                        };
                        if ui
                            .button(label)
                            .icon(IconName::Sidebar)
                            .icon_only()
                            .ghost()
                            .small()
                            .tooltip(label)
                            .clicked()
                        {
                            commands.push(Cmd::ToggleSidebar);
                        }
                        // The native title bar already shows the name.
                        if !self.cfg.native_titlebar {
                            ui.text(about::APP_NAME).font_bold();
                        }
                    });
                    let search = ui
                        .text_input(&mut self.search)
                        .placeholder("Search items")
                        .aria_label("Search items")
                        .w(SEARCH_WIDTH)
                        .small()
                        .response();
                    self.search_seen = self.search.len();
                    if search.changed() {
                        self.on_search_changed();
                    }
                    if std::mem::take(&mut self.focus_search) {
                        ui.focus(&search);
                    }
                    ui.row()
                        .w_fill()
                        .justify_end()
                        .items_center()
                        .children(|ui| {
                            ui.text(about::framework_label()).muted().text_sm();
                        });
                    ui.custom_area(HEARTBEAT, 1, 1);
                });
            ui.separator();
            ui.row().w_fill().h_fill().children(|ui| {
                // Sidebar (200 px, resizable, collapsible): the routes. A click navigates; a
                // detail route keeps its section highlighted. The pane's width animates and the
                // routes keep their width inside it, so closing slides them out.
                let mut shown = current.section();
                ui.resizable(&mut sidebar_drawn)
                    .min(0)
                    .max(SIDEBAR_MAX)
                    .first(|ui| {
                        ui.column()
                            .w(sidebar_full)
                            .h_fill()
                            .p(8)
                            .gap(2)
                            .bg(theme.surface)
                            .children(|ui| {
                                for route in SIDEBAR {
                                    ui.sidebar_item(&mut shown, route, route.title());
                                }
                            });
                    })
                    .second(|ui| {
                        if shown != current.section() {
                            go_to = Some(shown);
                        }
                        ui.column().w(content_w).h_fill().children(|ui| {
                            self.crash_banner(ui);
                            if self.images.in_main {
                                images::show(ui, &mut self.images, sidebar_before + 5.0);
                                return;
                            }
                            if self.web.in_main {
                                self.web.window_title = MAIN_TITLE.to_string();
                                webview_ui::show(ui, &mut self.web);
                                return;
                            }
                            if self.terminal.in_main {
                                let mut commands = Vec::new();
                                terminal_ui::show(
                                    ui,
                                    &mut self.terminal,
                                    sidebar_before + 5.0,
                                    &mut commands,
                                );
                                return;
                            }
                            if self.charts.scene.is_some() {
                                charts_ui::show(ui, &mut self.charts, sidebar_before + 5.0);
                                return;
                            }
                            match current {
                                Route::Home => {
                                    // Toolbar: database, network and windows, 8 px inside a group, 16 between. The
                                    // groups wrap onto a second row when the content is narrower than the six buttons
                                    // need (about 970 px).
                                    ui.flow().w_fill().px(16).py(8).gap_x(16).gap_y(8).children(
                                        |ui| {
                                            ui.row().gap(8).items_center().children(|ui| {
                                                if ui.button("Load from Database").clicked() {
                                                    commands.push(Cmd::LoadDb);
                                                }
                                                if ui
                                                    .button(if insert_busy {
                                                        "Inserting\u{2026}"
                                                    } else {
                                                        "Insert 10,000 Rows"
                                                    })
                                                    .loading(insert_busy)
                                                    .clicked()
                                                {
                                                    commands.push(Cmd::InsertRows);
                                                }
                                            });
                                            ui.row().gap(8).items_center().children(|ui| {
                                                if ui.button("Fetch from Server").clicked() {
                                                    commands.push(Cmd::FetchHttp);
                                                }
                                                if ui.button("Fetch 100 Requests").clicked() {
                                                    commands.push(Cmd::FetchMany);
                                                }
                                            });
                                            ui.row().gap(8).items_center().children(|ui| {
                                                if ui
                                                    .button("Open Window")
                                                    .disabled(free_child.is_none())
                                                    .clicked()
                                                {
                                                    commands.push(Cmd::OpenChild);
                                                }
                                                if ui.button("Check for Updates…").clicked() {
                                                    commands.push(Cmd::CheckUpdate);
                                                }
                                                if update_ready
                                                    && ui
                                                        .button("Install and Relaunch")
                                                        .disabled(update_installing)
                                                        .clicked()
                                                {
                                                    commands.push(Cmd::InstallUpdate);
                                                }
                                            });
                                        },
                                    );
                                    if let Some((message, action)) = banner {
                                        ui.row()
                                            .w_fill()
                                            .px(16)
                                            .pb(8)
                                            .opacity(banner_t)
                                            .offset(0, -slide_px * (1.0 - banner_t))
                                            .children(|ui| {
                                                ui.row().w_fill().gap(12).items_center().children(
                                                    |ui| {
                                                        ui.alert(message.as_str()).danger();
                                                        if ui.button(action).clicked() {
                                                            if message.contains("database") {
                                                                choose_database = true;
                                                            } else {
                                                                retry = true;
                                                            }
                                                        }
                                                    },
                                                );
                                            });
                                    }
                                    ui.separator();
                                    // Data grid, or the empty state that replaces it.
                                    if let Some((title, description, buttons)) = empty {
                                        let empty_ui =
                                            ui.empty(title.as_str()).icon(IconName::Search);
                                        let empty_ui = match &description {
                                            Some(text) => empty_ui.description(text.as_str()),
                                            None => empty_ui,
                                        };
                                        empty_ui.children(|ui| {
                                            if buttons {
                                                ui.row().gap(8).children(|ui| {
                                                    if ui.button("Load from Database").clicked() {
                                                        commands.push(Cmd::LoadDb);
                                                    }
                                                    if ui.button("Fetch from Server").clicked() {
                                                        commands.push(Cmd::FetchHttp);
                                                    }
                                                });
                                            }
                                        });
                                    } else {
                                        // Narrower than the columns need (about 800 px), the grid scrolls
                                        // sideways instead of squeezing the columns.
                                        ui.scroll().flex_row().w(content_w).h_fill().children(
                                            |ui| {
                                                ui.column()
                                                    .w(grid_w)
                                                    .h_fill()
                                                    .opacity(rows_t)
                                                    .children(|ui| {
                                                        let mut columns: Vec<TableColumn> = (0
                                                            ..grid::TITLES.len())
                                                            .map(|column| {
                                                                let base = TableColumn::new(
                                                                    grid::TITLES[column],
                                                                )
                                                                .sortable()
                                                                .resizable();
                                                                let base = match grid::WIDTHS
                                                                    .get(column)
                                                                {
                                                                    Some(width) => base.w(*width),
                                                                    None => base.w_fill(),
                                                                };
                                                                // ID and Price are numbers: right-aligned.
                                                                if column == 0
                                                                    || column == grid::PRICE_COLUMN
                                                                {
                                                                    base.align(Align::End)
                                                                } else {
                                                                    base
                                                                }
                                                            })
                                                            .collect();
                                                        columns.push(
                                                            TableColumn::new("Trend")
                                                                .w(grid::TREND_WIDTH),
                                                        );
                                                        self.charts.set_waker(ui.waker());
                                                        self.charts.ensure_metrics();
                                                        let metrics = self.charts.metrics.clone();
                                                        let palette = charts::Palette::of(&theme);
                                                        // Back on Home: while the grid is rebuilt, a stand-in selection at the last row it
                                                        // showed puts that row at the bottom edge, which restores the scroll position;
                                                        // then the real selection returns (it is inside that view, so nothing moves).
                                                        if let Some((frames, real)) =
                                                            self.home_restore
                                                        {
                                                            match (frames, self.home_saved) {
                                                                (0, _) | (_, None) => {
                                                                    self.selected = real;
                                                                    self.home_restore = None;
                                                                }
                                                                (frames, Some(saved)) => {
                                                                    let last = self
                                                                        .source
                                                                        .len()
                                                                        .saturating_sub(1);
                                                                    self.selected =
                                                                        Some(saved.min(last));
                                                                    self.home_restore =
                                                                        Some((frames - 1, real));
                                                                    ui.request_repaint();
                                                                }
                                                            }
                                                        }
                                                        let (source, order) =
                                                            (&self.source, self.order.as_deref());
                                                        let len = source.len();
                                                        let mut built = (usize::MAX, 0usize);
                                                        let table = ui
                                                            .table(&columns, len)
                                                            .row_height(ROW_HEIGHT)
                                                            .h_fill()
                                                            .selected(&mut self.selected)
                                                            .sort(&mut self.sort)
                                                            .column_widths(&mut self.col_widths)
                                                            .show(|cells, view| {
                                                                let data = match order {
                                                                    Some(order)
                                                                        if order.len() == len =>
                                                                    {
                                                                        order[view] as usize
                                                                    }
                                                                    _ => view,
                                                                };
                                                                built = (
                                                                    built.0.min(view),
                                                                    built.1.max(view),
                                                                );
                                                                let Some(row) = source.row(data)
                                                                else {
                                                                    return;
                                                                };
                                                                cells.text(row.id).mono();
                                                                cells.text(row.name());
                                                                cells.text(row.category());
                                                                cells.text(format_args!(
                                                                    "{:.2}",
                                                                    row.price
                                                                ));
                                                                cells.text(grid::format_created(
                                                                    row.created_at(),
                                                                ));
                                                                let spark = metrics
                                                                    .as_ref()
                                                                    .and_then(|m| m.spark(row.id));
                                                                let color = palette.series
                                                                    [row.id.rem_euclid(4) as usize];
                                                                cells.cell(|ui| {
                                                                    charts_ui::sparkline(
                                                                        ui, spark, color,
                                                                    )
                                                                });
                                                            });
                                                        if std::mem::take(&mut self.sorted_to_top) {
                                                            ui.scroll_to_row(&table.response(), 0);
                                                        }
                                                        self.table_rect =
                                                            Some(table.response().rect());
                                                        self.selected_seen = self.selected;
                                                        if built.0 != usize::MAX
                                                            && self.home_restore.is_none()
                                                        {
                                                            self.home_rows = Some(built.1);
                                                        }
                                                        if table.sort_changed() {
                                                            sort_clicked = true;
                                                        }
                                                        if let Some(view) = table.activated() {
                                                            // A double click opens the detail route; Enter opens a child window.
                                                            if ui
                                                                .input()
                                                                .keys
                                                                .contains(&cpui::Key::Enter)
                                                            {
                                                                activated_row = Some(view);
                                                            } else {
                                                                detail_row = Some(view);
                                                            }
                                                        }
                                                        let selection = self.selected;
                                                        ui.context_menu(&table.response())
                                                            .children(|ui| {
                                                                if ui
                                                                    .menu_item("Copy Name")
                                                                    .clicked()
                                                                {
                                                                    row_action =
                                                                        selection.map(|view| {
                                                                            (
                                                                                view,
                                                                                RowAction::CopyName,
                                                                            )
                                                                        });
                                                                }
                                                                if ui
                                                                    .menu_item("Copy as JSON")
                                                                    .clicked()
                                                                {
                                                                    row_action =
                                                                        selection.map(|view| {
                                                                            (
                                                                                view,
                                                                                RowAction::CopyJson,
                                                                            )
                                                                        });
                                                                }
                                                                if ui
                                                                    .menu_item("Delete Row")
                                                                    .clicked()
                                                                {
                                                                    row_action =
                                                                        selection.map(|view| {
                                                                            (
                                                                                view,
                                                                                RowAction::Delete,
                                                                            )
                                                                        });
                                                                }
                                                            });
                                                    });
                                            },
                                        );
                                    }
                                    // Status bar (28 px): counts, source and last operation on the left; a progress bar
                                    // on the right only while work runs.
                                    ui.separator();
                                    ui.row()
                                        .w_fill()
                                        .h(STATUS_HEIGHT)
                                        .px(16)
                                        .gap(12)
                                        .items_center()
                                        .bg(theme.surface)
                                        .children(|ui| {
                                            ui.text(status.as_str()).muted().text_sm();
                                            ui.spacer();
                                            if let Some(shown) = work_progress {
                                                ui.progress(f64::from(shown)).w(120);
                                            }
                                        });
                                }
                                Route::Data => self.data_ui(ui, &mut commands),
                                Route::Files => self.files_ui(ui),
                                Route::Editor => self.editor_ui(ui),
                                Route::Settings => self.settings_ui(ui),
                                Route::About => self.about_ui(ui, false),
                                Route::Item(id) => self.item_ui(ui, id, &mut commands),
                            }
                        });
                    });
            });
        });
        // A drag on the divider sets the width; below the minimum it collapses the sidebar.
        if (sidebar_drawn - sidebar_before).abs() > 0.5 {
            if sidebar_drawn < SIDEBAR_MIN {
                self.sidebar_restore = self.sidebar_width.max(SIDEBAR_MIN);
                self.sidebar_width = sidebar_drawn.max(1.0);
                self.sidebar_open = false;
                self.nudge();
            } else {
                self.sidebar_width = sidebar_drawn.min(SIDEBAR_MAX);
                self.sidebar_restore = self.sidebar_width;
            }
        }
        if let Some(leaf) = self.stress {
            let text = crate::workload::STRESS_LEAF[usize::from(leaf > 0)];
            layout_ui::stress(ui, crate::scenario::STRESS_NODES, text);
        }
        // The scenario may have shown or changed the tree after this pass began.
        if let Some(pass) = &mut self.pass {
            (pass.2, pass.3) = (self.stress.is_some(), self.stress.unwrap_or(0));
        }
        if let Some(route) = go_to {
            self.navigate(route);
        }
        if retry {
            commands.push(Cmd::FetchHttp);
        }
        if choose_database {
            ui.show_file_dialog(
                "choose-database",
                cpui::FileDialog::open_file().title("Choose Database"),
            );
        }
        if let Some(path) = ui
            .file_dialog_result("choose-database")
            .and_then(|paths| paths.first().cloned())
        {
            self.use_database(path);
        }
        for command in commands {
            self.apply_cmd(command, ui);
        }
        if sort_clicked {
            self.start_sort();
        }
        if let Some(view) = detail_row {
            self.selected = Some(view);
            if let Some(row) = self.row_at(view) {
                self.navigate(Route::Item(row.id));
            }
        }
        if let Some(view) = activated_row {
            self.selected = Some(view);
            self.open_selected_row(ui);
        }
        match row_action {
            Some((view, RowAction::CopyName)) => {
                if let Some(row) = self.row_at(view) {
                    ui.copy_text(row.name());
                }
            }
            Some((view, RowAction::CopyJson)) => {
                if let Some(row) = self.row_at(view) {
                    ui.copy_text(row.json());
                }
            }
            Some((view, RowAction::Delete)) => {
                if let Some(row) = self.row_at(view) {
                    self.pending_delete = Some((view, row.name().to_string()));
                    ui.open_dialog("delete-row");
                }
            }
            None => {}
        }
        // The confirmation is cpui's own alert dialog (drawn in the window, not a native sheet).
        if let Some((view, name)) = self.pending_delete.clone() {
            let confirmed = ui
                .alert_dialog("delete-row", format_args!("Delete \u{201c}{name}\u{201d}?"))
                .description("The row is removed from the list. The database is not changed.")
                .confirm("Delete")
                .danger()
                .confirmed();
            if confirmed {
                self.delete_row(view);
            }
            if confirmed || !ui.is_dialog_open("delete-row") {
                self.pending_delete = None;
            }
        }
        self.file_dialogs(ui);
    }

    /// The system file dialogs of Export, Import and the Settings folder picker, and what they
    /// return. The dialogs do not block the window; the result arrives in a later frame.
    fn file_dialogs(&mut self, ui: &mut Ui<'_>) {
        let json = |dialog: cpui::FileDialog| dialog.filter("JSON", &["json"]);
        match self.dialog_request.take() {
            Some(DialogKind::Export) => {
                let mut dialog = json(cpui::FileDialog::save_file().title("Export Items"))
                    .file_name("items.json");
                if let Some(dir) = &self.export_dir {
                    dialog = dialog.directory(dir);
                }
                ui.show_file_dialog("export", dialog);
            }
            Some(DialogKind::Import) => {
                let mut dialog = json(cpui::FileDialog::open_file().title("Import Items"));
                if let Some(dir) = &self.export_dir {
                    dialog = dialog.directory(dir);
                }
                ui.show_file_dialog("import", dialog);
            }
            Some(DialogKind::OpenFile) => {
                ui.show_file_dialog(
                    "open_file",
                    cpui::FileDialog::open_file()
                        .title("Open File")
                        .filter("CSV and Markdown", &["csv", "md", "markdown"]),
                );
            }
            Some(DialogKind::Folder) => {
                ui.show_file_dialog(
                    "folder",
                    cpui::FileDialog::open_folder().title("Choose Export Folder"),
                );
            }
            None => {}
        }
        let first = |paths: Option<&[std::path::PathBuf]>| paths.and_then(|p| p.first().cloned());
        if let Some(path) = first(ui.file_dialog_result("export")) {
            self.start_export(path);
        }
        if let Some(path) = first(ui.file_dialog_result("import")) {
            self.start_import(path);
        }
        if let Some(path) = first(ui.file_dialog_result("open_file")) {
            self.show_file(path);
        }
        if let Some(path) = first(ui.file_dialog_result("folder")) {
            self.export_dir = Some(path);
        }
    }

    /// The error banner of a background panic: the app keeps running, the user can dismiss it.
    fn crash_banner(&mut self, ui: &mut Ui<'_>) {
        let Some(report) = &self.crash else { return };
        self.crash_drawn |= self.crash_visible.is_none();
        let detail = format!("{}: {}", report.thread, report.message);
        let mut dismiss = false;
        let reduce = self.reduce_now();
        let seconds = if reduce {
            self.motion.fast
        } else {
            self.motion.normal
        };
        let t = motion::progress(
            *self.crash_at.get_or_insert_with(Instant::now),
            seconds,
            false,
        );
        if t < 1.0 {
            ui.request_repaint();
        }
        ui.row()
            .w_fill()
            .px(16)
            .py(8)
            .opacity(t)
            .offset(0, if reduce { 0.0 } else { -8.0 * (1.0 - t) })
            .gap(12)
            .items_center()
            .children(|ui| {
                ui.alert("A background task failed.").danger();
                // The button sits next to the message: the row is as wide as the toolbar (KI-052).
                if ui.button("Dismiss").clicked() {
                    dismiss = true;
                }
                ui.text(detail.as_str()).muted().text_sm();
            });
        ui.separator();
        if dismiss {
            self.crash = None;
            self.crash_at = None;
        }
    }

    fn child_ui(&mut self, ui: &mut Ui<'_>, n: u32) {
        let slot = n as usize - 1;
        self.child_first_ui[slot].get_or_insert_with(Instant::now);
        self.child_ui_calls[slot] += 1;
        // The window exists after the first pass; give it a blurred backdrop on the second.
        if self.child_ui_calls[slot] == 2 && self.cfg.tray {
            self.vibrancy[slot] = platform::add_vibrancy(&child_title(n), 12.0);
        }
        if ui.action(Command::CloseChild) {
            ui.close_window();
        }
        let theme = ui.theme();
        let row = self.child_rows[slot].clone();
        let opened = match (self.child_requested[slot], self.child_presented[slot]) {
            (Some(requested), Some(presented)) => {
                Some(presented.saturating_duration_since(requested).as_secs_f64() * 1000.0)
            }
            _ => None,
        };
        // Opening: the content fades in and rises 8 px (Reduce Motion: a short fade only).
        let reduce = self.reduce_now();
        let first = self.child_first_ui[slot].unwrap_or_else(Instant::now);
        let seconds = if reduce {
            self.motion.fast
        } else {
            self.motion.normal
        };
        let open_t = motion::progress(first, seconds, false);
        if open_t < 1.0 {
            ui.request_repaint();
        }
        let rise = if reduce { 0.0 } else { 8.0 * (1.0 - open_t) };
        // Rounded, translucent fill over the (blurred) backdrop; the window itself is frameless.
        ui.column()
            .fill()
            .opacity(open_t)
            .offset(0, rise)
            .bg(theme.background.alpha(0.6))
            .rounded(theme.radius_lg)
            .border(1, theme.border)
            .children(|ui| {
                // 32 px drag area with the custom close and minimize buttons.
                ui.row()
                    .w_fill()
                    .h(32)
                    .px(8)
                    .gap(4)
                    .items_center()
                    .drag_window()
                    .children(|ui| {
                        ui.text(child_title(n)).font_bold();
                        ui.spacer();
                        if ui
                            .button("Minimize Window")
                            .icon(IconName::Minus)
                            .icon_only()
                            .ghost()
                            .small()
                            .tooltip("Minimize")
                            .clicked()
                        {
                            platform::minimize(&child_title(n));
                        }
                        if ui
                            .button("Close Window")
                            .icon(IconName::Close)
                            .icon_only()
                            .ghost()
                            .small()
                            .tooltip("Close")
                            .clicked()
                        {
                            ui.close_window();
                        }
                        // Invisible marker: its paint callback is this window's first frame.
                        ui.custom_area(CHILD_TAG + n - 1, 1, 1);
                    });
                ui.column().fill().p(16).gap(8).children(|ui| {
                    ui.text(format_args!("Window {n} of {MAX_CHILDREN}"))
                        .text_size(FONT_LG)
                        .font_bold();
                    match opened {
                        Some(ms) => ui.text(format_args!("Opened in {} ms", ms.round() as u64)),
                        None => ui.text("Opening…"),
                    }
                    .muted();
                    if let Some((id, text)) = &row {
                        ui.text(format_args!("Row {id}")).font_medium();
                        ui.text(text).mono().text_sm();
                    }
                    ui.spacer();
                    ui.row().w_fill().justify_end().children(|ui| {
                        if ui.button("Close").clicked() {
                            ui.close_window();
                        }
                    });
                });
            });
    }

    /// Data route: the SQLite and HTTP actions with their last results.
    fn data_ui(&mut self, ui: &mut Ui<'_>, commands: &mut Vec<Cmd>) {
        let insert_busy = self.insert_busy();
        let status = self.status_text();
        let fraction = self.busy().then(|| self.work_fraction()).flatten();
        ui.column().fill().p(16).gap(16).children(|ui| {
            ui.heading("Data");
            ui.card().gap(8).children(|ui| {
                ui.text("SQLite").font_medium();
                ui.text("Read the items table, or write 10,000 new rows in one transaction.")
                    .muted()
                    .text_sm();
                ui.row().gap(8).children(|ui| {
                    if ui.button("Load from Database").clicked() {
                        commands.push(Cmd::LoadDb);
                    }
                    if ui
                        .button("Insert 10,000 Rows")
                        .disabled(insert_busy)
                        .clicked()
                    {
                        commands.push(Cmd::InsertRows);
                    }
                });
            });
            ui.card().gap(8).children(|ui| {
                ui.text("HTTP").font_medium();
                ui.text("Fetch the item list, or run 100 small requests on a pool of 8 threads.")
                    .muted()
                    .text_sm();
                ui.row().gap(8).children(|ui| {
                    if ui.button("Fetch from Server").clicked() {
                        commands.push(Cmd::FetchHttp);
                    }
                    if ui.button("Fetch 100 Requests").clicked() {
                        commands.push(Cmd::FetchMany);
                    }
                });
            });
            ui.row().gap(12).items_center().children(|ui| {
                ui.text(status.as_str()).muted().text_sm();
                if let Some(fraction) = fraction {
                    ui.progress(fraction).w(120);
                }
            });
        });
    }

    /// Files route: the CSV table or the Markdown rows.
    fn files_ui(&mut self, ui: &mut Ui<'_>) {
        let left = self.sidebar_px + 5.0;
        self.files_view(ui, left);
    }

    /// The Files view; its buttons send commands (the file dialog), run after it is drawn.
    fn files_view(&mut self, ui: &mut Ui<'_>, left: f32) {
        let mut commands = Vec::new();
        files_ui::show(ui, &mut self.files, left, &mut commands);
        for command in commands {
            self.apply_cmd(command, ui);
        }
    }

    /// Editor route: the same view as the Editor window.
    fn editor_ui(&mut self, ui: &mut Ui<'_>) {
        // Title bar, tab strip, status line and padding take about 150 px of the window.
        self.editor_with_paste(ui, 150.0);
    }

    fn editor_window_ui(&mut self, ui: &mut Ui<'_>) {
        self.editor_with_paste(ui, 110.0);
    }

    /// The editor, and under it an image pasted from the clipboard. cpui pastes text itself; when
    /// the clipboard holds no text, Cmd+V reads an image through `NSPasteboard` (platform code:
    /// cpui has no image clipboard). The image is shown, not saved.
    fn editor_with_paste(&mut self, ui: &mut Ui<'_>, chrome: f32) {
        let paste = ui.input().shortcuts.contains(&cpui::Shortcut::command('v'));
        if paste
            && ui.clipboard_text().is_none()
            && let Some(bitmap) =
                platform::clipboard_png().and_then(|png| cpui::Bitmap::from_png(&png).ok())
        {
            self.pasted = Some(bitmap);
        }
        let strip = if self.pasted.is_some() {
            PASTE_STRIP
        } else {
            0.0
        };
        let height = ui.window_size().1 - chrome - strip;
        editor_ui::show(ui, &mut self.ed, height);
        let Some(bitmap) = self.pasted.clone() else {
            return;
        };
        let (width, height) = bitmap.size();
        // Fit into 280 x 96 logical pixels, never enlarge.
        let scale = (280.0 / width as f32).min(96.0 / height as f32).min(1.0);
        let mut clear = false;
        ui.row()
            .w_fill()
            .h(PASTE_STRIP - 30.0)
            .px(16)
            .gap(12)
            .items_center()
            .children(|ui| {
                ui.image(&bitmap)
                    .size(width as f32 * scale, height as f32 * scale)
                    .alt("Pasted image");
                ui.column().gap(2).children(|ui| {
                    ui.text("Pasted image").font_medium();
                    ui.text(format_args!("{width} \u{d7} {height} px \u{b7} not saved"))
                        .muted()
                        .text_sm();
                });
                ui.spacer();
                if ui.button("Clear").clicked() {
                    clear = true;
                }
            });
        if clear {
            self.pasted = None;
        }
    }

    /// The row with `id` in the loaded data, if it is there.
    /// The rectangle of the first terminal row at its latest paint (tests click and drag in it).
    #[cfg(test)]
    pub fn terminal_area(&self) -> Option<Rect> {
        self.terminal.area()
    }

    #[cfg(test)]
    pub fn terminal_cell_width(&self) -> f32 {
        self.terminal.cell_width()
    }

    pub fn find_row(&self, id: i64) -> Option<Row> {
        match &self.source {
            Source::Rows(rows) => rows.iter().find(|row| row.id == id).cloned(),
            Source::Placeholder => (1..=crate::data::PLACEHOLDER_ROWS as i64)
                .contains(&id)
                .then(|| crate::data::placeholder_row(id as usize - 1)),
        }
    }

    /// Detail route `/item/<id>`.
    fn item_ui(&mut self, ui: &mut Ui<'_>, id: i64, commands: &mut Vec<Cmd>) {
        let Some(row) = self.find_row(id) else {
            ui.empty(format!("Item {id} is not loaded"))
                .icon(IconName::Search)
                .description("Load items from the database, then open the row again.")
                .children(|ui| {
                    if ui.button("Load from Database").clicked() {
                        commands.push(Cmd::LoadDb);
                    }
                });
            return;
        };
        let mut copy = false;
        let mut back = false;
        let can_go_back = self.router.can_go_back();
        ui.column().fill().p(16).gap(12).children(|ui| {
            ui.row().gap(12).items_center().children(|ui| {
                back = ui.button("Back").disabled(!can_go_back).clicked();
                ui.heading(format_args!("Item {id}"));
            });
            for (label, value) in [
                ("ID", row.id.to_string()),
                ("Name", row.name().to_string()),
                ("Category", row.category().to_string()),
                ("Price", format!("{:.2}", row.price)),
                (
                    "Created",
                    grid::format_created(row.created_at()).into_owned(),
                ),
            ] {
                ui.row().w_fill().gap(12).children(|ui| {
                    ui.text(label).muted().w(90);
                    ui.text(value.as_str());
                });
            }
            ui.row()
                .children(|ui| copy = ui.button("Copy as JSON").clicked());
        });
        if copy {
            ui.copy_text(row.json());
        }
        if back {
            self.go_back();
        }
    }

    /// Settings route. The page state is created on each visit and dropped on leaving.
    fn settings_ui(&mut self, ui: &mut Ui<'_>) {
        let mut note = std::mem::take(&mut self.settings.get_or_insert_with(Default::default).note);
        ui.column().fill().p(16).gap(12).children(|ui| {
            ui.heading("Settings");
            let mut dark = self.is_dark;
            if ui.switch(&mut dark, "Dark mode").changed() {
                self.apply_cmd(Cmd::ToggleDark, ui);
            }
            ui.row().gap(8).items_center().children(|ui| {
                ui.text(format_args!("UI zoom {:.0}%", self.zoom * 100.0));
                if ui.button("-").small().clicked() {
                    self.apply_cmd(Cmd::ZoomOut, ui);
                }
                if ui.button("+").small().clicked() {
                    self.apply_cmd(Cmd::ZoomIn, ui);
                }
                if ui.button("Reset").small().clicked() {
                    self.apply_cmd(Cmd::ZoomReset, ui);
                }
            });
            ui.text("Notifications").font_medium();
            ui.row().gap(8).items_center().children(|ui| {
                let (status, can_ask) = match &self.alerts {
                    Some(alerts) => alerts.status(),
                    None => ("Not available in this run.".to_string(), false),
                };
                ui.text(status.as_str()).muted().text_sm();
                if can_ask
                    && ui.button("Allow Notifications").small().clicked()
                    && let Some(alerts) = &self.alerts
                {
                    alerts.request_permission();
                }
            });
            ui.text("Startup").font_medium();
            let page = self.settings.get_or_insert_with(Default::default);
            let mut launch = *page
                .launch
                .get_or_insert_with(|| login::enabled(&self.login_dir));
            if ui.switch(&mut launch, "Launch at login").changed() {
                let exe = std::env::current_exe().unwrap_or_default();
                match login::set(&self.login_dir, &exe, launch) {
                    Ok(()) => {
                        page.launch = Some(launch);
                        page.launch_error = None;
                    }
                    Err(error) => page.launch_error = Some(error.to_string()),
                }
            }
            let mut keep = self.keep_running;
            if ui.switch(&mut keep, "Keep running when closed").changed() {
                self.set_keep_running(keep);
            }
            let page = self.settings.get_or_insert_with(Default::default);
            let danger = ui.theme().danger;
            if let Some(error) = &page.launch_error {
                ui.text(format_args!("Could not change the login item: {error}"))
                    .text_sm()
                    .text_color(danger);
            }
            ui.text("API token").font_medium();
            ui.row().gap(8).items_center().children(|ui| {
                let busy = self.token.busy;
                let waker = self.waker.clone();
                for (label, action) in [
                    ("Save Token", keychain::Action::Save),
                    ("Read Back", keychain::Action::Read),
                    ("Remove", keychain::Action::Delete),
                ] {
                    if ui.button(label).small().disabled(busy).clicked() {
                        self.token.start(action, waker.clone());
                    }
                }
            });
            ui.text(self.token.status.as_str()).muted().text_sm();
            ui.text("Export folder").font_medium();
            ui.row().gap(8).items_center().children(|ui| {
                let folder = self
                    .export_dir
                    .as_ref()
                    .map_or("Not chosen".to_string(), |dir| dir.display().to_string());
                ui.text(folder.as_str()).muted().text_sm();
                if ui.button("Choose Folder\u{2026}").small().clicked() {
                    self.dialog_request = Some(DialogKind::Folder);
                }
            });
            ui.text("Scratch note").font_medium();
            ui.text_input(&mut note)
                .placeholder("Cleared when you leave this page")
                .aria_label("Scratch note")
                .w(320);
        });
        if let Some(page) = self.settings.as_mut() {
            page.note = note;
        }
    }

    /// The About content: the window (`window`) closes with Esc and Cmd+W.
    fn about_ui(&mut self, ui: &mut Ui<'_>, window: bool) {
        if window && (ui.action(Command::CloseChild) || ui.action(Command::CloseWindow)) {
            ui.close_window();
        }
        let icon = self.about_icon.get_or_insert_with(|| {
            about::icon().unwrap_or_else(|| {
                cpui::Bitmap::from_rgba(1, 1, vec![0, 0, 0, 0]).expect("a 1x1 bitmap")
            })
        });
        let icon = icon.clone();
        let mut open: Option<&'static str> = None;
        let mut copy = false;
        let theme = ui.theme();
        ui.column()
            .fill()
            .p(16)
            .gap(8)
            .items_center()
            .children(|ui| {
                ui.image(&icon).size(72, 72).alt("Battle CPUI app icon");
                ui.text(about::APP_NAME).text_size(FONT_LG).font_bold();
                ui.text(format_args!(
                    "Version {} ({})",
                    about::version(),
                    env!("BENCH_GIT")
                ));
                ui.text(about::framework_label()).muted();
                let clicked = ui
                    .rich_text(|t| {
                        t.link("Documentation", about::DOCS_URL);
                        t.text("    ");
                        t.link("Source", about::PROJECT_URL);
                    })
                    .w(Sizing::Fit)
                    .clicked_key();
                if let Some(url) = clicked {
                    open = Some(url);
                }
                if ui.button("Copy Version Info").clicked() {
                    copy = true;
                }
                ui.scroll()
                    .w_fill()
                    .h_fill()
                    .p(12)
                    .gap(4)
                    .bg(theme.surface)
                    .border(1, theme.border)
                    .rounded(theme.radius)
                    .children(|ui| {
                        ui.text("Credits and licenses").font_bold();
                        for (name, license) in about::CREDITS {
                            ui.row().w_fill().children(|ui| {
                                ui.text(*name);
                                ui.spacer();
                                ui.text(*license).muted();
                            });
                        }
                        ui.text("SIL Open Font License 1.1").font_bold();
                        for (name, license) in about::FONT_LICENSES {
                            ui.text(name).text_sm();
                            ui.text(license).muted().text_sm();
                        }
                    });
            });
        if let Some(url) = open {
            let _ = std::process::Command::new("open").arg(url).spawn();
        }
        if copy {
            ui.copy_text(about::version_text());
        }
    }

    fn fonts_ui(&mut self, ui: &mut Ui<'_>) {
        let embedded = !self.cfg.no_embedded_fonts;
        // Without the embedded fonts the first two rows fall back to the system fonts and say so.
        let families = [
            ("Allo", cpui::FontKind::Ui, embedded),
            ("Obel Mono", cpui::FontKind::Mono, embedded),
            ("Helvetica Neue", HELVETICA_NEUE, true),
            ("Menlo", MENLO, true),
        ];
        let weights = [
            ("Regular", FontWeight::NORMAL),
            ("Medium", FontWeight::MEDIUM),
            ("Bold", FontWeight::BOLD),
        ];
        ui.scroll().fill().p(16).gap(8).children(|ui| {
            ui.text("Mixed scripts").muted().text_sm();
            ui.text(fonts::MIXED_SCRIPTS).text_size(FONT_LG);
            for (family, kind, available) in families {
                for (weight_name, weight) in weights {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.text(format_args!("{family} {weight_name}"))
                            .muted()
                            .text_sm()
                            .w(150);
                        ui.text(fonts::SAMPLE).font(kind).font_weight(weight);
                        if !available {
                            ui.text("(system font, not embedded)").muted().text_sm();
                        }
                    });
                }
            }
        });
    }
}

/// Tray-only mode ("Hide from Dock") is an accessory app only while no window is open: an
/// accessory app has no menu bar, so any open window makes the app regular until the last closes.
pub fn want_accessory(dock_hidden: bool, open_windows: usize) -> bool {
    dock_hidden && open_windows == 0
}

/// The app quits when the main window is gone, unless the tray hid it or the app stays running
/// (`keep_running`: tray-only mode or the "Keep Running When Closed" setting). Children close
/// with their parent because quitting closes every window.
pub fn should_quit(windows: &[Window], hidden_by_tray: bool, keep_running: bool) -> bool {
    !windows.contains(&Window::MAIN) && !hidden_by_tray && !keep_running
}

impl App for Bench {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        // With the `hot-reload` feature every frame goes through subsecond, so a patched
        // `ui_inner` (and everything it calls) takes effect on the next frame.
        #[cfg(feature = "hot-reload")]
        subsecond::call(|| self.ui_inner(ui));
        #[cfg(not(feature = "hot-reload"))]
        self.ui_inner(ui);
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        if let Some(slot) = tag
            .checked_sub(CHILD_TAG)
            .map(|n| n as usize)
            .filter(|n| *n < MAX_CHILDREN as usize)
        {
            let now = Instant::now();
            self.drawn_stamps.push(now);
            self.child_presented[slot].get_or_insert(now);
            self.theme_seen(slot + 1, now);
            return;
        }
        if tag == webview_ui::TAG_WEB {
            webview_ui::paint(&mut self.web, rect);
            return;
        }
        if (terminal_ui::TAG_ROW..=terminal_ui::TAG_ROW_END).contains(&tag)
            || tag == terminal_ui::TAG_INPUT
        {
            let now = self.scenario_stamp();
            terminal_ui::paint(&mut self.terminal, tag, frame, rect, now);
            return;
        }
        if (charts_ui::TAG_LINE..=charts_ui::TAG_TOOLTIP).contains(&tag) {
            let now = self.scenario_stamp();
            charts_ui::paint(&mut self.charts, tag, frame, rect, now);
            return;
        }
        if tag != HEARTBEAT {
            return;
        }
        // `paint` runs once per damaged rectangle, so a frame can call it several times. The
        // frame start time (`Ui::elapsed`) is the same in all of them: count one frame each.
        if self.counted_stamp != Some(self.frame_stamp) {
            self.counted_stamp = Some(self.frame_stamp);
            let now = Instant::now();
            self.frames
                .tick(metrics::next_tick_after(now, self.refresh_ms).unwrap_or(now));
            self.drawn_stamps.push(now);
            self.mark_visible(now);
        }
        let fraction = self.heartbeat.elapsed().as_secs_f32().fract();
        let bar = Rect::new(rect.x, rect.y, rect.w * fraction, rect.h);
        frame.rounded(bar, 2.0, Color::hex(0x2563eb));
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        let waker = app.waker();
        let outcome = self.update_core(app.windows(), &waker, app.reopened());
        for (window, options) in outcome.open {
            app.open_window(window, options);
        }
        for window in outcome.close {
            app.close_window(window);
        }
        if outcome.quit {
            self.shutdown();
            crate::flush_stdout();
            // KI-001: `app.quit()` makes winit drop every window inside `-[NSApplication run]`.
            // About 1 run in 500 of `--scenario=multiwindow` crashed there, in AppKit's dealloc of
            // a frame view (`NSGlassContentFrameView`), with no bench code on the stack. Nothing
            // needs the teardown (SQLite transactions are atomic and the OS closes the windows
            // and the status item), so the process exits directly.
            std::process::exit(0);
        }
    }
}

impl Bench {
    fn ui_inner(&mut self, ui: &mut Ui<'_>) {
        let window = ui.window();
        self.announce(window);
        let slot = if window == Window::MAIN {
            Some(0)
        } else {
            child_number(window).map(|n| n as usize)
        };
        if let Some(slot) = slot {
            self.window_bg[slot] = Some(ui.theme().background);
        }
        if window == Window::MAIN {
            self.main_ui(ui);
        } else if window == layout_window() {
            self.layout_seen = true;
            layout_ui::demo(ui, &mut self.layout_rtl);
        } else if window == images_window() {
            self.images_seen = true;
            images::show(ui, &mut self.images, 0.0);
        } else if window == web_window() {
            self.web_seen = true;
            webview_ui::show(ui, &mut self.web);
        } else if window == terminal_window() {
            self.terminal_seen = true;
            let mut commands = Vec::new();
            terminal_ui::show(ui, &mut self.terminal, 0.0, &mut commands);
            for command in commands {
                self.apply_cmd(command, ui);
            }
        } else if window == charts_window() {
            self.charts_seen = true;
            charts_ui::show(ui, &mut self.charts, 0.0);
        } else if window == editor_window() {
            self.editor_seen = true;
            self.editor_window_ui(ui);
        } else if window == fonts_window() {
            self.fonts_seen = true;
            self.fonts_ui(ui);
        } else if window == about_window() {
            self.about_seen = true;
            self.about_ui(ui, true);
        } else if let Some(n) = child_number(window) {
            self.child_ui(ui, n);
        }
    }

    /// Prints `WINDOW_ID=<windowNumber> NAME=<name>` once per opened window, so a script can
    /// capture it with `screencapture -l`.
    fn announce(&mut self, window: Window) {
        if self.announced.contains(&window) {
            return;
        }
        let (title, name) = if window == Window::MAIN {
            (MAIN_TITLE.to_string(), "main".to_string())
        } else if window == fonts_window() {
            ("Fonts".to_string(), "fonts".to_string())
        } else if window == about_window() {
            (about::WINDOW_TITLE.to_string(), "about".to_string())
        } else if window == editor_window() {
            ("Editor".to_string(), "editor".to_string())
        } else if window == layout_window() {
            ("Layout Demo".to_string(), "layout".to_string())
        } else if window == images_window() {
            ("Images".to_string(), "images".to_string())
        } else if window == web_window() {
            (WEB_TITLE.to_string(), "webview".to_string())
        } else if window == terminal_window() {
            ("Terminal".to_string(), "terminal".to_string())
        } else if window == charts_window() {
            ("Charts".to_string(), "charts".to_string())
        } else if let Some(n) = child_number(window) {
            (child_title(n), format!("child-{n}"))
        } else {
            return;
        };
        if let Some(number) = platform::window_number(&title) {
            log::info!("window opened: {name} (window id {number})");
            println!("WINDOW_ID={number} NAME={name}");
            crate::flush_stdout();
            self.announced.push(window);
        }
    }

    /// Window `slot` (0 main, 1 to 5 children) presented a frame: if it was drawn with the
    /// background the running theme change aims for, that window has switched.
    fn theme_seen(&mut self, slot: usize, now: Instant) {
        if let Some(track) = &mut self.theme_track {
            let bg = self.window_bg[slot];
            if track.started[slot].is_none() && bg != track.from {
                track.started[slot] = Some(now);
            }
            if track.seen[slot].is_none() && bg == Some(track.expected) {
                track.seen[slot] = Some(now);
            }
        }
    }

    /// The time of a paint that may set a visible mark; kept in a scenario run, so that
    /// `restamp_presented` can move the mark to the present.
    fn scenario_stamp(&mut self) -> Instant {
        let now = Instant::now();
        if self.scenario.is_some() {
            self.drawn_stamps.push(now);
        }
        now
    }

    /// `App::paint` runs while a frame is drawn, before it is presented, and cpui has no present
    /// hook. The marks are decided at paint time (what the frame shows), but their time is the
    /// later of two lower bounds on the present: the start of the next main-window frame (the
    /// present call has returned) and the first display-link tick after the draw (the earliest
    /// the display shows it). This is the "next frame callback after the draw" of
    /// docs/scenario-schema.md, the way GPUI's next-frame callback is a display-link tick.
    fn restamp_presented(&mut self, presented: Instant) {
        let drawn = std::mem::take(&mut self.drawn_stamps);
        let Some(&last_drawn) = drawn.last() else {
            return;
        };
        // A frame that follows at once (a wake-up redraws without waiting for the display) starts
        // before the display could show the previous one: the screen shows it at the first tick
        // after the draw, so the time is not earlier than that.
        let presented = metrics::next_tick_after(last_drawn, self.refresh_ms)
            .map_or(presented, |tick| tick.max(presented));
        let fix = |at: &mut Option<Instant>| {
            if at.is_some_and(|t| drawn.contains(&t)) {
                *at = Some(presented);
            }
        };
        if let Some(frame) = &mut self.last_frame
            && drawn.contains(&frame.presented)
        {
            frame.presented = presented;
        }
        self.child_presented.iter_mut().for_each(fix);
        if let Some(track) = &mut self.theme_track {
            track.started.iter_mut().for_each(fix);
            track.seen.iter_mut().for_each(fix);
        }
        self.ed.restamp(&fix);
        self.images.restamp(&fix);
        self.files.restamp(&fix);
        self.terminal.restamp(&fix);
        if let Some(probe) = &mut self.charts.probe {
            fix(&mut probe.visible);
        }
        if let Some(probe) = &mut self.sidebar_probe {
            fix(&mut probe.visible);
        }
        fix(&mut self.crash_visible);
        self.input_probes
            .iter_mut()
            .for_each(|p| fix(&mut p.visible));
        if let Some(track) = &mut self.track {
            fix(&mut track.visible);
            fix(&mut track.done_visible);
        }
        if let Some(nav) = &mut self.nav {
            fix(&mut nav.visible);
        }
        if let Some(track) = &mut self.http_track {
            fix(&mut track.visible);
        }
        if let Some(track) = &mut self.sort_track {
            fix(&mut track.visible);
        }
        if let Some(done) = &mut self.insert_done {
            fix(&mut done.visible);
        }
        fix(&mut self.progress.visible);
        fix(&mut self.update_visible);
    }

    /// Marks the first painted frame that shows rows applied for the latest query or fetch.
    fn mark_visible(&mut self, now: Instant) {
        self.theme_seen(0, now);
        if let Some((started, size, stress, leaf)) = self.pass {
            self.last_frame = Some(FrameInfo {
                started,
                drawn: now,
                presented: now,
                size,
                stress,
                leaf,
            });
            self.frame_count += 1;
        }
        self.ed.mark_visible(now);
        self.images.mark_visible(now);
        self.files.mark_visible(now);
        self.charts.mark_visible(now);
        if let Some(probe) = &mut self.sidebar_probe
            && probe.visible.is_none()
            && (self.sidebar_px - probe.from_px).abs() > 0.5
        {
            probe.visible = Some(now);
        }
        if self.crash_visible.is_none() && std::mem::take(&mut self.crash_drawn) {
            self.crash_visible = Some(now);
        }
        let (selected, search) = (self.selected_seen, self.search_seen);
        for probe in self.input_probes.iter_mut().filter(|p| p.visible.is_none()) {
            let shown = match probe.effect {
                InputEffect::Row(row) => selected == Some(row),
                InputEffect::SearchLen(len) => search >= len,
            };
            if shown {
                probe.visible = Some(now);
            }
        }
        if let Some(track) = &mut self.track {
            if track.visible.is_none() && track.first_update.is_some() {
                track.visible = Some(now);
            }
            if track.done_visible.is_none() && track.done.is_some() {
                track.done_visible = Some(now);
            }
        }
        if let Some(nav) = &mut self.nav
            && nav.visible.is_none()
            && nav.built
        {
            nav.visible = Some(now);
        }
        if let Some(track) = &mut self.http_track
            && track.visible.is_none()
            && track.applied.is_some()
        {
            track.visible = Some(now);
        }
        if let Some(track) = &mut self.sort_track
            && track.visible.is_none()
            && track.done_at.is_some()
        {
            track.visible = Some(now);
        }
        if let Some(done) = &mut self.insert_done
            && done.visible.is_none()
        {
            done.visible = Some(now);
        }
        if self.progress.visible.is_none() && self.progress.finished.is_some() {
            self.progress.visible = Some(now);
        }
        if self.update_visible.is_none() && self.update_report.is_some() {
            self.update_visible = Some(now);
        }
    }

    /// Cancels background work before the app exits.
    pub fn shutdown(&mut self) {
        if let Some(http) = &self.http {
            http.cancel();
        }
        self.db = None;
        self.http = None;
    }
}

/// `100000` as `100,000`.
pub fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Under one second in milliseconds, otherwise seconds with one decimal: `59 ms`, `1.4 s`.
pub fn format_duration(ms: f64) -> String {
    if ms < 1000.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{:.1} s", ms / 1000.0)
    }
}
