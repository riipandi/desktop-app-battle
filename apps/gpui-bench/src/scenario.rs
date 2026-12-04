//! Scenario drivers (`--scenario=<name>`). Each prints one JSON line and quits.
//! Metric definitions: docs/research/gpui.md, "Bench app implementation".

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow};
use gpui::{AsyncWindowContext, WeakEntity, Window};

use crate::bench::{cpu_seconds, json_opt, percentile, rss_bytes};
use crate::ops::{OpReport, elapsed_ms};
use crate::ui::{MAX_CHILDREN, MainView, SCROLL_ROWS_PER_SECOND, measure_refresh};

/// Seconds `idle` waits after the first frame before sampling RSS and starting the CPU window.
const IDLE_SETTLE_SECONDS: f64 = 5.0;
/// Text typed one character at a time by `db-search`.
const MIN_RECORD_SECONDS: f64 = 1.0;
const SEARCH_TEXT: &str = "delta-05";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
            "http-load" => Self::HttpLoad,
            "http-concurrent" => Self::HttpConcurrent,
            "http-slow" => Self::HttpSlow,
            "update-check" => Self::UpdateCheck,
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
            Self::HttpLoad => "http-load",
            Self::HttpConcurrent => "http-concurrent",
            Self::HttpSlow => "http-slow",
            Self::UpdateCheck => "update-check",
        }
    }

    pub fn needs_db(self) -> bool {
        matches!(self, Self::DbLoad | Self::DbSearch | Self::DbWrite)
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

fn frame_fields(this: &WeakEntity<MainView>, cx: &mut AsyncWindowContext) -> Result<String> {
    this.update(cx, |view, _| {
        view.end_recording();
        view.recorder.json_fields()
    })
}

/// The load and write operations finish in tens of milliseconds, so recording continues until
/// `MIN_RECORD_SECONDS` have passed since it started, to get a usable number of frames.
async fn keep_recording(cx: &mut AsyncWindowContext, started: Instant) {
    let remaining = MIN_RECORD_SECONDS - started.elapsed().as_secs_f64();
    if remaining > 0.0 {
        sleep(cx, remaining).await;
    }
}

async fn refresh_ms(this: &WeakEntity<MainView>, cx: &mut AsyncWindowContext) -> Result<f64> {
    let receiver = this.update_in(cx, |_, window, _| measure_refresh(window))?;
    receiver
        .recv()
        .await
        .context("refresh measurement was cancelled")
}

fn client_name(this: &WeakEntity<MainView>, cx: &mut AsyncWindowContext) -> Result<&'static str> {
    this.update(cx, |view, _| view.endpoints.fetcher.name())
}

