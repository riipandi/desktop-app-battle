//! The chart scenarios (docs/scenario-schema.md): `chart-stream` (the live line chart alone in the
//! main window for `--duration` seconds) and `chart-interact` (the scatter plot: 100 hover probes,
//! then 1 s of pan and 1 s of zoom, one step per frame).

use std::time::{Duration, Instant};

use rune::Tx;
use serde_json::json;

use crate::app::State;
use crate::bench::{self, Run, Scenario, percentile, round2};
use crate::charts::{HISTORY, POINTS_PER_S, SERIES, Scene};

const PROBES: usize = 100;
const PROBE_GAP: Duration = Duration::from_millis(100);
const SETTLE: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Waiting for the data to be read.
    Data,
    Settle,
    Probe,
    Waiting,
    Gap,
    Pan,
    Zoom,
    Stream,
}

pub struct ChartsRun {
    stage: Stage,
    until: Option<Instant>,
    sent_at: Option<Instant>,
    probes: usize,
    latencies: Vec<f64>,
    phase_started: Option<Instant>,
    rss_start: Option<u64>,
}

impl ChartsRun {
    pub fn new() -> ChartsRun {
        ChartsRun {
            stage: Stage::Data,
            until: None,
            sent_at: None,
            probes: 0,
            latencies: Vec::new(),
            phase_started: None,
            rss_start: None,
        }
    }
}

pub fn start(s: &mut State, tx: &mut Tx, run: &mut Run) {
    let scene = if run.scenario() == Scenario::ChartStream {
        Scene::Live
    } else {
        Scene::Scatter
    };
    s.charts.scene = Some(scene);
    s.ensure_charts();
    run.charts_mut().stage = Stage::Data;
    tx.wake_after(POLL);
}

fn ready(s: &State, scenario: Scenario) -> bool {
    match scenario {
        Scenario::ChartStream => s.charts.metrics.is_some(),
        _ => s.charts.load == crate::charts::Load::Ready,
    }
}

