//! State, actions and views of the bench app. One state `S` is shared by every window
//! (`SharedWindowSpec` windows read the same `State`).

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rune::{
    AppHandle, ColorScheme, KeyEvent, Latest, MenuItem, PopupItem, PopupMenu, SharedWindowSpec,
    TextEdit, Titlebar, Tx, WindowHandle, WindowOptions,
};

use crate::bench::{self, Run};
use crate::db::{self, Row};
use crate::keymap;
use crate::router::{Route, Router};
use crate::theme::{self, Theme, ThemeChoice};
use crate::ui::sort_order;
use crate::ui::{fmt_count, fmt_duration};
use crate::{http, update};
use rune_kit::{SortDir, TableState};

pub const ROW_H: f32 = 28.0;
pub const MAX_CHILDREN: usize = 5;
/// Rows of the seed `items` table, for the load progress bar.
const LOAD_ROWS: usize = 100_000;
pub const CHILD_BAR_H: f32 = 32.0;
/// Child window content size and the offset of each new child from the previous one (points).
pub const CHILD_SIZE: (f32, f32) = (400.0, 300.0);
const CASCADE_STEP: f64 = 24.0;

/// Command line configuration (see `main.rs`).
#[derive(Clone, Debug)]
pub struct Config {
    pub db: Option<PathBuf>,
    pub http_base: Option<String>,
    pub update_url: Option<String>,
    pub update_pubkey: String,
    /// `--fixtures=<dir>`: the `results/tmp` folder with the editor and image fixtures.
    pub fixtures: Option<PathBuf>,
    pub duration_s: f64,
    /// `--native-titlebar`: the standard titlebar instead of the custom 40 px bar.
    pub native_titlebar: bool,
    /// `--tray-only`: start as an accessory app (no Dock icon, not in Cmd+Tab).
    pub tray_only: bool,
    /// Keep Running When Closed: `--keep-running`, or saved in `settings.json`.
    pub keep_running: bool,
    /// `--route=<path>`: the route the main window starts on.
    pub route: Route,
    /// `--sidebar=collapsed`: start with the sidebar collapsed.
    pub sidebar_collapsed: bool,
}

/// Height of the custom titlebar of the main window.
pub const TITLEBAR_H: f32 = 40.0;

impl Default for Config {
    fn default() -> Self {
        Config {
            db: None,
            http_base: None,
            update_url: None,
            update_pubkey: update::DEFAULT_PUBKEY.to_string(),
            fixtures: None,
            duration_s: 10.0,
            native_titlebar: false,
            tray_only: false,
            keep_running: false,
            route: Route::Home,
            sidebar_collapsed: false,
        }
    }
}

/// One line per finished operation: its name, duration, and either the count or the error.
pub fn log_op<T: std::fmt::Display, E: std::fmt::Display>(
    op: &str,
    took: Duration,
    result: Result<T, E>,
) {
    let ms = took.as_secs_f64() * 1000.0;
    match result {
        Ok(n) => log::info!("{op}: {n} rows in {ms:.1} ms"),
        Err(e) => log::error!("{op}: failed after {ms:.1} ms: {e}"),
    }
}

thread_local! {
    /// Handles of the shared windows that opened, from `bench::announce_window` (UI thread).
    /// A handle of a window that closed since is harmless to close again.
    static OPEN_WINDOWS: std::cell::RefCell<Vec<WindowHandle>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn track_window(window: &WindowHandle) {
    if window.key() != "main" {
        OPEN_WINDOWS.with(|w| w.borrow_mut().push(window.clone()));
    }
}

pub struct Child {
    pub key: String,
    pub handle: WindowHandle,
    /// Request to first presented frame, once the window is on screen.
    pub open_ms: Option<f64>,
}

/// What the error banner says (docs/design.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    Database,
    Server,
}

/// The answer to one search request.
pub struct Answer {
    pub query: String,
    pub rows: Result<Vec<Row>, String>,
    pub query_ms: f64,
    /// When the worker finished, before any frame (the `*_done_ms` end point of db-search).
    pub done_at: Instant,
}

pub struct State {
    pub cfg: Arc<Config>,
    /// `None` in headless tests, where no event loop drains `AppHandle::update`.
    pub handle: Option<AppHandle<State>>,
    /// Every loaded row. Shared with the sort worker, which reads it without a copy.
    pub source: Arc<Vec<Row>>,
    pub filtered: Option<Arc<Vec<Row>>>,
    /// The visible rows in sorted order (indices into `source` or `filtered`); `None` is the
    /// loaded order. A sort worker computes it, so sorting 100,000 rows never blocks the UI.
    pub order: Option<Vec<u32>>,
    /// Sort requests issued, so a slow worker's answer for an older sort is dropped.
    pub sort_seq: u64,
    /// The data grid: sort shown in the header, column widths, selection and cursor.
    pub table: TableState,
    /// Bumped whenever the visible rows are replaced (not when they only grow).
    pub version: u64,
    pub query: TextEdit,
    pub search: Latest<Answer>,
    pub applied_query: String,
    /// When the worker of the answer last taken finished.
    pub last_answer_done: Option<Instant>,
    /// Left side of the status bar (docs/design.md "Labels").
    pub status: String,
    /// Result of the last update check, shown in the status bar.
    pub notice: String,
    /// The error banner above the grid.
    pub error: Option<ErrorKind>,
    /// A database chosen with "Choose Database…" (replaces `--db`).
    pub db_override: Option<PathBuf>,
    pub children: Vec<Child>,
    /// Where the main window is; the first child opens centered over it.
    pub main_placement: Option<rune::windows::WindowPlacement>,
    /// Top-left (logical points) of the child opened last; the next one cascades from it.
    pub child_pos: Option<(f64, f64)>,
    pub fonts_open: bool,
    pub db_total: Option<u64>,
    pub loading: bool,
    pub writing: bool,
    pub fetching: bool,
    pub http_done: usize,
    pub update: Option<update::Update>,
    pub cancel: Arc<AtomicBool>,
    pub bench: Option<Run>,
    pub beat: u64,
    /// The row Return or a double click opened in a child window.
    pub detail: Option<Row>,
    pub scheme: ColorScheme,
    /// View > Theme: which tokens the views use. `file_theme` (from `--theme-file`) wins until a
    /// menu item picks one.
    pub theme: ThemeChoice,
    pub file_theme: Option<Theme>,
    /// Bumped on every theme change: the views of every window read the state, so each one
    /// redraws, and `theme-switch` waits for them.
    pub theme_gen: u64,
    /// The appearance the last view run saw (views cannot write state, hence the `Cell`).
    pub seen_dark: Cell<bool>,
    pub zoom: f32,
    /// Last three menu/keyboard actions, shown in File > Recent.
    pub recent: Vec<String>,
    pub chord_pending: Option<Instant>,
    pub settings_open: bool,
    /// What the native menu was last built from; it is rebuilt when this changes.
    pub menu_sig: String,
    pub state_run: Option<bench::StateRun>,
    /// Progress of the running DB write or HTTP fetch, 0..=1 (tray title and tooltip).
    pub progress: f32,
    /// `--scenario=tray-anim`: keep the tray animating without real work.
    pub tray_forced: bool,
    /// "Hide from Dock": the app runs with the accessory activation policy (macOS).
    pub hide_dock: bool,
    /// "Keep Running When Closed": closing the main window of a regular app keeps the app.
    pub keep_running: bool,
    /// Whether the main window is shown, for the tray's Show/Hide label.
    pub main_shown: bool,
    /// The activation policy last applied: true is Regular (Dock icon and menu bar).
    pub policy_regular: bool,
    /// The open About window (one at a time) and its decoded icon.
    pub about: Option<WindowHandle>,
    pub about_icon: Option<rune::Pixels>,
    pub about_copied: bool,
    /// Where the main window is and where it came from.
    pub router: Router,
    /// Home's scroll offset (points) saved when leaving it, and the one still to restore.
    pub home_scroll: f32,
    pub home_restore: Option<f32>,
    /// Horizontal scroll accumulated by the current trackpad gesture.
    pub swipe: f32,
    home_vp_top: f32,
    /// Settings is rebuilt on every visit: the draft text size resets, `settings_builds` counts.
    pub settings_draft: f32,
    pub settings_builds: u32,
    /// The row the `/item/<id>` page shows.
    pub item: Option<Row>,
    /// The plain textarea and the code editor (the Editor window and the Editor route).
    pub editor: crate::editor::Editor,
    pub editor_window: Option<WindowHandle>,
    /// The layout demo window and its right-to-left toggle.
    pub layout_open: bool,
    pub layout_rtl: bool,
    pub layout_window: Option<WindowHandle>,
    pub images: crate::images::Images,
    /// The Files page: the open CSV or Markdown file.
    pub files: crate::files::Files,
    /// The Charts window and the sparkline data.
    pub charts: crate::charts::Charts,
    /// The Terminal window (rio-vt) and its screen.
    pub terminal: crate::terminal_ui::Terminal,
    /// The web view (wry) and its toolbar.
    pub web: crate::web::WebState,
    /// What the Dock badge shows now, and what Settings knows about the login item.
    pub dock_badge: u32,
    /// Which banners (error, crash) the last poll saw, so a new one slides in.
    pub banners_seen: (bool, bool),
    pub login: crate::dock::Login,
    /// The dummy API token in the Keychain (Settings), and the store the headless calls use.
    pub secret: crate::secure::Secret,
    pub secret_store: Box<dyn crate::secure::Store>,
    /// The sidebar's open state and width (kept across routes and windows).
    pub sidebar: crate::sidebar::Pane,
    /// Reduce Motion as the main view last saw it (a handler cannot ask).
    pub reduced_motion: Cell<bool>,
    /// The last panic on a background thread, shown as a banner until dismissed.
    pub crash: Option<crate::crash::Report>,
    /// Where the Export and Import dialogs start (Settings > Choose Folder…).
    pub export_dir: Option<PathBuf>,
    /// The answer to the confirm dialog before Delete Row.
    pub confirm: crate::interop::Confirm,
    /// Post a system notification when Insert 10,000 Rows finishes (the real app only).
    pub notify_enabled: bool,
    pub notify_permission: crate::interop::Permission,
    /// `layout-stress`: the 5,000-element tree shown instead of the app.
    pub stress: Option<crate::layout::Stress>,
    /// The main window's size at its last view (points), for the resize scenarios.
    pub win_size: Cell<(f32, f32)>,
}

