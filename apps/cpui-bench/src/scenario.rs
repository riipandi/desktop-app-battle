//! Scenario runner: `--scenario=<name>` drives the app through one scripted run, prints one
//! JSON line in the shared schema (docs/scenario-schema.md) and exits. The scripted actions call
//! the same methods the buttons call (`start_query`, `start_insert`, `ui.open_window`, ...);
//! typing is simulated by setting the search string, because a windowed cpui app cannot inject
//! key events.
//!
//! "Presented" is the `App::paint` callback of a marker area in the window, which runs while the
//! frame is drawn, just before it is handed to the display (cpui has no present callback).

use std::time::{Duration, Instant};

use cpui::{Sort, Ui};
use serde_json::{Map, Value, json};

use crate::app::{Bench, MAX_CHILDREN, child_options, child_window};
use crate::app::{InputEffect, InputProbe, MAIN_TITLE, ROW_HEIGHT};
use crate::cli::{Scenario, State};
use crate::cmd::Cmd;
use crate::editor_ui::{self, Probe, Tab};
use crate::grid;
use crate::images;
use crate::metrics::{self, ms};
use crate::router::Route;
use crate::theme::{self, ThemeChoice};
use crate::workload::{self, sweep};

mod charts;
mod files;
mod terminal;
mod webview;

/// Time between the first frame and the first scripted action (the schema's settle time).
const SETTLE: Duration = Duration::from_secs(1);
/// `idle` waits this long after the first frame before its window starts.
const IDLE_SETTLE: Duration = Duration::from_secs(5);
/// A scenario that has not finished by now is aborted with exit status 1.
const TIMEOUT: Duration = Duration::from_secs(120);
const SEARCH_TEXT: &str = "alpha-00";
const SLOW_DELAY_MS: u32 = 2000;
/// `scroll` moves the list this many rows per second (turning around at the ends).
pub const SCROLL_ROWS_PER_S: f64 = 2_000.0;
/// Pause between two simulated keystrokes of `db-search` (not a debounce: each keystroke starts
/// its query at once).
const KEY_PAUSE: Duration = Duration::from_millis(100);
const HTTP_CLIENT: &str = "ureq";
/// `table-resize`: the Name column goes from one width to the other over one second.
const RESIZE_SECONDS: f32 = 1.0;
const RESIZE_FROM_PX: f32 = workload::NAME_WIDTHS.0;
const RESIZE_TO_PX: f32 = workload::NAME_WIDTHS.1;
/// `routes`: pass 1 makes the first visits (cold), in this order, from the start route Home;
/// passes 2 to `ROUTE_PASSES` visit all seven routes again (warm).
const ROUTES_COLD: [Route; 6] = [
    Route::Data,
    Route::Files,
    Route::Editor,
    Route::Settings,
    Route::About,
    Route::Item(1),
];
const ROUTES_CYCLE: [Route; 7] = [
    Route::Home,
    Route::Data,
    Route::Files,
    Route::Editor,
    Route::Settings,
    Route::About,
    Route::Item(1),
];
const ROUTE_PASSES: usize = 100;
/// `theme-switch`: alternating light and dark switches, and the pause between two of them.
const THEME_SWITCHES: usize = 20;
const THEME_PAUSE: Duration = Duration::from_millis(150);
/// `textarea-type` and `editor-type`: 300 keystrokes, one every 1/30 s on a fixed schedule.
const TYPE_KEYS: usize = 300;
const TYPE_KEYS_PER_S: f64 = 30.0;
/// `editor-scroll`: the code editor scrolls this many lines per second.
const EDITOR_LINES_PER_S: f64 = 2_000.0;
/// `input-latency`: 100 clicks, then 100 keystrokes, 100 ms apart.
const LATENCY_EVENTS: usize = 100;
const LATENCY_PAUSE: Duration = Duration::from_millis(100);
/// `layout-stress`: nodes in the tree.
pub const STRESS_NODES: usize = 5_000;
/// `sidebar-toggle`: toggles per run.
const SIDEBAR_TOGGLES: usize = 10;
/// `resize`: the window goes from `RESIZE_FROM` to `RESIZE_TO` and back in this many steps each way.
const RESIZE_STEPS: usize = 60;
const RESIZE_FROM: (f32, f32) = (800.0, 600.0);
const RESIZE_TO: (f32, f32) = (1600.0, 1000.0);

/// One measured window: from the scenario's trigger to its end.
struct Window {
    start: Instant,
    cpu_start: f64,
    ended: Option<Ended>,
}

struct Ended {
    window_ms: f64,
    cpu_percent: f64,
    frames: Map<String, Value>,
}

pub struct Run {
    pub kind: Scenario,
    t0: Instant,
    stage: u32,
    stage_at: Instant,
    mark: Option<Instant>,
    mark_end: Option<Instant>,
    t0_child: Option<Instant>,
    index: usize,
    /// Per-item results (child open times, keystroke times).
    list: Vec<Value>,
    keys: Vec<(f64, f64)>,
    rows: usize,
    window: Option<Window>,
    notes: Vec<String>,
    rss_before: Option<u64>,
    updates_before: usize,
    finished: bool,
    /// `theme-switch`: the directory of the token file it rewrites, and the file's load time.
    scratch: Option<std::path::PathBuf>,
    file_load_ms: f64,
    /// Keystrokes sent so far, the base `Editor`/text marker, and a click offset (`dy`).
    sent: usize,
    base: u64,
    dy: f64,
    /// Fields kept while a later stage of the scenario runs, and a time carried over.
    extra_pending: Option<Map<String, Value>>,
    mark_ms: f64,
    /// `layout-stress`: when the current trigger fired, the frame count then and the fields so far.
    trigger: Option<Instant>,
    trigger_frames: u64,
    stress_fields: Map<String, Value>,
    start_size: (f32, f32),
}

impl Run {
    fn new(kind: Scenario) -> Run {
        let now = Instant::now();
        Run {
            kind,
            t0: now,
            stage: 0,
            stage_at: now,
            mark: None,
            mark_end: None,
            t0_child: None,
            index: 0,
            list: Vec::new(),
            keys: Vec::new(),
            rows: 0,
            window: None,
            notes: Vec::new(),
            rss_before: None,
            updates_before: 0,
            finished: false,
            scratch: None,
            file_load_ms: 0.0,
            sent: 0,
            base: 0,
            dy: 0.0,
            extra_pending: None,
            mark_ms: 0.0,
            trigger: None,
            trigger_frames: 0,
            stress_fields: Map::new(),
            start_size: (0.0, 0.0),
        }
    }

    fn goto(&mut self, stage: u32) {
        self.stage = stage;
        self.stage_at = Instant::now();
    }
}

/// Progress of a `--state=<name>` run.
pub struct StateRun {
    stage: u32,
    stage_at: Instant,
    opened: usize,
}

impl Bench {
    /// Starts a `--state` run: theme, data, windows, then `STATE_READY`.
    pub fn begin_state(&mut self) {
        if self.cfg.state.is_none() && self.cfg.dark.is_none() {
            return;
        }
        self.state_run = Some(StateRun {
            stage: 0,
            stage_at: Instant::now(),
            opened: 0,
        });
        // The script opens these menus, so File > Recent has entries. Set here and not in
        // `state_step`: the native menu is synced in `update`, which a repaint does not run.
        if let Some(State::MenuApp | State::MenuFile | State::Tray) = self.cfg.state {
            self.note_recent("New Window", Cmd::OpenChild);
            self.note_recent("Load from DB", Cmd::LoadDb);
            self.note_recent("Fetch from HTTP", Cmd::FetchHttp);
        }
    }

