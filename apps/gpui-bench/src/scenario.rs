//! Scenario drivers (`--scenario=<name>`). Each prints one JSON line and quits.
//! Metric definitions: docs/research/gpui.md, "Bench app implementation".

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow};
use gpui::{AppContext as _, AsyncWindowContext, Entity, WeakEntity, Window};
use serde_json::{Map, Value, json};

use crate::actions::{self, UiState};
use crate::bench::{FrameStats, cpu_seconds, percentile, r2, rss_bytes};
use crate::buffer::Pos;
use crate::editor::{EditorView, Kind};
use crate::grid::Column;
use crate::net;
use crate::ops::{OpReport, elapsed_ms};
use crate::platform;
use crate::router::Route;
use crate::theme::{self, ThemeChoice};
use crate::theme_file;
use crate::tray;
use crate::ui::{MAX_CHILDREN, MainView, RecordMode, SCROLL_ROWS_PER_SECOND, measure_refresh};

/// Seconds `idle` waits after the first frame before its window starts.
const IDLE_SETTLE_SECONDS: f64 = 5.0;
/// Seconds every other scenario waits after the first frame (docs/scenario-schema.md).
const SETTLE_SECONDS: f64 = 1.0;
/// Seconds the `table-resize` column resize lasts.
const RESIZE_SECONDS: f64 = 1.0;
/// Passes over all routes in `routes` (the first one is the cold pass).
const ROUTE_PASSES: usize = 100;
/// Keystrokes of the typing scenarios, and their rate.
const TYPE_KEYS: usize = 300;
const TYPE_KEYS_PER_S: f64 = 30.0;
/// Clicks and keystrokes of `input-latency`.
const LATENCY_EVENTS: usize = 100;
/// Window sizes of `resize`: out and back, `RESIZE_STEPS` frames each way.
const RESIZE_FROM: (f32, f32) = (800.0, 600.0);
const RESIZE_TO: (f32, f32) = (1600.0, 1000.0);
const RESIZE_STEPS: usize = 60;
/// Collapses and expands in `sidebar-toggle`.
const SIDEBAR_TOGGLES: usize = 10;
/// Theme changes in `theme-switch`.
const THEME_SWITCHES: usize = 20;
/// Column `csv-sort` sorts (a number: the keys compare as numbers).
const SORT_COLUMN: &str = "score";
/// Seconds the web view waits for the page `load` event.
const WEBVIEW_TIMEOUT_S: u64 = 45;
/// Keystrokes of `term-echo`, and the lines `term-resize` puts in the scrollback.
const ECHO_KEYS: usize = 100;
const RESIZE_LINES: usize = 10_000;
/// Hover probes of `chart-interact`.
const HOVER_PROBES: usize = 100;
/// Rewrites of the watched file in `file-watch`, one every `WATCH_INTERVAL_S`.
const WATCH_WRITES: usize = 20;
const WATCH_INTERVAL_S: f64 = 0.25;
/// Text typed one character at a time by `db-search`.
const SEARCH_TEXT: &str = "delta-05";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    Idle,
    Scroll,
    Multiwindow,
    DbLoad,
    DbSearch,
    DbWrite,
    TableSort,
    TableResize,
    HttpLoad,
    HttpConcurrent,
    HttpSlow,
    UpdateCheck,
    UpdateInstall,
    TrayAnim,
    Routes,
    ThemeSwitch,
    TextareaType,
    EditorOpen,
    EditorType,
    EditorScroll,
    InputLatency,
    LayoutStress,
    Resize,
    PanicBg,
    Images,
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
    WebView,
}

impl Scenario {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "idle" => Self::Idle,
            "scroll" => Self::Scroll,
            "multiwindow" => Self::Multiwindow,
            "db-load" => Self::DbLoad,
            "db-search" => Self::DbSearch,
            "db-write" => Self::DbWrite,
            "table-sort" => Self::TableSort,
            "table-resize" => Self::TableResize,
            "http-load" => Self::HttpLoad,
            "http-concurrent" => Self::HttpConcurrent,
            "http-slow" => Self::HttpSlow,
            "update-check" => Self::UpdateCheck,
            "update-install" => Self::UpdateInstall,
            "tray-anim" => Self::TrayAnim,
            "routes" => Self::Routes,
            "theme-switch" => Self::ThemeSwitch,
            "textarea-type" => Self::TextareaType,
            "editor-open" => Self::EditorOpen,
            "editor-type" => Self::EditorType,
            "editor-scroll" => Self::EditorScroll,
            "input-latency" => Self::InputLatency,
            "layout-stress" => Self::LayoutStress,
            "resize" => Self::Resize,
            "panic-bg" => Self::PanicBg,
            "images" => Self::Images,
            "sidebar-toggle" => Self::SidebarToggle,
            "csv-load" => Self::CsvLoad,
            "csv-sort" => Self::CsvSort,
            "md-load" => Self::MdLoad,
            "md-scroll" => Self::MdScroll,
            "file-watch" => Self::FileWatch,
            "chart-stream" => Self::ChartStream,
            "chart-interact" => Self::ChartInteract,
            "term-flood" => Self::TermFlood,
            "term-echo" => Self::TermEcho,
            "term-resize" => Self::TermResize,
            "webview" => Self::WebView,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Scroll => "scroll",
            Self::Multiwindow => "multiwindow",
            Self::DbLoad => "db-load",
            Self::DbSearch => "db-search",
            Self::DbWrite => "db-write",
            Self::TableSort => "table-sort",
            Self::TableResize => "table-resize",
            Self::HttpLoad => "http-load",
            Self::HttpConcurrent => "http-concurrent",
            Self::HttpSlow => "http-slow",
            Self::UpdateCheck => "update-check",
            Self::UpdateInstall => "update-install",
            Self::TrayAnim => "tray-anim",
            Self::Routes => "routes",
            Self::ThemeSwitch => "theme-switch",
            Self::TextareaType => "textarea-type",
            Self::EditorOpen => "editor-open",
            Self::EditorType => "editor-type",
            Self::EditorScroll => "editor-scroll",
            Self::InputLatency => "input-latency",
            Self::LayoutStress => "layout-stress",
            Self::Resize => "resize",
            Self::PanicBg => "panic-bg",
            Self::Images => "images",
            Self::SidebarToggle => "sidebar-toggle",
            Self::CsvLoad => "csv-load",
            Self::CsvSort => "csv-sort",
            Self::MdLoad => "md-load",
            Self::MdScroll => "md-scroll",
            Self::FileWatch => "file-watch",
            Self::ChartStream => "chart-stream",
            Self::ChartInteract => "chart-interact",
            Self::TermFlood => "term-flood",
            Self::TermEcho => "term-echo",
            Self::TermResize => "term-resize",
            Self::WebView => "webview",
        }
    }

    /// Seconds a timed scenario runs without `--duration`.
    pub fn default_duration(self) -> f64 {
        match self {
            Self::TrayAnim | Self::ChartStream => 60.0,
            // 8,000 of the 10,000 lines: scrolling past the end would replay cached colors.
            Self::EditorScroll => 4.0,
            _ => 10.0,
        }
    }

    pub fn needs_db(self) -> bool {
        // The grid shows rows of the `items` table, so every scenario that needs rows needs
        // the database (the app has no in-app data generator).
        matches!(
            self,
            Self::Scroll
                | Self::DbLoad
                | Self::DbSearch
                | Self::DbWrite
                | Self::TableSort
                | Self::TableResize
                | Self::Routes
                | Self::InputLatency
                | Self::ChartStream
                | Self::ChartInteract
        )
    }
}

pub struct FirstFrame {
    pub ms: f64,
    pub origin: &'static str,
}

async fn sleep(cx: &mut AsyncWindowContext, seconds: f64) {
    cx.background_executor()
        .timer(Duration::from_secs_f64(seconds))
        .await;
}

/// Display refresh, read once during the settle time of a scenario.
struct Refresh {
    /// From the system (`NSScreen.maximumFramesPerSecond`); the measured value where the
    /// system does not say.
    hz: f64,
    /// Median gap between idle frame callbacks (see `measure_refresh`).
    measured_hz: f64,
}

impl Refresh {
    fn interval_ms(&self) -> f64 {
        1000.0 / self.hz
    }
}

/// Waits `seconds` after the first frame (the refresh measurement runs inside that time).
async fn settle(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    seconds: f64,
) -> Result<Refresh> {
    let started = Instant::now();
    let receiver = this.update_in(cx, |_, window, _| measure_refresh(window))?;
    let measured_ms = receiver
        .recv()
        .await
        .context("refresh measurement was cancelled")?;
    let system_hz = this.update_in(cx, |_, window, _| platform::display_refresh_hz(window))?;
    sleep(cx, (seconds - started.elapsed().as_secs_f64()).max(0.0)).await;
    let measured_hz = 1000.0 / measured_ms;
    Ok(Refresh {
        hz: system_hz.unwrap_or(measured_hz),
        measured_hz,
    })
}

/// One measured window: from the scenario's trigger to its end.
struct Probe {
    start: Instant,
    cpu_start: f64,
}

/// What a finished window measured (the common fields of docs/scenario-schema.md).
pub struct Measured {
    pub window_ms: f64,
    pub cpu_percent: f64,
    pub frames: FrameStats,
    pub rss: Option<u64>,
}

impl Probe {
    fn begin(
        this: &WeakEntity<MainView>,
        cx: &mut AsyncWindowContext,
        refresh: &Refresh,
        mode: RecordMode,
    ) -> Result<Self> {
        let probe = Probe {
            start: Instant::now(),
            cpu_start: cpu_seconds(),
        };
        let interval = refresh.interval_ms();
        this.update_in(cx, |view, window, cx| {
            view.begin_recording(interval, mode, window, cx)
        })?;
        Ok(probe)
    }

