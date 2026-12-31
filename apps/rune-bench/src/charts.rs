//! The Charts window (View > Charts) and the Trend sparkline column of the data grid. Every chart
//! is drawn with Rune's own drawing API, `canvas_with` and `Shape` (strokes, rectangles), not with
//! Rune-kit's `LineChart` and `BarChart`, so the numbers measure the framework: a live line chart
//! of four `metrics` series, a bar chart of item counts per category from `items`, a 100,000-point
//! scatter from `points` with a hover tooltip and pan and zoom (wheel, drag and trackpad pinch,
//! which only Rune has an event for), and the sparklines. Colors come from the theme tokens.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{
    Color, Cx, Drag, El, MagnifyEvent, Phase, PointerEvent, Shape, SharedWindowSpec, Tx,
    WheelEvent, canvas_with, col, el, row,
};

use crate::app::{State, window_on_key};
use crate::bench;
use crate::db;
use crate::motion::Motion;
use crate::theme::Tokens;
use crate::ui::{fmt_count, label, muted, theme_for, title};

pub const SERIES: usize = 4;
/// Points per series on screen: the history, then the newest as it streams.
pub const HISTORY: usize = 10_000;
pub const POINTS_PER_S: f64 = 60.0;
/// Scatter plot height in points.
pub const SCATTER_H: f32 = 300.0;
/// The Charts window above and around the plot: the live panel, the gaps, and the scatter panel's
/// padding, title and buttons.
const ABOVE_SCATTER: f32 = 400.0;
/// Pointer distance, in points, within which a scatter point is hit.
const HIT_RADIUS: f32 = 8.0;
const MAX_ZOOM: f32 = 64.0;
/// How much one point of scroll with Cmd held zooms (up zooms in).
const ZOOM_PER_SCROLL: f32 = 0.004;

/// What a scenario shows alone in the main window instead of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Live,
    Scatter,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Load {
    Idle,
    Loading,
    Ready,
    Failed(String),
}

/// The 100,000 points and their categories.
pub struct Scatter {
    pub points: Vec<[f32; 2]>,
    pub category: Vec<u8>,
    pub categories: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct Hover {
    pub index: usize,
    /// The point on screen, in the plot's points.
    pub at: [f32; 2],
}

pub struct Charts {
    pub window_open: bool,
    pub scene: Option<Scene>,
    /// The four series of `metrics` (20,000 points each); the sparklines read it too.
    pub metrics: Option<Arc<Vec<Vec<f32>>>>,
    pub scatter: Option<Arc<Scatter>>,
    pub load: Load,
    /// The last [`HISTORY`] points of each series; the canvas reads it when it paints.
    pub live: Rc<RefCell<Vec<VecDeque<f32>>>>,
    pub appended: u64,
    live_since: Option<Instant>,
    live_ticked: u64,
    /// Items per category, the value each bar grows from and to, and when the growth started.
    pub bars: Vec<(String, u32)>,
    bars_from: Vec<f32>,
    bars_at: Option<Instant>,
    /// The scatter camera: the data point at the centre of the plot and the zoom factor.
    pub zoom: f32,
    pub center: [f32; 2],
    pub hover: Option<Hover>,
    pub plot: Rc<Cell<[f32; 2]>>,
    drag_last: [f32; 2],
}

impl Charts {
    pub fn new() -> Charts {
        Charts {
            window_open: false,
            scene: None,
            metrics: None,
            scatter: None,
            load: Load::Idle,
            live: Rc::new(RefCell::new(vec![VecDeque::new(); SERIES])),
            appended: 0,
            live_since: None,
            live_ticked: 0,
            bars: Vec::new(),
            bars_from: Vec::new(),
            bars_at: None,
            zoom: 1.0,
            center: [50.0, 50.0],
            hover: None,
            plot: Rc::new(Cell::new([800.0, SCATTER_H])),
            drag_last: [0.0, 0.0],
        }
    }

    fn running(&self) -> bool {
        self.window_open || self.scene.is_some()
    }