impl State {
    /// The state with the initial rows: the first 10,000 of `items` (read on a task thread, or
    /// right here in headless tests, which have no event loop to hand results back).
    pub fn new(cfg: Arc<Config>, handle: Option<AppHandle<State>>) -> State {
        let mut state = State::blank(cfg, handle);
        state.start_initial_load();
        state.start_metrics_load();
        match state.route() {
            Route::Item(id) => state.load_item(id),
            Route::Editor => state.ensure_editor(),
            Route::Settings => {
                state.read_notification_permission();
                state.read_login_status();
                state.read_secret();
            }
            _ => {}
        }
        state
    }

    fn blank(cfg: Arc<Config>, handle: Option<AppHandle<State>>) -> State {
        let hide_dock = cfg.tray_only;
        let keep_running = cfg.keep_running;
        let cfg_collapsed = cfg.sidebar_collapsed;
        let router = Router::new(cfg.route);
        State {
            cfg,
            handle,
            source: Arc::new(Vec::new()),
            filtered: None,
            order: None,
            sort_seq: 0,
            table: TableState::new().key("table"),
            version: 0,
            query: TextEdit::default(),
            // Debounce stays at zero (the default): keystroke-to-update is not padded.
            search: Latest::default(),
            applied_query: String::new(),
            last_answer_done: None,
            status: "No data loaded".into(),
            notice: String::new(),
            error: None,
            db_override: None,
            children: Vec::new(),
            fonts_open: false,
            db_total: None,
            loading: false,
            writing: false,
            fetching: false,
            http_done: 0,
            update: None,
            cancel: Arc::new(AtomicBool::new(false)),
            bench: None,
            beat: 0,
            detail: None,
            scheme: ColorScheme::System,
            theme: ThemeChoice::System,
            file_theme: None,
            theme_gen: 0,
            seen_dark: Cell::new(false),
            zoom: 1.0,
            recent: Vec::new(),
            main_placement: None,
            child_pos: None,
            chord_pending: None,
            settings_open: false,
            menu_sig: String::new(),
            state_run: None,
            progress: 0.0,
            tray_forced: false,
            hide_dock,
            keep_running,
            main_shown: true,
            policy_regular: true,
            about: None,
            about_icon: None,
            about_copied: false,
            router,
            home_scroll: 0.0,
            home_restore: None,
            swipe: 0.0,
            home_vp_top: 0.0,
            settings_draft: 1.0,
            settings_builds: 0,
            item: None,
            editor: crate::editor::Editor::new(),
            editor_window: None,
            layout_open: false,
            layout_rtl: false,
            layout_window: None,
            images: crate::images::Images::new(),
            files: crate::files::Files::new(),
            charts: crate::charts::Charts::new(),
            terminal: crate::terminal_ui::Terminal::new(),
            web: crate::web::WebState::new(),
            dock_badge: 0,
            banners_seen: (false, false),
            login: crate::dock::Login::Unknown,
            secret: crate::secure::Secret::Unknown,
            secret_store: crate::secure::default_store(),
            crash: None,
            sidebar: crate::sidebar::Pane::new(!cfg_collapsed),
            reduced_motion: Cell::new(false),
            export_dir: None,
            confirm: crate::interop::native_confirm,
            notify_enabled: false,
            notify_permission: crate::interop::Permission::Unknown,
            stress: None,
            win_size: Cell::new((0.0, 0.0)),
        }
    }

    /// The rows the grid shows before sorting: the search result, else everything loaded.
    pub(crate) fn base(&self) -> &Arc<Vec<Row>> {
        self.filtered.as_ref().unwrap_or(&self.source)
    }

    pub fn visible_len(&self) -> usize {
        self.base().len()
    }

    /// Row `i` of the grid, in sorted order.
    pub fn row(&self, i: usize) -> &Row {
        let base = self.base();
        match &self.order {
            Some(order) => &base[order[i] as usize],
            None => &base[i],
        }
    }

    /// "Choose Database…": a file dialog; the chosen file replaces `--db` and loads its rows.
    pub fn choose_database(&mut self, tx: &mut Tx) {
        tx.open_file(
            crate::ui::database_dialog(),
            |s: &mut State, picked, _tx: &mut Tx| {
                if let Some(path) = crate::interop::chosen(picked) {
                    s.db_override = Some(path);
                    s.error = None;
                    s.source = Arc::new(Vec::new());
                    s.start_initial_load();
                    s.reload_chart_data();
                }
            },
        );
    }

    /// The database in use: the one chosen in the app, else `--db`.
    pub fn db_path(&self) -> Option<PathBuf> {
        self.db_override.clone().or_else(|| self.cfg.db.clone())
    }

