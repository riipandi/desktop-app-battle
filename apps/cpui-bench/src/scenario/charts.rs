//! The chart scenarios: `chart-stream` (the live line chart redrawn every frame for
//! `--duration` seconds, 60 s by default) and `chart-interact` (hover tooltips on the 100,000
//! point scatter plot, then a pan and a zoom), and the `charts` screenshot state. The charts
//! replace the page of the main window, so the frame fields come from the same heartbeat as every
//! other scenario.

use std::time::{Duration, Instant};

use cpui::Ui;
use serde_json::{Map, Value, json};

use super::{SETTLE, fail, insert_percentiles, run_stage_age};
use crate::app::Bench;
use crate::charts::{self, HoverProbe, POINTS_PER_S, SERIES, Scene, View};
use crate::cli::Scenario;
use crate::metrics::{self, ms};
use crate::scatter_view;

/// `chart-interact`: probes, the pause between two, and the pan and zoom phases.
const HOVER_PROBES: usize = 100;
const HOVER_PAUSE: Duration = Duration::from_millis(100);

impl Bench {
    fn charts_ready(&self) -> bool {
        let drawn = |n: usize| self.charts.rects[n].is_some();
        self.charts.drawn_frames > 0
            && match self.charts.scene {
                Some(Scene::Live) => drawn(0),
                Some(Scene::Scatter) => drawn(2),
                None => (0..3).all(drawn),
            }
    }

    pub(super) fn charts_scenario(
        &mut self,
        ui: &mut Ui<'_>,
        kind: Scenario,
        stage: u32,
        settled: bool,
        now: Instant,
    ) -> bool {
        match (kind, stage) {
            // chart-stream: show the charts, wait for the history, then run for the duration.
            (Scenario::ChartStream | Scenario::ChartInteract, 0) if settled => {
                self.run().rss_before = metrics::rss_bytes();
                self.charts.scene = Some(if kind == Scenario::ChartStream {
                    Scene::Live
                } else {
                    Scene::Scatter
                });
                self.run().goto(1);
            }
            (Scenario::ChartStream, 1) => {
                self.charts_failed();
                if self.charts.live_ready()
                    && self.charts_ready()
                    && run_stage_age(&self.scenario) >= SETTLE
                {
                    self.run().rss_before = metrics::rss_bytes();
                    self.run().base = self.charts.appended as u64;
                    self.begin_window();
                    self.run().mark = Some(now);
                    self.run().goto(2);
                }
            }
            (Scenario::ChartStream, 2) => {
                self.charts_failed();
                let started = self.run().mark.unwrap_or(now);
                let elapsed = now.duration_since(started).as_secs_f64();
                let seconds = if self.cfg.duration_given {
                    self.cfg.duration
                } else {
                    60.0
                };
                if elapsed >= seconds {
                    let appended = self.charts.appended as u64 - self.run().base;
                    let before = self.run_ref_rss_before();
                    let growth = metrics::rss_bytes()
                        .zip(before)
                        .map(|(after, before)| after as i64 - before as i64);
                    let mut extra = Map::new();
                    extra.insert("series".into(), json!(SERIES));
                    extra.insert("history_points".into(), json!(charts::HISTORY));
                    extra.insert("points_per_s".into(), json!(POINTS_PER_S));
                    extra.insert("duration_s".into(), json!(seconds));
                    extra.insert("points_appended".into(), json!(appended));
                    extra.insert("rss_start_bytes".into(), json!(before));
                    extra.insert("rss_growth_bytes".into(), json!(growth));
                    self.run().notes.push(
                        "4 series of 10,000 points drawn as one Stroke::Line per segment (about \
                         40,000 segments, no decimation) on cpui's CPU rasterizer in every \
                         frame; a thread reads the next metrics rows from SQLite at 60 per \
                         second; rss_growth_bytes can be negative"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // chart-interact: 100 hover probes, then a pan, then a zoom.
            (Scenario::ChartInteract, 1) => {
                self.charts_failed();
                if self.charts.scatter.is_some()
                    && self.charts_ready()
                    && run_stage_age(&self.scenario) >= SETTLE
                {
                    self.run().index = 0;
                    self.run().goto(2);
                }
            }
            (Scenario::ChartInteract, 2) => {
                let index = self.run().index;
                let (Some(data), Some(rect)) = (self.charts.scatter.clone(), self.charts.rects[2])
                else {
                    return true;
                };
                let point = index * 997 % data.xs.len();
                let at = self
                    .charts
                    .view
                    .to_screen(rect, data.xs[point], data.ys[point]);
                self.charts.pointer_override = Some(at);
                self.charts.probe = Some(HoverProbe {
                    at: Instant::now(),
                    visible: None,
                });
                self.run().goto(3);
            }
            (Scenario::ChartInteract, 3) => {
                if let Some(probe) = &self.charts.probe
                    && let Some(visible) = probe.visible
                {
                    let took = ms(visible.saturating_duration_since(probe.at));
                    self.charts.pointer_override = None;
                    self.charts.probe = None;
                    let run = self.run();
                    run.list.push(json!(took));
                    run.index += 1;
                    run.goto(4);
                } else if run_stage_age(&self.scenario) > Duration::from_secs(3) {
                    fail("the hover tooltip never appeared");
                }
            }
            (Scenario::ChartInteract, 4) if run_stage_age(&self.scenario) >= HOVER_PAUSE => {
                if self.run().index >= HOVER_PROBES {
                    self.begin_window();
                    self.run().mark = Some(now);
                    self.run().goto(5);
                } else {
                    self.run().goto(2);
                }
            }
            (Scenario::ChartInteract, 5) => {
                let started = self.run().mark.unwrap_or(now);
                let e = now.duration_since(started).as_secs_f32();
                if e < scatter_view::PAN_SECONDS + scatter_view::ZOOM_SECONDS {
                    let [x0, y0, size] = scatter_view::at(e);
                    self.charts.view = View {
                        x0,
                        x1: x0 + size,
                        y0,
                        y1: y0 + size,
                    };
                } else {
                    let times: Vec<f64> =
                        self.run().list.iter().filter_map(Value::as_f64).collect();
                    let mut extra = Map::new();
                    extra.insert(
                        "points".into(),
                        json!(self.charts.scatter.as_ref().map_or(0, |d| d.xs.len())),
                    );
                    extra.insert("hover_probes".into(), json!(times.len()));
                    insert_percentiles(&mut extra, "hover_to_visible_ms", &times, true);
                    extra.insert(
                        "pan_zoom_ms".into(),
                        json!((scatter_view::PAN_SECONDS + scatter_view::ZOOM_SECONDS) * 1000.0),
                    );
                    self.run().notes.push(
                        "the pointer is set from the scenario (cpui cannot inject pointer \
                         events), the plot finds the nearest of 100,000 points by a linear scan \
                         and the frame that paints the tooltip is the one counted; the pan and \
                         zoom set the view on every frame and redraw every visible point as a 2 px \
                         rectangle, in data order"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }
            _ => return false,
        }
        true
    }

    fn charts_failed(&self) {
        if let Some(error) = &self.charts.error {
            fail(&format!("the charts could not read the database: {error}"));
        }
    }

    /// The `charts` state is ready once the live chart has its history and the other two their data.
    pub(super) fn charts_state_ready(&self) -> bool {
        self.charts.live_ready()
            && self.charts.scatter.is_some()
            && !self.charts.bars.is_empty()
            && !self.charts.growing()
            && self.charts_ready()
    }
}