    /// The bar values on screen now: the previous ones growing into the current counts.
    pub fn bar_values(&self, motion: &Motion, reduced: bool) -> Vec<f32> {
        let progress = match self.bars_at {
            Some(at) if !reduced => {
                (at.elapsed().as_secs_f32() * 1000.0 / motion.slow_ms).clamp(0.0, 1.0)
            }
            _ => 1.0,
        };
        let eased = motion.ease(progress);
        self.bars
            .iter()
            .enumerate()
            .map(|(i, (_, to))| {
                let from = self.bars_from.get(i).copied().unwrap_or(0.0);
                from + (*to as f32 - from) * eased
            })
            .collect()
    }

    /// The data range the scatter shows: `[x0, y0, width, height]`.
    fn view_rect(&self) -> [f32; 4] {
        let span = 100.0 / self.zoom;
        let x0 = (self.center[0] - span / 2.0).clamp(0.0, 100.0 - span);
        let y0 = (self.center[1] - span / 2.0).clamp(0.0, 100.0 - span);
        [x0, y0, span, span]
    }

    /// A data point on screen (what the hover probes aim at).
    pub fn to_screen_public(&self, p: [f32; 2]) -> [f32; 2] {
        self.to_screen(p, self.plot.get())
    }

    fn to_screen(&self, p: [f32; 2], plot: [f32; 2]) -> [f32; 2] {
        let [x0, y0, w, h] = self.view_rect();
        [
            (p[0] - x0) / w * plot[0],
            plot[1] - (p[1] - y0) / h * plot[1],
        ]
    }

    pub fn set_view(&mut self, zoom: f32, x0: f32, y0: f32) {
        self.zoom = zoom.clamp(1.0, MAX_ZOOM);
        let span = 100.0 / self.zoom;
        self.center = [x0 + span / 2.0, y0 + span / 2.0];
        let [x0, y0, _, _] = self.view_rect();
        self.center = [x0 + span / 2.0, y0 + span / 2.0];
    }

    /// Moves the content by `(dx, dy)` points on screen (positive: right and down).
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let plot = self.plot.get();
        let [x0, y0, w, h] = self.view_rect();
        self.set_view(self.zoom, x0 - dx / plot[0] * w, y0 + dy / plot[1] * h);
        self.hover = None;
    }

    /// Zooms by `1 + delta` about the point `(x, y)` of the plot, which stays where it is.
    pub fn zoom_about(&mut self, delta: f32, x: f32, y: f32) {
        let plot = self.plot.get();
        let [x0, y0, w, h] = self.view_rect();
        let (px, py) = (x0 + x / plot[0] * w, y0 + (plot[1] - y) / plot[1] * h);
        let zoom = (self.zoom * (1.0 + delta)).clamp(1.0, MAX_ZOOM);
        let span = 100.0 / zoom;
        self.set_view(
            zoom,
            px - x / plot[0] * span,
            py - (plot[1] - y) / plot[1] * span,
        );
        self.hover = None;
    }

    pub fn reset_view(&mut self) {
        self.zoom = 1.0;
        self.center = [50.0, 50.0];
        self.hover = None;
    }

    /// The point nearest to `(x, y)` within [`HIT_RADIUS`], if any.
    pub fn hit(&self, x: f32, y: f32) -> Option<Hover> {
        let scatter = self.scatter.as_ref()?;
        let plot = self.plot.get();
        let [vx, vy, vw, vh] = self.view_rect();
        let mut best: Option<(f32, usize, [f32; 2])> = None;
        for (i, p) in scatter.points.iter().enumerate() {
            if p[0] < vx || p[0] > vx + vw || p[1] < vy || p[1] > vy + vh {
                continue;
            }
            let s = self.to_screen(*p, plot);
            let d = (s[0] - x).hypot(s[1] - y);
            if d <= HIT_RADIUS && best.is_none_or(|(b, _, _)| d < b) {
                best = Some((d, i, s));
            }
        }
        best.map(|(_, index, at)| Hover { index, at })
    }
}

impl State {
    /// Another database was chosen: the sparklines and the charts read it.
    pub fn reload_chart_data(&mut self) {
        self.charts.metrics = None;
        self.charts.scatter = None;
        self.charts.hover = None;
        self.charts.load = Load::Idle;
        self.start_metrics_load();
        if self.charts.running() {
            self.ensure_charts();
        }
    }