    fn end(self, this: &WeakEntity<MainView>, cx: &mut AsyncWindowContext) -> Result<Measured> {
        let wall = self.start.elapsed().as_secs_f64();
        let cpu = cpu_seconds() - self.cpu_start;
        let frames = this.update(cx, |view, _| {
            view.end_recording();
            view.recorder.stats()
        })?;
        Ok(Measured {
            window_ms: wall * 1000.0,
            cpu_percent: cpu / wall * 100.0,
            frames,
            rss: rss_bytes(),
        })
    }
}

/// Starts an operation through `start` and waits for its report.
async fn run_op(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    start: impl FnOnce(&mut MainView, &mut Window, &mut gpui::Context<MainView>),
) -> Result<OpReport> {
    let (sender, receiver) = async_channel::bounded(8);
    this.update_in(cx, |view, window, cx| {
        view.report_tx = Some(sender);
        start(view, window, cx);
    })?;
    let report = receiver
        .recv()
        .await
        .context("operation ended without a report")?;
    match &report.error {
        Some(error) => Err(anyhow!("{:?} failed: {error}", report.kind)),
        None => Ok(report),
    }
}

fn client_name(this: &WeakEntity<MainView>, cx: &mut AsyncWindowContext) -> Result<&'static str> {
    this.update(cx, |view, _| view.endpoints.fetcher.name())
}

/// Builds the one JSON line of a scenario: the common fields first, then the scenario's own
/// (`extra`). A value that could not be measured is `null` and `notes` says why.
pub fn report_json(
    scenario: &str,
    first_frame: &FirstFrame,
    refresh_hz: f64,
    measured: &Measured,
    extra: Map<String, Value>,
    mut notes: Vec<String>,
) -> String {
    let frames = &measured.frames;
    if frames.p50.is_none() {
        notes.push(
            "fewer than two frames were drawn in the window, so frame intervals are null".into(),
        );
    }
    if measured.rss.is_none() {
        notes.push("rss_bytes could not be read".into());
    }
    let time = |value: Option<f64>| value.map(r2);
    let mut report = json!({
        "key": "gpui",
        "scenario": scenario,
        "schema": 1,
        "first_frame_ms": r2(first_frame.ms),
        "rss_bytes": measured.rss,
        "cpu_percent": r2(measured.cpu_percent),
        "window_ms": r2(measured.window_ms),
        "frames": frames.frames,
        "frame_ms_p50": time(frames.p50),
        "frame_ms_p95": time(frames.p95),
        "frame_ms_p99": time(frames.p99),
        "frame_ms_max": time(frames.max),
        "dropped_frames": frames.dropped,
        "refresh_hz": r2(refresh_hz),
        "notes": (!notes.is_empty()).then(|| notes.join("; ")),
        "first_frame_origin": first_frame.origin,
    });
    if let Value::Object(map) = &mut report {
        map.extend(extra);
    }
    report.to_string()
}