    /// The database could not be opened or read: the banner, and the status bar in place of
    /// "Loading…" or "Inserting…".
    fn database_failed(&mut self) {
        self.error = Some(ErrorKind::Database);
        self.status = "Could not open the database.".into();
    }

    fn replace_source(&mut self, rows: Vec<Row>) {
        self.source = Arc::new(rows);
        self.filtered = None;
        self.order = None;
        self.version += 1;
        self.table.clear_selection();
    }

    // ---- routing ------------------------------------------------------------------------

    pub fn route(&self) -> Route {
        self.router.current()
    }

    /// A sidebar click, a double click on a row, or `--route`: go to `route`.
    pub fn navigate(&mut self, route: Route, tx: &mut Tx) {
        let from = self.route();
        if self.router.go(route) {
            self.route_changed(from, tx);
        }
    }

    pub fn nav_back(&mut self, tx: &mut Tx) -> bool {
        let from = self.route();
        let moved = self.router.back().is_some();
        if moved {
            self.route_changed(from, tx);
        }
        moved
    }

    pub fn nav_forward(&mut self, tx: &mut Tx) -> bool {
        let from = self.route();
        let moved = self.router.forward().is_some();
        if moved {
            self.route_changed(from, tx);
        }
        moved
    }

    /// Per-route state: Home saves its scroll offset on the way out and restores it on the way
    /// back (the search text lives in the titlebar and is never dropped); Settings starts over.
    fn route_changed(&mut self, from: Route, tx: &mut Tx) {
        if from == Route::Home {
            // Both reads run before this handler's commit, while Home is still laid out.
            tx.read_layout("viewport", |s: &mut State, r, _| {
                s.home_vp_top = r.map_or(0.0, |r| r[1]);
            });
            tx.read_layout("rows", |s: &mut State, r, _| {
                s.home_scroll = r.map_or(0.0, |r| (s.home_vp_top - r[1]).max(0.0));
            });
        }
        match self.route() {
            Route::Home => self.home_restore = Some(self.home_scroll).filter(|y| *y > 0.0),
            Route::Settings => {
                self.settings_draft = self.zoom;
                self.settings_builds += 1;
                self.read_notification_permission();
                self.read_login_status();
                self.read_secret();
            }
            Route::About => crate::about::load_icon(self),
            Route::Item(id) => self.load_item(id),
            Route::Editor => self.ensure_editor(),
            _ => {}
        }
    }

    /// The row of `/item/<id>`: from the loaded rows, else one query on a task thread.
    fn load_item(&mut self, id: i64) {
        self.item = self.row_by_id(id);
        if self.item.is_some() {
            return;
        }
        let (Some(path), Some(handle)) = (self.db_path(), self.handle.clone()) else {
            return;
        };
        let _ = rune::task::spawn("db-item", move || {
            let row = db::item_by_id(&path, id);
            handle.update(move |s, tx| {
                tx.instant();
                if s.route() == Route::Item(id) {
                    s.item = row;
                }
            });
        });
    }

    // ---- sorting ------------------------------------------------------------------------

    /// Orders the visible rows by the sort the header shows, again after the rows changed. The
    /// work runs on a task thread; only the finished order comes back.
    pub fn resort(&mut self) {
        if let Some((column, dir)) = self.table.sort().map(|(c, d)| (c.to_string(), d)) {
            self.start_sort(&column, dir);
        }
    }

    /// A header click (`Table::on_sort`): sort the visible rows by `column`.
    pub fn start_sort(&mut self, column: &str, dir: SortDir) {
        self.sort_seq += 1;
        let seq = self.sort_seq;
        let rows = self.base().clone();
        let column = column.to_string();
        let trigger = Instant::now();
        let work = move || {
            let order = sort_order(&rows, &column, dir);
            (order, trigger.elapsed().as_secs_f64() * 1000.0)
        };
        let Some(handle) = self.handle.clone() else {
            // Headless tests: no event loop, sort in place.
            self.order = Some(work().0);
            return;
        };
        let result = rune::task::spawn("table-sort", move || {
            let (order, done_ms) = work();
            let done_at = Instant::now();
            handle.update(move |s, tx| {
                tx.instant();
                if seq != s.sort_seq {
                    return;
                }
                s.order = Some(order);
                s.version += 1;
                // The viewport follows the row that was on top; show the new first row instead.
                tx.scroll_to_y(crate::ui::GRID_VIEWPORT, 0.0);
                if let Some(b) = s.bench.as_mut() {
                    b.sort_ms = Some(done_ms);
                    b.sort_finished = Some(done_at);
                }
                bench::mark_rows_landed();
            });
        });
        if let Err(e) = result {
            self.status = format!("cannot start task: {e}");
        }
    }

    // ---- initial data ---------------------------------------------------------------------

