//! Scenario drivers (`--scenario=<name>`). Each prints one JSON line and quits.
//! Metric definitions: docs/research/gpui.md, "Bench app implementation".

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow};
use gpui::{AsyncWindowContext, WeakEntity, Window};
use serde_json::{Map, Value, json};

use crate::actions::{self, UiState};
use crate::bench::{FrameStats, cpu_seconds, percentile, r2, rss_bytes};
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
/// Theme changes in `theme-switch`.
const THEME_SWITCHES: usize = 20;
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
    TrayAnim,
    Routes,
    ThemeSwitch,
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
            "tray-anim" => Self::TrayAnim,
            "routes" => Self::Routes,
            "theme-switch" => Self::ThemeSwitch,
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
            Self::TrayAnim => "tray-anim",
            Self::Routes => "routes",
            Self::ThemeSwitch => "theme-switch",
        }
    }

    /// Seconds a timed scenario runs without `--duration`.
    pub fn default_duration(self) -> f64 {
        match self {
            Self::TrayAnim => 60.0,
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

pub const STATES: [&str; 9] = [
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