    /// Reads `metrics` on a task thread (the sparklines need it from the start).
    pub fn start_metrics_load(&mut self) {
        let Some(path) = self.db_path() else { return };
        let Some(handle) = self.handle.clone() else {
            if let Ok(m) = db::metrics(&path) {
                self.charts.metrics = Some(Arc::new(m));
            }
            return;
        };
        let _ = rune::task::spawn("metrics", move || {
            let result = db::metrics(&path);
            handle.update(move |s, tx| {
                tx.instant();
                // Another database was chosen meanwhile.
                if s.db_path().as_ref() != Some(&path) {
                    return;
                }
                if let Ok(m) = result {
                    s.charts.metrics = Some(Arc::new(m));
                    s.reset_live();
                }
            });
        });
    }

    /// Reads `points` and the category counts the first time the charts are shown.
    pub fn ensure_charts(&mut self) {
        if self.charts.load != Load::Idle {
            return;
        }
        let Some(path) = self.db_path() else {
            self.charts.load = Load::Failed("No database.".into());
            return;
        };
        self.charts.load = Load::Loading;
        let source = path.clone();
        let read = move || -> Result<(Scatter, Vec<(String, u32)>), String> {
            Ok((db::scatter(&path)?, db::category_counts(&path)?))
        };
        let Some(handle) = self.handle.clone() else {
            let result = read();
            self.finish_charts(result);
            return;
        };
        let spawned = rune::task::spawn("charts-data", move || {
            let result = read();
            handle.update(move |s, tx| {
                tx.instant();
                if s.db_path().as_ref() == Some(&source) {
                    s.finish_charts(result);
                }
            });
        });
        if let Err(e) = spawned {
            self.charts.load = Load::Failed(format!("Could not start the task: {e}"));
        }
    }

    fn finish_charts(&mut self, result: Result<(Scatter, Vec<(String, u32)>), String>) {
        match result {
            Ok((scatter, counts)) => {
                self.charts.scatter = Some(Arc::new(scatter));
                self.set_bars(counts);
                self.charts.load = Load::Ready;
                bench::mark_rows_landed();
            }
            Err(e) => self.charts.load = Load::Failed(e),
        }
    }

    /// New category counts: the bars grow from what they show now to these.
    pub fn set_bars(&mut self, counts: Vec<(String, u32)>) {
        let motion = Motion::default();
        let from = self.charts.bar_values(&motion, self.reduced_motion.get());
        self.charts.bars_from = from;
        self.charts.bars = counts;
        self.charts.bars_at = Some(Instant::now());
    }

    /// Recounts `items` per category (the bars animate to the new heights).
    pub fn reload_bars(&mut self) {
        let (Some(path), Some(handle)) = (self.db_path(), self.handle.clone()) else {
            return;
        };
        let _ = rune::task::spawn("charts-counts", move || {
            let result = db::category_counts(&path);
            handle.update(move |s, tx| {
                tx.instant();
                if let Ok(counts) = result {
                    s.set_bars(counts);
                }
            });
        });
    }

    /// The first [`HISTORY`] points of each series, as the chart starts.
    pub fn reset_live(&mut self) {
        let Some(m) = &self.charts.metrics else {
            return;
        };
        let mut live = self.charts.live.borrow_mut();
        for (series, values) in live.iter_mut().zip(m.iter()) {
            series.clear();
            series.extend(values.iter().take(HISTORY));
        }
        drop(live);
        self.charts.appended = 0;
        self.charts.live_since = None;
        self.charts.live_ticked = 0;
    }

    /// View > Charts.
    pub fn open_charts(&mut self, tx: &mut Tx) {
        self.ensure_charts();
        if self.charts.window_open {
            return;
        }
        self.charts.window_open = true;
        self.reset_live();
        let spec = SharedWindowSpec::new("charts", "Charts", (980.0, 760.0), charts_view)
            .min_size((640.0, 560.0))
            .chrome(rune::Chrome {
                full_size_content: false,
                ..rune::Chrome::DEFAULT
            })
            .on_key(window_on_key)
            .on_ready(bench::announce_window)
            .on_close(|s: &mut State, _| {
                s.charts.window_open = false;
                s.sync_policy();
            });
        tx.open_shared_window(spec);
    }