    pub fn start_initial_load(&mut self) {
        let Some(path) = self.db_path() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            match db::first_rows(&path, db::INITIAL_ROWS) {
                Ok(rows) => self.source = Arc::new(rows),
                Err(_) => self.database_failed(),
            }
            return;
        };
        let started = Instant::now();
        let result = rune::task::spawn("db-initial", move || {
            let rows = db::first_rows(&path, db::INITIAL_ROWS);
            let took = started.elapsed();
            log_op("db initial load", took, rows.as_ref().map(|r| r.len()));
            handle.update(move |s, tx| {
                tx.instant();
                // A "Load" or a fetch that finished first wins.
                match rows {
                    Ok(rows) if s.source.is_empty() && !s.loading => {
                        tx.animated();
                        s.status = format!(
                            "{} rows · Loaded from SQLite in {}",
                            fmt_count(rows.len()),
                            fmt_duration(took.as_secs_f64() * 1000.0)
                        );
                        s.replace_source(rows);
                        s.resort();
                    }
                    Err(_) => s.database_failed(),
                    _ => {}
                }
            });
        });
        if let Err(e) = result {
            self.status = format!("Could not start the task: {e}");
        }
    }

    // ---- SQLite -------------------------------------------------------------------------

    /// "Load": stream the whole `items` table into the list on a task thread.
    pub fn start_load(&mut self) {
        if self.loading {
            return;
        }
        let (Some(path), Some(handle)) = (self.db_path(), self.handle.clone()) else {
            self.database_failed();
            return;
        };
        self.loading = true;
        self.error = None;
        self.progress = 0.0;
        self.status = "Loading 100,000 rows…".into();
        let started = Instant::now();
        let result = rune::task::spawn("db-load", move || {
            let mut first = true;
            let sink_handle = handle.clone();
            let result = db::stream_items(&path, |chunk| {
                let is_first = std::mem::take(&mut first);
                sink_handle.update(move |s, tx| s.land_chunk(chunk, is_first, tx));
                true
            });
            let elapsed = started.elapsed();
            handle.update(move |s, tx| s.finish_load(result, elapsed, tx));
        });
        if let Err(e) = result {
            self.loading = false;
            self.status = format!("cannot start task: {e}");
        }
    }

    fn land_chunk(&mut self, chunk: Vec<Row>, first: bool, tx: &mut Tx) {
        tx.instant();
        if first {
            // The grid replaces the empty state with a fade although no input caused this.
            tx.animated();
            self.replace_source(chunk);
            bench::mark_rows_landed();
        } else {
            Arc::make_mut(&mut self.source).extend(chunk);
        }
        self.progress = (self.source.len() as f32 / LOAD_ROWS as f32).min(1.0);
    }

    fn finish_load(&mut self, result: Result<usize, String>, took: Duration, tx: &mut Tx) {
        tx.instant();
        self.loading = false;
        log_op("db load", took, result.as_ref().copied());
        match result {
            Ok(n) => {
                self.status = format!(
                    "{} rows · Loaded from SQLite in {}",
                    fmt_count(n),
                    fmt_duration(took.as_secs_f64() * 1000.0)
                );
            }
            Err(_) => self.database_failed(),
        }
        if let Some(b) = self.bench.as_mut() {
            b.load_finished = Some(Instant::now());
            b.load_db_ms = Some(took.as_secs_f64() * 1000.0);
        }
        self.resort();
    }

    /// "Insert 10k": one transaction on a task thread.
    pub fn start_insert(&mut self) {
        if self.writing {
            return;
        }
        let (Some(path), Some(handle)) = (self.db_path(), self.handle.clone()) else {
            self.database_failed();
            return;
        };
        self.writing = true;
        self.error = None;
        self.status = "Inserting 10,000 rows…".into();
        self.progress = 0.0;
        let trigger = Instant::now();
        let result = rune::task::spawn("db-write", move || {
            let progress_handle = handle.clone();
            let result = db::insert_rows(&path, &|n| {
                let p = n as f32 / db::INSERT_ROWS as f32;
                progress_handle.update(move |s, _| s.progress = p);
            });
            let done_ms = trigger.elapsed().as_secs_f64() * 1000.0;
            log_op(
                "db insert",
                trigger.elapsed(),
                result.as_ref().map(|d| d.rows),
            );
            handle.update(move |s, tx| {
                tx.instant();
                s.writing = false;
                match result {
                    Ok(done) => {
                        s.db_total = Some(done.total);
                        s.notify_insert_done(done.rows, done.write_ms);
                        s.status = format!(
                            "{} rows · Inserted {} rows in {}",
                            fmt_count(s.source.len()),
                            fmt_count(done.rows),
                            fmt_duration(done.write_ms)
                        );
                        if let Some(b) = s.bench.as_mut() {
                            b.write_ms = Some(done_ms);
                            b.write_total = Some(done.total);
                            b.write_finished = Some(Instant::now());
                        }
                        bench::mark_rows_landed();
                    }
                    Err(_) => s.database_failed(),
                }
            });
        });
        if let Err(e) = result {
            self.writing = false;
            self.status = format!("Could not start the task: {e}");
        }
    }

    /// The search box changed: ask for the new result set (latest wins, no debounce).
    pub fn on_query_changed(&mut self) {
        let query = self.query.text.clone();
        if query.is_empty() {
            self.search.cancel();
            self.applied_query.clear();
            self.filtered = None;
            self.order = None;
            self.version += 1;
            self.resort();
            return;
        }
        let Some(path) = self.db_path() else {
            self.database_failed();
            return;
        };
        self.search.request(query, move |q| {
            let started = Instant::now();
            let rows = db::search(&path, &q);
            Answer {
                query: q,
                rows,
                query_ms: started.elapsed().as_secs_f64() * 1000.0,
                done_at: Instant::now(),
            }
        });
    }

    /// Takes a finished search answer into the list. True when the list changed.
    pub fn take_answer(&mut self) -> bool {
        let Some(answer) = self.search.take() else {
            return false;
        };
        self.last_answer_done = Some(answer.done_at);
        log_op(
            &format!("db search '{}'", answer.query),
            Duration::from_secs_f64(answer.query_ms / 1000.0),
            answer.rows.as_ref().map(|r| r.len()),
        );
        match answer.rows {
            Ok(rows) => {
                self.status = format!(
                    "{} rows · Search finished in {}",
                    fmt_count(rows.len()),
                    fmt_duration(answer.query_ms)
                );
                self.filtered = Some(Arc::new(rows));
                self.order = None;
                self.version += 1;
                self.applied_query = answer.query;
                self.resort();
                bench::mark_rows_landed();
            }
            Err(_) => self.database_failed(),
        }
        true
    }

    // ---- HTTP ---------------------------------------------------------------------------

    fn http_base(&mut self) -> Option<(String, AppHandle<State>)> {
        match (self.cfg.http_base.clone(), self.handle.clone()) {
            (Some(base), Some(handle)) => Some((base.trim_end_matches('/').to_string(), handle)),
            _ => {
                self.error = Some(ErrorKind::Server);
                None
            }
        }
    }

    /// "Fetch": GET `items.json` (optionally slowed by the fixture server) into the list.
    pub fn start_fetch(&mut self, delay_ms: Option<u32>) {
        if self.fetching {
            return;
        }
        let Some((base, handle)) = self.http_base() else {
            return;
        };
        self.fetching = true;
        self.error = None;
        self.status = "Fetching items…".into();
        let cancel = self.cancel.clone();
        let started = Instant::now();
        self.progress = 0.0;
        let result = rune::task::spawn("http-fetch", move || {
            let progress_handle = handle.clone();
            let result = http::fetch_items(&base, delay_ms, &|p| {
                progress_handle.update(move |s, _| s.progress = p);
            });
            let took = started.elapsed();
            log_op("http fetch", took, result.as_ref().map(|r| r.len()));
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            handle.update(move |s, tx| {
                tx.instant();
                s.fetching = false;
                match result {
                    Ok(rows) => {
                        s.status = format!(
                            "{} rows · Loaded from the server in {}",
                            fmt_count(rows.len()),
                            fmt_duration(took.as_secs_f64() * 1000.0)
                        );
                        if let Some(b) = s.bench.as_mut() {
                            b.http_ms = Some(took.as_secs_f64() * 1000.0);
                            b.http_rows = Some(rows.len());
                            b.http_finished = Some(Instant::now());
                        }
                        s.replace_source(rows);
                        s.resort();
                        bench::mark_rows_landed();
                    }
                    Err(e) => {
                        s.error = Some(ErrorKind::Server);
                        if let Some(b) = s.bench.as_mut() {
                            b.error = Some(e);
                        }
                    }
                }
            });
        });
        if let Err(e) = result {
            self.fetching = false;
            self.status = format!("Could not start the task: {e}");
        }
    }

    /// "Fetch 100": 100 small requests on 8 task threads, with a progress count.
    pub fn start_fetch_many(&mut self) {
        if self.fetching {
            return;
        }
        let Some((base, handle)) = self.http_base() else {
            return;
        };
        self.fetching = true;
        self.http_done = 0;
        self.progress = 0.0;
        self.error = None;
        self.status = "Fetching items…".into();
        let trigger = Instant::now();
        let progress: Arc<dyn Fn(http::Progress) + Send + Sync> = Arc::new(move |p| {
            let done_ms = trigger.elapsed().as_secs_f64() * 1000.0;
            handle.update(move |s, tx| {
                tx.instant();
                s.http_done = p.done;
                s.progress = p.done as f32 / http::MANY as f32;
                if p.finished {
                    log::info!(
                        "http fetch 100: {} ok, {} errors, cancelled {} in {done_ms:.1} ms",
                        p.ok,
                        p.errors,
                        p.cancelled
                    );
                    s.fetching = false;
                    if p.errors > 0 && p.ok == 0 {
                        s.error = Some(ErrorKind::Server);
                    } else if !p.cancelled {
                        s.status = format!(
                            "{} requests · Fetched from the server in {}",
                            fmt_count(p.ok),
                            fmt_duration(done_ms)
                        );
                    }
                    if let Some(b) = s.bench.as_mut() {
                        b.many = Some((p.ok, p.errors));
                        b.http_ms = Some(done_ms);
                        b.http_finished = Some(Instant::now());
                    }
                }
            });
        });
        http::fetch_many(base, http::MANY, self.cancel.clone(), progress);
    }

    // ---- Update -------------------------------------------------------------------------

    /// "Check for updates": fetch the manifest on a task thread.
    pub fn start_update_check(&mut self) {
        self.start_update_check_with(self.bench.is_some());
    }

    /// `verify_payload`: also download the payload and verify its signature (scenario only).
    pub fn start_update_check_with(&mut self, verify_payload: bool) {
        let (Some(url), Some(handle)) = (self.cfg.update_url.clone(), self.handle.clone()) else {
            self.notice = "Could not check for updates.".into();
            return;
        };
        let pubkey = self.cfg.update_pubkey.clone();
        self.notice = "Checking for updates…".into();
        let result = rune::task::spawn("update-check", move || {
            let started = Instant::now();
            let outcome = update::check(&url, &pubkey, verify_payload);
            log::info!(
                "update check: {} in {:.1} ms",
                outcome.summary(),
                started.elapsed().as_secs_f64() * 1000.0
            );
            handle.update(move |s, tx| {
                tx.instant();
                s.notice = outcome.summary();
                if let Some(b) = s.bench.as_mut() {
                    b.update = Some(outcome.clone());
                    b.update_finished = Some(Instant::now());
                }
                s.update = outcome.update;
            });
        });
        if let Err(e) = result {
            self.notice = format!("Could not start the task: {e}");
        }
    }

    /// "Install and Relaunch": download, verify the minisign signature, replace the app, relaunch.
    /// Wired but not exercised by the bench (needs a signed bundle).
    pub fn start_install(&mut self) {
        let (Some(update), Some(handle)) = (self.update.clone(), self.handle.clone()) else {
            return;
        };
        self.notice = "Downloading the update…".into();
        let result = rune::task::spawn("update-install", move || {
            let outcome = update::download_verify_install(&update, true);
            match &outcome {
                Ok(ms) => log::info!("update install: verified and installed in {ms:.1} ms"),
                Err(e) => log::error!("update install: {e}"),
            }
            handle.update(move |s, tx| match outcome {
                Ok(_) => {
                    s.notice = "Update installed. Restarting…".into();
                    tx.relaunch();
                }
                Err(_) => s.notice = "The update signature is not valid.".into(),
            });
        });
        if let Err(e) = result {
            self.notice = format!("Could not start the task: {e}");
        }
    }

    // ---- Windows ------------------------------------------------------------------------

    /// Opens the next free child window (at most [`MAX_CHILDREN`]).
    pub fn open_child(&mut self, tx: &mut Tx) -> bool {
        if self.children.len() >= MAX_CHILDREN {
            return false;
        }
        let Some(n) = (0..MAX_CHILDREN).find(|n| {
            let key = format!("child-{n}");
            !self.children.iter().any(|c| c.key == key)
        }) else {
            return false;
        };
        let key = format!("child-{n}");
        let mut spec = SharedWindowSpec::new(
            key.clone(),
            format!("Window {}", n + 1),
            CHILD_SIZE,
            child_view,
        )
        // Rune's default floor is 420x400, which would clamp a 400x300 window.
        .options(
            WindowOptions::default()
                .transparent(true)
                .min_size((200.0, 150.0)),
        )
        // No native title bar and no native buttons: the view draws its own.
        .titlebar(Titlebar::new(CHILD_BAR_H).controls(false))
        .on_key(window_on_key)
        .on_close(on_child_close);
        if let Some((x, y)) = self.next_child_pos() {
            spec = spec.logical_position((x, y));
        }
        bench::child_presented_reset(&key);
        let presented_key = key.clone();
        let presented_handle = self.handle.clone();
        let requested = Instant::now();
        let encoded_key = key.clone();
        spec = spec.on_frame_encoded(move |f| bench::wmark_encoded(&encoded_key, f));
        spec = spec.on_frame_presented(move |p| {
            if bench::wmark_presented(&presented_key, p)
                && let Some(handle) = &presented_handle
            {
                handle.wake();
            }
            if let Some(at) = p.presented_at()
                && bench::child_presented(&presented_key, at)
                && let Some(handle) = &presented_handle
            {
                let (key, ms) = (
                    presented_key.clone(),
                    at.saturating_duration_since(requested).as_secs_f64() * 1000.0,
                );
                handle.update(move |s, tx| {
                    // The open animation plays although no input caused this commit.
                    tx.animated();
                    if let Some(c) = s.children.iter_mut().find(|c| c.key == key) {
                        c.open_ms = Some(ms);
                    }
                });
            }
        });
        if let Some(handle) = self.handle.clone() {
            spec = spec.on_ready(move |window| {
                bench::announce_window(window);
                handle.wake();
            });
        }
        let window = tx.open_shared_window(spec);
        self.children.push(Child {
            key,
            handle: window,
            open_ms: None,
        });
        true
    }

    fn next_child_pos(&mut self) -> Option<(f64, f64)> {
        let prev = self.child_pos.filter(|_| !self.children.is_empty());
        let pos = child_position(&self.main_placement?, prev);
        self.child_pos = Some(pos);
        Some(pos)
    }

    pub fn open_fonts(&mut self, tx: &mut Tx) {
        if self.fonts_open {
            return;
        }
        self.fonts_open = true;
        let spec = SharedWindowSpec::new("fonts", "Fonts", (720.0, 560.0), fonts_view)
            .min_size((300.0, 200.0))
            // A standard titled window: content starts below the native titlebar.
            .chrome(rune::Chrome {
                full_size_content: false,
                ..rune::Chrome::DEFAULT
            })
            .on_key(window_on_key)
            .on_ready(bench::announce_window)
            .on_close(on_fonts_close);
        tx.open_shared_window(spec);
    }

    /// Main window closing: close every child (Rune does not do it on macOS by itself for a
    /// kept-alive app) and stop background requests.
    pub fn close_all(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        // A tray-only app lives on and can start new requests: they get a fresh flag.
        self.cancel = Arc::new(AtomicBool::new(false));
        self.search.cancel();
        for child in self.children.drain(..) {
            child.handle.close();
        }
        // The other shared windows too: Rune keeps them open when the app keeps running.
        for window in OPEN_WINDOWS.with(|w| std::mem::take(&mut *w.borrow_mut())) {
            window.close();
        }
    }
}