pub async fn run(
    scenario: Scenario,
    duration_seconds: f64,
    first_frame: FirstFrame,
    this: WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
) -> Result<String> {
    let body = match scenario {
        Scenario::Idle => {
            sleep(cx, IDLE_SETTLE_SECONDS).await;
            let rss = rss_bytes();
            let cpu_start = cpu_seconds();
            let window_start = Instant::now();
            sleep(cx, duration_seconds).await;
            let cpu_percent =
                (cpu_seconds() - cpu_start) / window_start.elapsed().as_secs_f64() * 100.0;
            format!(
                "\"settle_s\":{IDLE_SETTLE_SECONDS},\"duration_s\":{duration_seconds},\
                 \"rss_bytes\":{},\"idle_cpu_percent\":{cpu_percent:.2}",
                json_opt(rss)
            )
        }
        Scenario::Scroll => {
            let refresh = refresh_ms(&this, cx).await?;
            this.update_in(cx, |view, window, cx| {
                view.begin_recording(refresh, window, cx)
            })?;
            sleep(cx, duration_seconds).await;
            format!(
                "\"duration_s\":{duration_seconds},\"rows_per_s\":{SCROLL_ROWS_PER_SECOND},{}",
                frame_fields(&this, cx)?
            )
        }
        Scenario::Multiwindow => {
            sleep(cx, 1.0).await;
            let rss_main = rss_bytes();
            let opening_start = Instant::now();
            let receivers = this.update_in(cx, |view, _, cx| {
                (0..MAX_CHILDREN)
                    .filter_map(|_| view.open_child(cx))
                    .collect::<Vec<_>>()
            })?;
            let opened = receivers.len();
            let mut last_frame = opening_start;
            for receiver in receivers {
                last_frame = last_frame.max(receiver.recv().await.context("child never drew")?);
            }
            let open_ms = elapsed_ms(opening_start, last_frame);
            sleep(cx, 1.0).await;
            let rss_all = rss_bytes();
            format!(
                "\"children\":{opened},\"open_ms\":{open_ms:.2},\"rss_main_only_bytes\":{},\
                 \"rss_with_children_bytes\":{}",
                json_opt(rss_main),
                json_opt(rss_all)
            )
        }
        Scenario::DbLoad => {
            let refresh = refresh_ms(&this, cx).await?;
            let window_start = Instant::now();
            let report = run_op(&this, cx, move |view, window, cx| {
                view.begin_recording(refresh, window, cx);
                view.start_load(window, cx);
            })
            .await?;
            keep_recording(cx, window_start).await;
            format!(
                "{},{}",
                list_fields(&report, "query_ms"),
                frame_fields(&this, cx)?
            )
        }
        Scenario::DbSearch => {
            let mut queries = Vec::new();
            let mut typed = String::new();
            for character in SEARCH_TEXT.chars() {
                typed.push(character);
                let text = character.to_string();
                let key_time = Instant::now();
                let report = run_op(&this, cx, move |view, window, cx| {
                    view.next_origin = Some(key_time);
                    let input = view.search.clone();
                    input.update(cx, |input, cx| input.type_text(&text, window, cx));
                })
                .await?;
                queries.push((typed.clone(), report));
                sleep(cx, 0.1).await;
            }
            let first_rows: Vec<f64> = queries.iter().map(|(_, r)| first_rows_ms(r)).collect();
            let totals: Vec<f64> = queries
                .iter()
                .map(|(_, r)| elapsed_ms(r.started, r.done_visible))
                .collect();
            let detail: Vec<String> = queries
                .iter()
                .map(|(query, report)| {
                    format!(
                        "{{\"query\":\"{query}\",\"rows\":{},\"query_ms\":{:.2},\
                         \"first_rows_ms\":{:.2},\"total_ms\":{:.2}}}",
                        report.rows,
                        report.work_ms,
                        first_rows_ms(report),
                        elapsed_ms(report.started, report.done_visible)
                    )
                })
                .collect();
            format!(
                "\"keystrokes\":{},\"key_to_first_rows_ms_p50\":{:.2},\
                 \"key_to_first_rows_ms_p95\":{:.2},\"key_to_first_rows_ms_max\":{:.2},\
                 \"key_to_done_ms_p50\":{:.2},\"key_to_done_ms_p95\":{:.2},\
                 \"key_to_done_ms_max\":{:.2},\"queries\":[{}]",
                queries.len(),
                percentile(&first_rows, 50.0),
                percentile(&first_rows, 95.0),
                percentile(&first_rows, 100.0),
                percentile(&totals, 50.0),
                percentile(&totals, 95.0),
                percentile(&totals, 100.0),
                detail.join(",")
            )
        }
        Scenario::DbWrite => {
            let refresh = refresh_ms(&this, cx).await?;
            let window_start = Instant::now();
            let report = run_op(&this, cx, move |view, window, cx| {
                view.begin_recording(refresh, window, cx);
                view.start_insert(window, cx);
            })
            .await?;
            keep_recording(cx, window_start).await;
            format!(
                "\"rows_inserted\":{},\"insert_ms\":{:.2},\"write_ms\":{:.2},{},{}",
                report.rows,
                report.work_ms,
                elapsed_ms(report.started, report.done_visible),
                report.extra,
                frame_fields(&this, cx)?
            )
        }
        Scenario::HttpLoad => {
            let report = run_op(&this, cx, |view, window, cx| {
                view.start_http_fetch(None, window, cx)
            })
            .await?;
            format!(
                "\"http_client\":\"{}\",{}",
                client_name(&this, cx)?,
                list_fields(&report, "fetch_ms")
            )
        }
        Scenario::HttpSlow => {
            let refresh = refresh_ms(&this, cx).await?;
            let report = run_op(&this, cx, move |view, window, cx| {
                view.begin_recording(refresh, window, cx);
                view.start_http_fetch(Some(crate::net::SLOW_DELAY_MS), window, cx);
            })
            .await?;
            format!(
                "\"http_client\":\"{}\",\"delay_ms\":{},{},{}",
                client_name(&this, cx)?,
                crate::net::SLOW_DELAY_MS,
                list_fields(&report, "fetch_ms"),
                frame_fields(&this, cx)?
            )
        }
        Scenario::HttpConcurrent => {
            let report = run_op(&this, cx, |view, window, cx| {
                view.start_http_many(window, cx)
            })
            .await?;
            format!(
                "\"http_client\":\"{}\",\"requests\":{},\"threads\":{},\"fetch_ms\":{:.2},\"total_ms\":{:.2}",
                client_name(&this, cx)?,
                report.rows,
                crate::net::HTTP_THREADS,
                report.work_ms,
                elapsed_ms(report.started, report.done_visible)
            )
        }
        Scenario::UpdateCheck => {
            let report = run_op(&this, cx, |view, window, cx| {
                view.start_update_check(window, cx)
            })
            .await?;
            format!(
                "\"check_ms\":{:.2},\"total_ms\":{:.2},{}",
                report.work_ms,
                elapsed_ms(report.started, report.done_visible),
                report.extra
            )
        }
    };
    Ok(format!(
        "{{\"scenario\":\"{}\",\"first_frame_ms\":{:.2},\"first_frame_origin\":\"{}\",{body}}}",
        scenario.name(),
        first_frame.ms,
        first_frame.origin
    ))
}

fn first_rows_ms(report: &OpReport) -> f64 {
    elapsed_ms(
        report.started,
        report.first_visible.unwrap_or(report.done_visible),
    )
}

fn list_fields(report: &OpReport, work_name: &str) -> String {
    format!(
        "\"rows\":{},\"{work_name}\":{:.2},\"first_rows_ms\":{:.2},\"total_ms\":{:.2}",
        report.rows,
        report.work_ms,
        first_rows_ms(report),
        elapsed_ms(report.started, report.done_visible)
    )
}

pub const STATES: [&str; 8] = [
    "main",
    "main-native",
    "children",
    "fonts",
    "menu-app",
    "menu-file",
    "tray",
    "context",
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