    /// Per frame, from `poll`: streams the live series at [`POINTS_PER_S`] and keeps frames coming
    /// while the charts show. True when what the views read changed.
    pub fn charts_poll(&mut self, tx: &mut Tx) -> bool {
        if !self.charts.running() || self.charts.metrics.is_none() {
            self.charts.live_since = None;
            return false;
        }
        let now = Instant::now();
        let since = *self.charts.live_since.get_or_insert(now);
        let due = (now.duration_since(since).as_secs_f64() * POINTS_PER_S) as u64;
        let new = due.saturating_sub(self.charts.live_ticked);
        if new > 0
            && let Some(m) = self.charts.metrics.clone()
        {
            let mut live = self.charts.live.borrow_mut();
            for n in 0..new {
                // The rows that follow the history, wrapping at the end of the table.
                let t = (HISTORY as u64 + self.charts.appended + n) as usize % db::METRIC_POINTS;
                for (series, values) in live.iter_mut().zip(m.iter()) {
                    if series.len() >= HISTORY {
                        series.pop_front();
                    }
                    series.push_back(values[t]);
                }
            }
            self.charts.appended += new;
            self.charts.live_ticked = due;
        }
        tx.wake_after(Duration::ZERO);
        true
    }

    /// The pointer moved over the scatter plot (also what `chart-interact` calls).
    pub fn scatter_hover(&mut self, x: f32, y: f32) {
        self.charts.hover = self.charts.hit(x, y);
        bench::mark_rows_landed();
    }
}

// ---- views ----------------------------------------------------------------------------------

/// Series colors: the accent, then the status colors in turn.
pub fn series_colors(t: &Tokens, accent: Color) -> [Color; SERIES] {
    [accent, t.success, t.warning, t.danger]
}

/// The eight scatter categories.
fn category_color(t: &Tokens, accent: Color, i: u8) -> Color {
    let base = series_colors(t, accent);
    let c = base[i as usize % SERIES];
    if i as usize >= SERIES {
        c.alpha(0.55)
    } else {
        c
    }
}

pub fn charts_view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    s.reduced_motion.set(cx.is_reduced_motion());
    let accent = t.accent_or(cx.accent());
    let (width, height) = cx.window_size();
    let width = width - 2.0 * t.space_lg;
    col()
        .w_full()
        .h_full()
        .fill(t.background)
        .child(content(s, t, accent, s.zoom, width, height))
}

/// A titled panel around one chart.
fn panel(t: &Tokens, z: f32, key: &'static str, name: &str, detail: String, body: El) -> El {
    col()
        .key(key)
        .gap(t.space_sm)
        .padding(t.space_md)
        .radius(t.radius_md)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(
            row()
                .items_center()
                .gap(t.space_md)
                .child(
                    label(t, z, name.to_string())
                        .font(rune::TextStyle::new(t.font_md * z, 600.0))
                        .role("heading"),
                )
                .child(el().grow(1.0))
                .child(muted(t, z, detail)),
        )
        .child(body)
}

/// The live chart, and the bar chart next to the scatter plot, which fill the window's `height`.
pub fn content(s: &State, t: &Tokens, accent: Color, z: f32, width: f32, height: f32) -> El {
    let c = &s.charts;
    if let Load::Failed(e) = &c.load {
        return col()
            .key("charts")
            .grow(1.0)
            .center()
            .gap(t.space_sm)
            .child(title(t, z, "Could not read the chart data."))
            .child(muted(t, z, e.clone()));
    }
    let live = panel(
        t,
        z,
        "chart-live",
        "Live Metrics",
        format!(
            "{SERIES} series · {} points each · {POINTS_PER_S:.0} points per second",
            fmt_count(HISTORY)
        ),
        live_chart(s, t, accent, z, 190.0),
    );
    let bar_w = 300.0;
    let scatter_w = (width - bar_w - t.space_md).max(240.0);
    let bars = panel(
        t,
        z,
        "chart-bars",
        "Items per Category",
        String::new(),
        bar_chart(s, t, accent, z, bar_w - 2.0 * t.space_md),
    );
    // What is left of the window under the live chart and around the plot.
    let scatter_h = (height - ABOVE_SCATTER).max(SCATTER_H);
    let scatter = panel(
        t,
        z,
        "chart-scatter",
        "Scatter",
        scatter_detail(s),
        scatter_chart(s, t, accent, scatter_w - 2.0 * t.space_md, scatter_h),
    );
    col()
        .key("charts")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .padding(t.space_lg)
        .gap(t.space_md)
        .child(live)
        .child(
            row()
                .gap(t.space_md)
                .child(bars.w(bar_w))
                .child(scatter.grow(1.0).min_w(0.0)),
        )
}