impl State {
    // ---- appearance, zoom, menu actions --------------------------------------------------

    pub fn dark_now(&self) -> bool {
        if let Some(t) = &self.file_theme {
            return t.dark;
        }
        match self.scheme {
            ColorScheme::Dark => true,
            ColorScheme::Light => false,
            _ => self.seen_dark.get(),
        }
    }

    /// The tokens the views paint with right now. System follows the OS appearance, and the OS
    /// "Increase contrast" setting selects the high contrast tokens.
    pub fn resolve_theme(&self, system_dark: bool, increased_contrast: bool) -> Theme {
        if let Some(t) = &self.file_theme {
            return t.clone();
        }
        let choice = match self.theme {
            ThemeChoice::System if increased_contrast => ThemeChoice::HighContrast,
            other => other,
        };
        theme::builtin(choice, system_dark)
    }

    pub fn toggle_dark(&mut self, tx: &mut Tx) {
        let next = if self.dark_now() {
            ThemeChoice::Light
        } else {
            ThemeChoice::Dark
        };
        self.set_theme(next, tx);
    }

    /// View > Theme: switch the tokens of every window and the native chrome with them.
    pub fn set_theme(&mut self, choice: ThemeChoice, tx: &mut Tx) {
        self.theme = choice;
        self.file_theme = None;
        self.scheme = choice.scheme();
        self.theme_gen += 1;
        self.apply_scheme(tx);
    }

