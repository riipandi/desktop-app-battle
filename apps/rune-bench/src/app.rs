//! State, actions and views of the bench app. One state `S` is shared by every window
//! (`SharedWindowSpec` windows read the same `State`).

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use std::borrow::Cow;

use rune::tok::{self, Theme};
use rune::{
    Align, AppHandle, Color, ColorScheme, Cx, El, Family, KeyEvent, Latest, MenuItem, PopupItem,
    PopupMenu, SharedWindowSpec, SystemMaterial, TextEdit, TextStyle, Titlebar, Tx, WindowHandle,
    WindowOptions, col, el, row, text, text_input,
};

use crate::bench::{self, Run};
use crate::db::{self, Row};
use crate::keymap;
use crate::{http, update};
use rune_kit::{Cell as GridCell, Kit, SortDir, Table, TableColumn, TableState, TableStyle};

pub const ROW_H: f32 = 28.0;
pub const MAX_CHILDREN: usize = 5;
pub const CHILD_BAR_H: f32 = 34.0;

/// Command line configuration (see `main.rs`).
#[derive(Clone, Debug)]
pub struct Config {
    pub db: Option<PathBuf>,
    pub http_base: Option<String>,
    pub update_url: Option<String>,
    pub update_pubkey: String,
    pub duration_s: f64,
    /// `--native-titlebar`: the standard titlebar instead of the custom 40 px bar.
    pub native_titlebar: bool,
    /// `--tray-only`: start as an accessory app (no Dock icon, not in Cmd+Tab).
    pub tray_only: bool,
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
            duration_s: 10.0,
            native_titlebar: false,
            tray_only: false,
        }
    }
}

pub struct Child {
    pub key: String,
    pub handle: WindowHandle,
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
    pub status: String,
    pub http_status: String,
    pub update_status: String,
    pub children: Vec<Child>,
    pub fonts_open: bool,
    pub shared_counter: u32,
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
    /// The checkmark the tray menu was last drawn with.
    pub tray_hide_dock: bool,
    /// The open About window (one at a time) and its decoded icon.
    pub about: Option<WindowHandle>,
    pub about_icon: Option<rune::Pixels>,
    pub about_copied: bool,
}

impl State {
    /// The state with the initial rows: the first 10,000 of `items` (read on a task thread, or
    /// right here in headless tests, which have no event loop to hand results back).
    pub fn new(cfg: Arc<Config>, handle: Option<AppHandle<State>>) -> State {
        let mut state = State::blank(cfg, handle);
        state.start_initial_load();
        state
    }