fn scatter_detail(s: &State) -> String {
    match &s.charts.scatter {
        Some(sc) => format!(
            "{} points · {:.1}×",
            fmt_count(sc.points.len()),
            s.charts.zoom
        ),
        None => "Loading…".into(),
    }
}

/// The scene a scenario shows alone in the main window.
pub fn scene_content(s: &State, t: &Tokens, accent: Color, z: f32, width: f32) -> El {
    let body = match s.charts.scene {
        Some(Scene::Scatter) => panel(
            t,
            z,
            "chart-scatter",
            "Scatter",
            scatter_detail(s),
            scatter_chart(s, t, accent, width - 2.0 * t.space_md, SCATTER_H),
        ),
        _ => panel(
            t,
            z,
            "chart-live",
            "Live Metrics",
            String::new(),
            live_chart(s, t, accent, z, 300.0),
        ),
    };
    col()
        .key("charts")
        .grow(1.0)
        .min_w(0.0)
        .padding(t.space_lg)
        .child(body)
}

fn live_chart(s: &State, t: &Tokens, accent: Color, z: f32, height: f32) -> El {
    let colors = series_colors(t, accent);
    let live = s.charts.live.clone();
    let grid = t.border;
    let plot = canvas_with(move |[w, h], _| {
        let mut shape = Shape::new();
        for i in 0..=4 {
            let y = (h - 1.0) * i as f32 / 4.0 + 0.5;
            shape = shape.stroke(vec![[0.0, y], [w, y]], 1.0, grid);
        }
        let live = live.borrow();
        for (series, color) in live.iter().zip(colors) {
            let n = series.len();
            if n < 2 {
                continue;
            }
            let step = w / (n - 1) as f32;
            let line: Vec<[f32; 2]> = series
                .iter()
                .enumerate()
                .map(|(i, v)| [i as f32 * step, h - v / 100.0 * h])
                .collect();
            shape = shape.stroke(line, 1.5, color);
        }
        shape
    })
    .key("live-canvas")
    .role("img")
    .label("Live line chart of four series")
    .grow(1.0)
    .h(height);
    let axis = col()
        .h(height)
        .justify_between()
        .children(["100", "75", "50", "25", "0"].map(|v| muted(t, z, v)));
    let legend = row().gap(t.space_md).children((0..SERIES).map(|i| {
        row()
            .items_center()
            .gap(t.space_xs)
            .child(el().size(8.0, 8.0).radius(4.0).fill(colors[i]))
            .child(muted(t, z, format!("Series {}", i + 1)))
    }));
    col()
        .gap(t.space_sm)
        .child(legend)
        .child(row().gap(t.space_sm).child(axis).child(plot))
}

fn bar_chart(s: &State, t: &Tokens, accent: Color, z: f32, width: f32) -> El {
    let values = s.charts.bar_values(&t.motion, s.reduced_motion.get());
    let max = s
        .charts
        .bars
        .iter()
        .map(|(_, n)| *n)
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let track = (width - 150.0).max(40.0);
    let (fill, base) = (accent, t.border);
    let mut rows = col()
        .gap(t.space_xs)
        .role("list")
        .label("Items per category");
    for (i, (name, count)) in s.charts.bars.iter().enumerate() {
        let value = values.get(i).copied().unwrap_or(0.0);
        let bar = canvas_with(move |[w, h], _| {
            Shape::new()
                .rounded_rect([0.0, 0.0, w, h], 3.0, base)
                .rounded_rect([0.0, 0.0, (w * value / max).max(0.0), h], 3.0, fill)
        })
        .w(track)
        .h(14.0);
        rows = rows.child(
            row()
                .key(format!("bar-{name}"))
                .role("listitem")
                .label(format!("{name}: {}", fmt_count(*count as usize)))
                .items_center()
                .gap(t.space_sm)
                .child(el().w(64.0).child(muted(t, z, name.clone())))
                .child(bar)
                .child(muted(t, z, fmt_count(value.round() as usize))),
        );
    }
    if s.charts.bars.is_empty() {
        rows = rows.child(muted(t, z, "Loading…"));
    }
    rows.child(
        row().child(
            crate::ui::button(t, accent, z, "bars-reload", "Reload", true)
                .on_press(|s: &mut State| s.reload_bars()),
        ),
    )
}