/// Per-poll driver; true when the scenario finished.
pub fn step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if let crate::charts::Load::Failed(e) = &s.charts.load {
        let e = e.clone();
        bench::fail(run, &e);
    }
    let scenario = run.scenario();
    match run.charts_mut().stage {
        Stage::Data => {
            if ready(s, scenario) {
                let c = run.charts_mut();
                c.stage = Stage::Settle;
                c.until = Some(Instant::now() + SETTLE);
                tx.wake_after(SETTLE);
            } else {
                tx.wake_after(POLL);
            }
            false
        }
        Stage::Settle => {
            let until = run.charts_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            if scenario == Scenario::ChartStream {
                s.reset_live();
                let c = run.charts_mut();
                c.rss_start = bench::rss_bytes();
                c.stage = Stage::Stream;
                c.phase_started = Some(Instant::now());
                bench::rec_start(true);
            } else {
                let c = run.charts_mut();
                c.rss_start = bench::rss_bytes();
                c.stage = Stage::Probe;
                tx.wake_after(Duration::ZERO);
            }
            false
        }
        Stage::Stream => {
            let started = run.charts_mut().phase_started.unwrap_or_else(Instant::now);
            if started.elapsed() < run.duration() {
                return false;
            }
            let rss_start = run.charts_mut().rss_start;
            let mut f = bench::rec_stop();
            f.insert("series".into(), json!(SERIES));
            f.insert("history_points".into(), json!(HISTORY));
            f.insert("points_per_s".into(), json!(POINTS_PER_S));
            f.insert(
                "duration_s".into(),
                json!(round2(started.elapsed().as_secs_f64())),
            );
            f.insert("points_appended".into(), json!(s.charts.appended));
            f.insert("rss_start_bytes".into(), json!(rss_start));
            f.insert(
                "rss_growth_bytes".into(),
                json!(
                    bench::rss_bytes()
                        .zip(rss_start)
                        .map(|(a, b)| a as i64 - b as i64)
                ),
            );
            bench::emit(Scenario::ChartStream, f, tx);
            true
        }
        Stage::Probe => {
            if run.charts_mut().probes >= PROBES {
                // Zoom in first, so a pan has somewhere to go; this is not timed.
                s.charts.zoom_about(3.0, 400.0, 150.0);
                let c = run.charts_mut();
                c.stage = Stage::Pan;
                c.phase_started = Some(Instant::now());
                bench::reset_mark();
                bench::rec_start(true);
                tx.wake_after(Duration::ZERO);
                run.set_dirty();
                return false;
            }
            // The pointer goes onto a point: its position on screen is where the hover handler
            // gets it (Rune cannot inject a pointer event, KI-085).
            let Some(scatter) = s.charts.scatter.clone() else {
                return false;
            };
            let n = scatter.points.len();
            let index = run.charts_mut().probes * 997 % n;
            let at = s.charts.to_screen_public(scatter.points[index]);
            bench::reset_mark();
            let c = run.charts_mut();
            c.sent_at = Some(Instant::now());
            c.probes += 1;
            c.stage = Stage::Waiting;
            run.take_first_visible();
            s.scatter_hover(at[0], at[1]);
            tx.wake_after(POLL);
            run.set_dirty();
            false
        }
        Stage::Waiting => {
            let (Some(at), Some(sent)) = (run.take_first_visible(), run.charts_mut().sent_at)
            else {
                tx.wake_after(POLL);
                return false;
            };
            let c = run.charts_mut();
            c.latencies
                .push(at.saturating_duration_since(sent).as_secs_f64() * 1000.0);
            c.stage = Stage::Gap;
            c.until = Some(Instant::now() + PROBE_GAP);
            tx.wake_after(PROBE_GAP);
            false
        }
        Stage::Gap => {
            let until = run.charts_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            run.charts_mut().stage = Stage::Probe;
            tx.wake_after(Duration::ZERO);
            false
        }
        Stage::Pan | Stage::Zoom => {
            let started = run.charts_mut().phase_started.unwrap_or_else(Instant::now);
            let t = started.elapsed().as_secs_f32();
            let pan = run.charts_mut().stage == Stage::Pan;
            if pan && t >= 1.0 {
                let c = run.charts_mut();
                c.stage = Stage::Zoom;
                c.phase_started = Some(Instant::now());
            } else if !pan && t >= 1.0 {
                return finish(s, tx, run, started);
            } else if pan {
                // A back-and-forth drag across the plot: 6 px per frame.
                let dir = if ((t * 2.0) as u32).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                s.charts.pan(6.0 * dir, 3.0 * dir);
            } else {
                // A pinch in and out about the middle of the plot.
                let dir = if ((t * 2.0) as u32).is_multiple_of(2) {
                    0.03
                } else {
                    -0.03
                };
                s.charts.zoom_about(dir, 400.0, 150.0);
            }
            tx.wake_after(Duration::ZERO);
            run.set_dirty();
            false
        }
    }
}

fn finish(s: &mut State, tx: &mut Tx, run: &mut Run, zoom_started: Instant) -> bool {
    let c = run.charts_mut();
    let (p50, p95, max) = (
        percentile(&c.latencies, 50.0),
        percentile(&c.latencies, 95.0),
        c.latencies.iter().copied().fold(0.0, f64::max),
    );
    let (probes, rss_start) = (c.probes, c.rss_start);
    let mut f = bench::rec_stop();
    f.insert(
        "points".into(),
        json!(s.charts.scatter.as_ref().map(|d| d.points.len())),
    );
    f.insert("hover_probes".into(), json!(probes));
    f.insert("rss_start_bytes".into(), json!(rss_start));
    f.insert("hover_to_visible_ms_p50".into(), json!(round2(p50)));
    f.insert("hover_to_visible_ms_p95".into(), json!(round2(p95)));
    f.insert("hover_to_visible_ms_max".into(), json!(round2(max)));
    f.insert(
        "pan_zoom_ms".into(),
        json!(round2(
            1000.0 + zoom_started.elapsed().as_secs_f64() * 1000.0
        )),
    );
    f.insert("final_zoom".into(), json!(round2(f64::from(s.charts.zoom))));
    bench::emit(Scenario::ChartInteract, f, tx);
    true
}