pub async fn run(
    scenario: Scenario,
    duration_seconds: f64,
    first_frame: FirstFrame,
    this: WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
) -> Result<String> {
    let mut notes = Vec::new();
    let mut extra = Map::new();
    let refresh = settle(
        &this,
        cx,
        if scenario == Scenario::Idle {
            IDLE_SETTLE_SECONDS
        } else {
            SETTLE_SECONDS
        },
    )
    .await?;
    extra.insert("refresh_measured_hz".into(), json!(r2(refresh.measured_hz)));
    let measured = match scenario {
        Scenario::Idle => {
            // Passive: nothing may force a redraw while idle CPU is sampled.
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Passive)?;
            sleep(cx, duration_seconds).await;
            extra.insert("duration_s".into(), json!(duration_seconds));
            notes.push(
                "frames are the draws the app made on its own; dropped_frames is 0 because \
                 gaps between draws are idleness"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::Scroll => {
            let rows = this.update(cx, |view, _| view.rows.len())?;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Scroll)?;
            sleep(cx, duration_seconds).await;
            extra.insert("rows".into(), json!(rows));
            extra.insert("rows_per_s".into(), json!(SCROLL_ROWS_PER_SECOND));
            extra.insert("duration_s".into(), json!(duration_seconds));
            probe.end(&this, cx)?
        }
        Scenario::Multiwindow => {
            let rss_before = rss_bytes();
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let first_request = Instant::now();
            let mut last_frame = first_request;
            let mut each = Vec::new();
            // One window at a time: the next request starts after the previous child drew.
            for _ in 0..MAX_CHILDREN {
                let requested = Instant::now();
                let presented = this
                    .update_in(cx, |view, _, cx| view.open_child(cx))?
                    .context("could not open a child window")?;
                last_frame = presented.recv().await.context("child never drew")?;
                each.push(r2(elapsed_ms(requested, last_frame)));
            }
            let mut measured = probe.end(&this, cx)?;
            sleep(cx, SETTLE_SECONDS).await;
            let rss_after = rss_bytes();
            measured.rss = rss_after;
            extra.insert("children".into(), json!(each.len()));
            extra.insert("open_ms_each".into(), json!(each));
            extra.insert(
                "open_ms_total".into(),
                json!(r2(elapsed_ms(first_request, last_frame))),
            );
            extra.insert("rss_before_bytes".into(), json!(rss_before));
            extra.insert("rss_after_bytes".into(), json!(rss_after));
            notes.push(
                "frames cover the main window; the window ends at the last child's first frame, \
                 rss_bytes is read 1 s later"
                    .into(),
            );
            measured
        }
        Scenario::DbLoad => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let report = run_op(&this, cx, |view, window, cx| view.start_load(window, cx)).await?;
            extra.insert("rows".into(), json!(report.rows));
            extra.insert("query_done_ms".into(), json!(r2(done_ms(&report))));
            extra.insert("rows_visible_ms".into(), json!(r2(first_rows_ms(&report))));
            extra.insert("all_rows_visible_ms".into(), json!(r2(visible_ms(&report))));
            probe.end(&this, cx)?
        }
        Scenario::DbSearch => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let mut reports = Vec::new();
            for character in SEARCH_TEXT.chars() {
                let text = character.to_string();
                let key_time = Instant::now();
                // No debounce: every keystroke starts its own query at once.
                let report = run_op(&this, cx, move |view, window, cx| {
                    view.next_origin = Some(key_time);
                    let input = view.search.clone();
                    input.update(cx, |input, cx| input.type_text(&text, window, cx));
                })
                .await?;
                reports.push(report);
            }
            let to_visible: Vec<f64> = reports.iter().map(first_rows_ms).collect();
            let to_done: Vec<f64> = reports.iter().map(done_ms).collect();
            extra.insert("keystrokes".into(), json!(reports.len()));
            extra.insert("query".into(), json!(SEARCH_TEXT));
            extra.insert(
                "key_to_visible_ms_p50".into(),
                json!(r2(percentile(&to_visible, 50.0))),
            );
            extra.insert(
                "key_to_visible_ms_max".into(),
                json!(r2(percentile(&to_visible, 100.0))),
            );
            extra.insert(
                "key_to_done_ms_p50".into(),
                json!(r2(percentile(&to_done, 50.0))),
            );
            extra.insert(
                "final_rows".into(),
                json!(reports.last().map_or(0, |report| report.rows)),
            );
            probe.end(&this, cx)?
        }
        Scenario::DbWrite => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let report =
                run_op(&this, cx, |view, window, cx| view.start_insert(window, cx)).await?;
            extra.insert("rows_inserted".into(), json!(report.rows));
            extra.insert("write_done_ms".into(), json!(r2(done_ms(&report))));
            extra.insert("rows_visible_ms".into(), json!(r2(visible_ms(&report))));
            extra.extend(report.extra);
            notes.push(
                "rows_visible_ms is the frame that shows the result status; the write does not \
                 change the list"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::TableSort => {
            // 100,000 rows first (not measured), then the click on the `price` header.
            run_op(&this, cx, |view, window, cx| view.start_load(window, cx)).await?;
            sleep(cx, SETTLE_SECONDS / 2.0).await;
            let rows = this.update(cx, |view, _| view.rows.len())?;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let report = run_op(&this, cx, |view, window, cx| {
                view.on_header_click(Column::Price, window, cx)
            })
            .await?;
            extra.insert("rows".into(), json!(rows));
            extra.insert("column".into(), json!(Column::Price.title()));
            extra.insert("sort_done_ms".into(), json!(r2(done_ms(&report))));
            extra.insert("rows_visible_ms".into(), json!(r2(visible_ms(&report))));
            notes.push(
                "the load of 100,000 rows before the click is not part of the window; sort_done_ms \
                 includes copying the keys out on the UI thread"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::TableResize => {
            let from = this.update(cx, |view, _| view.column_width(Column::Name))?;
            let to = from + 200.0;
            let probe = Probe::begin(
                &this,
                cx,
                &refresh,
                RecordMode::Resize {
                    column: Column::Name,
                    from,
                    to,
                    seconds: RESIZE_SECONDS,
                },
            )?;
            sleep(cx, RESIZE_SECONDS).await;
            extra.insert("column".into(), json!(Column::Name.title()));
            extra.insert("from_px".into(), json!(from));
            extra.insert("to_px".into(), json!(to));
            probe.end(&this, cx)?
        }
        Scenario::HttpLoad => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let report = run_op(&this, cx, |view, window, cx| {
                view.start_http_fetch(None, window, cx)
            })
            .await?;
            extra.insert("rows".into(), json!(report.rows));
            extra.insert("fetch_done_ms".into(), json!(r2(done_ms(&report))));
            extra.insert("rows_visible_ms".into(), json!(r2(first_rows_ms(&report))));
            extra.insert("all_rows_visible_ms".into(), json!(r2(visible_ms(&report))));
            extra.insert("client".into(), json!(client_name(&this, cx)?));
            probe.end(&this, cx)?
        }
        Scenario::HttpConcurrent => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let report = run_op(&this, cx, |view, window, cx| {
                view.start_http_many(window, cx)
            })
            .await?;
            extra.insert("requests".into(), json!(report.rows));
            extra.insert("concurrency".into(), json!(net::HTTP_THREADS));
            extra.insert("all_done_ms".into(), json!(r2(done_ms(&report))));
            extra.insert("client".into(), json!(client_name(&this, cx)?));
            probe.end(&this, cx)?
        }
        Scenario::HttpSlow => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let report = run_op(&this, cx, |view, window, cx| {
                view.start_http_fetch(Some(net::SLOW_DELAY_MS), window, cx)
            })
            .await?;
            extra.insert("delay_ms".into(), json!(net::SLOW_DELAY_MS));
            extra.insert("fetch_done_ms".into(), json!(r2(done_ms(&report))));
            extra.insert("rows".into(), json!(report.rows));
            extra.insert("client".into(), json!(client_name(&this, cx)?));
            notes.push(
                "the window ends when the result was presented, a few frames after fetch_done_ms"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::TrayAnim => {
            if !cx.update(|_, cx| cx.has_global::<tray::Tray>())? {
                return Err(anyhow!("the tray icon is not available"));
            }
            let rss_start = rss_bytes();
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Passive)?;
            let progress = cx.update(|_, cx| tray::begin_work(cx))?;
            // A synthetic long task: its progress grows linearly, so the title counts 0 to 100.
            let started = Instant::now();
            loop {
                let elapsed = started.elapsed().as_secs_f64();
                if elapsed >= duration_seconds {
                    break;
                }
                progress.store(
                    (elapsed / duration_seconds * 100.0) as u8,
                    std::sync::atomic::Ordering::Relaxed,
                );
                sleep(cx, (duration_seconds - elapsed).min(0.25)).await;
            }
            let updates = cx.update(|_, cx| tray::Tray::animation_updates(cx))?;
            cx.update(|_, cx| tray::end_work(cx))?;
            let measured = probe.end(&this, cx)?;
            extra.insert("duration_s".into(), json!(duration_seconds));
            extra.insert("animation_fps_target".into(), json!(10));
            extra.insert("tray_updates".into(), json!(updates));
            extra.insert(
                "animation_fps".into(),
                json!(r2(updates as f64 / duration_seconds)),
            );
            extra.insert("rss_start_bytes".into(), json!(rss_start));
            extra.insert(
                "rss_growth_bytes".into(),
                json!(match (rss_start, measured.rss) {
                    (Some(start), Some(end)) => Some(end as i64 - start as i64),
                    _ => None,
                }),
            );
            notes.push(
                "the animation runs from a synthetic task with linear progress; the scenario does not \
                 redraw the main window, so frames are the draws the app made on its own"
                    .into(),
            );
            measured
        }
        Scenario::Routes => {
            // Start route is Home. A pass visits the routes in this order, ending on Home.
            let tour = [
                Route::Data,
                Route::Files,
                Route::Editor,
                Route::Settings,
                Route::About,
                Route::Item(1),
                Route::Home,
            ];
            let rss_start = rss_bytes();
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let mut cold = Vec::new();
            let mut warm = Vec::new();
            for pass in 0..ROUTE_PASSES {
                for route in tour {
                    let ms = navigate_visible(&this, cx, route).await?;
                    if pass == 0 && route != Route::Home {
                        cold.push(r2(ms));
                    } else {
                        warm.push(ms);
                    }
                }
            }
            let measured = probe.end(&this, cx)?;
            extra.insert("routes".into(), json!(tour.len()));
            extra.insert(
                "route_order".into(),
                json!(tour.iter().map(|route| route.path()).collect::<Vec<_>>()),
            );
            extra.insert("passes".into(), json!(ROUTE_PASSES));
            extra.insert(
                "cold_visible_ms_max".into(),
                json!(r2(cold.iter().copied().fold(0.0, f64::max))),
            );
            extra.insert("cold_visible_ms_each".into(), json!(cold));
            for (name, percent) in [("p50", 50.0), ("p95", 95.0), ("max", 100.0)] {
                extra.insert(
                    format!("warm_visible_ms_{name}"),
                    json!(r2(percentile(&warm, percent))),
                );
            }
            extra.insert("rss_start_bytes".into(), json!(rss_start));
            extra.insert("rss_after_bytes".into(), json!(measured.rss));
            extra.insert(
                "rss_growth_bytes".into(),
                json!(match (rss_start, measured.rss) {
                    (Some(start), Some(end)) => Some(end as i64 - start as i64),
                    _ => None,
                }),
            );
            notes.push(
                "each navigation calls the code a sidebar click runs and is timed to the first \
                 presented frame of the new route (two next-frame callbacks, so up to one refresh \
                 interval late); Home is the start route and is left out of the cold list; the \
                 Editor and Files routes are placeholders until their content exists"
                    .into(),
            );
            measured
        }
        Scenario::ThemeSwitch => {
            for _ in 0..MAX_CHILDREN {
                let presented = this
                    .update_in(cx, |view, _, cx| view.open_child(cx))?
                    .context("could not open a child window")?;
                presented.recv().await.context("child never drew")?;
            }
            sleep(cx, SETTLE_SECONDS / 2.0).await;
            let windows = cx.update(|_, cx| cx.windows().len())?;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let mut dark = !cx.update(|_, cx| cx.global::<UiState>().is_dark())?;
            let mut each = Vec::new();
            for _ in 0..THEME_SWITCHES {
                let choice = if dark {
                    ThemeChoice::Dark
                } else {
                    ThemeChoice::Light
                };
                let (start, presented) = cx.update(|window, cx| {
                    let start = Instant::now();
                    actions::set_theme(cx, choice);
                    (start, window_frames(window, cx))
                })?;
                each.push(elapsed_ms(start, last_frame(presented).await?));
                dark = !dark;
            }
            // The cost of a theme file: read and parse, then a rewrite seen by the watcher.
            let path =
                std::env::temp_dir().join(format!("gpui-bench-theme-{}.json", std::process::id()));
            std::fs::write(&path, theme::HIGH_CONTRAST_JSON)?;
            let load_start = Instant::now();
            theme_file::load_file(&path).map_err(|error| anyhow!(error))?;
            let file_load_ms = load_start.elapsed().as_secs_f64() * 1000.0;
            let (applied_tx, applied_rx) = async_channel::unbounded();
            cx.update(|_, cx| theme_file::watch(cx, path.clone(), Some(applied_tx)))??;
            sleep(cx, 0.2).await;
            let changed = theme::HIGH_CONTRAST_JSON.replace("#FFD60A", "#00C8FF");
            let expected = theme::parse(&changed)
                .map_err(|error| anyhow!(error))?
                .accent;
            let write_start = Instant::now();
            std::fs::write(&path, &changed)?;
            loop {
                applied_rx
                    .recv()
                    .await
                    .context("the theme file watcher stopped")?;
                let seen = cx.update(|_, cx| {
                    cx.global::<UiState>().file_theme.map(|theme| theme.accent) == Some(expected)
                })?;
                if seen {
                    break;
                }
            }
            let presented = cx.update(window_frames)?;
            let file_visible_ms = elapsed_ms(write_start, last_frame(presented).await?);
            std::fs::remove_file(&path).ok();
            let measured = probe.end(&this, cx)?;
            extra.insert("windows".into(), json!(windows));
            extra.insert("switches".into(), json!(each.len()));
            extra.insert(
                "switch_visible_ms_p50".into(),
                json!(r2(percentile(&each, 50.0))),
            );
            extra.insert(
                "switch_visible_ms_max".into(),
                json!(r2(percentile(&each, 100.0))),
            );
            extra.insert("file_load_ms".into(), json!(r2(file_load_ms)));
            extra.insert("file_visible_ms".into(), json!(r2(file_visible_ms)));
            notes.push(
                "a switch is timed from the theme change to the last of the main window and the five \
                 children presenting a frame (two next-frame callbacks each, so up to one refresh \
                 interval late); file_visible_ms starts at the write and includes the watcher's \
                 latency"
                    .into(),
            );
            measured
        }
        Scenario::TextareaType | Scenario::EditorType => {
            let kind = if scenario == Scenario::TextareaType {
                Kind::Plain
            } else {
                Kind::Code
            };
            let (editor, ..) = open_editor(&this, cx, kind).await?;
            // Type in the middle of the file, with the view following the caret.
            let lines = editor.update(cx, |editor, cx| {
                editor.set_cursor(Pos::new(5_000, 0), cx);
                editor.line_count()
            })?;
            let focus = editor.update(cx, |editor, _| editor.focus_handle_ref().clone())?;
            this.update_in(cx, |_, window, _| window.focus(&focus))?;
            sleep(cx, SETTLE_SECONDS).await;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let each = type_keys(&this, cx, &editor).await?;
            extra.insert("lines".into(), json!(lines));
            extra.insert("keystrokes".into(), json!(each.len()));
            extra.insert("keys_per_s".into(), json!(TYPE_KEYS_PER_S));
            extra.extend(percentiles("key_to_frame_ms", &each, true));
            if kind == Kind::Code {
                // Select all and delete, then undo, each timed to the frame that shows it.
                let delete = timed_frame(
                    &this,
                    cx,
                    |window_editor, cx| {
                        window_editor.update(cx, |editor, cx| {
                            editor.select_all_text(cx);
                            editor.delete_selection_or(true, cx);
                        })
                    },
                    &editor,
                )
                .await?;
                let undo = timed_frame(
                    &this,
                    cx,
                    |window_editor, cx| window_editor.update(cx, |editor, cx| editor.undo_edit(cx)),
                    &editor,
                )
                .await?;
                let restored = editor.update(cx, |editor, _| editor.line_count())?;
                extra.insert("bulk_delete_visible_ms".into(), json!(r2(delete)));
                extra.insert("bulk_undo_visible_ms".into(), json!(r2(undo)));
                if restored != lines {
                    notes.push(format!("undo restored {restored} lines, expected {lines}"));
                }
            }
            notes.push(
                "keys go through the input-method path at the fixed rate into the middle of the file \
                 (line 5,001), each timed to the first presented frame that shows it (two next-frame \
                 callbacks, so up to one refresh interval late); the main window redraws at every vsync"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::EditorOpen => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let (editor, done_ms, visible_ms) = open_editor(&this, cx, Kind::Code).await?;
            let lines = editor.update(cx, |editor, _| editor.line_count())?;
            extra.insert("lines".into(), json!(lines));
            extra.insert("open_done_ms".into(), json!(r2(done_ms)));
            extra.insert("open_visible_ms".into(), json!(r2(visible_ms)));
            notes.push(
                "the trigger is a navigation to the Editor route, which reads sample.rs, builds the buffer \
                 and colors the first 60 lines; the window opening itself is not part of it (see multiwindow)"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::EditorScroll => {
            let (editor, ..) = open_editor(&this, cx, Kind::Code).await?;
            let lines = editor.update(cx, |editor, _| editor.line_count())?;
            sleep(cx, SETTLE_SECONDS).await;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::EditorScroll)?;
            sleep(cx, duration_seconds).await;
            extra.insert("lines".into(), json!(lines));
            extra.insert("lines_per_s".into(), json!(SCROLL_ROWS_PER_SECOND));
            extra.insert("duration_s".into(), json!(duration_seconds));
            notes.push(
                "the first view of each line is colored while scrolling (lines are parsed once and cached); \
                 the scroll stops at the last line"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::InputLatency => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let mut clicks = Vec::new();
            for i in 0..LATENCY_EVENTS {
                let row = i % 8;
                let (signal, handled) = async_channel::bounded(1);
                this.update(cx, |view, _| view.click_signal = Some(signal))?;
                let start = Instant::now();
                let posted = cx.update(|window, _| {
                    platform::post_click(window, crate::ui::layout::grid_row(row))
                })?;
                if !posted {
                    return Err(anyhow!("could not post a mouse click to the window"));
                }
                recv_within(cx, &handled, 2.0, "the click was not delivered").await?;
                let presented =
                    this.update_in(cx, |_, window, _| crate::ui::frame_presented(window))?;
                clicks.push(elapsed_ms(
                    start,
                    presented.recv().await.context("no frame")?,
                ));
                let selected = this.update(cx, |view, _| view.selected)?;
                if selected != Some(row) {
                    return Err(anyhow!("click on row {row} selected {selected:?}"));
                }
                sleep(cx, 0.02).await;
            }
            let mut keys = Vec::new();
            for i in 0..LATENCY_EVENTS {
                let text = ((b'a' + (i % 26) as u8) as char).to_string();
                let (start, presented) = this.update_in(cx, |view, window, cx| {
                    let start = Instant::now();
                    let input = view.search.clone();
                    input.update(cx, |input, cx| input.type_text(&text, window, cx));
                    (start, crate::ui::frame_presented(window))
                })?;
                keys.push(elapsed_ms(
                    start,
                    presented.recv().await.context("no frame")?,
                ));
                sleep(cx, 0.02).await;
            }
            extra.insert("clicks".into(), json!(clicks.len()));
            extra.insert("keystrokes".into(), json!(keys.len()));
            extra.extend(percentiles("click_to_frame_ms", &clicks, false));
            extra.extend(percentiles("key_to_frame_ms", &keys, false));
            notes.push(
                "clicks are mouse down and up events sent through the window's input pipeline onto \
                 grid rows; keys go through the input-method path into the search box; each is timed \
                 to the first presented frame (two next-frame callbacks, so up to one refresh interval late)"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::Resize => {
            cx.update(|window, _| {
                window.resize(gpui::size(gpui::px(RESIZE_FROM.0), gpui::px(RESIZE_FROM.1)))
            })?;
            sleep(cx, SETTLE_SECONDS).await;
            let probe = Probe::begin(
                &this,
                cx,
                &refresh,
                RecordMode::WindowResize {
                    from: RESIZE_FROM,
                    to: RESIZE_TO,
                    steps: RESIZE_STEPS,
                },
            )?;
            // One step per frame, out and back, then a short margin.
            sleep(cx, (2 * RESIZE_STEPS) as f64 / refresh.hz + 0.5).await;
            let done = this.update(cx, |view, _| view.window_resize.map(|anim| anim.3))?;
            extra.insert(
                "from".into(),
                json!(format!("{}x{}", RESIZE_FROM.0, RESIZE_FROM.1)),
            );
            extra.insert(
                "to".into(),
                json!(format!("{}x{}", RESIZE_TO.0, RESIZE_TO.1)),
            );
            extra.insert("steps".into(), json!(RESIZE_STEPS));
            extra.insert("artifacts".into(), json!(null));
            notes.push(format!(
                "artifacts (blank or stretched frames) are not counted by the app and need a screen \
                 capture; the window was resized with Window::resize one step per frame ({} of {} \
                 steps ran)",
                done.unwrap_or(0),
                2 * RESIZE_STEPS + 1
            ));
            probe.end(&this, cx)?
        }
        Scenario::LayoutStress => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            // First layout: the stress tree replaces the page.
            let (start, presented) = this.update_in(cx, |view, window, cx| {
                let start = Instant::now();
                view.stress = Some(crate::layout_demo::Stress::new());
                cx.notify();
                (start, crate::ui::frame_presented(window))
            })?;
            let first_visible = elapsed_ms(start, presented.recv().await.context("no frame")?);
            sleep(cx, SETTLE_SECONDS).await;
            let marks = |this: &WeakEntity<MainView>, cx: &mut AsyncWindowContext| {
                this.update(cx, |view, _| {
                    view.stress
                        .as_ref()
                        .map(|s| s.probe.clone())
                        .context("no stress view")
                })?
            };
            let frames = marks(&this, cx)?;
            let first = *frames
                .frames
                .borrow()
                .first()
                .context("no frame was measured")?;
            // Window resize: one step, then the first frame at the new size.
            let before = frames.frames.borrow().len();
            let old = frames
                .frames
                .borrow()
                .last()
                .map(|m| m.viewport)
                .context("no frame")?;
            let (start, presented) = cx.update(|window, _| {
                let start = Instant::now();
                window.resize(gpui::size(gpui::px(old.0 + 160.0), gpui::px(old.1 + 100.0)));
                (start, crate::ui::frame_presented(window))
            })?;
            let resize_visible = elapsed_ms(start, presented.recv().await.context("no frame")?);
            sleep(cx, SETTLE_SECONDS / 2.0).await;
            let resized = frames
                .frames
                .borrow()
                .iter()
                .skip(before)
                .find(|m| m.viewport != old)
                .copied()
                .context("no frame at the new size")?;
            // One leaf changes.
            let before = frames.frames.borrow().len();
            let (start, presented) = this.update_in(cx, |view, window, cx| {
                let start = Instant::now();
                if let Some(stress) = view.stress.as_mut() {
                    stress.leaf = "changed".into();
                }
                cx.notify();
                (start, crate::ui::frame_presented(window))
            })?;
            let leaf_visible = elapsed_ms(start, presented.recv().await.context("no frame")?);
            sleep(cx, SETTLE_SECONDS / 2.0).await;
            let leaf = *frames
                .frames
                .borrow()
                .get(before)
                .context("no frame after the change")?;
            let cost = |m: crate::layout_demo::FrameMarks| r2(m.build_ms + m.layout_ms);
            extra.insert("nodes".into(), json!(crate::layout_demo::STRESS_NODES));
            extra.insert("first_layout_ms".into(), json!(cost(first)));
            extra.insert("first_visible_ms".into(), json!(r2(first_visible)));
            extra.insert("resize_layout_ms".into(), json!(cost(resized)));
            extra.insert("resize_visible_ms".into(), json!(r2(resize_visible)));
            extra.insert("leaf_layout_ms".into(), json!(cost(leaf)));
            extra.insert("leaf_visible_ms".into(), json!(r2(leaf_visible)));
            notes.push(
                "*_layout_ms is the time to build the element tree in render plus the span from the \
                 start of the tree's request_layout to the start of its prepaint (every node's layout \
                 request and the layout computation), read from a wrapper element; GPUI rebuilds and \
                 relayouts the whole tree on every frame, so a changed leaf costs what the first layout \
                 costs"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::PanicBg => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let (signal, reported) = async_channel::bounded(1);
            this.update(cx, |view, _| view.crash_signal = Some(signal))?;
            let start = Instant::now();
            crate::crash::panic_in_background("the background task panicked on purpose");
            recv_within(cx, &reported, 5.0, "the panic was not reported").await?;
            let presented =
                this.update_in(cx, |_, window, _| crate::ui::frame_presented(window))?;
            let error_visible_ms = elapsed_ms(start, presented.recv().await.context("no frame")?);
            // The UI must keep presenting frames after the panic.
            let mut alive = true;
            for _ in 0..10 {
                let presented =
                    this.update_in(cx, |_, window, _| crate::ui::frame_presented(window))?;
                alive &= recv_within(cx, &presented, 2.0, "no frame after the panic")
                    .await
                    .is_ok();
            }
            let shown = this.update(cx, |view, _| view.crash.is_some())?;
            extra.insert("panicked".into(), json!(true));
            extra.insert("ui_alive".into(), json!(alive));
            extra.insert("error_shown".into(), json!(shown));
            extra.insert("error_visible_ms".into(), json!(r2(error_visible_ms)));
            notes.push(
                "a worker thread panics; a panic hook reports it to the UI, which shows an error \
                 banner; error_visible_ms runs from the spawn of the thread to the presented frame \
                 with the banner (two next-frame callbacks, so up to one refresh interval late)"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::SidebarToggle => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            // Reduce Motion makes the change instant: report what the app really did.
            let animation_ms = if platform::reduce_motion() {
                0.0
            } else {
                crate::sidebar::ANIMATION_MS
            };
            let mut visible = Vec::new();
            for _ in 0..SIDEBAR_TOGGLES {
                let (start, presented) = this.update_in(cx, |view, window, cx| {
                    let start = Instant::now();
                    view.toggle_sidebar(cx);
                    (start, crate::ui::frame_presented(window))
                })?;
                visible.push(elapsed_ms(
                    start,
                    presented.recv().await.context("no frame")?,
                ));
                // Let the animation end before the next toggle.
                sleep(cx, animation_ms / 1000.0 + 0.15).await;
            }
            extra.insert("toggles".into(), json!(SIDEBAR_TOGGLES));
            extra.insert("animation_ms".into(), json!(animation_ms));
            extra.extend(percentiles("toggle_to_visible_ms", &visible, true));
            notes.push(
                "the first toggle collapses, the next expands, and so on (the last one expands); \
                 toggle_to_visible_ms runs from the call to the first presented frame, which shows \
                 the first step of the width animation; the animation redraws every frame \
                 (request_animation_frame), and each toggle waits for the previous animation to end"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::Images => {
            let rss_before = rss_bytes();
            let (signal, decoded) = async_channel::bounded(1);
            // The grid replaces the page in the main window (next to the sidebar).
            this.update_in(cx, |view, window, cx| {
                let dir = crate::editor::fixture_path("images");
                view.images = Some(cx.new(|cx| {
                    let mut grid = crate::images::ImagesView::new(dir, crate::ui::layout::SIDEBAR);
                    grid.report_tx = Some(signal);
                    grid.start(window, cx);
                    grid
                }));
                cx.notify();
            })?;
            let report =
                recv_within(cx, &decoded, 120.0, "the thumbnails were not decoded").await?;
            if report.images == 0 {
                return Err(anyhow!(
                    "no thumbnails in {}: run scripts/image-fixtures.sh",
                    crate::editor::fixture_path("images").display()
                ));
            }
            sleep(cx, SETTLE_SECONDS).await;
            let rss_after = rss_bytes();
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::ImagesScroll)?;
            sleep(cx, duration_seconds).await;
            extra.insert("images".into(), json!(report.images));
            extra.insert("failed".into(), json!(report.failed));
            extra.insert(
                "decode_done_ms".into(),
                json!(r2(elapsed_ms(report.started, report.decoded_at))),
            );
            extra.insert(
                "first_visible_ms".into(),
                json!(
                    report
                        .first_visible
                        .map(|at| r2(elapsed_ms(report.started, at)))
                ),
            );
            extra.insert("rss_before_bytes".into(), json!(rss_before));
            extra.insert("rss_after_bytes".into(), json!(rss_after));
            extra.insert("rows_per_s".into(), json!(crate::images::ROWS_PER_SECOND));
            extra.insert("duration_s".into(), json!(duration_seconds));
            notes.push(
                "thumbnails are 256x256 PNGs decoded with GPUI's decoder (Image::to_image_data, \
                 cores minus one workers) on the background executor and kept as BGRA \
                 images; the grid scrolls by grid rows at rows_per_s (scroll_to_item); \
                 rss_after_bytes is read 1 s after the last decode, before the scroll"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::CsvLoad | Scenario::MdLoad => {
            let csv = scenario == Scenario::CsvLoad;
            let path = crate::editor::fixture_path(if csv {
                "files/data.csv"
            } else {
                "files/doc.md"
            });
            let rss_before = rss_bytes();
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let report = open_file(&this, cx, path).await?;
            let measured = probe.end(&this, cx)?;
            sleep(cx, SETTLE_SECONDS).await;
            let at =
                |instant: Option<Instant>| instant.map(|at| r2(elapsed_ms(report.started, at)));
            extra.insert(
                if csv { "file_bytes" } else { "bytes" }.into(),
                json!(report.bytes),
            );
            if csv {
                extra.insert("rows".into(), json!(report.rows));
                extra.insert("columns".into(), json!(report.columns));
            } else {
                extra.insert("blocks".into(), json!(report.blocks));
                extra.insert("images".into(), json!(report.images));
            }
            extra.insert(
                "parse_done_ms".into(),
                json!(r2(elapsed_ms(report.started, report.parsed_at))),
            );
            extra.insert("first_visible_ms".into(), json!(at(report.first_visible)));
            if csv {
                extra.insert("rows_visible_ms".into(), json!(at(report.all_visible)));
            } else {
                extra.insert("all_visible_ms".into(), json!(at(report.all_visible)));
            }
            extra.insert("rss_before_bytes".into(), json!(rss_before));
            extra.insert("rss_after_bytes".into(), json!(rss_bytes()));
            notes.push(if csv {
                "the file is read and decoded on the background executor, then parsed in chunks \
                 of 4,096 rows that are sent to the view as they are ready; first_rows_visible_ms \
                 is the first presented frame with rows, all_rows_visible_ms the frame after the \
                 last chunk; the whole file is read into memory first (not streamed from disk)"
                    .into()
            } else {
                "pulldown-cmark parses on the background executor; code blocks are highlighted \
                 with syntect there too (both themes at once) and blocks reach the view in \
                 batches of 200; first_visible_ms is the first presented frame with blocks, \
                 all_visible_ms the frame after the last batch; images load when their block \
                 is first drawn, so decoding is not in these numbers"
                    .into()
            });
            measured
        }
        Scenario::CsvSort => {
            let path = crate::editor::fixture_path("files/data.csv");
            open_file(&this, cx, path).await?;
            sleep(cx, SETTLE_SECONDS / 2.0).await;
            let column = this
                .update(cx, |view, cx| {
                    view.files_page
                        .as_ref()
                        .and_then(|files| files.read(cx).column_index(SORT_COLUMN))
                })?
                .with_context(|| format!("the CSV has no column named {SORT_COLUMN}"))?;
            let (sender, receiver) = async_channel::bounded(2);
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            this.update_in(cx, |view, window, cx| {
                if let Some(files) = view.files_page.clone() {
                    files.update(cx, |files, cx| {
                        files.sort_report_tx = Some(sender);
                        files.sort_by(column, window, cx);
                    });
                }
            })?;
            let report = recv_within(cx, &receiver, 60.0, "the sort did not finish").await?;
            extra.insert("rows".into(), json!(report.rows));
            extra.insert("column".into(), json!(SORT_COLUMN));
            extra.insert(
                "sort_done_ms".into(),
                json!(r2(elapsed_ms(report.started, report.done_at))),
            );
            extra.insert(
                "rows_visible_ms".into(),
                json!(r2(elapsed_ms(report.started, report.visible))),
            );
            notes.push(
                "the click on the header runs the same code as a real click (sort_by); the keys \
                 are read from the cells and sorted on the background executor; rows_visible_ms \
                 is the first presented frame after the new order is applied"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::MdScroll => {
            let path = crate::editor::fixture_path("files/doc.md");
            let rss_before = rss_bytes();
            let report = open_file(&this, cx, path).await?;
            sleep(cx, SETTLE_SECONDS).await;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::FilesScroll)?;
            sleep(cx, duration_seconds).await;
            extra.insert("bytes".into(), json!(report.bytes));
            extra.insert("blocks".into(), json!(report.blocks));
            extra.insert("px_per_s".into(), json!(crate::files::PX_PER_SECOND));
            extra.insert("duration_s".into(), json!(duration_seconds));
            extra.insert("rss_before_bytes".into(), json!(rss_before));
            extra.insert("rss_after_bytes".into(), json!(rss_bytes()));
            notes.push(
                "the document is a list of its top-level blocks with variable heights, scrolled \
                 by px_per_s: each frame moves the list by the time since the previous frame \
                 times px_per_s (ListState::scroll_by); GPUI measures only the blocks near the \
                 viewport, so a jump is never larger than what is measured"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::FileWatch => {
            let dir = std::env::temp_dir().join(format!("gpui-bench-watch-{}", std::process::id()));
            std::fs::create_dir_all(&dir)?;
            let path = dir.join("watch.csv");
            std::fs::write(&path, watch_csv(1))?;
            let temp = dir.join("watch.csv.tmp");
            open_file(&this, cx, path.clone()).await?;
            let (sender, receiver) = async_channel::unbounded();
            this.update_in(cx, |view, window, cx| {
                if let Some(files) = view.files_page.clone() {
                    files.update(cx, |files, cx| {
                        files.report_tx = Some(sender);
                        files.set_watch(true, window, cx);
                    });
                }
            })?;
            // The watcher needs a moment to start before the first write.
            sleep(cx, SETTLE_SECONDS).await;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let (mut to_event, mut to_done, mut to_visible) = (Vec::new(), Vec::new(), Vec::new());
            for rows in 2..=WATCH_WRITES + 1 {
                let written = Instant::now();
                // An atomic rewrite: the new content is written aside and renamed over the file.
                std::fs::write(&temp, watch_csv(rows))?;
                std::fs::rename(&temp, &path)?;
                // A write can reach the watcher in several events and the file may be read
                // half written: wait for the load that shows all the rows.
                let report = loop {
                    let report =
                        recv_within(cx, &receiver, 10.0, "the change was not shown").await?;
                    if report.rows == rows {
                        break report;
                    }
                };
                to_event.push(
                    report
                        .event_at
                        .map_or(f64::NAN, |at| elapsed_ms(written, at)),
                );
                to_done.push(elapsed_ms(written, report.parsed_at));
                to_visible.push(
                    report
                        .all_visible
                        .map_or(f64::NAN, |at| elapsed_ms(written, at)),
                );
                sleep(cx, WATCH_INTERVAL_S).await;
            }
            std::fs::remove_dir_all(&dir).ok();
            extra.insert("file".into(), json!("csv"));
            extra.insert("watcher".into(), json!("notify 9 (FSEvents)"));
            extra.insert("writes".into(), json!(WATCH_WRITES));
            extra.extend(percentiles("write_to_event_ms", &to_event, false));
            extra.extend(percentiles("write_to_reload_done_ms", &to_done, false));
            extra.extend(percentiles("write_to_visible_ms", &to_visible, true));
            notes.push(
                "each write rewrites a small CSV (2 to 11 rows) with std::fs::write from the \
                 scenario driver, no debounce; write_to_event_ms ends when the notify event \
                 (FSEvents) reaches the app, write_to_reload_done_ms when the background parse \
                 ended, write_to_visible_ms at the presented frame that shows all the new rows; \
                 a load that read the file half written is ignored"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::ChartStream => {
            let charts = show_charts(&this, cx, crate::charts::Show::LiveOnly).await?;
            sleep(cx, SETTLE_SECONDS).await;
            let rss_start = rss_bytes();
            charts.update(cx, |charts, _| charts.restart_clock())?;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::ChartStream)?;
            sleep(cx, duration_seconds).await;
            let appended = charts.read_with(cx, |charts, _| charts.appended())?;
            let measured = probe.end(&this, cx)?;
            extra.insert("series".into(), json!(crate::charts::SERIES));
            extra.insert("history_points".into(), json!(crate::charts::HISTORY));
            extra.insert(
                "points_per_s".into(),
                json!(crate::charts::POINTS_PER_SECOND),
            );
            extra.insert("duration_s".into(), json!(duration_seconds));
            extra.insert("points_appended".into(), json!(appended));
            extra.insert("rss_start_bytes".into(), json!(rss_start));
            extra.insert(
                "rss_growth_bytes".into(),
                json!(
                    measured
                        .rss
                        .zip(rss_start)
                        .map(|(end, start)| end as i64 - start as i64)
                ),
            );
            notes.push(
                "the live chart redraws every frame: 4 series of 10,000 points are each stroked as \
                 paths of 1,500 points (a path holds at most 65,535 vertices) and tessellated on \
                 the CPU every frame; new rows of metrics are appended by wall clock at 60 per \
                 second per series, the oldest dropped; only the live chart is shown (the \
                 other charts of the window are not drawn)"
                    .into(),
            );
            measured
        }
        Scenario::ChartInteract => {
            let charts = show_charts(&this, cx, crate::charts::Show::ScatterOnly).await?;
            sleep(cx, SETTLE_SECONDS).await;
            let points = charts.read_with(cx, |charts, _| charts.points_len())?;
            let mut visible = Vec::new();
            let mut missed = 0;
            for probe in 0..HOVER_PROBES {
                let index = probe * 997 % points.max(1);
                let (started, presented, shown) = this.update_in(cx, |_, window, cx| {
                    let started = Instant::now();
                    let shown = charts.update(cx, |charts, cx| {
                        let position = charts.point_position(index);
                        if let Some(position) = position {
                            charts.hover_at(position, cx);
                        }
                        charts.tooltip_id().is_some()
                    });
                    (started, crate::ui::frame_presented(window), shown)
                })?;
                let at = presented.recv().await.context("no frame")?;
                if shown {
                    visible.push(elapsed_ms(started, at));
                } else {
                    missed += 1;
                }
                sleep(cx, 0.1).await;
            }
            charts.update(cx, |charts, cx| charts.zoom_at(1.0, (0.0, 0.0), cx))?;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::ChartInteract)?;
            sleep(cx, 2.0).await;
            extra.insert("points".into(), json!(points));
            extra.insert("hover_probes".into(), json!(HOVER_PROBES));
            extra.insert("hover_misses".into(), json!(missed));
            extra.insert(
                "hover_to_visible_ms_p50".into(),
                json!(r2(percentile(&visible, 50.0))),
            );
            extra.insert(
                "hover_to_visible_ms_p95".into(),
                json!(r2(percentile(&visible, 95.0))),
            );
            extra.insert(
                "hover_to_visible_ms_max".into(),
                json!(r2(percentile(&visible, 100.0))),
            );
            extra.insert("pan_zoom_ms".into(), json!(2000));
            notes.push(
                "the pointer is put on a point by calling the plot's hover handler (GPUI 0.2.2 has \
                 no way to inject a pointer event outside tests), which scans all 100,000 points \
                 for the nearest within 8 px; hover_to_visible_ms ends at the presented frame with \
                 the tooltip; pan (1 s) and zoom (1 s) take one step per frame and the frame \
                 fields cover them; the plot draws every visible point as a 2 px quad"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::TermFlood => {
            let path = crate::terminal::fixture("term-10mb.txt");
            let bytes = std::fs::metadata(&path)
                .with_context(|| format!("{}: run scripts/file-fixtures.sh", path.display()))?
                .len();
            // The shell waits for a newline, so the flood starts at the trigger, after the
            // terminal has its size.
            let script = format!("IFS= read -r _; exec /bin/cat '{}'", path.display());
            let (terminal, exits) =
                show_terminal(&this, cx, Some(("/bin/sh", &["-c", &script]))).await?;
            sleep(cx, SETTLE_SECONDS).await;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let started = Instant::now();
            terminal.read_with(cx, |terminal, _| terminal.send(b"\n".to_vec()))?;
            let crate::terminal::Event::ChildExited(done_at) =
                recv_within(cx, &exits, 120.0, "the flood did not finish").await?;
            let presented =
                this.update_in(cx, |_, window, _| crate::ui::frame_presented(window))?;
            // A frame that follows the last byte: the grid is synced during that paint.
            terminal.update(cx, |_, cx| cx.notify())?;
            let visible = presented.recv().await.context("no frame")?;
            let last = presented_after(&this, cx).await?;
            let (history, _) = terminal.read_with(cx, |terminal, _| terminal.history())?;
            extra.insert("bytes".into(), json!(bytes));
            extra.insert("scrollback_lines".into(), json!(crate::term::SCROLLBACK));
            extra.insert("history_lines".into(), json!(history));
            extra.insert(
                "drain_done_ms".into(),
                json!(r2(elapsed_ms(started, done_at))),
            );
            extra.insert(
                "drain_visible_ms".into(),
                json!(r2(elapsed_ms(started, last.max(visible)))),
            );
            notes.push(
                "/bin/cat of term-10mb.txt through a PTY into rio-vt 0.5.32 (Machine reader \
                 thread); drain_done_ms ends when the reader thread reports the child exited, \
                 after it parsed everything; drain_visible_ms ends at a presented frame after \
                 that, whose paint synced the grid; rows are shaped again only when the engine \
                 marked them dirty"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::TermEcho => {
            let (terminal, _exits) = show_terminal(&this, cx, Some(("/bin/cat", &[]))).await?;
            sleep(cx, SETTLE_SECONDS).await;
            let mut latencies = Vec::new();
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            for index in 0..ECHO_KEYS {
                // One unique glyph per key: the grid must show one more glyph than before.
                let glyph = char::from(b'a' + (index % 26) as u8).to_string();
                let before = terminal.read_with(cx, |terminal, _| terminal.painted_glyphs())?;
                let started = Instant::now();
                terminal.read_with(cx, |terminal, _| terminal.type_text(&glyph))?;
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    let presented =
                        this.update_in(cx, |_, window, _| crate::ui::frame_presented(window))?;
                    let at = presented.recv().await.context("no frame")?;
                    let now = terminal.read_with(cx, |terminal, _| terminal.painted_glyphs())?;
                    if now > before {
                        latencies.push(elapsed_ms(started, at));
                        break;
                    }
                    if Instant::now() > deadline {
                        return Err(anyhow!("key {index} was never echoed on screen"));
                    }
                }
                sleep(cx, 0.1).await;
            }
            extra.insert("keystrokes".into(), json!(ECHO_KEYS));
            extra.extend(percentiles("key_to_glyph_ms", &latencies, true));
            notes.push(
                "one key every 100 ms written to the PTY of /bin/cat (the line discipline echoes \
                 it); key_to_glyph_ms ends at the presented frame whose paint showed one more \
                 glyph cell than before; the keys go to the terminal's write path, not through \
                 the key-down handler (GPUI 0.2.2 cannot inject key events outside tests)"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::TermResize => {
            let line = "0".repeat(150);
            let script =
                format!("yes {line} | head -n {RESIZE_LINES}; echo FILLED; exec sleep 600");
            let (terminal, _exits) =
                show_terminal(&this, cx, Some(("/bin/sh", &["-c", &script]))).await?;
            let deadline = Instant::now() + Duration::from_secs(60);
            while !terminal
                .read_with(cx, |terminal, _| terminal.screen_text().contains("FILLED"))?
            {
                if Instant::now() > deadline {
                    return Err(anyhow!("the scrollback was not filled"));
                }
                sleep(cx, 0.1).await;
            }
            sleep(cx, SETTLE_SECONDS).await;
            let (history, _) = terminal.read_with(cx, |terminal, _| terminal.history())?;
            let rss_full = rss_bytes();
            let (columns, rows) = terminal.read_with(cx, |terminal, _| terminal.grid_size())?;
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let started = Instant::now();
            let presented = this.update_in(cx, |_, window, _| {
                let current = window.viewport_size();
                window.resize(gpui::size(
                    current.width + gpui::px(320.0),
                    current.height + gpui::px(180.0),
                ));
                crate::ui::frame_presented(window)
            })?;
            let visible = presented.recv().await.context("no frame")?;
            // The reflow happens in the paint after the window changed size.
            let mut resized = None;
            for _ in 0..50 {
                resized = terminal.read_with(cx, |terminal, _| terminal.last_resize())?;
                if resized.is_some_and(|(at, _)| at > started) {
                    break;
                }
                next_frame(&this, cx).await?;
            }
            let (reflowed_at, call_ms) = resized
                .filter(|(at, _)| *at > started)
                .context("the grid was not resized")?;
            let last = presented_after(&this, cx).await?;
            let (new_columns, new_rows) =
                terminal.read_with(cx, |terminal, _| terminal.grid_size())?;
            extra.insert("scrollback_lines".into(), json!(history));
            extra.insert("from".into(), json!(format!("{columns}x{rows}")));
            extra.insert("to".into(), json!(format!("{new_columns}x{new_rows}")));
            extra.insert(
                "resize_done_ms".into(),
                json!(r2(elapsed_ms(started, reflowed_at))),
            );
            extra.insert(
                "resize_visible_ms".into(),
                json!(r2(elapsed_ms(started, last.max(visible)))),
            );
            extra.insert("reflow_call_ms".into(), json!(r2(call_ms)));
            extra.insert("rss_full_bytes".into(), json!(rss_full));
            notes.push(
                "10,000 lines of 150 characters fill the scrollback (the history is capped at \
                 scrollback_lines; each line wraps to two rows at 80 columns); the window grows by \
                 320 x 180 px, the terminal sees the new size in its next paint and calls \
                 Crosswords::resize (reflow under the lock, reflow_call_ms); resize_done_ms runs \
                 from the window change to that call's return, resize_visible_ms to a frame \
                 presented after it"
                    .into(),
            );
            probe.end(&this, cx)?
        }
        Scenario::WebView => {
            use crate::webview::Event as WebEvent;
            let rss_before = rss_bytes();
            let (processes_before, _) = webkit_processes();
            let (sender, events) = async_channel::unbounded();
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let started = Instant::now();
            let panel = this.update_in(cx, |view, window, cx| {
                let panel = cx.new(|cx| {
                    let mut panel = crate::webview::WebViewPanel::new(crate::webview::URL);
                    panel.opened = started;
                    panel.report_tx = Some(sender);
                    panel.start(window, cx);
                    panel
                });
                view.webview = Some(panel.clone());
                cx.notify();
                panel
            })?;
            // The page `load` event ends the window: the frames cover the native UI while the
            // page loads.
            let mut loaded = None;
            let mut error = None;
            // The page can send its message before wry reports the load (the page's own `load`
            // event comes first), so both loops record both messages.
            let (mut js_to_rust, mut rust_to_js) = (false, false);
            let deadline = Instant::now() + Duration::from_secs(WEBVIEW_TIMEOUT_S);
            while loaded.is_none() {
                let left = deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs_f64();
                if left <= 0.0 {
                    error = Some(format!(
                        "no load event after {WEBVIEW_TIMEOUT_S} s (the page needs the internet)"
                    ));
                    break;
                }
                match recv_within(cx, &events, left, "web view").await {
                    Ok(WebEvent::Page(wry::PageLoadEvent::Finished, _, at)) => loaded = Some(at),
                    Ok(WebEvent::Message(_)) => js_to_rust = true,
                    Ok(WebEvent::BannerShown(ok)) => rust_to_js = ok,
                    Ok(_) => {}
                    Err(_) => {
                        error = Some(format!(
                            "no load event after {WEBVIEW_TIMEOUT_S} s (the page needs the internet)"
                        ));
                        break;
                    }
                }
            }
            let measured = probe.end(&this, cx)?;
            if let Some(embed_error) =
                panel.read_with(cx, |panel, _| panel.error().map(str::to_string))?
            {
                error = Some(embed_error);
            }
            // The two messages: from the page (after `load`) and the banner script's answer.
            let wait = Instant::now() + Duration::from_secs(6);
            while loaded.is_some() && !(js_to_rust && rust_to_js) && Instant::now() < wait {
                match recv_within(cx, &events, 6.0, "web view message").await {
                    Ok(WebEvent::Message(_)) => js_to_rust = true,
                    Ok(WebEvent::BannerShown(ok)) => rust_to_js = ok,
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            sleep(cx, SETTLE_SECONDS).await;
            let (processes_after, helpers_rss) = webkit_processes();
            let renderer = panel.read_with(cx, |panel, _| panel.renderer().map(str::to_string))?;
            extra.insert("url".into(), json!(crate::webview::URL));
            extra.insert("embedded".into(), json!(true));
            extra.insert(
                "load_ms".into(),
                json!(loaded.map(|at| r2(elapsed_ms(started, at)))),
            );
            extra.insert("rss_before_bytes".into(), json!(rss_before));
            extra.insert("rss_after_bytes".into(), json!(rss_bytes()));
            extra.insert("processes_before".into(), json!(processes_before + 1));
            extra.insert("processes_after".into(), json!(processes_after + 1));
            extra.insert("js_to_rust_ok".into(), json!(js_to_rust));
            extra.insert("rust_to_js_ok".into(), json!(rust_to_js));
            extra.insert("helpers_rss_bytes".into(), json!(helpers_rss));
            extra.insert("webgl_renderer".into(), json!(renderer));
            if let Some(error) = error {
                notes.push(error);
            }
            notes.push(
                "wry 0.58 WKWebView added as a child of the main window under the placeholder; \
                 load_ms runs from the open request to wry's page-load Finished callback; \
                 processes are the app plus every process with com.apple.WebKit in its command \
                 (WebKit helpers are launchd services, so all WebKit processes of the machine are \
                 counted: close other WebKit apps for a clean number); rss_after_bytes is the app \
                 alone and helpers_rss_bytes the WebKit helpers"
                    .into(),
            );
            measured
        }
        Scenario::UpdateInstall => {
            anyhow::bail!("update-install runs in main() before any window opens")
        }
        Scenario::UpdateCheck => {
            let probe = Probe::begin(&this, cx, &refresh, RecordMode::Redraw)?;
            let report = run_op(&this, cx, |view, window, cx| {
                view.start_update_check(window, cx)
            })
            .await?;
            if report.extra.get("verify_ms").is_some_and(Value::is_null) {
                notes.push(
                    "the manifest is not newer than this app, so nothing was downloaded or \
                     verified (verify_ms and signature_valid are null)"
                        .into(),
                );
            }
            extra.extend(report.extra);
            probe.end(&this, cx)?
        }
    };
    Ok(report_json(
        scenario.name(),
        &first_frame,
        refresh.hz,
        &measured,
        extra,
        notes,
    ))
}

/// One frame-presented receiver for every open window (the caller's window included).
fn window_frames(window: &mut Window, cx: &mut gpui::App) -> Vec<async_channel::Receiver<Instant>> {
    let own = window.window_handle().window_id();
    let mut receivers = vec![crate::ui::frame_presented(window)];
    for handle in cx.windows() {
        if handle.window_id() == own {
            continue;
        }
        if let Ok(receiver) = handle.update(cx, |_, window, _| crate::ui::frame_presented(window)) {
            receivers.push(receiver);
        }
    }
    receivers
}

/// The instant the last of the windows presented its frame.
async fn last_frame(receivers: Vec<async_channel::Receiver<Instant>>) -> Result<Instant> {
    let mut last = None;
    for receiver in receivers {
        let at = receiver
            .recv()
            .await
            .context("a window never presented a frame")?;
        last = last.max(Some(at));
    }
    last.context("no windows")
}

/// Waits for `receiver` at most `seconds`; an error says what did not happen.
async fn recv_within<T>(
    cx: &mut AsyncWindowContext,
    receiver: &async_channel::Receiver<T>,
    seconds: f64,
    what: &str,
) -> Result<T> {
    use futures::future::{Either, select};
    let timer = cx
        .background_executor()
        .timer(Duration::from_secs_f64(seconds));
    match select(Box::pin(receiver.recv()), Box::pin(timer)).await {
        Either::Left((value, _)) => value.map_err(|_| anyhow!("{what}: channel closed")),
        Either::Right(_) => Err(anyhow!("{what}: nothing after {seconds} s")),
    }
}

/// Percentiles of `values` as `<prefix>_p50/_p95/_p99/_max` (the p95, p99 and max only when
/// `all` is set; input-latency reports p50, p95 and p99).
fn percentiles(prefix: &str, values: &[f64], all: bool) -> Map<String, Value> {
    let mut map = Map::new();
    for (name, percent) in [("p50", 50.0), ("p95", 95.0), ("p99", 99.0)] {
        map.insert(
            format!("{prefix}_{name}"),
            json!(r2(percentile(values, percent))),
        );
    }
    if all {
        map.insert(
            format!("{prefix}_max"),
            json!(r2(percentile(values, 100.0))),
        );
    }
    map
}

/// Shows the charts in the main window (replacing the page) and waits until their tables are
/// loaded.
async fn show_charts(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    show: crate::charts::Show,
) -> Result<Entity<crate::charts::ChartsView>> {
    let (sender, ready) = async_channel::bounded(1);
    let charts = this.update_in(cx, |view, window, cx| {
        let db = view.endpoints.db.clone();
        let charts = cx.new(|cx| {
            let mut charts = crate::charts::ChartsView::new(db, false);
            charts.show = show;
            charts.ready_tx = Some(sender);
            charts.load(window, cx);
            charts
        });
        view.charts = Some(charts.clone());
        cx.notify();
        charts
    })?;
    recv_within(cx, &ready, 60.0, "the chart data did not load").await?;
    next_frame(this, cx).await?;
    Ok(charts)
}

/// Starts `command` in a terminal that replaces the page of the main window; waits for its
/// first paint (so the grid has its size). Returns the view and the channel of its exit.
async fn show_terminal(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    command: Option<(&str, &[&str])>,
) -> Result<(
    Entity<crate::terminal::TerminalView>,
    async_channel::Receiver<crate::terminal::Event>,
)> {
    let command = command.map(|(program, args)| {
        (
            program.to_string(),
            args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>(),
        )
    });
    let (sender, exits) = async_channel::unbounded();
    let terminal = this.update_in(cx, |view, window, cx| {
        let terminal = cx.new(|cx| {
            let mut terminal = crate::terminal::TerminalView::new(command, cx);
            terminal.exit_tx = Some(sender);
            terminal.start(window, cx);
            terminal
        });
        view.terminal = Some(terminal.clone());
        cx.notify();
        terminal
    })?;
    next_frame(this, cx).await?;
    next_frame(this, cx).await?;
    Ok((terminal, exits))
}

/// The instant of the next presented frame.
async fn presented_after(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
) -> Result<Instant> {
    let presented = this.update_in(cx, |view, window, cx| {
        cx.notify();
        let _ = view;
        crate::ui::frame_presented(window)
    })?;
    presented.recv().await.context("no frame was presented")
}

/// `(count, resident bytes)` of the processes whose command has `com.apple.WebKit` in it.
fn webkit_processes() -> (usize, u64) {
    let Ok(output) = std::process::Command::new("ps")
        .args(["-axo", "rss=,command="])
        .output()
    else {
        return (0, 0);
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut count = 0;
    let mut bytes = 0;
    for line in text
        .lines()
        .filter(|line| line.contains("com.apple.WebKit"))
    {
        count += 1;
        bytes += line
            .split_whitespace()
            .next()
            .and_then(|rss| rss.parse::<u64>().ok())
            .unwrap_or(0)
            * 1024;
    }
    (count, bytes)
}

/// A small CSV with `rows` data rows (the file `file-watch` rewrites).
fn watch_csv(rows: usize) -> String {
    let mut text = String::from("id,name,balance\n");
    for id in 1..=rows {
        text.push_str(&format!("{id},row {id},{}.50\n", id * 10));
    }
    text
}

/// Shows the Files page, opens `path` in it and waits for the load report.
async fn open_file(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    path: std::path::PathBuf,
) -> Result<crate::files::LoadReport> {
    if !path.is_file() {
        return Err(anyhow!(
            "{} does not exist: run scripts/file-fixtures.sh",
            path.display()
        ));
    }
    let (sender, receiver) = async_channel::unbounded();
    this.update_in(cx, |view, window, cx| {
        view.navigate(Route::Files, window, cx);
        if let Some(files) = view.files_page.clone() {
            files.update(cx, |files, cx| {
                files.report_tx = Some(sender);
                files.open(path, window, cx);
            });
        }
    })?;
    recv_within(cx, &receiver, 120.0, "the file was not loaded").await
}

/// Navigates to the Editor route with `tab`, waits for its first presented frame and returns
/// the editor with `open_done_ms` and `open_visible_ms`.
async fn open_editor(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    tab: Kind,
) -> Result<(Entity<EditorView>, f64, f64)> {
    let (start, presented) = this.update_in(cx, |view, window, cx| {
        let start = Instant::now();
        view.editor_tab = tab;
        view.navigate(Route::Editor, window, cx);
        (start, crate::ui::frame_presented(window))
    })?;
    let at = presented.recv().await.context("no frame was presented")?;
    let (editor, opened_at) = this.update(cx, |view, cx| {
        let editor = view
            .editor_panel
            .as_ref()
            .and_then(|panel| panel.read(cx).current())
            .context("the editor was not built")?;
        let opened_at = editor.read(cx).opened_at;
        Ok::<_, anyhow::Error>((editor, opened_at))
    })??;
    Ok((editor, elapsed_ms(start, opened_at), elapsed_ms(start, at)))
}

/// Runs `action` and returns the milliseconds until the next presented frame.
async fn timed_frame(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    action: impl FnOnce(&Entity<EditorView>, &mut gpui::Context<MainView>),
    editor: &Entity<EditorView>,
) -> Result<f64> {
    let (start, presented) = this.update_in(cx, |_, window, cx| {
        let start = Instant::now();
        action(editor, cx);
        (start, crate::ui::frame_presented(window))
    })?;
    let at = presented.recv().await.context("no frame was presented")?;
    Ok(elapsed_ms(start, at))
}

/// Types `TYPE_KEYS` characters at `TYPE_KEYS_PER_S` on a fixed schedule (a slow frame does not
/// delay the next key) and returns the key-to-frame times.
async fn type_keys(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    editor: &Entity<EditorView>,
) -> Result<Vec<f64>> {
    const KEYS: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
    let interval = Duration::from_secs_f64(1.0 / TYPE_KEYS_PER_S);
    let begin = Instant::now();
    let mut pending = Vec::new();
    for i in 0..TYPE_KEYS {
        let due = begin + interval * i as u32;
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            cx.background_executor().timer(wait).await;
        }
        let text = (KEYS[i % KEYS.len()] as char).to_string();
        pending.push(this.update_in(cx, |_, window, cx| {
            let start = Instant::now();
            editor.update(cx, |editor, cx| editor.type_text(&text, window, cx));
            (start, crate::ui::frame_presented(window))
        })?);
    }
    let mut each = Vec::new();
    for (start, presented) in pending {
        each.push(elapsed_ms(
            start,
            presented.recv().await.context("no frame was presented")?,
        ));
    }
    Ok(each)
}

/// Navigates to `route` and returns the milliseconds until its first presented frame.
async fn navigate_visible(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    route: Route,
) -> Result<f64> {
    let (start, presented) = this.update_in(cx, |view, window, cx| {
        let start = Instant::now();
        view.navigate(route, window, cx);
        (start, crate::ui::frame_presented(window))
    })?;
    let at = presented.recv().await.context("no frame was presented")?;
    Ok(elapsed_ms(start, at))
}

/// Trigger to the first presented frame that shows rows (the whole result when it has none).
fn first_rows_ms(report: &OpReport) -> f64 {
    elapsed_ms(
        report.started,
        report.first_visible.unwrap_or(report.done_visible),
    )
}

/// Trigger to the end of the work on the background thread.
fn done_ms(report: &OpReport) -> f64 {
    elapsed_ms(report.started, report.done_at)
}

/// Trigger to the frame that shows the final state.
fn visible_ms(report: &OpReport) -> f64 {
    elapsed_ms(report.started, report.done_visible)
}

pub const STATES: [&str; 17] = [
    "editor",
    "webview",
    "terminal",
    "charts",
    "files-csv",
    "files-md",
    "layout",
    "images",
    "main",
    "main-native",
    "children",
    "fonts",
    "menu-app",
    "menu-file",
    "tray",
    "context",
    "about",
];

async fn next_frame(this: &WeakEntity<MainView>, cx: &mut AsyncWindowContext) -> Result<()> {
    let receiver = this.update_in(cx, |_, window, _| crate::ui::frame_presented(window))?;
    receiver.recv().await.context("no frame was presented")?;
    Ok(())
}

/// Puts the app into a fixed UI state for screenshots (`--state=<name>`).
pub async fn prepare_state(
    name: &str,
    has_db: bool,
    this: WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
) -> Result<()> {
    match name {
        "main" | "main-native" => {
            if has_db {
                run_op(&this, cx, |view, window, cx| view.start_load(window, cx)).await?;
            }
        }
        "children" => {
            let receivers = this.update_in(cx, |view, _, cx| {
                (0..3)
                    .filter_map(|_| view.open_child(cx))
                    .collect::<Vec<_>>()
            })?;
            for receiver in receivers {
                receiver.recv().await.context("child never drew")?;
            }
        }
        "editor" => {
            // The code editor tab of the Editor route, with the caret in the middle of the file.
            this.update_in(cx, |view, window, cx| {
                view.editor_tab = crate::editor::Kind::Code;
                view.navigate(Route::Editor, window, cx);
                if let Some(editor) = view
                    .editor_panel
                    .as_ref()
                    .and_then(|panel| panel.read(cx).current())
                {
                    window.focus(editor.read(cx).focus_handle_ref());
                    editor.update(cx, |editor, cx| {
                        editor.set_cursor(crate::buffer::Pos::new(120, 0), cx)
                    });
                }
            })?;
        }
        "layout" => {
            this.update(cx, |view, cx| view.open_layout_window(cx))?;
        }
        "files-csv" | "files-md" => {
            let csv = name == "files-csv";
            let path = crate::editor::fixture_path(if csv {
                "files/data.csv"
            } else {
                "files/doc.md"
            });
            open_file(&this, cx, path).await?;
            if !csv {
                // A screen with a table and a code block, not just the heading.
                let block = 7;
                this.update(cx, |view, cx| {
                    if let Some(files) = &view.files_page {
                        files.read(cx).scroll_to_block(block);
                    }
                    cx.notify();
                })?;
            }
            if csv {
                // Sorted by a column, as the screenshot list asks.
                let column = this.update(cx, |view, cx| {
                    view.files_page
                        .as_ref()
                        .and_then(|files| files.read(cx).column_index("score"))
                })?;
                let (sender, receiver) = async_channel::bounded(2);
                this.update_in(cx, |view, window, cx| {
                    if let (Some(files), Some(column)) = (view.files_page.clone(), column) {
                        files.update(cx, |files, cx| {
                            files.sort_report_tx = Some(sender);
                            files.sort_by(column, window, cx);
                        });
                    }
                })?;
                recv_within(cx, &receiver, 60.0, "the sort did not finish").await?;
            }
        }
        "webview" => {
            this.update(cx, |view, cx| view.open_webview_window(cx))?;
            // The page loads from the internet: give it time (the state needs a network).
            sleep(cx, 8.0).await;
        }
        "terminal" => {
            let script = "CLICOLOR_FORCE=1 ls -laG /usr; \
                printf '\\033[38;2;255;100;0mtrue color\\033[0m \\033[1mbold\\033[0m \\033[4munderline\\033[0m \\033[7minverse\\033[0m\\n'; \
                printf 'ansi:'; for c in 1 2 3 4 5 6; do printf ' \\033[3%sm%s\\033[0m' $c color$c; done; printf '\\n$ '; exec cat";
            let command = Some((
                "/bin/sh".to_string(),
                vec!["-c".to_string(), script.to_string()],
            ));
            this.update(cx, |view, cx| view.open_terminal_window(command, cx))?;
            sleep(cx, 2.0).await;
        }
        "charts" => {
            this.update(cx, |view, cx| view.open_charts_window(cx))?;
            // The tables are read and the live chart fills in the window.
            sleep(cx, 3.0).await;
        }
        "images" => {
            this.update(cx, |view, cx| view.open_images_window(cx))?;
            // The decode of 1,000 thumbnails runs in the window; give it time to finish.
            sleep(cx, 3.0).await;
        }
        "fonts" => {
            this.update(cx, |view, cx| view.open_fonts(cx))?;
        }
        "about" => {
            this.update(cx, |view, cx| view.open_about(cx))?;
        }
        "context" => {
            this.update(cx, |view, cx| {
                view.select(3, cx);
                view.context_menu = Some((3, gpui::point(gpui::px(260.0), gpui::px(300.0))));
                cx.notify();
            })?;
        }
        // GPUI 0.2.2 cannot open a native menu from code: leave the app ready (File >
        // Recent has entries) for a scripted click on the menu bar.
        "menu-app" | "menu-file" | "tray" => {
            cx.update(|_, cx| {
                for label in ["Open child", "Load from DB", "Fetch from HTTP"] {
                    crate::actions::note_recent(cx, label);
                }
            })?;
        }
        other => return Err(anyhow!("unknown state '{other}'")),
    }
    next_frame(&this, cx).await?;
    next_frame(&this, cx).await
}