fn scatter_chart(s: &State, t: &Tokens, accent: Color, width: f32, height: f32) -> El {
    let c = &s.charts;
    let colors: Vec<Color> = (0..8).map(|i| category_color(t, accent, i)).collect();
    let (data, zoom_view) = (c.scatter.clone(), c.view_rect());
    let plot = c.plot.clone();
    let border = t.border;
    let ring = t.text;
    let hover = c.hover;
    let canvas = canvas_with(move |[w, h], _| {
        plot.set([w, h]);
        let mut shape = Shape::new().stroke(
            vec![
                [0.5, 0.5],
                [w - 0.5, 0.5],
                [w - 0.5, h - 0.5],
                [0.5, h - 0.5],
            ],
            1.0,
            border,
        );
        let Some(data) = &data else { return shape };
        let [x0, y0, vw, vh] = zoom_view;
        for (p, cat) in data.points.iter().zip(&data.category) {
            if p[0] < x0 || p[0] > x0 + vw || p[1] < y0 || p[1] > y0 + vh {
                continue;
            }
            let sx = (p[0] - x0) / vw * w;
            let sy = h - (p[1] - y0) / vh * h;
            shape = shape.rect([sx - 1.0, sy - 1.0, 2.0, 2.0], colors[*cat as usize % 8]);
        }
        if let Some(hv) = hover {
            let r = 5.0;
            shape = shape.stroke_with(
                vec![
                    [hv.at[0] - r, hv.at[1] - r],
                    [hv.at[0] + r, hv.at[1] - r],
                    [hv.at[0] + r, hv.at[1] + r],
                    [hv.at[0] - r, hv.at[1] + r],
                ],
                true,
                1.5,
                rune::LineCap::Round,
                ring,
            );
        }
        shape
    })
    .key("scatter")
    .role("img")
    .label("Scatter plot of 100,000 points")
    .w(width)
    .h(height)
    .on_pointer_move_local(|s: &mut State, p: PointerEvent, _| {
        s.charts.plot.set([p.w, p.h]);
        if !p.pressing {
            s.scatter_hover(p.x, p.y);
        }
    })
    .on_hover_change(|s: &mut State, inside: bool, _| {
        if !inside {
            s.charts.hover = None;
        }
    })
    .on_wheel(|s: &mut State, e: WheelEvent, _| {
        if e.mods.cmd {
            s.charts
                .zoom_about((e.dy * ZOOM_PER_SCROLL).exp() - 1.0, e.x, e.y);
        } else {
            s.charts.pan(e.dx, e.dy);
        }
        true
    })
    .on_magnify(|s: &mut State, e: MagnifyEvent, _| {
        s.charts.zoom_about(e.delta, e.x, e.y);
        true
    })
    .on_drag(|s: &mut State, d: &mut Drag, _| {
        if d.phase == Phase::Down {
            s.charts.drag_last = [0.0, 0.0];
        }
        let last = s.charts.drag_last;
        s.charts.pan(d.dx - last[0], d.dy - last[1]);
        s.charts.drag_last = [d.dx, d.dy];
    });
    let mut stack = el().child(canvas);
    if let Some(hv) = c.hover
        && let Some(data) = &c.scatter
    {
        let p = data.points[hv.index];
        let name = data
            .categories
            .get(data.category[hv.index] as usize)
            .cloned()
            .unwrap_or_default();
        let flip = hv.at[0] > width - 190.0;
        stack = stack.child(
            el().key("scatter-tooltip")
                .role("tooltip")
                .absolute(
                    if flip {
                        hv.at[0] - 180.0
                    } else {
                        hv.at[0] + 12.0
                    },
                    (hv.at[1] - 8.0).max(0.0),
                )
                .px(t.space_sm)
                .py(t.space_xs)
                .radius(t.radius_sm)
                .fill(t.surface_alt)
                .border(1.0, t.border)
                .child(crate::ui::muted(
                    t,
                    1.0,
                    format!("{name} · x {:.1} · y {:.1}", p[0], p[1]),
                )),
        );
    }
    let reset = crate::ui::button(
        t,
        accent,
        1.0,
        "scatter-reset",
        "Reset View",
        s.charts.zoom > 1.0,
    )
    .on_press(|s: &mut State| s.charts.reset_view());
    col().gap(t.space_sm).child(stack).child(
        row()
            .items_center()
            .gap(t.space_md)
            .child(reset)
            .child(muted(
                t,
                1.0,
                "Scroll or drag to pan, pinch or Cmd-scroll to zoom.",
            )),
    )
}