    /// The native side of the theme (titlebars, system materials) for every window: a scheme set
    /// through `Tx` reaches only the window that handled the menu action.
    fn apply_scheme(&self, tx: &mut Tx) {
        match &self.handle {
            Some(handle) => handle.set_color_scheme(self.scheme),
            None => tx.set_color_scheme(self.scheme),
        }
    }

    /// A theme file was read (or read again after a change): its tokens replace the built-in ones.
    pub fn apply_file_theme(&mut self, tokens: Theme, tx: &mut Tx) {
        self.scheme = if tokens.dark {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        };
        bench::theme_applied(&tokens);
        self.file_theme = Some(tokens);
        self.theme_gen += 1;
        self.apply_scheme(tx);
    }

    pub fn note_recent(&mut self, label: &str) {
        self.recent.retain(|r| r != label);
        self.recent.insert(0, label.to_string());
        self.recent.truncate(3);
    }

    /// One entry point for menu items and key bindings.
    pub fn run_action(&mut self, action: &str, tx: &mut Tx) {
        match action {
            "settings" => self.open_settings(tx),
            "check_updates" => {
                self.start_update_check();
                self.note_recent("Check for Updates");
            }
            "open_child" => {
                self.open_child(tx);
                self.note_recent("New Window");
            }
            "load" => {
                self.start_load();
                self.note_recent("Load from DB");
            }
            "fetch" => {
                self.start_fetch(None);
                self.note_recent("Fetch from HTTP");
            }
            "insert" => self.start_insert(),
            "close_window" => {
                if !crate::platform::close_key_window() {
                    tx.close_window();
                }
            }
            "find" => tx.focus("search", true),
            "toggle_dark" => self.toggle_dark(tx),
            "show_fonts" => self.open_fonts(tx),
            "open_editor" => self.open_editor(tx),
            "open_file" => self.open_file_dialog(tx),
            "export" => self.export_items(tx),
            "import" => self.import_items_dialog(tx),
            "show_layout" => self.open_layout(tx),
            "show_images" => self.open_images(tx),
            "show_charts" => self.open_charts(tx),
            "show_terminal" => self.open_terminal(tx),
            "show_web" => self.open_web(tx),
            "toggle_sidebar" => self.toggle_sidebar(tx),
            "hide_dock" => self.set_hide_dock(!self.hide_dock),
            "keep_running" => self.set_keep_running(!self.keep_running),
            "zoom_in" => self.zoom = (self.zoom * 1.1).min(2.0),
            "zoom_out" => self.zoom = (self.zoom / 1.1).max(0.6),
            "zoom_reset" => self.zoom = 1.0,
            "fullscreen" => tx.toggle_full_screen(),
            "show_log" => {
                if let Some(paths) = crate::FOLDERS.get() {
                    log::info!("show log folder: {}", paths.logs.display());
                    if let Err(e) = std::process::Command::new("open").arg(&paths.logs).spawn() {
                        log::error!("show log folder: {e}");
                    }
                }
            }
            "docs" => {
                let _ = tx.open_url("https://github.com/anomalyco/rune");
            }
            "quit" => tx.quit(),
            _ => {}
        }
    }

    /// Switches between a regular app and a tray-only app (macOS activation policy Regular and
    /// Accessory) with Rune's `AppHandle::set_dock_icon`; windows, the tray and the global hotkey
    /// stay. The menu and tray checkmarks follow in `poll`.
    pub fn set_hide_dock(&mut self, hide: bool) {
        self.hide_dock = hide;
        log::info!(
            "tray-only mode {}",
            if hide { "on (Hide from Dock)" } else { "off" }
        );
        self.sync_policy();
    }

    /// The main window shown or hidden: its Show/Hide label, and the activation policy with it.
    pub fn set_main_shown(&mut self, shown: bool) {
        self.main_shown = shown;
        self.sync_policy();
    }

    /// Windows on screen: the main window and every other window the app keeps a flag for.
    pub fn open_window_count(&self) -> usize {
        [
            self.main_shown,
            self.fonts_open,
            self.settings_open,
            self.about.is_some(),
            self.layout_open,
            self.editor.window_open,
            self.charts.window_open,
            self.images.window_open,
            self.terminal.window_open,
            self.web.window_open,
        ]
        .into_iter()
        .filter(|open| *open)
        .count()
            + self.children.len()
    }

    /// An Accessory app has no menu bar, so a tray-only app is Regular while a window is open and
    /// goes back to Accessory when the last one closes (macOS). Cheap: acts only on a change.
    pub fn sync_policy(&mut self) {
        let windows = self.open_window_count();
        let regular = dock_visible(self.hide_dock, windows);
        if regular == self.policy_regular {
            return;
        }
        self.policy_regular = regular;
        log::info!(
            "activation policy {} (hide from dock {}, {windows} open window(s))",
            if regular { "regular" } else { "accessory" },
            self.hide_dock
        );
        if regular && self.hide_dock {
            // `set_dock_icon` is applied later by the event loop, and macOS drops an activation
            // that comes before the change: change the policy here, then activate.
            crate::platform::become_regular();
            crate::platform::activate();
        }
        if let Some(handle) = &self.handle {
            handle.set_dock_icon(regular);
        }
    }

    /// Keep Running When Closed (tray menu and Settings): kept in `settings.json`.
    pub fn set_keep_running(&mut self, on: bool) {
        self.keep_running = on;
        log::info!("keep running when closed {}", if on { "on" } else { "off" });
        if let Some(file) = crate::settings::path()
            && let Err(e) = crate::settings::write_keep_running(&file, on)
        {
            log::error!("settings {}: {e}", file.display());
        }
    }

    pub fn open_settings(&mut self, tx: &mut Tx) {
        if self.settings_open {
            return;
        }
        self.settings_open = true;
        self.read_notification_permission();
        self.read_login_status();
        self.read_secret();
        let spec = SharedWindowSpec::new("settings", "Settings", (420.0, 440.0), settings_view)
            .min_size((300.0, 180.0))
            .chrome(rune::Chrome {
                full_size_content: false,
                ..rune::Chrome::DEFAULT
            })
            .on_key(window_on_key)
            .on_ready(bench::announce_window)
            .on_close(|s: &mut State, _| {
                s.settings_open = false;
                s.sync_policy();
            });
        tx.open_shared_window(spec);
    }

    // ---- grid selection ---------------------------------------------------------------------

    /// The row under the grid's cursor (the table names rows by id, so it survives a re-sort).
    fn selected_row(&self) -> Option<Row> {
        let id: i64 = self.table.cursor()?.parse().ok()?;
        self.row_by_id(id)
    }

    /// Return or a double click on a row (`Table::on_open`): show it in a child window.
    pub fn open_row(&mut self, id: &str, tx: &mut Tx) {
        let Some(row) = id.parse().ok().and_then(|id| self.row_by_id(id)) else {
            return;
        };
        self.detail = Some(row);
        if self.children.is_empty() {
            self.open_child(tx);
        }
    }