    /// Called from the main window's `ui`. Stays quiet once the state is ready.
    pub fn state_step(&mut self, ui: &mut Ui<'_>) {
        let Some(run) = &self.state_run else { return };
        let (stage, age) = (run.stage, run.stage_at.elapsed());
        let state = self.cfg.state;
        ui.request_repaint();
        let goto = |bench: &mut Bench, stage: u32| {
            if let Some(run) = bench.state_run.as_mut() {
                run.stage = stage;
                run.stage_at = Instant::now();
            }
        };
        match stage {
            0 if age >= SETTLE => {
                if let Some(dark) = self.cfg.dark {
                    self.set_appearance(if dark {
                        cpui::Appearance::Dark
                    } else {
                        cpui::Appearance::Light
                    });
                }
                let wants_data = !matches!(state, Some(State::Fonts) | None);
                if wants_data && self.cfg.db.is_some() {
                    self.start_query(None);
                    goto(self, 1);
                } else {
                    goto(self, 2);
                }
            }
            1 => {
                let loaded = self
                    .track
                    .as_ref()
                    .is_some_and(|t| t.done.is_some() && t.visible.is_some());
                if loaded {
                    goto(self, 2);
                }
            }
            2 => match state {
                Some(State::Children) => {
                    let opened = self.state_run.as_ref().map_or(0, |r| r.opened);
                    if opened >= 3 {
                        goto(self, 3);
                    } else if opened == 0 || self.child_first_ui[opened - 1].is_some() {
                        self.apply_cmd(Cmd::OpenChild, ui);
                        if let Some(run) = self.state_run.as_mut() {
                            run.opened += 1;
                        }
                    }
                }
                Some(State::Fonts) => {
                    if !self.fonts_seen {
                        if age >= Duration::from_millis(50) {
                            self.apply_cmd(Cmd::ShowFonts, ui);
                        }
                    } else {
                        goto(self, 3);
                    }
                }
                Some(State::Editor) => {
                    self.ed.tab = crate::editor_ui::Tab::Code;
                    self.ed.want_focus = true;
                    if !self.editor_seen {
                        if age >= Duration::from_millis(50) {
                            self.apply_cmd(Cmd::OpenEditor, ui);
                        }
                    } else if self.ed.code_drawn {
                        goto(self, 3);
                    }
                }
                Some(State::Layout | State::LayoutRtl) => {
                    self.layout_rtl = state == Some(State::LayoutRtl);
                    if !self.layout_seen {
                        if age >= Duration::from_millis(50) {
                            self.apply_cmd(Cmd::ShowLayout, ui);
                        }
                    } else {
                        goto(self, 3);
                    }
                }
                Some(State::Images) => {
                    if !self.images_seen {
                        if age >= Duration::from_millis(50) {
                            self.apply_cmd(Cmd::ShowImages, ui);
                        }
                    } else if self.images.state == images::State::Done
                        && self.images.first_visible.is_some()
                    {
                        goto(self, 3);
                    }
                }
                Some(state @ (State::FilesCsv | State::FilesMd)) => {
                    if self.files_state_ready(ui, state) {
                        goto(self, 3);
                    }
                }
                Some(State::Charts) => {
                    if !self.charts_seen {
                        if age >= Duration::from_millis(50) {
                            self.apply_cmd(Cmd::ShowCharts, ui);
                        }
                    } else if self.charts_state_ready() {
                        goto(self, 3);
                    }
                }
                Some(State::Webview) => {
                    if !self.web_seen {
                        if age >= Duration::from_millis(50) {
                            self.apply_cmd(Cmd::ShowWebView, ui);
                        }
                    } else if self.web_state_ready() {
                        goto(self, 3);
                    }
                }
                Some(State::Terminal) => {
                    if !self.terminal_seen {
                        self.terminal.command = Some(Bench::terminal_state_command());
                        if age >= Duration::from_millis(50) {
                            self.apply_cmd(Cmd::ShowTerminal, ui);
                        }
                    } else if self.terminal_state_ready() {
                        goto(self, 3);
                    }
                }
                Some(State::About) => {
                    if !self.about_seen {
                        if age >= Duration::from_millis(50) {
                            self.apply_cmd(Cmd::About, ui);
                        }
                    } else {
                        goto(self, 3);
                    }
                }
                Some(State::Context) => {
                    // A right click on row 4 (index 3), as a person would open the menu.
                    if let Some(rect) = self.table_rect {
                        self.selected = Some(3);
                        let y = f64::from(rect.y) + 28.0 + 14.0 + 3.0 * f64::from(ROW_HEIGHT);
                        crate::platform::send_right_click(MAIN_TITLE, f64::from(rect.x) + 60.0, y);
                        goto(self, 3);
                    }
                }
                _ => goto(self, 3),
            },
            3 if age >= Duration::from_millis(800) => {
                println!("STATE_READY");
                crate::flush_stdout();
                self.state_run = None;
            }
            _ => {}
        }
    }
}

/// Milliseconds from send to the frame that showed it, for each probe.
fn probe_times(probes: &[Probe]) -> Vec<f64> {
    probes
        .iter()
        .filter_map(|p| p.visible.map(|v| ms(v.saturating_duration_since(p.sent))))
        .collect()
}