/// The Trend cell of the data grid: 32 points of series `id % 4` starting at `t = id % 19968`,
/// a 1.5 px line scaled to its own min and max, inset 4 px inside `size`.
pub fn sparkline(s: &State, colors: [Color; SERIES], id: i64, size: [f32; 2]) -> El {
    const INSET: f32 = 4.0;
    let [cw, ch] = size;
    let Some(metrics) = s.charts.metrics.clone() else {
        return el().w(cw).h(ch);
    };
    let (series, start) = (id.rem_euclid(4) as usize, id.rem_euclid(19_968) as usize);
    let color = colors[series];
    canvas_with(move |[w, h], _| {
        let values = &metrics[series][start..start + 32];
        let (lo, hi) = values
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        let span = (hi - lo).max(1e-3);
        let (iw, ih) = (w - 2.0 * INSET, h - 2.0 * INSET);
        let line: Vec<[f32; 2]> = values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                [
                    INSET + i as f32 * iw / 31.0,
                    INSET + ih * (1.0 - (v - lo) / span),
                ]
            })
            .collect();
        Shape::new().stroke(line, 1.5, color)
    })
    .w(cw)
    .h(ch)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A database with the three chart tables: `metrics` (4 x 20,000), `points` (1,000) and `items`.
    pub(crate) fn chart_db(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("rune-bench-{}-{tag}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut conn = rusqlite::Connection::open(&path).expect("create");
        conn.execute_batch(
            "CREATE TABLE metrics (series INTEGER, t INTEGER, value REAL, PRIMARY KEY (series, t));
             CREATE TABLE points (id INTEGER PRIMARY KEY, x REAL, y REAL, category TEXT);
             CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, category TEXT, price REAL, created_at TEXT);",
        )
        .expect("schema");
        let tx = conn.transaction().expect("tx");
        for series in 0..4 {
            for t in 0..db::METRIC_POINTS {
                tx.execute(
                    "INSERT INTO metrics VALUES (?1, ?2, ?3)",
                    rusqlite::params![series as i64, t as i64, ((t * (series + 1)) % 100) as f64],
                )
                .expect("metric");
            }
        }
        for id in 0..1000 {
            let cat = ["books", "games"][id % 2];
            tx.execute(
                "INSERT INTO points VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![id as i64, (id % 100) as f64, (id / 10) as f64, cat],
            )
            .expect("point");
            tx.execute(
                "INSERT INTO items VALUES (?1, 'n', ?2, 1.0, '2024-01-01 00:00:00')",
                rusqlite::params![id as i64, cat],
            )
            .expect("item");
        }
        tx.commit().expect("commit");
        path
    }

    fn loaded(tag: &str) -> State {
        let cfg = crate::app::Config {
            db: Some(chart_db(tag)),
            ..Default::default()
        };
        let mut s = State::new(Arc::new(cfg), None);
        s.ensure_charts();
        s
    }

    #[test]
    fn the_tables_load_and_the_live_chart_starts_with_ten_thousand_points() {
        let mut s = loaded("charts-load");
        assert_eq!(s.charts.load, Load::Ready);
        assert_eq!(
            s.charts.scatter.as_ref().map(|d| d.points.len()),
            Some(1000)
        );
        assert_eq!(
            s.charts.bars,
            [("books".to_string(), 500), ("games".to_string(), 500)]
        );
        s.reset_live();
        assert!(s.charts.live.borrow().iter().all(|v| v.len() == HISTORY));
    }

    #[test]
    fn streaming_appends_the_next_rows_and_drops_the_oldest() {
        let mut s = loaded("charts-stream");
        s.charts.scene = Some(Scene::Live);
        s.reset_live();
        let first = s.charts.live.borrow()[1][0];
        let mut tx = Tx::default();
        s.charts_poll(&mut tx);
        std::thread::sleep(Duration::from_millis(120));
        s.charts_poll(&mut tx);
        assert!(s.charts.appended >= 5, "about 60 points per second");
        let live = s.charts.live.borrow();
        assert!(live.iter().all(|v| v.len() == HISTORY));
        let metrics = s.charts.metrics.as_ref().expect("metrics");
        // The newest value of series 1 is the metrics row after the history.
        let newest = HISTORY + s.charts.appended as usize - 1;
        assert_eq!(live[1].back(), Some(&metrics[1][newest]));
        assert_ne!(live[1][0], first, "the oldest point is gone");
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer_and_pan_stays_inside_the_data() {
        let mut c = Charts::new();
        c.plot.set([800.0, 300.0]);
        c.pan(100.0, 0.0);
        assert_eq!(c.view_rect()[0], 0.0, "no room to pan at 1x");
        let before = (c.view_rect()[0] + 600.0 / 800.0 * c.view_rect()[2], 50.0);
        c.zoom_about(3.0, 600.0, 150.0);
        let r = c.view_rect();
        assert!((c.zoom - 4.0).abs() < 1e-4);
        let after = r[0] + 600.0 / 800.0 * r[2];
        assert!((after - before.0).abs() < 0.01, "{after} vs {}", before.0);
        c.pan(-5000.0, 5000.0);
        let r = c.view_rect();
        assert!(r[0] + r[2] <= 100.0 + 1e-3 && r[1] >= 0.0);
        c.reset_view();
        assert_eq!((c.zoom, c.center), (1.0, [50.0, 50.0]));
    }

    #[test]
    fn a_hover_finds_the_nearest_point_within_reach_only() {
        let mut s = loaded("charts-hit");
        s.charts.plot.set([1000.0, 500.0]);
        let scatter = s.charts.scatter.clone().expect("scatter");
        let p = scatter.points[7];
        let at = s.charts.to_screen_public(p);
        s.scatter_hover(at[0] + 1.0, at[1] - 1.0);
        let hit = s.charts.hover.expect("a point under the pointer");
        let found = scatter.points[hit.index];
        let screen = s.charts.to_screen_public(found);
        assert!((screen[0] - at[0]).hypot(screen[1] - at[1]) < HIT_RADIUS * 2.0);
        s.scatter_hover(-500.0, -500.0);
        assert!(s.charts.hover.is_none());
    }

    #[test]
    fn bars_grow_to_the_counts_and_jump_under_reduced_motion() {
        let mut s = loaded("charts-bars");
        let m = Motion::default();
        let now = s.charts.bar_values(&m, false);
        assert!(now.iter().all(|v| *v < 500.0), "starts below the counts");
        assert_eq!(s.charts.bar_values(&m, true), [500.0, 500.0]);
        std::thread::sleep(Duration::from_millis(320));
        assert_eq!(s.charts.bar_values(&m, false), [500.0, 500.0]);
        s.set_bars(vec![("books".into(), 100), ("games".into(), 900)]);
        let mid = s.charts.bar_values(&m, false);
        assert!(
            (mid[0] - 500.0).abs() < 1.0,
            "a new reload starts from what was shown"
        );
    }

    #[test]
    fn every_sparkline_window_fits_in_the_series() {
        for id in [1_i64, 19_967, 19_968, 20_000, 100_000, 1_000_000] {
            let start = id.rem_euclid(19_968) as usize;
            assert!(start + 32 <= db::METRIC_POINTS, "id {id}");
        }
    }

    #[test]
    fn missing_tables_are_an_error_state_not_a_panic() {
        let path = std::env::temp_dir().join(format!("rune-bench-{}-empty.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        rusqlite::Connection::open(&path).expect("create");
        let mut s = State::new(
            Arc::new(crate::app::Config {
                db: Some(path),
                ..Default::default()
            }),
            None,
        );
        s.ensure_charts();
        assert!(matches!(s.charts.load, Load::Failed(_)));
    }
}