    /// Right-click menu of a grid row: Copy Name, Copy as JSON, Delete Row.
    pub fn row_context_menu(&mut self, tx: &mut Tx, id: i64, at: impl Into<rune::PopupAnchor>) {
        let menu = PopupMenu::new()
            .item(PopupItem::new("copy-name", "Copy Name"))
            .item(PopupItem::new("copy-json", "Copy as JSON"))
            .item(PopupItem::new("delete", "Delete Row"));
        tx.popup_menu(menu, at, move |s: &mut State, picked, tx| {
            let Some(row) = s.row_by_id(id) else { return };
            match picked {
                Some("copy-name") => tx.copy(row.name.clone()),
                Some("copy-json") => tx.copy(row.json().to_string()),
                Some("delete") => s.request_delete(id),
                _ => {}
            }
        });
    }

    /// Selects grid row `index` and opens its context menu, as a right click at `at` does. (Anchored
    /// to the row element instead, the native menu becomes as wide as the row.)
    pub fn open_row_context_menu(&mut self, tx: &mut Tx, index: usize, at: (f32, f32)) {
        if index < self.visible_len() {
            let id = self.row(index).id;
            self.table.select(id.to_string());
            self.row_context_menu(tx, id, at);
        }
    }

    pub fn delete_row(&mut self, id: i64) {
        Arc::make_mut(&mut self.source).retain(|r| r.id != id);
        if let Some(rows) = self.filtered.as_mut() {
            Arc::make_mut(rows).retain(|r| r.id != id);
        }
        self.order = None;
        self.version += 1;
        self.table.clear_selection();
        self.resort();
    }

    pub(crate) fn row_by_id(&self, id: i64) -> Option<Row> {
        self.base().iter().find(|r| r.id == id).cloned()
    }

    /// Key bindings of the main window, after the focused control passed the key up (so a
    /// focused search box keeps its editing keys, and the focused grid its own navigation).
    /// True when the key was used.
    pub fn handle_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.handle_chord(ev, tx) {
            return true;
        }
        let hit = |action: &str| keymap::keybind(action).is_some_and(|k| k.matches(ev));
        if hit("nav_back") {
            return self.nav_back(tx);
        }
        if hit("nav_forward") {
            return self.nav_forward(tx);
        }
        if hit("copy_row") && self.route() == Route::Home {
            let Some(row) = self.selected_row() else {
                return false;
            };
            tx.copy(format!(
                "{}\t{}\t{}\t{}\t{}",
                row.id,
                row.name,
                row.category,
                row.price_text(),
                row.created_text()
            ));
            return true;
        }
        false
    }

    /// Cmd+K then Cmd+T (default) toggles dark mode; any other key cancels the chord.
    pub fn handle_chord(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let (Some(first), Some(second)) =
            (keymap::step("dark_chord", 0), keymap::step("dark_chord", 1))
        else {
            return false;
        };
        let pending = self
            .chord_pending
            .take()
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2));
        if pending && second.matches(ev) {
            self.toggle_dark(tx);
            return true;
        }
        if first.matches(ev) {
            self.chord_pending = Some(Instant::now());
            return true;
        }
        false
    }

    // ---- native menu ------------------------------------------------------------------------

    fn menu_signature(&self) -> String {
        format!(
            "{}|{}|{}|{:?}|{:?}|{}",
            self.dark_now(),
            self.writing,
            self.hide_dock,
            self.recent,
            self.menu_theme(),
            self.sidebar.open
        )
    }

    /// The checked View > Theme item; none while a theme file is in use.
    fn menu_theme(&self) -> Option<ThemeChoice> {
        self.file_theme.is_none().then_some(self.theme)
    }

    /// Rebuilds the native menu when something it shows changed (checkmark, enabled state,
    /// recent list).
    pub fn sync_menu(&mut self) {
        let sig = self.menu_signature();
        if sig == self.menu_sig {
            return;
        }
        self.menu_sig = sig;
        if let Some(handle) = &self.handle {
            let _ = handle.set_menu(menu_items(
                self.dark_now(),
                self.writing,
                self.hide_dock,
                &self.recent,
                self.menu_theme(),
                self.sidebar.open,
            ));
        }
    }
}

/// "About Battle Rune": replaces the standard About item in the macOS app menu (Opt+click opens
/// the standard panel instead); in Help elsewhere.
fn about_item() -> MenuItem<State> {
    if cfg!(target_os = "macos") {
        MenuItem::about(crate::about::TITLE, crate::about::action)
    } else {
        MenuItem::with_action(crate::about::TITLE, crate::about::action)
            .id("about")
            .menu("Help")
    }
}

/// The action a File > Recent entry (the label `note_recent` stored) runs again.
pub fn recent_action(label: &str) -> &'static str {
    match label {
        "Check for Updates" => "check_updates",
        "New Window" => "open_child",
        "Fetch from HTTP" => "fetch",
        _ => "load",
    }
}

fn menu_action(title: &str, action: &'static str) -> MenuItem<State> {
    let mut item = MenuItem::with_action(title, move |s: &mut State, tx: &mut Tx| {
        s.run_action(action, tx)
    })
    .id(action);
    if let Some(shortcut) = keymap::shortcut(action) {
        item = item.key_equivalent(shortcut);
    }
    item
}

/// The application menu bar. On macOS the app-name menu (About, Services, Hide, Quit, ...), Edit,
/// Window and Help already exist (Rune builds them), custom items are added into them by name.
/// Elsewhere the app-menu items move into File and Help.
pub fn menu_items(
    dark: bool,
    writing: bool,
    hide_dock: bool,
    recent: &[String],
    theme: Option<ThemeChoice>,
    sidebar_open: bool,
) -> Vec<MenuItem<State>> {
    let mac = cfg!(target_os = "macos");
    let app_menu = |item: MenuItem<State>, other: &str| if mac { item } else { item.menu(other) };
    let mut items = vec![
        about_item(),
        app_menu(
            menu_action("Check for Updates\u{2026}", "check_updates"),
            "Help",
        ),
        app_menu(menu_action("Settings\u{2026}", "settings"), "File"),
        menu_action("New Window", "open_child").menu("File"),
        menu_action("Open Editor", "open_editor").menu("File"),
        menu_action("Open File\u{2026}", "open_file").menu("File"),
        menu_action("Load from DB", "load").menu("File"),
        menu_action("Fetch from HTTP", "fetch").menu("File"),
        MenuItem::with_action("Insert 10k", |s: &mut State, tx: &mut Tx| {
            s.run_action("insert", tx)
        })
        .id("insert")
        .enabled(!writing)
        .menu("File"),
        menu_action("Import\u{2026}", "import").menu("File"),
        menu_action("Export\u{2026}", "export").menu("File"),
        MenuItem::separator().menu("File"),
    ];
    let recents: Vec<MenuItem<State>> = if recent.is_empty() {
        vec![
            MenuItem::with_action("(none)", |_: &mut State, _: &mut Tx| {})
                .id("recent-none")
                .enabled(false),
        ]
    } else {
        recent
            .iter()
            .enumerate()
            .map(|(i, label)| {
                // Choosing an entry runs the action again.
                let action = recent_action(label);
                MenuItem::with_action(label.clone(), move |s: &mut State, tx: &mut Tx| {
                    s.run_action(action, tx)
                })
                .id(format!("recent-{i}"))
            })
            .collect()
    };
    items.push(
        MenuItem::submenu("Recent", recents)
            .id("recent")
            .menu("File"),
    );
    items.push(MenuItem::separator().menu("File"));
    // keys_first: Cmd+W goes to the key window first (a child or About window closes itself).
    items.push(
        menu_action("Close Window", "close_window")
            .keys_first()
            .menu("File"),
    );
    if !mac {
        items.push(
            MenuItem::with_action("Exit", |s: &mut State, tx: &mut Tx| {
                s.run_action("quit", tx)
            })
            .id("quit")
            .menu("File"),
        );
    }
    items.push(menu_action("Find", "find").menu("Edit").after("selectAll:"));
    items.push(
        menu_action("Toggle Dark Mode", "toggle_dark")
            .checked(dark)
            .menu("View"),
    );
    // Rune's menu items have a checkmark but no radio style: the checked one is the current theme.
    let themes = ThemeChoice::ALL.map(|choice| {
        MenuItem::with_action(choice.title(), move |s: &mut State, tx: &mut Tx| {
            s.set_theme(choice, tx)
        })
        .id(choice.id())
        .checked(theme == Some(choice))
    });
    items.push(MenuItem::submenu("Theme", themes).id("theme").menu("View"));
    items.push(
        menu_action(
            if sidebar_open {
                "Hide Sidebar"
            } else {
                "Show Sidebar"
            },
            "toggle_sidebar",
        )
        .menu("View"),
    );
    items.push(menu_action("Show Fonts Window", "show_fonts").menu("View"));
    items.push(menu_action("Layout Demo", "show_layout").menu("View"));
    items.push(menu_action("Images", "show_images").menu("View"));
    items.push(menu_action("Charts", "show_charts").menu("View"));
    items.push(menu_action("Terminal", "show_terminal").menu("View"));
    items.push(menu_action("Web View", "show_web").menu("View"));
    if mac {
        items.push(
            menu_action("Hide from Dock", "hide_dock")
                .checked(hide_dock)
                .menu("View"),
        );
    }
    items.push(menu_action("Zoom In", "zoom_in").menu("View"));
    items.push(menu_action("Zoom Out", "zoom_out").menu("View"));
    items.push(menu_action("Actual Size", "zoom_reset").menu("View"));
    if !mac {
        // macOS adds Enter Full Screen to the View menu itself.
        items.push(menu_action("Enter Full Screen", "fullscreen").menu("View"));
    }
    items.push(menu_action("Documentation", "docs").menu("Help"));
    items.push(menu_action("Show Log Folder", "show_log").menu("Help"));
    items
}