/// `<prefix>_p50`, `_p95`, `_p99` (and `_max`) of `values`.
fn insert_percentiles(extra: &mut Map<String, Value>, prefix: &str, values: &[f64], max: bool) {
    for (suffix, percent) in [("p50", 50.0), ("p95", 95.0), ("p99", 99.0)] {
        extra.insert(
            format!("{prefix}_{suffix}"),
            json!(round2(metrics::percentile(values, percent))),
        );
    }
    if max {
        extra.insert(
            format!("{prefix}_max"),
            json!(round2(values.iter().copied().fold(0.0, f64::max))),
        );
    }
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

/// Everything `build_report` needs besides the scenario's own fields.
pub struct Common<'a> {
    pub scenario: &'a str,
    pub first_frame_ms: Option<f64>,
    pub start_basis: &'a str,
    pub rss_bytes: Option<u64>,
    pub window_ms: f64,
    pub cpu_percent: f64,
    pub frames: Map<String, Value>,
    pub notes: Vec<String>,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Added to every scenario that reports a trigger-to-frame time (see `Bench::restamp_presented`).
const PRESENTED_NOTE: &str = "cpui has no present callback: a frame counts as presented at the \
    later of the start of the next main-window frame (the present call has returned) and the \
    first display-link tick after the draw (an own CVDisplayLink, as GPUI's next-frame callback \
    is a tick)";

/// The JSON object of one scenario: the common fields of docs/scenario-schema.md, then the
/// scenario's own (`extra`). Whatever could not be measured is `null` and `notes` says why.
pub fn build_report(common: Common<'_>, extra: Map<String, Value>) -> Value {
    let mut notes = common.notes;
    if common.frames["frame_ms_p50"].is_null() {
        notes.push(
            "fewer than two frames were presented in the window, so frame intervals are null"
                .into(),
        );
    }
    if extra.keys().any(|k| {
        ["visible", "to_frame", "to_glyph"]
            .iter()
            .any(|p| k.contains(p))
    }) {
        notes.push(PRESENTED_NOTE.into());
    }
    let mut out = Map::new();
    out.insert("key".into(), json!("cpui"));
    out.insert("scenario".into(), json!(common.scenario));
    out.insert("schema".into(), json!(1));
    out.insert(
        "first_frame_ms".into(),
        json!(common.first_frame_ms.map(round2)),
    );
    out.insert("rss_bytes".into(), json!(common.rss_bytes));
    out.insert("cpu_percent".into(), json!(round2(common.cpu_percent)));
    out.insert("window_ms".into(), json!(round2(common.window_ms)));
    out.extend(common.frames);
    out.insert(
        "notes".into(),
        if notes.is_empty() {
            Value::Null
        } else {
            json!(notes.join("; "))
        },
    );
    out.insert("start_basis".into(), json!(common.start_basis));
    out.extend(extra);
    Value::Object(out)
}

impl Bench {
    /// Called from the first `update`, right after the first frame.
    pub fn begin_scenario(&mut self) {
        let Some(kind) = self.cfg.scenario else {
            return;
        };
        let needs_db = matches!(
            kind,
            Scenario::DbLoad
                | Scenario::DbSearch
                | Scenario::DbWrite
                | Scenario::TableSort
                | Scenario::TableResize
                | Scenario::Routes
                | Scenario::InputLatency
                | Scenario::ChartStream
                | Scenario::ChartInteract
        );
        if needs_db && self.cfg.db.is_none() {
            fail("--scenario needs --db=<path>");
        }
        if kind == Scenario::TrayAnim {
            if !self.cfg.tray || self.tray_error.is_some() {
                fail("--scenario=tray-anim needs the tray icon, which is not available");
            }
            // No frame drives this scenario: a timer wake-up starts the window after the settle
            // time, and the tray ticker wakes the app every 100 ms from then on.
            if let Some(waker) = self.waker.clone() {
                std::thread::spawn(move || {
                    std::thread::sleep(SETTLE);
                    waker.wake();
                });
            }
        }
        if kind == Scenario::UpdateCheck && self.cfg.update_url.is_none() {
            fail("--scenario=update-check needs --update-url=<url>");
        }
        self.scenario = Some(Run::new(kind));
        if kind == Scenario::Idle {
            // The idle scenario draws nothing, so two wake-ups from a timer thread are what
            // run `update` to start the window (5 s after the first frame) and to end it.
            if let Some(waker) = self.waker.clone() {
                let duration = self.cfg.duration;
                std::thread::spawn(move || {
                    std::thread::sleep(IDLE_SETTLE);
                    waker.wake();
                    std::thread::sleep(Duration::from_secs_f64(duration));
                    waker.wake();
                });
            }
        }
    }

    /// Starts the measured window now: frame recording and the CPU clock.
    fn begin_window(&mut self) {
        self.frames.start();
        let run = self.run();
        run.window = Some(Window {
            start: Instant::now(),
            cpu_start: metrics::cpu_seconds(),
            ended: None,
        });
    }

    /// Ends the measured window now (frames after this are not counted).
    fn end_window(&mut self) {
        let refresh_ms = self.refresh_ms;
        self.frames.stop();
        let mut frames = self.frames.stats(refresh_ms);
        // These scenarios redraw only when woken: a gap between redraws is idleness, not a drop.
        let passive = matches!(
            self.scenario.as_ref().map(|run| run.kind),
            Some(Scenario::Idle | Scenario::TrayAnim)
        );
        if passive {
            frames.insert("dropped_frames".into(), json!(0));
        }
        let cpu_now = metrics::cpu_seconds();
        let run = self.run();
        let Some(window) = run.window.as_mut().filter(|w| w.ended.is_none()) else {
            return;
        };
        let wall = window.start.elapsed().as_secs_f64();
        window.ended = Some(Ended {
            window_ms: wall * 1000.0,
            cpu_percent: (cpu_now - window.cpu_start) / wall.max(1e-9) * 100.0,
            frames,
        });
    }

    /// Idle scenario, called from `update`: the window starts 5 s after the first frame and lasts
    /// `--duration` seconds.
    pub fn idle_step(&mut self) {
        let duration = self.cfg.duration;
        let Some(run) = self.scenario.as_ref() else {
            return;
        };
        if run.kind != Scenario::Idle || run.finished {
            return;
        }
        match run.stage {
            0 if run.t0.elapsed() >= IDLE_SETTLE - Duration::from_millis(50) => {
                let rss = metrics::rss_bytes();
                self.begin_window();
                let run = self.run();
                run.rss_before = rss;
                run.goto(1);
                self.trace_tray();
            }
            // The second wake-up comes `duration` after the first, a few ms before the window
            // (which starts when `update` handles the first) is that old.
            1 if run
                .window
                .as_ref()
                .is_some_and(|w| w.start.elapsed().as_secs_f64() >= duration - 0.05) =>
            {
                self.end_window();
                let run = self.run();
                run.notes.push(
                    "cpui draws on demand: the only frames in the window are the ones the \
                     5 s wake-up and other system events caused, not a steady rate; \
                     dropped_frames is 0 because gaps between redraws are idleness"
                        .into(),
                );
                let mut extra = Map::new();
                extra.insert("duration_s".into(), json!(duration));
                let rss_start = run.rss_before;
                extra.insert("rss_at_window_start_bytes".into(), json!(rss_start));
                self.finish(None, extra);
            }
            _ => {}
        }
    }

    /// `tray-anim`, called from `update`: after the settle time a synthetic task runs for
    /// `--duration` seconds (60 by default) with linear progress, and the tray animates it.
    pub fn tray_anim_step(&mut self) {
        let duration = if self.cfg.duration_given {
            self.cfg.duration
        } else {
            60.0
        };
        let Some(run) = self.scenario.as_ref() else {
            return;
        };
        if run.kind != Scenario::TrayAnim || run.finished {
            return;
        }
        match run.stage {
            0 if run.t0.elapsed() >= SETTLE - Duration::from_millis(50) => {
                let rss = metrics::rss_bytes();
                let updates = self.tray_icon_updates;
                self.begin_window();
                self.synthetic_work = true;
                self.synthetic_pct = 0;
                let run = self.run();
                run.rss_before = rss;
                run.updates_before = updates;
                run.goto(1);
            }
            1 => {
                let Some(started) = run.window.as_ref().map(|w| w.start) else {
                    return;
                };
                let elapsed = started.elapsed().as_secs_f64();
                self.synthetic_pct = (elapsed / duration * 100.0).min(100.0) as u8;
                if elapsed < duration {
                    return;
                }
                self.synthetic_work = false;
                self.end_window();
                let updates = self.tray_icon_updates - self.run().updates_before;
                let rss_start = self.run().rss_before;
                let rss_end = metrics::rss_bytes();
                let mut extra = Map::new();
                extra.insert("duration_s".into(), json!(duration));
                extra.insert("animation_fps_target".into(), json!(crate::tray_anim::FPS));
                extra.insert(
                    "animation_fps".into(),
                    json!(round2(updates as f64 / duration)),
                );
                extra.insert("tray_updates".into(), json!(updates));
                extra.insert("rss_start_bytes".into(), json!(rss_start));
                extra.insert(
                    "rss_growth_bytes".into(),
                    json!(match (rss_start, rss_end) {
                        (Some(start), Some(end)) => Some(end as i64 - start as i64),
                        _ => None,
                    }),
                );
                self.run().notes.push(
                    "synthetic task with linear progress; the scenario draws nothing itself, but \
                     every tray tick wakes the app, and cpui redraws every window on a wake, so \
                     the frame fields count those redraws and dropped_frames is 0 because the \
                     gaps are idleness; tray_updates counts image replacements"
                        .into(),
                );
                self.finish(None, extra);
            }
            _ => {}
        }
    }

    /// With `CPUI_BENCH_TRACE` set, prints where the tray status item is on screen.
    fn trace_tray(&self) {
        if std::env::var_os("CPUI_BENCH_TRACE").is_some() {
            let rect = self.tray_screen_rect();
            eprintln!("tray: status item screen rect after 5 s {rect:?}");
        }
    }

    /// Frame-driven scenarios, called from the main window's `ui`.
    pub fn scenario_step(&mut self, ui: &mut Ui<'_>) {
        let Some(run) = &self.scenario else { return };
        if matches!(run.kind, Scenario::Idle | Scenario::TrayAnim) || run.finished {
            return;
        }
        let (kind, stage) = (run.kind, run.stage);
        let settled = run.stage_at.elapsed() >= SETTLE;
        if run.t0.elapsed() > TIMEOUT {
            fail("scenario timed out");
        }
        ui.request_repaint();
        let now = Instant::now();
        match (kind, stage) {
            (Scenario::Idle, _) => {}

            // Scroll the 10,000-row list at a fixed rate, down and back up.
            (Scenario::Scroll, 0) if settled => {
                self.begin_window();
                let run = self.run();
                run.mark = Some(now);
                run.goto(1);
            }
            (Scenario::Scroll, 1) => {
                let started = self.run().mark.unwrap_or(now);
                let elapsed = now.duration_since(started).as_secs_f64();
                let rows = self.source.len().max(1);
                // The table scrolls a changed selection into view: that is the programmatic scroll.
                let row = sweep(elapsed * SCROLL_ROWS_PER_S, (rows - 1) as f64);
                self.selected = Some(row as usize);
                if elapsed >= self.cfg.duration {
                    let mut extra = Map::new();
                    extra.insert("rows".into(), json!(rows));
                    extra.insert("rows_per_s".into(), json!(SCROLL_ROWS_PER_S));
                    extra.insert("duration_s".into(), json!(self.cfg.duration));
                    self.finish(Some(ui), extra);
                }
            }

            // Open five child windows one after the other; each is timed from its request to
            // its first presented frame.
            (Scenario::Multiwindow, 0) if settled => {
                let rss = metrics::rss_bytes();
                self.begin_window();
                let run = self.run();
                run.rss_before = rss;
                run.index = 0;
                run.mark = Some(now);
                run.goto(1);
            }
            (Scenario::Multiwindow, 1) => {
                let n = self.run().index as u32 + 1;
                self.note_child_open(n);
                ui.open_window(child_window(n), child_options(n));
                let run = self.run();
                run.t0_child = Some(now);
                run.goto(2);
            }
            (Scenario::Multiwindow, 2) => {
                let index = self.run().index;
                if let Some(presented) = self.child_presented[index] {
                    let run = self.run();
                    let requested = run.t0_child.unwrap_or(now);
                    run.list
                        .push(json!(ms(presented.saturating_duration_since(requested))));
                    run.index += 1;
                    if run.index >= MAX_CHILDREN as usize {
                        run.mark_end = Some(presented);
                        run.goto(3);
                        self.end_window();
                    } else {
                        run.goto(1);
                    }
                }
            }
            (Scenario::Multiwindow, 3) if run_stage_age(&self.scenario) >= SETTLE => {
                let vibrancy = self.vibrancy.iter().filter(|v| **v).count();
                let run = self.run();
                let first = run.mark.unwrap_or(now);
                let last = run.mark_end.unwrap_or(now);
                let mut extra = Map::new();
                extra.insert("children".into(), json!(run.list.len()));
                extra.insert(
                    "open_ms_each".into(),
                    Value::Array(std::mem::take(&mut run.list)),
                );
                extra.insert(
                    "open_ms_total".into(),
                    json!(ms(last.saturating_duration_since(first))),
                );
                extra.insert("rss_before_bytes".into(), json!(run.rss_before));
                extra.insert("rss_after_bytes".into(), json!(metrics::rss_bytes()));
                extra.insert("vibrancy_applied".into(), json!(vibrancy));
                run.notes.push(
                    "frames cover the main window; the window ends at the last child's first \
                     presented frame, rss_bytes and rss_after_bytes are read 1 s later; vibrancy \
                     is added on a child's second pass, after its first frame"
                        .into(),
                );
                self.finish(Some(ui), extra);
            }

            // db-load: click Load, measure until the rows are painted.
            (Scenario::DbLoad, 0) if settled => {
                self.begin_window();
                self.start_query(None);
                self.run().goto(1);
            }
            (Scenario::DbLoad, 1) => {
                if let Some(times) = self.query_times() {
                    let mut extra = Map::new();
                    extra.insert("rows".into(), json!(times.rows));
                    extra.insert("query_done_ms".into(), json!(times.done_ms));
                    extra.insert("rows_visible_ms".into(), json!(times.visible_ms));
                    extra.insert("all_rows_visible_ms".into(), json!(times.all_visible_ms));
                    extra.insert("query_ms".into(), json!(times.query_ms));
                    self.run().notes.push(
                        "rows_visible_ms is the first presented frame after the first 200-row \
                         chunk; query_done_ms is when the worker had sent every row"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // db-search: load everything, then type "alpha-00" one character at a time.
            (Scenario::DbSearch, 0) if settled => {
                self.start_query(None);
                self.run().goto(1);
            }
            (Scenario::DbSearch, 1) => {
                if self.query_times().is_some() {
                    self.run().goto(2);
                }
            }
            (Scenario::DbSearch, 2) if settled => {
                self.begin_window();
                self.run().goto(3);
            }
            (Scenario::DbSearch, 3) => {
                let index = self.run().index;
                self.search = SEARCH_TEXT[..=index].to_string();
                self.on_search_changed();
                self.run().goto(4);
            }
            (Scenario::DbSearch, 4) => {
                if let Some(times) = self.query_times() {
                    let run = self.run();
                    run.keys.push((times.visible_ms, times.done_ms));
                    run.list.push(json!(times.rows));
                    run.index += 1;
                    run.goto(5);
                }
            }
            (Scenario::DbSearch, 5) if run_stage_age(&self.scenario) >= KEY_PAUSE => {
                if self.run().index < SEARCH_TEXT.len() {
                    self.run().goto(3);
                } else {
                    let run = self.run();
                    let visible: Vec<f64> = run.keys.iter().map(|k| k.0).collect();
                    let done: Vec<f64> = run.keys.iter().map(|k| k.1).collect();
                    let mut extra = Map::new();
                    extra.insert("keystrokes".into(), json!(run.keys.len()));
                    extra.insert("query".into(), json!(SEARCH_TEXT));
                    extra.insert(
                        "key_to_visible_ms_p50".into(),
                        json!(round2(metrics::percentile(&visible, 50.0))),
                    );
                    extra.insert(
                        "key_to_visible_ms_max".into(),
                        json!(round2(visible.iter().copied().fold(0.0, f64::max))),
                    );
                    extra.insert(
                        "key_to_done_ms_p50".into(),
                        json!(round2(metrics::percentile(&done, 50.0))),
                    );
                    extra.insert(
                        "final_rows".into(),
                        run.list.last().cloned().unwrap_or(Value::Null),
                    );
                    extra.insert(
                        "rows_per_keystroke".into(),
                        Value::Array(std::mem::take(&mut run.list)),
                    );
                    run.notes.push(
                        "no debounce (the app has none); each keystroke waits for its result to be \
                         presented, then 100 ms, before the next; key_to_visible is to the first \
                         presented frame with rows"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // table-sort and table-resize: load all 100,000 rows, settle, then act on the grid.
            (Scenario::TableSort | Scenario::TableResize, 0) if settled => {
                self.start_query(None);
                self.run().goto(1);
            }
            (Scenario::TableSort | Scenario::TableResize, 1) => {
                if let Some(times) = self.query_times() {
                    self.run().rows = times.rows;
                    self.run().goto(2);
                }
            }
            // Click the Price header: the same call the header click makes.
            (Scenario::TableSort, 2) if settled => {
                self.begin_window();
                self.sort = Some(Sort::ascending(grid::PRICE_COLUMN));
                self.start_sort();
                self.run().goto(3);
            }
            (Scenario::TableSort, 3) => {
                if let Some(track) = &self.sort_track
                    && let (Some(done_at), Some(visible)) = (track.done_at, track.visible)
                {
                    let mut extra = Map::new();
                    extra.insert("rows".into(), json!(track.rows));
                    extra.insert("column".into(), json!(grid::column_key(track.column)));
                    extra.insert(
                        "sort_done_ms".into(),
                        json!(ms(done_at.saturating_duration_since(track.requested))),
                    );
                    extra.insert(
                        "rows_visible_ms".into(),
                        json!(ms(visible.saturating_duration_since(track.requested))),
                    );
                    self.run().notes.push(
                        "sort_done_ms is the sort thread finishing (a stable sort of 100,000 \
                         rows by price, ascending); rows_visible_ms is the first presented \
                         frame after the new order was applied"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }
            // Drag the Name column border from one width to the other over 1 s.
            (Scenario::TableResize, 2) if settled => {
                self.begin_window();
                let run = self.run();
                run.mark = Some(now);
                run.goto(3);
            }
            (Scenario::TableResize, 3) => {
                let started = self.run().mark.unwrap_or(now);
                let progress =
                    (now.duration_since(started).as_secs_f32() / RESIZE_SECONDS).min(1.0);
                let width = RESIZE_FROM_PX + (RESIZE_TO_PX - RESIZE_FROM_PX) * progress;
                if let Some(slot) = self.col_widths.get_mut(grid::NAME_COLUMN) {
                    *slot = width;
                }
                if progress >= 1.0 {
                    let mut extra = Map::new();
                    extra.insert("column".into(), json!(grid::column_key(grid::NAME_COLUMN)));
                    extra.insert("from_px".into(), json!(RESIZE_FROM_PX));
                    extra.insert("to_px".into(), json!(RESIZE_TO_PX));
                    extra.insert("rows".into(), json!(self.run().rows));
                    self.run().notes.push(
                        "the Name column width is set linearly for 1 s before each frame is \
                         built, through Table::column_widths (the same state a drag changes)"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // routes: load the list, then visit every route once (cold) and 100 times over (warm).
            (Scenario::Routes, 0) if settled => {
                self.start_query(None);
                self.run().goto(1);
            }
            (Scenario::Routes, 1) => {
                if self.query_times().is_some() {
                    self.run().goto(2);
                }
            }
            (Scenario::Routes, 2) if settled => {
                let rss = metrics::rss_bytes();
                self.begin_window();
                let run = self.run();
                run.rss_before = rss;
                run.index = 0;
                run.goto(3);
            }
            // Navigate with the call the sidebar and the shortcuts make; the next frame shows it.
            (Scenario::Routes, 3) => {
                let n = self.run().index;
                let route = match n.checked_sub(ROUTES_COLD.len()) {
                    None => ROUTES_COLD[n],
                    Some(warm) => ROUTES_CYCLE[warm % ROUTES_CYCLE.len()],
                };
                self.navigate(route);
                self.run().goto(4);
            }
            (Scenario::Routes, 4) => {
                let Some(nav) = self.nav.as_ref() else { return };
                let Some(visible) = nav.visible else { return };
                // The next visit starts after that frame is on screen.
                if Instant::now() < visible {
                    return;
                }
                let took = visible.saturating_duration_since(nav.requested);
                let run = self.run();
                if run.index < ROUTES_COLD.len() {
                    run.list.push(json!(ms(took)));
                } else {
                    run.keys.push((ms(took), 0.0));
                }
                run.index += 1;
                if run.index < ROUTES_COLD.len() + ROUTES_CYCLE.len() * (ROUTE_PASSES - 1) {
                    run.goto(3);
                } else {
                    let warm: Vec<f64> = run.keys.iter().map(|k| k.0).collect();
                    let rss_before = run.rss_before;
                    let rss_after = metrics::rss_bytes();
                    let mut extra = Map::new();
                    let cold: Vec<f64> = run
                        .list
                        .iter()
                        .filter_map(serde_json::Value::as_f64)
                        .collect();
                    extra.insert("routes".into(), json!(ROUTES_CYCLE.len()));
                    extra.insert("passes".into(), json!(ROUTE_PASSES));
                    extra.insert(
                        "cold_visible_ms_each".into(),
                        Value::Array(std::mem::take(&mut run.list)),
                    );
                    extra.insert(
                        "cold_visible_ms_max".into(),
                        json!(round2(cold.iter().copied().fold(0.0, f64::max))),
                    );
                    extra.insert(
                        "warm_visible_ms_p50".into(),
                        json!(round2(metrics::percentile(&warm, 50.0))),
                    );
                    extra.insert(
                        "warm_visible_ms_p95".into(),
                        json!(round2(metrics::percentile(&warm, 95.0))),
                    );
                    extra.insert(
                        "warm_visible_ms_max".into(),
                        json!(round2(warm.iter().copied().fold(0.0, f64::max))),
                    );
                    extra.insert("rss_start_bytes".into(), json!(rss_before));
                    extra.insert("rss_after_bytes".into(), json!(rss_after));
                    extra.insert(
                        "rss_growth_bytes".into(),
                        json!(match (rss_before, rss_after) {
                            (Some(before), Some(after)) => Some(after as i64 - before as i64),
                            _ => None,
                        }),
                    );
                    run.notes.push(
                        "each visit is a call to navigate() (what a sidebar click or Cmd+[ makes) \
                         followed by the app's presented-frame mark of the first frame that \
                         draws the new route, one visit at a time; pass 1 is the six first \
                         visits from Home; passes 2 to 100 cycle through all seven routes \
                         (warm_visible_ms covers those 693 visits); Home restores its scroll \
                         position and Settings is rebuilt on each visit"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // theme-switch: five children, 20 light/dark switches, then a rewrite of the token file.
            (Scenario::ThemeSwitch, 0) if settled => {
                self.set_theme(ThemeChoice::Light);
                self.run().goto(1);
            }
            (Scenario::ThemeSwitch, 1) if run_stage_age(&self.scenario) >= THEME_PAUSE => {
                let n = self.run().index as u32 + 1;
                self.note_child_open(n);
                ui.open_window(child_window(n), child_options(n));
                self.run().goto(2);
            }
            (Scenario::ThemeSwitch, 2) => {
                let index = self.run().index;
                if self.child_presented[index].is_some() {
                    let run = self.run();
                    run.index += 1;
                    if run.index >= MAX_CHILDREN as usize {
                        run.goto(3);
                    } else {
                        run.goto(1);
                    }
                }
            }
            (Scenario::ThemeSwitch, 3) if settled => {
                self.begin_window();
                self.run().index = 0;
                self.run().goto(4);
            }
            (Scenario::ThemeSwitch, 4) => {
                let choice = if self.run().index.is_multiple_of(2) {
                    ThemeChoice::Dark
                } else {
                    ThemeChoice::Light
                };
                let expected = theme::palette(choice, None, None).background(false);
                self.start_theme_track(expected);
                self.set_theme(choice);
                self.run().goto(5);
            }
            (Scenario::ThemeSwitch, 5) => {
                if let Some((took, started)) = self.theme_track_done() {
                    let run = self.run();
                    run.list.push(json!(took));
                    run.keys.push((started, 0.0));
                    run.index += 1;
                    run.goto(6);
                }
            }
            (Scenario::ThemeSwitch, 6) if run_stage_age(&self.scenario) >= THEME_PAUSE => {
                if self.run().index < THEME_SWITCHES {
                    self.run().goto(4);
                } else {
                    self.run().goto(7);
                }
            }
            // The token file starts as the light theme and is rewritten as high contrast.
            (Scenario::ThemeSwitch, 7) => {
                let dir = std::env::temp_dir().join(format!("cpui-theme-{}", std::process::id()));
                if std::fs::create_dir_all(&dir).is_err()
                    || std::fs::write(dir.join("hc.json"), theme::HIGH_CONTRAST).is_err()
                    || std::fs::write(dir.join("theme.json"), theme::LIGHT).is_err()
                {
                    fail("cannot write the scratch theme file");
                }
                self.use_theme_file(&dir.join("theme.json"));
                let run = self.run();
                run.scratch = Some(dir);
                run.goto(8);
            }
            (Scenario::ThemeSwitch, 8) if run_stage_age(&self.scenario) >= SETTLE / 2 => {
                let dir = self.run().scratch.clone().unwrap_or_default();
                let started = Instant::now();
                let tokens = std::fs::read_to_string(dir.join("hc.json")).unwrap_or_default();
                let palette = theme::palette(ThemeChoice::System, Some(&tokens), None);
                let load_ms = ms(started.elapsed());
                self.run().file_load_ms = load_ms;
                self.start_theme_track(palette.background(false));
                if std::fs::write(dir.join("theme.json"), &tokens).is_err() {
                    fail("cannot rewrite the scratch theme file");
                }
                self.run().goto(9);
            }
            (Scenario::ThemeSwitch, 9) => {
                if let Some((took, _)) = self.theme_track_done() {
                    let run = self.run();
                    let first: Vec<f64> = run.keys.iter().map(|k| k.0).collect();
                    let switches: Vec<f64> = run
                        .list
                        .iter()
                        .filter_map(serde_json::Value::as_f64)
                        .collect();
                    let mut extra = Map::new();
                    extra.insert("windows".into(), json!(1 + MAX_CHILDREN));
                    extra.insert("switches".into(), json!(switches.len()));
                    extra.insert(
                        "switch_visible_ms_p50".into(),
                        json!(round2(metrics::percentile(&switches, 50.0))),
                    );
                    extra.insert(
                        "switch_visible_ms_max".into(),
                        json!(round2(switches.iter().copied().fold(0.0, f64::max))),
                    );
                    extra.insert(
                        "switch_first_change_ms_p50".into(),
                        json!(round2(metrics::percentile(&first, 50.0))),
                    );
                    extra.insert(
                        "theme_fade_ms".into(),
                        json!(round2(cpui::Theme::light().motion as f64 * 2000.0)),
                    );
                    extra.insert("file_load_ms".into(), json!(round2(run.file_load_ms)));
                    extra.insert("file_visible_ms".into(), json!(took));
                    if let Some(dir) = run.scratch.take() {
                        let _ = std::fs::remove_dir_all(dir);
                    }
                    run.notes.push(
                        "a switch is set_themes plus set_appearance on the next main-window \
                         pass, timed from the trigger to the last of the six windows (main and \
                         five children) to present a frame drawn with the new background; cpui \
                         fades a theme change in over theme_fade_ms (2 x Theme::motion), so the \
                         switch times include that animation, and switch_first_change_ms_p50 is \
                         the first presented frame that already differs from the old theme in \
                         all windows; file tokens are read from a scratch copy of \
                         high-contrast.json, and file_visible_ms includes the notify (FSEvents) \
                         latency and the same fade"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // textarea-type and editor-type: 300 keys at 30 keys/s into the editor route.
            (Scenario::TextareaType | Scenario::EditorType, 0) if settled => {
                self.ed.tab = if kind == Scenario::EditorType {
                    Tab::Code
                } else {
                    Tab::Plain
                };
                self.navigate(Route::Editor);
                self.run().goto(1);
            }
            (Scenario::TextareaType | Scenario::EditorType, 1) => {
                self.ed.want_focus = true;
                let ready = self.ed.load == editor_ui::Load::Ready && self.ed.is_focused();
                if let editor_ui::Load::Failed(error) = &self.ed.load {
                    fail(error);
                }
                if ready && !self.ed.caret_placed {
                    // Type in the middle of the file, with the view following the caret.
                    self.ed.place_caret(workload::TYPE_LINE);
                    self.run().goto(1);
                } else if ready && run_stage_age(&self.scenario) >= SETTLE {
                    self.ed.want_focus = false;
                    self.ed.probes.clear();
                    self.begin_window();
                    let base = self.ed.seen;
                    let run = self.run();
                    run.base = base;
                    run.sent = 0;
                    run.mark = Some(now);
                    run.goto(2);
                } else if !ready {
                    self.run().goto(1);
                }
            }
            (Scenario::TextareaType | Scenario::EditorType, 2) => {
                let started = self.run().mark.unwrap_or(now);
                let due = ((now.duration_since(started).as_secs_f64() * TYPE_KEYS_PER_S) as usize
                    + 1)
                .min(TYPE_KEYS);
                while self.run().sent < due {
                    let (sent, base) = (self.run().sent, self.run().base);
                    let letter = char::from(b'a' + (sent % 26) as u8).to_string();
                    if !crate::platform::send_key(MAIN_TITLE, &letter) {
                        fail("cannot send a key to the main window");
                    }
                    self.ed.probes.push(Probe {
                        sent: Instant::now(),
                        target: base + sent as u64 + 1,
                        visible: None,
                    });
                    self.run().sent += 1;
                }
                let all_seen = self.run().sent >= TYPE_KEYS
                    && self.ed.probes.iter().all(|probe| probe.visible.is_some());
                if all_seen {
                    let times = probe_times(&self.ed.probes);
                    let lines = if kind == Scenario::EditorType {
                        self.ed.lines()
                    } else {
                        self.ed.plain.lines().count()
                    };
                    let mut extra = Map::new();
                    extra.insert("lines".into(), json!(lines));
                    extra.insert("keystrokes".into(), json!(times.len()));
                    extra.insert("keys_per_s".into(), json!(TYPE_KEYS_PER_S));
                    insert_percentiles(&mut extra, "key_to_frame_ms", &times, true);
                    if kind == Scenario::TextareaType {
                        self.run().notes.push(
                            "keys go through the view's keyDown: into cpui's own textarea (UI \
                             font, KI-010); each is timed from the send to the first presented \
                             frame whose text is as long as it needs to be"
                                .into(),
                        );
                        self.finish(Some(ui), extra);
                    } else {
                        // Keep the typing numbers; the bulk edits follow.
                        self.run().list = times.iter().map(|t| json!(t)).collect();
                        let target = self.ed.bulk_delete();
                        self.ed.probes.clear();
                        self.ed.probes.push(Probe {
                            sent: Instant::now(),
                            target,
                            visible: None,
                        });
                        self.run().extra_pending = Some(extra);
                        self.run().goto(3);
                    }
                }
            }
            (Scenario::EditorType, 3) => {
                if let Some(visible) = self.ed.probes.first().and_then(|p| p.visible) {
                    let sent = self.ed.probes[0].sent;
                    let deleted = ms(visible.saturating_duration_since(sent));
                    let target = self.ed.undo();
                    self.ed.probes.clear();
                    self.ed.probes.push(Probe {
                        sent: Instant::now(),
                        target,
                        visible: None,
                    });
                    self.run().mark_ms = deleted;
                    self.run().goto(4);
                }
            }
            (Scenario::EditorType, 4) => {
                if let Some(visible) = self.ed.probes.first().and_then(|p| p.visible) {
                    let sent = self.ed.probes[0].sent;
                    let undone = ms(visible.saturating_duration_since(sent));
                    let run = self.run();
                    let mut extra = run.extra_pending.take().unwrap_or_default();
                    extra.insert("bulk_delete_visible_ms".into(), json!(round2(run.mark_ms)));
                    extra.insert("bulk_undo_visible_ms".into(), json!(undone));
                    run.notes.push(
                        "keys go through the view's keyDown: into the code editor and are timed \
                         from the send to the first presented frame that draws the new buffer \
                         version; select all + delete and undo call the editor functions the \
                         Cmd+A, Backspace and Cmd+Z keys call (trigger to the frame showing \
                         the result)"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // editor-open: open the Editor route on the Code tab; the file is read, the buffer
            // built and the first screen highlighted on a thread.
            (Scenario::EditorOpen, 0) if settled => {
                self.begin_window();
                self.ed.tab = Tab::Code;
                self.ed.start_load(ui.waker());
                self.navigate(Route::Editor);
                self.run().goto(1);
            }
            (Scenario::EditorOpen, 1) => {
                if let editor_ui::Load::Failed(error) = &self.ed.load {
                    fail(error);
                }
                if let (Some(requested), Some(done), Some(visible)) =
                    (self.ed.requested, self.ed.done_at, self.ed.code_visible)
                {
                    let mut extra = Map::new();
                    extra.insert("lines".into(), json!(self.ed.lines()));
                    extra.insert(
                        "open_done_ms".into(),
                        json!(ms(done.saturating_duration_since(requested))),
                    );
                    extra.insert(
                        "open_visible_ms".into(),
                        json!(ms(visible.saturating_duration_since(requested))),
                    );
                    self.run().notes.push(
                        "the trigger starts a thread that reads both files, builds the buffer \
                         and loads syntect's syntaxes and themes and highlights the first 48 \
                         lines (open_done_ms); open_visible_ms is the first presented frame \
                         with the code editor"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // editor-scroll: scroll the code editor at 2,000 lines per second.
            (Scenario::EditorScroll, 0) if settled => {
                self.ed.tab = Tab::Code;
                self.navigate(Route::Editor);
                self.run().goto(1);
            }
            (Scenario::EditorScroll, 1) => {
                if let editor_ui::Load::Failed(error) = &self.ed.load {
                    fail(error);
                }
                if self.ed.load == editor_ui::Load::Ready
                    && self.ed.code_drawn
                    && run_stage_age(&self.scenario) >= SETTLE
                {
                    self.begin_window();
                    self.run().mark = Some(now);
                    self.run().goto(2);
                }
            }
            (Scenario::EditorScroll, 2) => {
                let started = self.run().mark.unwrap_or(now);
                let elapsed = now.duration_since(started).as_secs_f64();
                let last = self.ed.lines().saturating_sub(1) as f64;
                self.ed.scroll =
                    sweep(elapsed * EDITOR_LINES_PER_S, last) as f32 * editor_ui::LINE_HEIGHT;
                if elapsed >= self.cfg.duration {
                    let mut extra = Map::new();
                    extra.insert("lines".into(), json!(self.ed.lines()));
                    extra.insert("lines_per_s".into(), json!(EDITOR_LINES_PER_S));
                    extra.insert("duration_s".into(), json!(self.cfg.duration));
                    self.finish(Some(ui), extra);
                }
            }

            // images: decode the 1,000 thumbnails in the main window, then scroll the grid.
            (Scenario::Images, 0) if settled => {
                let rss = metrics::rss_bytes();
                self.run().rss_before = rss;
                self.images.in_main = true;
                self.images.start(ui.waker());
                self.run().goto(1);
            }
            (Scenario::Images, 1) => {
                if self.images.state == images::State::Empty {
                    fail("no thumbnails: run scripts/image-fixtures.sh");
                }
                if self.images.state == images::State::Done
                    && self.images.first_visible.is_some()
                    && run_stage_age(&self.scenario) >= SETTLE
                {
                    // Read before the scroll, a second after the last decode.
                    let rss_after = metrics::rss_bytes();
                    let fields = self.images_fields(rss_after);
                    self.run().extra_pending = Some(fields);
                    self.begin_window();
                    self.run().mark = Some(now);
                    self.run().goto(2);
                }
            }
            (Scenario::Images, 2) => {
                let started = self.run().mark.unwrap_or(now);
                let elapsed = now.duration_since(started).as_secs_f64();
                let last = self.images.row_count().saturating_sub(1) as f64;
                self.images.scroll_to =
                    Some(sweep(elapsed * images::ROWS_PER_SECOND, last) as usize);
                if elapsed >= self.cfg.duration {
                    let mut extra = self.run().extra_pending.take().unwrap_or_default();
                    extra.insert("rows_per_s".into(), json!(images::ROWS_PER_SECOND));
                    extra.insert("duration_s".into(), json!(self.cfg.duration));
                    self.run().notes.push(
                        "256x256 PNGs decoded with cpui's Bitmap::from_png on cores-minus-one \
                         threads and kept as RGBA bitmaps; the grid is a virtual list of grid \
                         rows scrolled by scroll_to_row at rows_per_s; rss_after_bytes is read \
                         1 s after the last decode, before the scroll"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // sidebar-toggle: ten toggles through the command the button, the menu and Ctrl+Cmd+S
            // run, each timed to the first presented frame that shows the width changing, then
            // waited out until the 200 ms animation has settled.
            (Scenario::SidebarToggle, 0) if settled => {
                self.begin_window();
                let run = self.run();
                run.index = 0;
                run.goto(1);
            }
            (Scenario::SidebarToggle, 1) => {
                // The command arrives as a menu item or the shortcut does: through the channel,
                // handled in `update`, before the next frame is built.
                self.sidebar_probe = None;
                let _ = self.cmd_tx.send(Cmd::ToggleSidebar);
                ui.waker().wake();
                self.run().goto(2);
            }
            (Scenario::SidebarToggle, 2) => {
                let Some((sent, visible)) = self
                    .sidebar_probe
                    .and_then(|probe| probe.visible.map(|at| (probe.sent, at)))
                else {
                    return;
                };
                let target = if self.sidebar_open {
                    self.sidebar_width
                } else {
                    0.0
                };
                if (self.sidebar_px - target).abs() > 0.5 {
                    return;
                }
                let run = self.run();
                run.list
                    .push(json!(ms(visible.saturating_duration_since(sent))));
                run.index += 1;
                if run.index < SIDEBAR_TOGGLES {
                    run.goto(1);
                } else {
                    let values: Vec<f64> = run.list.iter().filter_map(Value::as_f64).collect();
                    let mut extra = Map::new();
                    extra.insert("toggles".into(), json!(SIDEBAR_TOGGLES));
                    let reduce = crate::platform::reduce_motion();
                    extra.insert("animation_ms".into(), json!(if reduce { 0 } else { 200 }));
                    insert_percentiles(&mut extra, "toggle_to_visible_ms", &values, true);
                    self.run().notes.push(
                        "each toggle sends the command the View menu item and Ctrl+Cmd+S \
                         send (the titlebar button pushes the same one); toggle_to_visible_ms runs from the command to the \
                         first presented frame whose sidebar width differs from the width before; \
                         the next toggle starts once the width has settled; the width animates \
                         with Ui::animate_with over 200 ms (0 with Reduce Motion); frame fields \
                         cover all ten animations"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // panic-bg: a worker thread panics; the hook reports it and the window shows the error.
            (Scenario::PanicBg, 0) if settled => {
                self.begin_window();
                let run = self.run();
                run.mark = Some(now);
                run.goto(1);
                crate::crash::panic_in_background("the background task panicked on purpose");
            }
            (Scenario::PanicBg, 1) => {
                if run_stage_age(&self.scenario) > Duration::from_secs(5) {
                    fail("the panic was not reported");
                }
                if let Some(visible) = self.crash_visible {
                    let started = self.run().mark.unwrap_or(now);
                    let base = self.frame_count;
                    let run = self.run();
                    run.mark_ms = ms(visible.saturating_duration_since(started));
                    run.base = base;
                    run.goto(2);
                }
            }
            // The window must keep presenting frames after the panic: ten more within 2 s.
            (Scenario::PanicBg, 2) => {
                let alive = self.frame_count >= self.run().base + 10;
                if alive || run_stage_age(&self.scenario) > Duration::from_secs(2) {
                    let mut extra = Map::new();
                    extra.insert("panicked".into(), json!(true));
                    extra.insert("ui_alive".into(), json!(alive));
                    extra.insert("error_shown".into(), json!(self.crash.is_some()));
                    extra.insert("error_visible_ms".into(), json!(self.run().mark_ms));
                    self.run().notes.push(
                        "a worker thread panics; a panic hook queues the report and wakes the \
                         loop; the main window shows an error banner; error_visible_ms runs from \
                         the spawn of the thread to the presented frame that drew the banner"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // input-latency: 100 clicks on grid rows, then 100 keystrokes in the search box.
            (Scenario::InputLatency, 0) if settled => {
                self.start_query(None);
                self.run().goto(1);
            }
            (Scenario::InputLatency, 1) => {
                if self.query_times().is_some() {
                    self.run().goto(2);
                }
            }
            // One click to find where the rows are: aim at row 4 and see which one is selected.
            (Scenario::InputLatency, 2) if settled => {
                let Some(rect) = self.table_rect else { return };
                self.selected = Some(0);
                self.run().dy = 4.0 * 28.0;
                let y = f64::from(rect.y) + 28.0 + 14.0 + self.run().dy;
                crate::platform::send_click(MAIN_TITLE, f64::from(rect.x) + 300.0, y);
                self.run().goto(3);
            }
            (Scenario::InputLatency, 3) if run_stage_age(&self.scenario) >= LATENCY_PAUSE * 3 => {
                let Some(got) = self.selected.filter(|row| *row != 0) else {
                    fail("the calibration click selected no row");
                };
                // Rows are 28 px: move the aim by the rows it missed.
                self.run().dy += (4.0 - got as f64) * 28.0;
                self.begin_window();
                self.input_probes.clear();
                let run = self.run();
                run.index = 0;
                run.goto(4);
            }
            (Scenario::InputLatency, 4) if run_stage_age(&self.scenario) >= LATENCY_PAUSE => {
                let (n, dy) = (self.run().index, self.run().dy);
                let Some(rect) = self.table_rect else { return };
                let row = if n % 2 == 0 { 8 } else { 2 };
                let y = f64::from(rect.y) + 28.0 + 14.0 + dy + (row as f64 - 4.0) * 28.0;
                self.input_probes.push(InputProbe {
                    sent: Instant::now(),
                    effect: InputEffect::Row(row),
                    visible: None,
                });
                crate::platform::send_click(MAIN_TITLE, f64::from(rect.x) + 300.0, y);
                let run = self.run();
                run.index += 1;
                if run.index >= LATENCY_EVENTS {
                    run.goto(5);
                } else {
                    run.goto(4);
                }
            }
            (Scenario::InputLatency, 5) => {
                if self.input_probes.iter().all(|p| p.visible.is_some()) {
                    self.focus_search_box();
                    self.run().index = 0;
                    self.run().goto(6);
                }
            }
            (Scenario::InputLatency, 6) if run_stage_age(&self.scenario) >= SETTLE / 2 => {
                self.run().goto(7);
            }
            (Scenario::InputLatency, 7) if run_stage_age(&self.scenario) >= LATENCY_PAUSE => {
                let n = self.run().index;
                let letter = char::from(b'a' + (n % 26) as u8).to_string();
                self.input_probes.push(InputProbe {
                    sent: Instant::now(),
                    effect: InputEffect::SearchLen(self.search.len() + 1),
                    visible: None,
                });
                crate::platform::send_key(MAIN_TITLE, &letter);
                let run = self.run();
                run.index += 1;
                if run.index >= LATENCY_EVENTS {
                    run.goto(8);
                } else {
                    run.goto(7);
                }
            }
            (Scenario::InputLatency, 8) => {
                if self.input_probes.iter().all(|p| p.visible.is_some()) {
                    let times = |want_row: bool| -> Vec<f64> {
                        self.input_probes
                            .iter()
                            .filter(|p| matches!(p.effect, InputEffect::Row(_)) == want_row)
                            .filter_map(|p| {
                                p.visible.map(|v| ms(v.saturating_duration_since(p.sent)))
                            })
                            .collect()
                    };
                    let (clicks, keys) = (times(true), times(false));
                    let mut extra = Map::new();
                    extra.insert("clicks".into(), json!(clicks.len()));
                    extra.insert("keystrokes".into(), json!(keys.len()));
                    insert_percentiles(&mut extra, "click_to_frame_ms", &clicks, false);
                    insert_percentiles(&mut extra, "key_to_frame_ms", &keys, false);
                    self.run().notes.push(
                        "clicks are NSEvent mouse down/up delivered to the content view, keys \
                         are NSEvent key down/up (keyDown:) into the focused search box, 100 ms \
                         apart; each is timed from the send to the first presented frame that \
                         shows the selected row or the longer search text; every keystroke also \
                         starts a database query, as in normal use"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // layout-stress: show 5,000 nodes, resize the window once, change one leaf.
            (Scenario::LayoutStress, 0) if settled => {
                self.begin_window();
                let frames = self.frame_count;
                self.stress = Some(0);
                let run = self.run();
                (run.trigger, run.trigger_frames) = (Some(now), frames);
                run.goto(1);
            }
            (Scenario::LayoutStress, 1) => {
                if let Some(frame) = self.stress_frame(|f| f.stress) {
                    self.record_stress(frame, "first");
                    self.run().start_size = frame.size;
                    self.run().goto(2);
                }
            }
            (Scenario::LayoutStress, 2) if run_stage_age(&self.scenario) >= SETTLE / 2 => {
                let (width, height) = workload::STRESS_RESIZE;
                ui.set_window_size(width, height);
                let frames = self.frame_count;
                let run = self.run();
                (run.trigger, run.trigger_frames) = (Some(now), frames);
                run.goto(3);
            }
            (Scenario::LayoutStress, 3) => {
                let from = self.run().start_size;
                if let Some(frame) = self.stress_frame(|f| f.stress && f.size != from) {
                    self.record_stress(frame, "resize");
                    self.run().goto(4);
                }
            }
            (Scenario::LayoutStress, 4) if run_stage_age(&self.scenario) >= SETTLE / 2 => {
                self.stress = Some(1);
                let frames = self.frame_count;
                let run = self.run();
                (run.trigger, run.trigger_frames) = (Some(now), frames);
                run.goto(5);
            }
            (Scenario::LayoutStress, 5) => {
                if let Some(frame) = self.stress_frame(|f| f.stress && f.leaf == 1) {
                    self.record_stress(frame, "leaf");
                    let mut extra = std::mem::take(&mut self.run().stress_fields);
                    extra.insert("nodes".into(), json!(STRESS_NODES));
                    self.run().notes.push(
                        "*_layout_ms is the time from the start of the frame's first ui pass \
                         to the presented-frame mark of the same frame, so it holds the app's \
                         tree building and cpui's layout of all passes (cpui rebuilds and \
                         relays out the whole tree on every frame, so the three cases cost \
                         about the same); *_visible_ms is the trigger to that mark; a leaf is a \
                         row with a text in it, counted as one node"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // resize: 800x600 -> 1600x1000 -> 800x600, one step per frame.
            (Scenario::Resize, 0) if settled => {
                ui.set_window_size(RESIZE_FROM.0, RESIZE_FROM.1);
                self.run().goto(1);
            }
            (Scenario::Resize, 1) if run_stage_age(&self.scenario) >= SETTLE && self.new_frame => {
                self.begin_window();
                self.run().index = 0;
                self.run().goto(2);
            }
            (Scenario::Resize, 2) if self.new_frame => {
                let n = self.run().index;
                if n >= 2 * RESIZE_STEPS {
                    self.run().goto(3);
                } else {
                    let t = if n < RESIZE_STEPS {
                        (n + 1) as f32 / RESIZE_STEPS as f32
                    } else {
                        1.0 - (n + 1 - RESIZE_STEPS) as f32 / RESIZE_STEPS as f32
                    };
                    let width = RESIZE_FROM.0 + (RESIZE_TO.0 - RESIZE_FROM.0) * t;
                    let height = RESIZE_FROM.1 + (RESIZE_TO.1 - RESIZE_FROM.1) * t;
                    ui.set_window_size(width.round(), height.round());
                    self.run().index += 1;
                }
            }
            (Scenario::Resize, 3)
                if run_stage_age(&self.scenario) >= Duration::from_millis(150) =>
            {
                let mut extra = Map::new();
                extra.insert("from".into(), json!("800x600"));
                extra.insert("to".into(), json!("1600x1000"));
                extra.insert("steps".into(), json!(RESIZE_STEPS));
                extra.insert("artifacts".into(), Value::Null);
                self.run().notes.push(
                    "the window is resized with Ui::set_window_size once per frame; blank or \
                     stretched frames are not counted by the app (artifacts is null): cpui draws \
                     each size from scratch with the CPU rasteriser, so a frame is either the \
                     new size or the old one"
                        .into(),
                );
                self.finish(Some(ui), extra);
            }

            // db-write: click "Insert 10k", measure until the result is painted.
            (Scenario::DbWrite, 0) if settled => {
                self.begin_window();
                self.start_insert();
                self.run().goto(1);
            }
            (Scenario::DbWrite, 1) => {
                if let (Some(requested), Some(done)) = (self.insert_requested, &self.insert_done)
                    && let Some(visible) = done.visible
                {
                    let mut extra = Map::new();
                    extra.insert("rows_inserted".into(), json!(done.inserted));
                    extra.insert(
                        "write_done_ms".into(),
                        json!(ms(done.at.saturating_duration_since(requested))),
                    );
                    extra.insert(
                        "rows_visible_ms".into(),
                        json!(ms(visible.saturating_duration_since(requested))),
                    );
                    extra.insert("insert_ms".into(), json!(round2(done.insert_ms)));
                    extra.insert("table_rows".into(), json!(self.table_rows));
                    self.run().notes.push(
                        "rows_visible_ms is the frame that shows the result status; the write \
                         does not change the list"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // http-load and http-slow: click "Fetch", measure until the rows are painted.
            (Scenario::HttpLoad | Scenario::HttpSlow, 0) if settled => {
                self.begin_window();
                let delay = (kind == Scenario::HttpSlow).then_some(SLOW_DELAY_MS);
                self.start_http_items(delay);
                self.run().goto(1);
            }
            (Scenario::HttpLoad | Scenario::HttpSlow, 1) => {
                if let Some(error) = &self.http_error {
                    fail(&format!("http error: {error}"));
                }
                if let Some(track) = &self.http_track
                    && let (Some(visible), Some(done_at)) = (track.visible, track.done_at)
                {
                    let mut extra = Map::new();
                    extra.insert("rows".into(), json!(track.rows));
                    extra.insert(
                        "fetch_done_ms".into(),
                        json!(ms(done_at.saturating_duration_since(track.requested))),
                    );
                    if kind == Scenario::HttpLoad {
                        extra.insert(
                            "rows_visible_ms".into(),
                            json!(ms(visible.saturating_duration_since(track.requested))),
                        );
                    } else {
                        extra.insert("delay_ms".into(), json!(SLOW_DELAY_MS));
                    }
                    extra.insert("client".into(), json!(HTTP_CLIENT));
                    extra.insert("bytes".into(), json!(track.bytes));
                    extra.insert("fetch_ms".into(), json!(round2(track.fetch_ms)));
                    extra.insert("parse_ms".into(), json!(round2(track.parse_ms)));
                    let note = if kind == Scenario::HttpSlow {
                        "the window ends when the rows were presented, a few frames after \
                         fetch_done_ms; fetch_done_ms includes the JSON parse"
                    } else {
                        "fetch_done_ms includes the JSON parse on the worker thread"
                    };
                    self.run().notes.push(note.into());
                    self.finish(Some(ui), extra);
                }
            }

            // http-concurrent: click "Fetch 100", measure until all 100 answered.
            (Scenario::HttpConcurrent, 0) if settled => {
                self.begin_window();
                self.start_http_many();
                self.run().goto(1);
            }
            (Scenario::HttpConcurrent, 1) => {
                let progress = &self.progress;
                if let (Some(started), Some(finished), Some(_)) =
                    (progress.started, progress.finished, progress.visible)
                {
                    if progress.failed > 0 {
                        fail(&format!(
                            "http error: {} requests failed ({:?})",
                            progress.failed, self.http_error
                        ));
                    }
                    let mut extra = Map::new();
                    extra.insert("requests".into(), json!(progress.total));
                    extra.insert("concurrency".into(), json!(crate::http::POOL_SIZE));
                    extra.insert(
                        "all_done_ms".into(),
                        json!(ms(finished.saturating_duration_since(started))),
                    );
                    extra.insert("client".into(), json!(HTTP_CLIENT));
                    extra.insert("ok".into(), json!(progress.done));
                    extra.insert("failed".into(), json!(progress.failed));
                    extra.insert("bytes".into(), json!(progress.bytes));
                    self.finish(Some(ui), extra);
                }
            }

            // update-check: click "Check for updates", measure until the result is painted.
            (Scenario::UpdateCheck, 0) if settled => {
                self.begin_window();
                self.start_update_check();
                self.run().goto(1);
            }
            (Scenario::UpdateCheck, 1) => {
                if let Some((_, report)) = &self.update_report
                    && self.update_visible.is_some()
                {
                    if let crate::update::Status::Failed(error) = &report.status {
                        fail(&format!("update check failed: {error}"));
                    }
                    let (result, signature_valid) = match &report.status {
                        crate::update::Status::Available { verified, .. } => {
                            ("update_available", Some(*verified))
                        }
                        _ => ("up_to_date", None),
                    };
                    let mut extra = Map::new();
                    extra.insert("check_ms".into(), json!(round2(report.manifest_ms)));
                    extra.insert("verify_ms".into(), json!(report.verify_ms.map(round2)));
                    extra.insert("result".into(), json!(result));
                    extra.insert("signature_valid".into(), json!(signature_valid));
                    let note = if signature_valid.is_none() {
                        "the manifest is not newer than this app, so nothing was downloaded or \
                         verified (verify_ms and signature_valid are null); the updater's check \
                         does not verify signatures, only the download does (KI-032)"
                    } else {
                        "check_ms is the manifest fetch and parse; verify_ms is the download of \
                         the artifact plus the minisign check (the updater's check does not \
                         verify, KI-032)"
                    };
                    self.run().notes.push(note.into());
                    self.finish(Some(ui), extra);
                }
            }
            _ => {
                let _ = self.files_scenario(ui, kind, stage, settled, now)
                    || self.charts_scenario(ui, kind, stage, settled, now)
                    || self.terminal_scenario(ui, kind, stage, settled, now)
                    || self.web_scenario(ui, kind, stage, settled, now);
            }
        }
    }

    /// Starts timing a theme change that ends with every window drawn on background `expected`.
    fn start_theme_track(&mut self, expected: cpui::Color) {
        self.theme_track = Some(crate::app::ThemeTrack {
            requested: Instant::now(),
            from: self.window_bg[0],
            expected,
            started: [None; 1 + MAX_CHILDREN as usize],
            seen: [None; 1 + MAX_CHILDREN as usize],
        });
    }

    /// Milliseconds from the trigger to the last window's frame, once all six have presented.
    fn theme_track_done(&self) -> Option<(f64, f64)> {
        let track = self.theme_track.as_ref()?;
        let last = |marks: &[Option<Instant>]| {
            let all = marks.iter().copied().collect::<Option<Vec<_>>>()?;
            Some(ms(all
                .into_iter()
                .max()?
                .saturating_duration_since(track.requested)))
        };
        Some((last(&track.seen)?, last(&track.started)?))
    }

    /// The latest presented frame, once it follows the current trigger and satisfies `wanted`.
    fn stress_frame(
        &mut self,
        wanted: impl Fn(&crate::app::FrameInfo) -> bool,
    ) -> Option<crate::app::FrameInfo> {
        let after = self.run().trigger_frames;
        let frame = self.last_frame?;
        (self.frame_count > after && wanted(&frame)).then_some(frame)
    }

    fn record_stress(&mut self, frame: crate::app::FrameInfo, name: &str) {
        let trigger = self.run().trigger.unwrap_or(frame.started);
        let layout = ms(frame.drawn.saturating_duration_since(frame.started));
        let visible = ms(frame.presented.saturating_duration_since(trigger));
        let fields = &mut self.run().stress_fields;
        fields.insert(format!("{name}_layout_ms"), json!(layout));
        fields.insert(format!("{name}_visible_ms"), json!(visible));
    }

    fn focus_search_box(&mut self) {
        self.search.clear();
        self.request_search_focus();
    }

    fn run(&mut self) -> &mut Run {
        self.scenario.as_mut().expect("a scenario is running")
    }

    /// Timing of the latest query once its rows are applied and painted.
    fn query_times(&self) -> Option<QueryTimes> {
        let track = self.track.as_ref()?;
        let (done_at, rows, query_ms) = track.done?;
        let visible = track.visible?;
        let all_visible = track.done_visible?;
        if self.db_status.starts_with("database error") {
            fail(&self.db_status);
        }
        let since = |at: Instant| ms(at.saturating_duration_since(track.requested));
        Some(QueryTimes {
            rows,
            query_ms: round2(query_ms),
            done_ms: since(done_at),
            visible_ms: since(visible),
            all_visible_ms: since(all_visible),
        })
    }

    /// Prints the JSON line and asks the app to quit.
    fn finish(&mut self, ui: Option<&mut Ui<'_>>, extra: Map<String, Value>) {
        self.end_window();
        let first_frame_ms = self.first_frame_ms;
        let rss_bytes = metrics::rss_bytes();
        let Some(run) = self.scenario.as_mut() else {
            return;
        };
        run.finished = true;
        let Some(ended) = run.window.as_mut().and_then(|w| w.ended.take()) else {
            return;
        };
        let report = build_report(
            Common {
                scenario: run.kind.name(),
                first_frame_ms,
                start_basis: metrics::start_basis(),
                rss_bytes,
                window_ms: ended.window_ms,
                cpu_percent: ended.cpu_percent,
                frames: ended.frames,
                notes: std::mem::take(&mut run.notes),
            },
            extra,
        );
        println!("{report}");
        crate::flush_stdout();
        self.want_quit = true;
        if let Some(ui) = ui {
            ui.quit();
        }
    }
}

struct QueryTimes {
    rows: usize,
    query_ms: f64,
    done_ms: f64,
    visible_ms: f64,
    all_visible_ms: f64,
}

impl Bench {
    /// The fields of `images` known when the scroll starts.
    fn images_fields(&self, rss_after: Option<u64>) -> Map<String, Value> {
        let images = &self.images;
        let since = |at: Option<Instant>| {
            images
                .started
                .zip(at)
                .map(|(start, at)| ms(at.saturating_duration_since(start)))
        };
        let mut extra = Map::new();
        extra.insert("images".into(), json!(images.loaded));
        extra.insert("failed".into(), json!(images.failed));
        extra.insert("decode_done_ms".into(), json!(since(images.decoded_at)));
        extra.insert(
            "first_visible_ms".into(),
            json!(since(images.first_visible)),
        );
        extra.insert("rss_before_bytes".into(), json!(self.run_ref_rss_before()));
        extra.insert("rss_after_bytes".into(), json!(rss_after));
        extra
    }

    fn run_ref_rss_before(&self) -> Option<u64> {
        self.scenario.as_ref().and_then(|run| run.rss_before)
    }
}

fn run_stage_age(run: &Option<Run>) -> Duration {
    run.as_ref()
        .map_or(Duration::ZERO, |run| run.stage_at.elapsed())
}