    fn blank(cfg: Arc<Config>, handle: Option<AppHandle<State>>) -> State {
        let hide_dock = cfg.tray_only;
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
            http_status: String::new(),
            update_status: String::new(),
            children: Vec::new(),
            fonts_open: false,
            shared_counter: 0,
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
            seen_dark: Cell::new(false),
            zoom: 1.0,
            recent: Vec::new(),
            chord_pending: None,
            settings_open: false,
            menu_sig: String::new(),
            state_run: None,
            progress: 0.0,
            tray_forced: false,
            hide_dock,
            tray_hide_dock: hide_dock,
            about: None,
            about_icon: None,
            about_copied: false,
        }
    }

    /// The rows the grid shows before sorting: the search result, else everything loaded.
    fn base(&self) -> &Arc<Vec<Row>> {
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

    fn replace_source(&mut self, rows: Vec<Row>) {
        self.source = Arc::new(rows);
        self.filtered = None;
        self.order = None;
        self.version += 1;
        self.table.clear_selection();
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

    fn start_initial_load(&mut self) {
        let Some(path) = self.cfg.db.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            if let Ok(rows) = db::first_rows(&path, db::INITIAL_ROWS) {
                self.source = Arc::new(rows);
            }
            return;
        };
        let started = Instant::now();
        let result = rune::task::spawn("db-initial", move || {
            let rows = db::first_rows(&path, db::INITIAL_ROWS);
            let took = started.elapsed();
            handle.update(move |s, tx| {
                tx.instant();
                // A "Load" or a fetch that finished first wins.
                if let (Ok(rows), true) = (rows, s.source.is_empty() && !s.loading) {
                    s.status = format!(
                        "Loaded from SQLite in {:.0} ms",
                        took.as_secs_f64() * 1000.0
                    );
                    s.replace_source(rows);
                    s.resort();
                }
            });
        });
        if let Err(e) = result {
            self.status = format!("cannot start task: {e}");
        }
    }

    // ---- SQLite -------------------------------------------------------------------------

    /// "Load": stream the whole `items` table into the list on a task thread.
    pub fn start_load(&mut self) {
        if self.loading {
            return;
        }
        let (Some(path), Some(handle)) = (self.cfg.db.clone(), self.handle.clone()) else {
            self.status = "Load needs --db=<path>".into();
            return;
        };
        self.loading = true;
        self.status = "Loading...".into();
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
            self.replace_source(chunk);
            bench::mark_rows_landed();
        } else {
            Arc::make_mut(&mut self.source).extend(chunk);
        }
        self.status = format!("Loading... {} rows", self.source.len());
    }

    fn finish_load(&mut self, result: Result<usize, String>, took: Duration, tx: &mut Tx) {
        tx.instant();
        self.loading = false;
        self.status = match result {
            Ok(n) => format!("Loaded {n} rows in {:.0} ms", took.as_secs_f64() * 1000.0),
            Err(e) => format!("Load failed: {e}"),
        };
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
        let (Some(path), Some(handle)) = (self.cfg.db.clone(), self.handle.clone()) else {
            self.status = "Insert needs --db=<path>".into();
            return;
        };
        self.writing = true;
        self.status = "Inserting 10,000 rows...".into();
        self.progress = 0.0;
        let trigger = Instant::now();
        let result = rune::task::spawn("db-write", move || {
            let progress_handle = handle.clone();
            let result = db::insert_rows(&path, &|n| {
                let p = n as f32 / db::INSERT_ROWS as f32;
                progress_handle.update(move |s, _| s.progress = p);
            });
            let done_ms = trigger.elapsed().as_secs_f64() * 1000.0;
            handle.update(move |s, tx| {
                tx.instant();
                s.writing = false;
                match result {
                    Ok(done) => {
                        s.db_total = Some(done.total);
                        s.status = format!(
                            "Inserted {} rows in {:.0} ms; table now has {} rows",
                            done.rows, done.write_ms, done.total
                        );
                        if let Some(b) = s.bench.as_mut() {
                            b.write_ms = Some(done_ms);
                            b.write_total = Some(done.total);
                            b.write_finished = Some(Instant::now());
                        }
                        bench::mark_rows_landed();
                    }
                    Err(e) => s.status = format!("Insert failed: {e}"),
                }
            });
        });
        if let Err(e) = result {
            self.writing = false;
            self.status = format!("cannot start task: {e}");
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
        let Some(path) = self.cfg.db.clone() else {
            self.status = "Search needs --db=<path>".into();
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
        match answer.rows {
            Ok(rows) => {
                self.status = format!(
                    "{} rows match \"{}\" ({:.0} ms)",
                    rows.len(),
                    answer.query,
                    answer.query_ms
                );
                self.filtered = Some(Arc::new(rows));
                self.order = None;
                self.version += 1;
                self.applied_query = answer.query;
                self.resort();
                bench::mark_rows_landed();
            }
            Err(e) => self.status = format!("Search failed: {e}"),
        }
        true
    }

    // ---- HTTP ---------------------------------------------------------------------------

    fn http_base(&mut self) -> Option<(String, AppHandle<State>)> {
        match (self.cfg.http_base.clone(), self.handle.clone()) {
            (Some(base), Some(handle)) => Some((base.trim_end_matches('/').to_string(), handle)),
            _ => {
                self.http_status = "Fetch needs --http-base=<url>".into();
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
        self.http_status = "Fetching items.json...".into();
        let cancel = self.cancel.clone();
        let started = Instant::now();
        self.progress = 0.0;
        let result = rune::task::spawn("http-fetch", move || {
            let progress_handle = handle.clone();
            let result = http::fetch_items(&base, delay_ms, &|p| {
                progress_handle.update(move |s, _| s.progress = p);
            });
            let took = started.elapsed();
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            handle.update(move |s, tx| {
                tx.instant();
                s.fetching = false;
                match result {
                    Ok(rows) => {
                        s.http_status = format!(
                            "Fetched {} rows in {:.0} ms",
                            rows.len(),
                            took.as_secs_f64() * 1000.0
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
                        s.http_status = format!("Fetch failed: {e}");
                        if let Some(b) = s.bench.as_mut() {
                            b.error = Some(e);
                        }
                    }
                }
            });
        });
        if let Err(e) = result {
            self.fetching = false;
            self.http_status = format!("cannot start task: {e}");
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
        self.http_status = format!("Fetching 0/{}", http::MANY);
        let trigger = Instant::now();
        let progress: Arc<dyn Fn(http::Progress) + Send + Sync> = Arc::new(move |p| {
            let done_ms = trigger.elapsed().as_secs_f64() * 1000.0;
            handle.update(move |s, tx| {
                tx.instant();
                s.http_done = p.done;
                s.progress = p.done as f32 / http::MANY as f32;
                if p.finished {
                    s.fetching = false;
                    s.http_status = if p.cancelled {
                        format!("Cancelled at {}/{}", p.done, http::MANY)
                    } else {
                        format!("Fetched {} ok, {} failed", p.ok, p.errors)
                    };
                    if let Some(b) = s.bench.as_mut() {
                        b.many = Some((p.ok, p.errors));
                        b.http_ms = Some(done_ms);
                        b.http_finished = Some(Instant::now());
                    }
                } else {
                    s.http_status = format!("Fetching {}/{}", p.done, http::MANY);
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
            self.update_status = "Check needs --update-url=<url>".into();
            return;
        };
        let pubkey = self.cfg.update_pubkey.clone();
        self.update_status = "Checking for updates...".into();
        let result = rune::task::spawn("update-check", move || {
            let outcome = update::check(&url, &pubkey, verify_payload);
            handle.update(move |s, tx| {
                tx.instant();
                s.update_status = outcome.summary();
                if let Some(b) = s.bench.as_mut() {
                    b.update = Some(outcome.clone());
                    b.update_finished = Some(Instant::now());
                }
                s.update = outcome.update;
            });
        });
        if let Err(e) = result {
            self.update_status = format!("cannot start task: {e}");
        }
    }

    /// "Install update": download, verify the minisign signature, replace the app, relaunch.
    /// Wired but not exercised by the bench (needs a signed bundle).
    pub fn start_install(&mut self) {
        let (Some(update), Some(handle)) = (self.update.clone(), self.handle.clone()) else {
            return;
        };
        self.update_status = "Downloading update...".into();
        let result = rune::task::spawn("update-install", move || {
            let outcome = update::download_verify_install(&update, true);
            handle.update(move |s, tx| match outcome {
                Ok(_) => {
                    s.update_status = "Installed, relaunching".into();
                    tx.relaunch();
                }
                Err(e) => s.update_status = format!("install failed: {e}"),
            });
        });
        if let Err(e) = result {
            self.update_status = format!("cannot start task: {e}");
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
            format!("Child {}", n + 1),
            (400.0, 300.0),
            child_view,
        )
        // Rune's default floor is 420x400, which would clamp a 400x300 window.
        .options(WindowOptions {
            transparent: true,
            min_size: Some((200.0, 150.0)),
            ..WindowOptions::default()
        })
        // No native title bar and no native buttons: the view draws its own.
        .titlebar(Titlebar::new(CHILD_BAR_H).controls(false))
        .on_key(window_on_key)
        .on_close(on_child_close);
        bench::child_presented_reset(&key);
        let presented_key = key.clone();
        spec = spec.on_frame_presented(move |p| {
            if let Some(at) = p.presented_at() {
                bench::child_presented(&presented_key, at);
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
        });
        true
    }

    pub fn open_fonts(&mut self, tx: &mut Tx) {
        if self.fonts_open {
            return;
        }
        self.fonts_open = true;
        let spec = SharedWindowSpec::new("fonts", "Fonts", (620.0, 560.0), fonts_view)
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
        self.search.cancel();
        for child in self.children.drain(..) {
            child.handle.close();
        }
    }
}

impl State {
    // ---- appearance, zoom, menu actions --------------------------------------------------

    pub fn dark_now(&self) -> bool {
        match self.scheme {
            ColorScheme::Dark => true,
            ColorScheme::Light => false,
            _ => self.seen_dark.get(),
        }
    }

    pub fn toggle_dark(&mut self, tx: &mut Tx) {
        self.scheme = if self.dark_now() {
            ColorScheme::Light
        } else {
            ColorScheme::Dark
        };
        // Native chrome (title bars, menus) follows too.
        tx.set_color_scheme(self.scheme);
    }

    fn note_recent(&mut self, label: &str) {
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
                self.note_recent("Open child");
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
            "close_window" => tx.close_window(),
            "find" => tx.focus("search", true),
            "toggle_dark" => self.toggle_dark(tx),
            "show_fonts" => self.open_fonts(tx),
            "hide_dock" => self.set_hide_dock(!self.hide_dock),
            "zoom_in" => self.zoom = (self.zoom * 1.1).min(2.0),
            "zoom_out" => self.zoom = (self.zoom / 1.1).max(0.6),
            "zoom_reset" => self.zoom = 1.0,
            "fullscreen" => tx.toggle_full_screen(),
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
        if let Some(handle) = &self.handle {
            handle.set_dock_icon(!hide);
        }
    }

    pub fn open_settings(&mut self, tx: &mut Tx) {
        if self.settings_open {
            return;
        }
        self.settings_open = true;
        let spec = SharedWindowSpec::new("settings", "Settings", (420.0, 260.0), settings_view)
            .min_size((300.0, 180.0))
            .chrome(rune::Chrome {
                full_size_content: false,
                ..rune::Chrome::DEFAULT
            })
            .on_key(window_on_key)
            .on_ready(bench::announce_window)
            .on_close(|s: &mut State, _| s.settings_open = false);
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
            .separator()
            .item(PopupItem::new("delete", "Delete Row"));
        tx.popup_menu(menu, at, move |s: &mut State, picked, tx| {
            let Some(row) = s.row_by_id(id) else { return };
            match picked {
                Some("copy-name") => tx.copy(row.name.clone()),
                Some("copy-json") => tx.copy(row.json().to_string()),
                Some("delete") => s.delete_row(id),
                _ => {}
            }
        });
    }

    /// Opens the row context menu over grid row `index` (anchored to the row element).
    pub fn open_row_context_menu(&mut self, tx: &mut Tx, index: usize) {
        if index < self.visible_len() {
            let id = self.row(index).id;
            self.row_context_menu(tx, id, id.to_string());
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

    fn row_by_id(&self, id: i64) -> Option<Row> {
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
        if hit("copy_row") {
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
            "{}|{}|{}|{:?}",
            self.dark_now(),
            self.writing,
            self.hide_dock,
            self.recent
        )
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
        menu_action("Open child", "open_child").menu("File"),
        menu_action("Load from DB", "load").menu("File"),
        menu_action("Fetch from HTTP", "fetch").menu("File"),
        MenuItem::with_action("Insert 10k", |s: &mut State, tx: &mut Tx| {
            s.run_action("insert", tx)
        })
        .id("insert")
        .enabled(!writing)
        .menu("File"),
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
                MenuItem::with_action(label.clone(), |_: &mut State, _: &mut Tx| {})
                    .id(format!("recent-{i}"))
                    .enabled(false)
            })
            .collect()
    };
    items.push(
        MenuItem::submenu("Recent", recents)
            .id("recent")
            .menu("File"),
    );
    // keys_first: Cmd+W goes to the key window first (a child or About window closes itself);
    // the menu item alone would close the main window, whichever window is key.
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
    items.push(menu_action("Show Fonts Window", "show_fonts").menu("View"));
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

pub fn main_on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.handle_key(ev, tx)
}

fn on_child_close(s: &mut State, tx: &mut Tx) {
    if let Some(key) = tx.window_key().map(str::to_owned) {
        s.children.retain(|c| c.key != key);
    }
}

fn on_fonts_close(s: &mut State, _tx: &mut Tx) {
    s.fonts_open = false;
}

pub fn on_main_close(s: &mut State, _tx: &mut Tx) {
    s.close_all();
}

/// Called every frame of the main window.
pub fn poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    s.sync_menu();
    if s.hide_dock != s.tray_hide_dock {
        s.tray_hide_dock = s.hide_dock;
        crate::tray::set_hide_dock(s.hide_dock);
    }
    crate::tray::tick(s.writing || s.fetching || s.tray_forced, s.progress, tx);
    let mut changed = s.take_answer();
    changed |= bench::state_step(s, tx);
    changed |= bench::step(s, tx);
    changed
}

// ---- Views ------------------------------------------------------------------------------

pub(crate) fn ui(z: f32) -> TextStyle {
    TextStyle::new(13.0 * z, 400.0)
}

pub(crate) fn label(t: &Theme, z: f32, content: impl Into<String>) -> El {
    text(content).font(ui(z)).color(t.text)
}

pub(crate) fn button(t: &Theme, z: f32, key: &'static str, caption: &str) -> El {
    el().key(key)
        .role("button")
        .label(caption)
        .focusable(true)
        .h(30.0 * z)
        .px(14.0)
        .radius(6.0)
        .fill(t.control_track)
        .hover_fill(t.hover)
        .center()
        .child(
            text(caption.to_string())
                .font(TextStyle::new(13.0 * z, 500.0))
                .color(t.text),
        )
}

/// Sorted row indices for `column` (ties by id). Pure, so it runs on a task thread.
pub fn sort_order(rows: &[Row], column: &str, dir: SortDir) -> Vec<u32> {
    let mut order: Vec<u32> = (0..rows.len() as u32).collect();
    let key = |a: &Row, b: &Row| match column {
        "name" => a.name.cmp(&b.name),
        "category" => a.category.cmp(&b.category),
        "price" => a.price.total_cmp(&b.price),
        "created" => a.created_at.cmp(&b.created_at),
        _ => a.id.cmp(&b.id),
    };
    order.sort_by(|&i, &j| {
        let (a, b) = (&rows[i as usize], &rows[j as usize]);
        dir.apply(key(a, b)).then(a.id.cmp(&b.id))
    });
    order
}

/// The data grid: Rune-kit's `Table` (sticky header, sort, resizable columns, virtualized rows,
/// keyboard navigation, selection) over the loaded rows; 80 / 240 / 140 / 110 / flexible columns.
fn grid(s: &State, dark: bool, _accent: Color, z: f32) -> El {
    let t = crate::theme::tokens(dark);
    let body = TextStyle::new(t.font_md * z, 400.0);
    let style = TableStyle {
        row_height: t.row_height * z,
        header_height: 28.0 * z,
        cell_pad: t.space_md,
        font: body,
        mono: body.family(Family::Mono).features("'tnum' 1"),
        header_font: TextStyle::new(t.font_sm * z, 500.0),
        text: t.text,
        muted: t.text_muted,
        header_text: t.text_muted,
        rule: t.border,
        selected: t.selection,
        stripe: t.surface,
    };
    let kit = Kit::neutral(dark);
    Table::new(
        |s: &State| &s.table,
        |s: &mut State| &mut s.table,
        |s: &State| s.visible_len(),
        |s: &State, i| Cow::Owned(s.row(i).id.to_string()),
    )
    .column(
        TableColumn::new("id", "ID")
            .width(80.0)
            .min(48.0)
            .align(Align::End)
            .sortable(),
    )
    .column(
        TableColumn::new("name", "Name")
            .width(240.0)
            .min(80.0)
            .sortable(),
    )
    .column(
        TableColumn::new("category", "Category")
            .width(140.0)
            .min(80.0)
            .sortable(),
    )
    .column(
        TableColumn::new("price", "Price")
            .width(110.0)
            .min(64.0)
            .align(Align::End)
            .sortable(),
    )
    .column(
        TableColumn::new("created", "Created")
            .flex(1.0)
            .min(140.0)
            .sortable(),
    )
    .cell(|s: &State, i, column| {
        let r = s.row(i);
        match column {
            "id" => GridCell::text(r.id.to_string()).mono(),
            "name" => GridCell::text(&r.name),
            "category" => GridCell::text(&r.category),
            "price" => GridCell::text(r.price_text()),
            _ => GridCell::text(r.created_text()),
        }
    })
    .row(|s: &State, i, row| {
        let id = s.row(i).id;
        row.on_secondary_press(move |s: &mut State, press, tx| {
            if !s.table.is_selected(&id.to_string()) {
                s.table.select(id.to_string());
            }
            s.row_context_menu(tx, id, press);
        })
    })
    .on_sort(|s: &mut State, column, dir, _| s.start_sort(column, dir))
    .on_open(|s: &mut State, id, tx| s.open_row(id, tx))
    .zebra(true)
    .style(style)
    .name("Items")
    .build(s, &kit)
    .key("list")
    .grow(1.0)
    .min_h(0.0)
}

/// The search box: Obel Mono (the `Mono` font slot), single line.
fn search_box(s: &State, t: &Theme) -> El {
    text_input(&s.query, TextStyle::new(13.0, 400.0).family(Family::Mono))
        .key("search")
        .single_line()
        .on_edit(|s: &mut State| &mut s.query)
        .on_input_change(|s: &mut State, _| s.on_query_changed())
        .label("Search")
        .placeholder("search name (LIKE)", t.text_secondary)
        .w(300.0)
        .h(30.0)
        .px(8.0)
        .radius(6.0)
        .fill(t.control_track)
        .border(1.0, t.card_border)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    // Follows the system appearance (the view re-runs when it flips) unless the View menu forced
    // light or dark.
    let system_dark = cx.system_dark();
    s.seen_dark.set(system_dark);
    let dark = match s.scheme {
        ColorScheme::Dark => true,
        ColorScheme::Light => false,
        _ => system_dark,
    };
    let z = s.zoom;
    let t = tok::theme(dark);
    let insets = cx.chrome_insets();
    let custom_bar = insets.height > 0.0;

    // Custom titlebar: app title + search box, 40 px, drags the window (a double press zooms),
    // clear of the traffic lights on the leading edge.
    let bar = row()
        .key("titlebar")
        .window_drag()
        .w_full()
        .h(TITLEBAR_H)
        .items_center()
        .gap(14.0)
        .pl(insets.leading.max(12.0) + 4.0)
        .pr(insets.trailing.max(12.0))
        .child(
            text("Rune Bench")
                .font(TextStyle::new(15.0, 700.0))
                .color(t.text),
        )
        .child(el().grow(1.0))
        .child(search_box(s, &t));

    let mut header = row().items_center().gap(10.0);
    if !custom_bar {
        header = header
            .child(
                text("Rune Bench")
                    .font(TextStyle::new(18.0, 700.0))
                    .color(t.text),
            )
            .child(el().grow(1.0));
    } else {
        header = header.child(el().grow(1.0));
    }
    header = header
        .child(
            button(&t, z, "open-child", "Open child").on_press_tx(|s: &mut State, tx| {
                s.open_child(tx);
            }),
        )
        .child(
            button(&t, z, "open-fonts", "Fonts").on_press_tx(|s: &mut State, tx| s.open_fonts(tx)),
        )
        .child(
            button(&t, z, "check-update", "Check for updates")
                .on_press(|s: &mut State| s.start_update_check()),
        );
    if s.update.is_some() {
        header = header.child(
            button(&t, z, "install-update", "Install update")
                .on_press(|s: &mut State| s.start_install()),
        );
    }

    let mut db_row = row()
        .items_center()
        .gap(10.0)
        .child(label(&t, z, "SQLite"))
        .child(button(&t, z, "db-load", "Load").on_press(|s: &mut State| s.start_load()))
        .child(button(&t, z, "db-insert", "Insert 10k").on_press(|s: &mut State| s.start_insert()));
    if !custom_bar {
        db_row = db_row.child(search_box(s, &t));
    }

    let http_row = row()
        .items_center()
        .gap(10.0)
        .child(label(&t, z, "HTTP"))
        .child(button(&t, z, "http-fetch", "Fetch").on_press(|s: &mut State| s.start_fetch(None)))
        .child(
            button(&t, z, "http-fetch-100", "Fetch 100")
                .on_press(|s: &mut State| s.start_fetch_many()),
        )
        .child(
            text(s.http_status.clone())
                .font(ui(z))
                .color(t.text_secondary),
        );

    let mut status = row()
        .items_center()
        .gap(14.0)
        .child(text(s.status.clone()).font(ui(z)).color(t.text_secondary));
    if !s.update_status.is_empty() {
        status = status.child(
            text(s.update_status.clone())
                .font(ui(z))
                .color(t.text_secondary),
        );
    }
    if s.bench.is_some() {
        status = status.child(
            text(format!("frame tick {}", s.beat))
                .font(ui(z))
                .color(t.text_secondary),
        );
    }

    let list = grid(s, dark, cx.accent(), z);

    let body = col()
        .grow(1.0)
        .min_h(0.0)
        .padding(12.0)
        .gap(10.0)
        .child(header)
        .child(db_row)
        .child(http_row)
        .child(status)
        .child(list);

    let mut root = col().w_full().h_full().min_h(0.0).fill(t.bg);
    if custom_bar {
        root = root.child(bar);
    }
    root.child(body)
}

/// A round caption button for the frameless child windows.
fn caption_button(t: &Theme, key: &'static str, glyph: &str, label_text: &str) -> El {
    el().key(key)
        .role("button")
        .label(label_text)
        .focusable(true)
        .size(22.0, 22.0)
        .radius(11.0)
        .fill(t.control_track)
        .hover_fill(t.hover)
        .center()
        .child(
            text(glyph.to_string())
                .font(TextStyle::new(13.0, 600.0))
                .color(t.text),
        )
}

pub(crate) fn dark_for(s: &State, cx: &Cx<State>) -> bool {
    match s.scheme {
        ColorScheme::Dark => true,
        ColorScheme::Light => false,
        _ => cx.system_dark(),
    }
}

pub fn child_view(s: &State, cx: &mut Cx<State>) -> El {
    let t = tok::theme(dark_for(s, cx));
    let z = s.zoom;
    let bar = row()
        .key("child-bar")
        .window_drag()
        .w_full()
        .h(CHILD_BAR_H)
        .items_center()
        .gap(8.0)
        .px(12.0)
        .child(
            text("Child window")
                .font(TextStyle::new(14.0, 700.0))
                .color(t.text),
        )
        .child(el().grow(1.0))
        .child(
            caption_button(&t, "child-minimize", "-", "Minimize")
                .on_press_tx(|_: &mut State, tx| tx.minimize()),
        )
        .child(
            caption_button(&t, "child-close", "x", "Close")
                .on_press_tx(|_: &mut State, tx| tx.close_window()),
        );
    let body = col()
        .grow(1.0)
        .padding(16.0)
        .gap(10.0)
        .child(label(&t, z, format!("Open children: {}", s.children.len())))
        .child(label(
            &t,
            z,
            format!("Shared counter: {}", s.shared_counter),
        ))
        .child(label(
            &t,
            z,
            format!("Rows in the main list: {}", s.visible_len()),
        ))
        .child(
            button(&t, z, "child-increment", "Increment shared counter")
                .on_press(|s: &mut State| s.shared_counter += 1),
        );
    // Translucent fill over the system material: vibrancy on macOS, blur where the platform
    // offers it, the plain fill elsewhere. Rounded corners are the element's own radius.
    col()
        .w_full()
        .h_full()
        .radius(12.0)
        .fill(t.bg.alpha(0.78))
        .system_material(SystemMaterial::Popover)
        .child(bar)
        .child(body)
}

pub fn fonts_view(s: &State, cx: &mut Cx<State>) -> El {
    let t = tok::theme(dark_for(s, cx));
    let families: [(&str, Family); 4] = [
        ("Allo (embedded sans)", Family::Named("Allo")),
        ("Obel Mono (embedded mono)", Family::Named("Obel Mono")),
        ("Helvetica Neue (system)", Family::Named("Helvetica Neue")),
        ("Menlo (system)", Family::Named("Menlo")),
    ];
    let weights: [(&str, f32); 3] = [("Regular", 400.0), ("Medium", 500.0), ("Bold", 700.0)];
    let mut root = col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .padding(16.0)
        .gap(6.0)
        .child(
            text("Fonts")
                .font(TextStyle::new(18.0, 700.0))
                .color(t.text),
        );
    for (name, family) in families {
        root = root.child(
            text(name)
                .font(TextStyle::new(12.0, 400.0))
                .color(t.text_secondary),
        );
        for (weight_name, weight) in weights {
            root = root.child(
                text(format!(
                    "{weight_name} {weight:.0}: The quick brown fox 0123456789 ÅÉÎõü"
                ))
                .key(format!("font-{name}-{weight_name}"))
                .font(TextStyle::new(15.0, weight).family(family))
                .color(t.text),
            );
        }
    }
    root
}

pub fn settings_view(s: &State, cx: &mut Cx<State>) -> El {
    let t = tok::theme(dark_for(s, cx));
    let z = s.zoom;
    col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .padding(16.0)
        .gap(10.0)
        .child(
            text("Settings")
                .font(TextStyle::new(18.0, 700.0))
                .color(t.text),
        )
        .child(label(
            &t,
            z,
            format!(
                "Database: {}",
                s.cfg
                    .db
                    .as_ref()
                    .map_or("(none)".into(), |p| p.display().to_string())
            ),
        ))
        .child(label(&t, z, format!("Zoom: {:.0}%", z * 100.0)))
        .child(
            button(&t, z, "settings-dark", "Toggle dark mode")
                .on_press_tx(|s: &mut State, tx| s.toggle_dark(tx)),
        )
}