/// Escape closes the focused child window; the chord works everywhere.
pub fn window_on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let closes = |action: &str| keymap::keybind(action).is_some_and(|k| k.matches(ev));
    if closes("close_child") || closes("close_window") {
        tx.close_window();
        return true;
    }
    s.handle_chord(ev, tx)
}

/// The search box changed (kept as a free function for the view's `fn` handler).
pub fn search_changed(s: &mut State) {
    s.on_query_changed();
}

pub fn main_on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.handle_key(ev, tx)
}

fn on_child_close(s: &mut State, tx: &mut Tx) {
    if let Some(key) = tx.window_key().map(str::to_owned) {
        log::info!("window closed: {key}");
        s.children.retain(|c| c.key != key);
        s.sync_policy();
    }
}

fn on_fonts_close(s: &mut State, _tx: &mut Tx) {
    s.fonts_open = false;
    s.sync_policy();
}

/// Where a new child opens (top-left, logical points): centered over the main window when no
/// other child is open, otherwise 24 px right and down from `prev`, kept inside the work area.
pub fn child_position(
    main: &rune::windows::WindowPlacement,
    prev: Option<(f64, f64)>,
) -> (f64, f64) {
    let (mx, my) = main.logical_position();
    let (mw, mh) = main.logical_content_size();
    let (cw, ch) = (CHILD_SIZE.0 as f64, CHILD_SIZE.1 as f64);
    let mut pos = match prev {
        Some((x, y)) => (x + CASCADE_STEP, y + CASCADE_STEP),
        None => (mx + (mw as f64 - cw) / 2.0, my + (mh as f64 - ch) / 2.0),
    };
    if let Some(((wx, wy), (ww, wh))) = main.logical_work_area() {
        pos.0 = pos.0.min(wx + ww as f64 - cw).max(wx);
        pos.1 = pos.1.min(wy + wh as f64 - ch).max(wy);
    }
    pos
}

pub fn on_main_placement(
    s: &mut State,
    placement: rune::windows::WindowPlacement,
    _tx: &mut Tx,
) -> bool {
    s.main_placement = Some(placement);
    false
}

/// Whether the app shows its Dock icon and menu bar: always, unless it is tray-only with no window.
pub fn dock_visible(hide_dock: bool, open_windows: usize) -> bool {
    !hide_dock || open_windows > 0
}

/// Regular app, keep running off: the main window closing ends the app. Regular with keep running
/// on, and tray-only: the windows close and the process stays (and the tray), until Quit (the
/// tray's, or the app menu's in the regular app).
pub fn quits_when_main_closes(hide_dock: bool, keep_running: bool, already_quitting: bool) -> bool {
    !hide_dock && !keep_running && !already_quitting
}

/// The app is `keep_running` so the tray-only app survives its last window; a regular app quits
/// here instead (`Tx::quit`, since Rune's default quit on the last window is off).
pub fn on_main_close(s: &mut State, tx: &mut Tx) {
    log::info!(
        "window closed: main (tray-only {}, keep running {})",
        s.hide_dock,
        s.keep_running
    );
    s.close_all();
    s.set_main_shown(false);
    if quits_when_main_closes(s.hide_dock, s.keep_running, rune::quitting()) {
        tx.quit();
    }
}

/// Cmd+Q and the app-menu Quit: a tray-only app closes its windows and defers the quit (a
/// logout or shutdown still quits); a regular app quits, whatever Keep Running says.
pub fn on_quit_request(
    s: &mut State,
    reason: rune::QuitReason,
    _tx: &mut Tx,
) -> rune::QuitResponse {
    log::info!(
        "quit requested: {reason:?}, {}",
        if s.hide_dock {
            "tray-only: windows close, app stays"
        } else {
            "quitting"
        }
    );
    if !s.hide_dock || reason.is_session_end() {
        return rune::QuitResponse::Quit;
    }
    s.close_all();
    if let Some(handle) = &s.handle {
        handle.close();
    }
    rune::QuitResponse::Defer
}

/// A click on the Dock icon (macOS): with no window on screen the default brings the hidden main
/// window back, so only the Show/Hide label needs to know.
pub fn on_reopen(s: &mut State, has_visible_windows: bool, _tx: &mut Tx) -> bool {
    log::info!("reopen: visible windows {has_visible_windows}");
    if !has_visible_windows {
        s.set_main_shown(true);
    }
    false
}

/// Called every frame of the main window.
pub fn poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    s.sync_menu();
    s.sync_policy();
    crate::tray::set_menu_state(s.hide_dock, s.keep_running, s.main_shown);
    crate::tray::tick(s.writing || s.fetching || s.tray_forced, s.progress, tx);
    if let Some(y) = s.home_restore.take()
        && s.route() == Route::Home
    {
        tx.scroll_to_y(crate::ui::GRID_VIEWPORT, y);
    }
    let mut changed = s.take_answer();
    changed |= s.images_poll();
    changed |= s.charts_poll(tx);
    changed |= s.terminal_poll();
    changed |= s.web.poll();
    s.sync_dock();
    // A banner that a task brought slides in although no input caused it.
    let banners = (s.error.is_some(), s.crash.is_some());
    if (banners.0 && !s.banners_seen.0) || (banners.1 && !s.banners_seen.1) {
        tx.animated();
    }
    s.banners_seen = banners;
    changed |= bench::state_step(s, tx);
    changed |= bench::step(s, tx);
    changed
}

pub use crate::ui::{child_view, fonts_view, settings_view, view};
