//! The Charts window (View > Charts) and the charts of the `chart-stream` and `chart-interact`
//! scenarios. Everything is drawn with GPUI's own drawing calls (`canvas`, `PathBuilder`,
//! `paint_quad`), never a chart library, from the seed database tables: a live line chart of
//! four `metrics` series, a bar chart of the `items` categories that grows when the data is
//! loaded again, and a scatter plot of the 100,000 `points` rows with a hover tooltip that pans
//! with scroll and drag and zooms with a pinch or Cmd-scroll. The same `metrics` rows give the
//! sparkline column of the data grid.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Bounds, Context, FontWeight, MouseButton, MouseMoveEvent, PathBuilder, PinchEvent, Pixels,
    Point, Render, Rgba, ScrollDelta, ScrollEvent, SharedString, Task, Window, canvas, div, fill,
    point, prelude::*, px, size,
};
use rusqlite::{Connection, OpenFlags};

use crate::fonts::Fonts;
use crate::format;
use crate::theme::Theme;
use crate::workload::PLOT_HEIGHT;

pub const SERIES: usize = 4;
/// How far the scatter plot zooms in.
const MAX_ZOOM: f32 = 64.0;
/// Points per series on screen, and the rows of each series read as history.
pub const HISTORY: usize = 10_000;
/// Rows per series in `metrics`.
#[cfg(test)]
pub const SERIES_LEN: usize = 20_000;
/// New points per second, per series.
pub const POINTS_PER_SECOND: f64 = 60.0;
/// A series is drawn in pieces of this many points. GPUI 0.2.2 needed that (a stroked path held
/// at most 65,535 vertices); GPUI Fast now keeps paths as curves without that limit, and the
/// pieces stay until the chart is measured without them.
const PATH_PIECE: usize = 1_500;
/// Points and sparkline length of the data grid column.
pub const SPARK_POINTS: usize = 32;
const SPARK_START_MOD: i64 = 19_968;
/// Bar growth time when the categories are loaded.
const BAR_MS: f64 = 600.0;
const HOVER_RADIUS: f32 = 8.0;

/// Series colors in the order of docs/design.md: accent, success, warning, danger. The data
/// grid colors the sparkline of item `id` with `series_colors(theme)[id % 4]`.
pub fn series_colors(theme: &Theme) -> [Rgba; SERIES] {
    [theme.accent, theme.success, theme.warning, theme.danger]
}

/// All rows of the `metrics` table, one vector per series, ordered by `t`.
pub struct Metrics {
    pub series: [Vec<f32>; SERIES],
}

impl Metrics {
    /// The 32 points of the sparkline of item `id`: series `id % 4` from `t = id % 19968`.
    pub fn sparkline(&self, id: i64) -> &[f32] {
        let series = &self.series[id.rem_euclid(SERIES as i64) as usize];
        let start = (id.rem_euclid(SPARK_START_MOD) as usize).min(series.len());
        &series[start..(start + SPARK_POINTS).min(series.len())]
    }
}

fn open(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| error.to_string())
}

pub fn load_metrics(path: &Path) -> Result<Metrics, String> {
    let connection = open(path)?;
    let mut statement = connection
        .prepare("SELECT series, value FROM metrics ORDER BY series, t")
        .map_err(|error| error.to_string())?;
    let mut metrics = Metrics {
        series: Default::default(),
    };
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)))
        .map_err(|error| error.to_string())?;
    for row in rows {
        let (series, value) = row.map_err(|error| error.to_string())?;
        if let Some(values) = metrics.series.get_mut(series as usize) {
            values.push(value as f32);
        }
    }
    if metrics.series.iter().any(Vec::is_empty) {
        return Err("the metrics table is empty".into());
    }
    Ok(metrics)
}

/// `(category, item count)` from the `items` table, by name.
pub fn load_categories(path: &Path) -> Result<Vec<(String, i64)>, String> {
    let connection = open(path)?;
    let mut statement = connection
        .prepare("SELECT category, COUNT(*) FROM items GROUP BY category ORDER BY category")
        .map_err(|error| error.to_string())?;
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|error| error.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|error: rusqlite::Error| error.to_string())
}

/// One row of `points`.
#[derive(Clone, Copy)]
pub struct DataPoint {
    pub id: i64,
    pub x: f32,
    pub y: f32,
    /// Index into `Scatter::categories`.
    pub category: u8,
}

pub struct Scatter {
    pub points: Vec<DataPoint>,
    pub categories: Vec<String>,
}

pub fn load_points(path: &Path) -> Result<Scatter, String> {
    let connection = open(path)?;
    let mut statement = connection
        .prepare("SELECT id, x, y, category FROM points ORDER BY id")
        .map_err(|error| error.to_string())?;
    let mut categories: Vec<String> = Vec::new();
    let mut points = Vec::new();
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, f64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    for row in rows {
        let (id, x, y, category) = row.map_err(|error| error.to_string())?;
        let index = categories
            .iter()
            .position(|known| *known == category)
            .unwrap_or_else(|| {
                categories.push(category);
                categories.len() - 1
            });
        points.push(DataPoint {
            id,
            x: x as f32,
            y: y as f32,
            category: index as u8,
        });
    }
    Ok(Scatter { points, categories })
}

/// The part of the data plane the scatter shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
}

impl Viewport {
    pub const FULL: Viewport = Viewport {
        x0: 0.0,
        x1: 100.0,
        y0: 0.0,
        y1: 100.0,
    };

    /// How far the view is zoomed in: 1 shows the full range.
    pub fn zoom_factor(self) -> f32 {
        (Self::FULL.x1 - Self::FULL.x0) / (self.x1 - self.x0)
    }

    /// Data to pixels inside a plot `width` x `height` (y grows upward in the data).
    pub fn to_screen(self, x: f32, y: f32, width: f32, height: f32) -> (f32, f32) {
        (
            (x - self.x0) / (self.x1 - self.x0) * width,
            height - (y - self.y0) / (self.y1 - self.y0) * height,
        )
    }

    pub fn to_data(self, px: f32, py: f32, width: f32, height: f32) -> (f32, f32) {
        (
            self.x0 + px / width * (self.x1 - self.x0),
            self.y0 + (height - py) / height * (self.y1 - self.y0),
        )
    }

    /// Zooms by `factor` (above 1 zooms in) keeping the data under the pixel `(px, py)` fixed. The
    /// view stays inside the full range, between 1x and `MAX_ZOOM`.
    pub fn zoom(&self, factor: f32, px: f32, py: f32, width: f32, height: f32) -> Viewport {
        let (dx, dy) = self.to_data(px, py, width, height);
        let zoom = (self.zoom_factor() * factor).clamp(1.0, MAX_ZOOM);
        let factor = zoom / self.zoom_factor();
        Viewport {
            x0: dx - (dx - self.x0) / factor,
            x1: dx + (self.x1 - dx) / factor,
            y0: dy - (dy - self.y0) / factor,
            y1: dy + (self.y1 - dy) / factor,
        }
        .inside()
    }

    /// The same size, moved back inside the full range.
    fn inside(self) -> Viewport {
        let fit = |low: f32, high: f32, min: f32, max: f32| {
            let size = (high - low).min(max - min);
            let low = low.clamp(min, max - size);
            (low, low + size)
        };
        let (x0, x1) = fit(self.x0, self.x1, Self::FULL.x0, Self::FULL.x1);
        let (y0, y1) = fit(self.y0, self.y1, Self::FULL.y0, Self::FULL.y1);
        Viewport { x0, x1, y0, y1 }
    }

    /// Moves the view (inside the full range) by a drag of `(dx, dy)` pixels.
    pub fn pan(&self, dx: f32, dy: f32, width: f32, height: f32) -> Viewport {
        let (sx, sy) = (
            (self.x1 - self.x0) / width.max(1.0),
            (self.y1 - self.y0) / height.max(1.0),
        );
        Viewport {
            x0: self.x0 - dx * sx,
            x1: self.x1 - dx * sx,
            y0: self.y0 + dy * sy,
            y1: self.y1 + dy * sy,
        }
        .inside()
    }
}

/// The point nearest to the pixel `(px, py)` within `radius` pixels, or `None`.
pub fn nearest(
    points: &[DataPoint],
    view: &Viewport,
    width: f32,
    height: f32,
    (px, py): (f32, f32),
    radius: f32,
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (index, point) in points.iter().enumerate() {
        if point.x < view.x0 || point.x > view.x1 || point.y < view.y0 || point.y > view.y1 {
            continue;
        }
        let (sx, sy) = view.to_screen(point.x, point.y, width, height);
        let distance = ((sx - px).powi(2) + (sy - py).powi(2)).sqrt();
        if distance <= radius && best.is_none_or(|(_, nearest)| distance < nearest) {
            best = Some((index, distance));
        }
    }
    best.map(|(index, _)| index)
}

/// The live series: a window of the last `HISTORY` points of each series, and the row of
/// `metrics` that comes next.
pub struct Live {
    pub window: [VecDeque<f32>; SERIES],
    next: usize,
    pub appended: usize,
}

impl Live {
    fn new(metrics: &Metrics) -> Self {
        Self {
            window: std::array::from_fn(|series| {
                metrics.series[series]
                    .iter()
                    .take(HISTORY)
                    .copied()
                    .collect()
            }),
            next: HISTORY,
            appended: 0,
        }
    }

    /// Appends the next `count` rows of every series, dropping the oldest points. Wraps to the
    /// start of the data when it runs out.
    pub fn append(&mut self, metrics: &Metrics, count: usize) {
        for _ in 0..count {
            for (series, window) in self.window.iter_mut().enumerate() {
                let values = &metrics.series[series];
                window.push_back(values[self.next % values.len()]);
                if window.len() > HISTORY {
                    window.pop_front();
                }
            }
            self.next += 1;
            self.appended += 1;
        }
    }
}

/// The bar chart's `(category, count)` rows and when their growth started.
type Bars = (Vec<(String, i64)>, Option<Instant>);

/// Loaded data of the window.
struct Data {
    metrics: Arc<Metrics>,
    scatter: Arc<Scatter>,
}

/// A hovered scatter point and where to show its tooltip (pixels inside the plot).
#[derive(Clone, Copy)]
struct Hover {
    index: usize,
    at: (f32, f32),
}

/// Which charts the view shows: all of them in the window, one alone in a scenario so the
/// measured frames draw only that chart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Show {
    All,
    LiveOnly,
    ScatterOnly,
}

pub struct ChartsView {
    pub show: Show,
    db: Option<PathBuf>,
    data: Option<Data>,
    error: Option<String>,
    live: Rc<RefCell<Live>>,
    /// Bars: `(category, count)` and when the growth started.
    bars: Rc<RefCell<Bars>>,
    view: Rc<Cell<Viewport>>,
    plot: Rc<Cell<Bounds<Pixels>>>,
    hover: Option<Hover>,
    drag_from: Option<Point<Pixels>>,
    /// The view draws a new frame by itself while it is open (a window); the scenario driver
    /// ticks it from the main window instead.
    self_driven: bool,
    started: Option<Instant>,
    task: Option<Task<()>>,
    pub ready_tx: Option<async_channel::Sender<()>>,
}

impl ChartsView {
    pub fn new(db: Option<PathBuf>, self_driven: bool) -> Self {
        Self {
            show: Show::All,
            db,
            data: None,
            error: None,
            live: Rc::new(RefCell::new(Live {
                window: Default::default(),
                next: HISTORY,
                appended: 0,
            })),
            bars: Rc::new(RefCell::new((Vec::new(), None))),
            view: Rc::new(Cell::new(Viewport::FULL)),
            plot: Rc::new(Cell::new(Bounds::default())),
            hover: None,
            drag_from: None,
            self_driven,
            started: None,
            task: None,
            ready_tx: None,
        }
    }

    pub fn points_len(&self) -> usize {
        self.data
            .as_ref()
            .map_or(0, |data| data.scatter.points.len())
    }

    pub fn appended(&self) -> usize {
        self.live.borrow().appended
    }

    #[cfg(test)]
    pub fn live_len(&self) -> usize {
        self.live.borrow().window[0].len()
    }

    pub fn tooltip_id(&self) -> Option<i64> {
        let hover = self.hover?;
        Some(self.data.as_ref()?.scatter.points[hover.index].id)
    }

    /// Reads another database.
    pub fn set_db(&mut self, db: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.db = db;
        self.data = None;
        self.error = None;
        self.hover = None;
        self.load(window, cx);
    }

    /// Reads the three tables on the background executor.
    pub fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.db.clone() else {
            self.error = Some("Start the app with --db=<path> to see the charts.".into());
            cx.notify();
            return;
        };
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    Ok::<_, String>((
                        load_metrics(&path)?,
                        load_points(&path)?,
                        load_categories(&path)?,
                    ))
                })
                .await;
            this.update_in(cx, |view, window, cx| {
                match loaded {
                    Ok((metrics, scatter, categories)) => {
                        *view.live.borrow_mut() = Live::new(&metrics);
                        view.data = Some(Data {
                            metrics: Arc::new(metrics),
                            scatter: Arc::new(scatter),
                        });
                        *view.bars.borrow_mut() = (categories, Some(Instant::now()));
                        // A reload keeps the frame loop of the first load.
                        let first = view.started.replace(Instant::now()).is_none();
                        if view.self_driven && first {
                            view.schedule_tick(window, cx);
                        }
                        if let Some(ready) = view.ready_tx.take() {
                            ready.try_send(()).ok();
                        }
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Loads the categories again; the bars grow from zero (View > Charts > Reload).
    pub fn reload_categories(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.db.clone() else {
            return;
        };
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move { load_categories(&path) })
                .await;
            this.update_in(cx, |view, window, cx| {
                if let Ok(categories) = loaded {
                    *view.bars.borrow_mut() = (categories, Some(Instant::now()));
                    cx.notify();
                    cx.on_next_frame(window, |view, window, cx| view.animate_bars(window, cx));
                }
            })
            .ok();
        }));
    }

    fn animate_bars(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let growing = self
            .bars
            .borrow()
            .1
            .is_some_and(|at| at.elapsed().as_secs_f64() * 1000.0 < BAR_MS);
        if growing {
            cx.notify();
            cx.on_next_frame(window, |view, window, cx| view.animate_bars(window, cx));
        }
    }

    /// Appends the points that are due by `now` (60 per second per series since the start).
    pub fn tick(&mut self, now: Instant, cx: &mut Context<Self>) {
        let (Some(started), Some(data)) = (self.started, &self.data) else {
            return;
        };
        let due = (now.duration_since(started).as_secs_f64() * POINTS_PER_SECOND) as usize;
        let appended = self.live.borrow().appended;
        if due > appended {
            let metrics = data.metrics.clone();
            self.live.borrow_mut().append(&metrics, due - appended);
        }
        cx.notify();
    }

    /// Restarts the live clock (the scenario's first tick is time zero).
    pub fn restart_clock(&mut self) {
        self.started = Some(Instant::now());
        self.live.borrow_mut().appended = 0;
    }

    fn schedule_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |view, window, cx| {
            view.tick(Instant::now(), cx);
            view.schedule_tick(window, cx);
        });
    }

    fn plot_size(&self) -> (f32, f32) {
        let bounds = self.plot.get();
        (
            f32::from(bounds.size.width).max(1.0),
            f32::from(bounds.size.height).max(1.0),
        )
    }

    /// The pointer is at `position` (window coordinates) over the scatter plot: finds the point
    /// under it. The tooltip is drawn by the next frame.
    pub fn hover_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(data) = &self.data else { return };
        let bounds = self.plot.get();
        let (width, height) = self.plot_size();
        let local = (
            f32::from(position.x - bounds.origin.x),
            f32::from(position.y - bounds.origin.y),
        );
        let view = self.view.get();
        self.hover = nearest(
            &data.scatter.points,
            &view,
            width,
            height,
            local,
            HOVER_RADIUS,
        )
        .map(|index| Hover { index, at: local });
        cx.notify();
    }

    /// A window position as pixels inside the scatter plot.
    fn local(&self, position: Point<Pixels>) -> (f32, f32) {
        let origin = self.plot.get().origin;
        (
            f32::from(position.x - origin.x),
            f32::from(position.y - origin.y),
        )
    }

    /// Zooms around the pixel `local` by `factor`.
    pub fn zoom_at(&mut self, factor: f32, local: (f32, f32), cx: &mut Context<Self>) {
        let (width, height) = self.plot_size();
        self.view.set(
            self.view
                .get()
                .zoom(factor, local.0, local.1, width, height),
        );
        self.hover = None;
        cx.notify();
    }

    /// Shows the square of `size` data units from `(x0, y0)` (the `chart-interact` scenario).
    pub fn set_view(&mut self, x0: f32, y0: f32, size: f32, cx: &mut Context<Self>) {
        self.view.set(Viewport {
            x0,
            x1: x0 + size,
            y0,
            y1: y0 + size,
        });
        self.hover = None;
        cx.notify();
    }

    /// Shows the full range again.
    pub fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.view.set(Viewport::FULL);
        self.hover = None;
        cx.notify();
    }

    /// Moves the scatter by a drag of `(dx, dy)` pixels.
    pub fn pan_by(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        let (width, height) = self.plot_size();
        self.view.set(self.view.get().pan(dx, dy, width, height));
        self.hover = None;
        cx.notify();
    }

    /// Window position of a point of the scatter (the scenario puts the pointer there).
    pub fn point_position(&self, index: usize) -> Option<Point<Pixels>> {
        let data = self.data.as_ref()?;
        let point = data.scatter.points.get(index)?;
        let bounds = self.plot.get();
        let (width, height) = self.plot_size();
        let (x, y) = self.view.get().to_screen(point.x, point.y, width, height);
        Some(bounds.origin + gpui::point(px(x), px(y)))
    }

    fn card(&self, theme: Theme, title: &str, caption: String) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .gap(px(theme.spacing_sm))
            .p(px(theme.spacing_md))
            .rounded(px(theme.radius_md))
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(theme.font_md))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(theme.font_sm))
                            .text_color(theme.text_muted)
                            .child(caption),
                    ),
            )
    }

    fn line_chart(&self, theme: Theme) -> impl IntoElement {
        let live = self.live.clone();
        canvas(
            |bounds, _, _| bounds,
            move |bounds, _, window, _| {
                window.paint_quad(fill(bounds, theme.background));
                for step in 0..=4 {
                    let y = bounds.top() + bounds.size.height * (step as f32 / 4.0);
                    window.paint_quad(fill(
                        Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(1.0))),
                        theme.border,
                    ));
                }
                let live = live.borrow();
                let colors = series_colors(&theme);
                let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                for (series, values) in live.window.iter().enumerate() {
                    let count = values.len();
                    if count < 2 {
                        continue;
                    }
                    let step = width / (HISTORY - 1) as f32;
                    let at = |index: usize, value: f32| {
                        point(
                            bounds.left() + px(index as f32 * step),
                            bounds.top() + px(height - value / 100.0 * height),
                        )
                    };
                    let mut start = 0;
                    while start < count - 1 {
                        let end = (start + PATH_PIECE).min(count - 1);
                        let mut builder = PathBuilder::stroke(px(1.5));
                        builder.move_to(at(start, values[start]));
                        for (index, value) in
                            values.iter().enumerate().take(end + 1).skip(start + 1)
                        {
                            builder.line_to(at(index, *value));
                        }
                        if let Ok(path) = builder.build() {
                            window.paint_path(path, colors[series]);
                        }
                        start = end;
                    }
                }
            },
        )
        .size_full()
    }

    /// Growth of the bars after a (re)load, 0 to 1: fast first, slow at the end.
    fn bar_growth(&self) -> f32 {
        let progress = self.bars.borrow().1.map_or(1.0, |at| {
            (at.elapsed().as_secs_f64() * 1000.0 / BAR_MS).min(1.0)
        });
        (1.0 - (1.0 - progress).powi(3)) as f32
    }

    /// One row per category: name, bar, count.
    fn bar_chart(&self, theme: Theme) -> impl IntoElement {
        let growth = self.bar_growth();
        let bars = self.bars.borrow();
        let top = bars.0.iter().map(|bar| bar.1).max().unwrap_or(1).max(1) as f32;
        div()
            .flex()
            .flex_col()
            .gap(px(theme.spacing_xs))
            .text_size(px(theme.font_sm))
            .text_color(theme.text_muted)
            .children(bars.0.iter().map(|(name, count)| {
                let share = *count as f32 / top * growth;
                let shown = (*count as f32 * growth).round() as usize;
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing_sm))
                    .child(div().w(px(64.0)).flex_none().child(name.clone()))
                    .child(
                        div().flex_1().h(px(14.0)).child(
                            div()
                                .h_full()
                                .w(gpui::relative(share))
                                .rounded(px(3.0))
                                .bg(theme.accent),
                        ),
                    )
                    .child(div().w(px(46.0)).flex_none().child(format::count(shown)))
            }))
    }

    fn scatter_chart(&self, theme: Theme) -> impl IntoElement {
        let data = self.data.as_ref().map(|data| data.scatter.clone());
        let (view, plot) = (self.view.clone(), self.plot.clone());
        canvas(
            move |bounds, _, _| {
                plot.set(bounds);
                bounds
            },
            move |bounds, _, window, _| {
                window.paint_quad(fill(bounds, theme.background));
                let Some(scatter) = &data else { return };
                let view = view.get();
                let colors = category_colors(&theme);
                let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                // One layer for all the points: every primitive outside a layer is ordered
                // against the ones before it (a bounds-tree insert, about 5 us each, which made a
                // frame of 100,000 quads take 540 ms); inside a layer they share one order.
                window.paint_layer(bounds, |window| {
                    for point_data in &scatter.points {
                        if point_data.x < view.x0
                            || point_data.x > view.x1
                            || point_data.y < view.y0
                            || point_data.y > view.y1
                        {
                            continue;
                        }
                        let (x, y) = view.to_screen(point_data.x, point_data.y, width, height);
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.left() + px(x - 1.0), bounds.top() + px(y - 1.0)),
                                size(px(2.0), px(2.0)),
                            ),
                            colors[point_data.category as usize % colors.len()],
                        ));
                    }
                });
            },
        )
        .size_full()
    }
}

/// Eight category colors: the four series colors, then the same at 55% opacity.
fn category_colors(theme: &Theme) -> Vec<Rgba> {
    let series = series_colors(theme);
    (0..8)
        .map(|index| {
            let color = series[index % SERIES];
            let a = if index < SERIES { color.a } else { 0.55 };
            Rgba { a, ..color }
        })
        .collect()
}

impl Render for ChartsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        let root = div()
            .flex()
            .flex_col()
            .size_full()
            .gap(px(theme.spacing_md))
            .p(px(theme.spacing_lg))
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(fonts.sans.clone())
            .text_size(px(theme.font_md));
        if let Some(error) = &self.error {
            return root
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(theme.font_lg))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("The charts could not load"),
                )
                .child(div().text_color(theme.text_muted).child(error.clone()))
                .into_any_element();
        }
        if self.data.is_none() {
            return root
                .items_center()
                .justify_center()
                .text_color(theme.text_muted)
                .child("Loading charts\u{2026}")
                .into_any_element();
        }
        let colors = series_colors(&theme);
        let legend = div()
            .flex()
            .gap(px(theme.spacing_md))
            .children((0..SERIES).map(|series| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing_xs))
                    .text_size(px(theme.font_sm))
                    .text_color(theme.text_muted)
                    .child(div().size(px(8.0)).rounded_full().bg(colors[series]))
                    .child(format!("Series {}", series + 1))
            }));
        let points = self.points_len();
        let hover = self.hover.zip(self.data.as_ref());
        let tooltip = hover.map(|(hover, data)| {
            let point_data = data.scatter.points[hover.index];
            let category = data.scatter.categories[point_data.category as usize].clone();
            let (width, height) = self.plot_size();
            // Keep the box inside the plot: flip it to the left and up near the edges.
            let left = if hover.at.0 > width - 190.0 {
                hover.at.0 - 180.0
            } else {
                hover.at.0 + 12.0
            };
            let top = if hover.at.1 > height - 70.0 {
                hover.at.1 - 62.0
            } else {
                hover.at.1 + 12.0
            };
            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(170.0))
                .p(px(theme.spacing_sm))
                .rounded(px(theme.radius_md))
                .border_1()
                .border_color(theme.border)
                .bg(theme.surface_alt)
                .text_size(px(theme.font_sm))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("Point {}", point_data.id)),
                )
                .child(
                    div()
                        .text_color(theme.text_muted)
                        .child(format!("x {:.2}, y {:.2}", point_data.x, point_data.y)),
                )
                .child(div().text_color(theme.text_muted).child(category))
        });
        let reload = crate::ui::button("charts-reload", "Reload", 80.0, 40, theme)
            .on_click(cx.listener(|this, _, window, cx| this.reload_categories(window, cx)));
        let scatter = div()
            .id("scatter")
            .relative()
            .when(self.show == Show::All, |plot| plot.flex_1().min_h_0())
            .when(self.show != Show::All, |plot| plot.h(px(PLOT_HEIGHT)))
            .overflow_hidden()
            .cursor_crosshair()
            .child(self.scatter_chart(theme))
            .children(tooltip)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left)
                    && let Some(from) = this.drag_from
                {
                    let delta = event.position - from;
                    this.pan_by(f32::from(delta.x), f32::from(delta.y), cx);
                    this.drag_from = Some(event.position);
                } else {
                    this.drag_from = None;
                    this.hover_at(event.position, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, _| {
                    this.drag_from = Some(event.position)
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.drag_from = None),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                const LINE_PX: f32 = 40.0;
                let (dx, dy) = match event.delta {
                    ScrollDelta::Pixels(delta) => (f32::from(delta.x), f32::from(delta.y)),
                    ScrollDelta::Lines(delta) => (delta.x * LINE_PX, delta.y * LINE_PX),
                    ScrollDelta::Pages(delta) => (delta.x * LINE_PX, delta.y * LINE_PX),
                };
                if event.modifiers.platform {
                    this.zoom_at((dy * 0.004).exp(), this.local(event.position), cx);
                } else {
                    this.pan_by(dx, dy, cx);
                }
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.zoom_at(1.0 + event.delta, this.local(event.position), cx);
            }));
        let labels = div()
            .flex()
            .flex_col()
            .justify_between()
            .flex_none()
            .text_size(px(theme.font_sm))
            .text_color(theme.text_muted)
            .children(["100", "75", "50", "25", "0"]);
        let live_caption = format!(
            "{SERIES} series \u{b7} {} points each \u{b7} {POINTS_PER_SECOND:.0} points per second",
            format::count(HISTORY)
        );
        let top = self
            .card(theme, "Live Metrics", live_caption)
            .child(legend)
            .child(
                div()
                    .flex()
                    .gap(px(theme.spacing_sm))
                    .h(px(if self.show == Show::All {
                        190.0
                    } else {
                        PLOT_HEIGHT
                    }))
                    .child(labels)
                    .child(div().flex_1().min_w_0().child(self.line_chart(theme))),
            );
        let bars = self
            .card(theme, "Items per Category", String::new())
            .w(px(300.0))
            .flex_none()
            .child(self.bar_chart(theme))
            .child(reload);
        let reset = crate::ui::enabled_when(
            crate::ui::button("scatter-reset", "Reset View", 104.0, 41, theme),
            self.view.get() != Viewport::FULL,
        )
        .on_click(cx.listener(|this, _, _, cx| this.reset_view(cx)));
        let scatter_card = self
            .card(
                theme,
                "Scatter",
                format!(
                    "{} points \u{b7} {:.1}\u{d7}",
                    format::count(points),
                    self.view.get().zoom_factor()
                ),
            )
            .when(self.show == Show::All, |card| card.flex_1())
            .min_w_0()
            .child(scatter)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing_md))
                    .child(reset)
                    .child(
                        div()
                            .text_size(px(theme.font_sm))
                            .text_color(theme.text_muted)
                            .child("Scroll or drag to pan, pinch or Cmd-scroll to zoom."),
                    ),
            );
        match self.show {
            Show::All => root
                .child(top)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .gap(px(theme.spacing_md))
                        .child(bars)
                        .child(scatter_card),
                )
                .into_any_element(),
            Show::LiveOnly => root.child(top).into_any_element(),
            Show::ScatterOnly => root.child(scatter_card).into_any_element(),
        }
    }
}

/// Sparkline inset and line width (docs/design.md "Trend column").
const SPARK_INSET: f32 = 4.0;
const SPARK_LINE: f32 = 1.5;

/// Used by the data grid: the sparkline polyline of `values` in `bounds`, scaled to the min and
/// max of its own points and inset 4 px.
pub fn paint_sparkline(window: &mut Window, bounds: Bounds<Pixels>, values: &[f32], color: Rgba) {
    if values.len() < 2 {
        return;
    }
    let width = f32::from(bounds.size.width) - 2.0 * SPARK_INSET;
    let height = f32::from(bounds.size.height) - 2.0 * SPARK_INSET;
    let (min, max) = values
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let range = (max - min).max(f32::EPSILON);
    let step = width / (values.len() - 1) as f32;
    let mut builder = PathBuilder::stroke(px(SPARK_LINE));
    for (index, value) in values.iter().enumerate() {
        let at = point(
            bounds.left() + px(SPARK_INSET + index as f32 * step),
            bounds.top() + px(SPARK_INSET + height - (value - min) / range * height),
        );
        if index == 0 {
            builder.move_to(at);
        } else {
            builder.line_to(at);
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// Window title of the Charts window and its size.
pub const WINDOW_SIZE: (f32, f32) = (980.0, 760.0);

impl ChartsView {
    pub fn title() -> SharedString {
        "Charts".into()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn database(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "gpui-fast-bench-charts-{}-{name}.db",
            std::process::id()
        ));
        std::fs::remove_file(&path).ok();
        let mut connection = Connection::open(&path).expect("create db");
        connection
            .execute_batch(
                "CREATE TABLE metrics (series INTEGER NOT NULL, t INTEGER NOT NULL, value REAL NOT NULL, PRIMARY KEY (series, t)) WITHOUT ROWID;
                 CREATE TABLE points (id INTEGER PRIMARY KEY, x REAL NOT NULL, y REAL NOT NULL, category TEXT NOT NULL);
                 CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, category TEXT, price REAL, created_at TEXT);",
            )
            .expect("schema");
        let transaction = connection.transaction().expect("transaction");
        for series in 0..SERIES as i64 {
            for t in 0..SERIES_LEN as i64 {
                transaction
                    .execute(
                        "INSERT INTO metrics VALUES (?1, ?2, ?3)",
                        rusqlite::params![series, t, (series * 10 + t % 50) as f64],
                    )
                    .expect("insert");
            }
        }
        for id in 1..=200i64 {
            transaction
                .execute(
                    "INSERT INTO points VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![
                        id,
                        id as f64 / 2.0,
                        (id % 100) as f64,
                        if id % 2 == 0 { "a" } else { "b" }
                    ],
                )
                .expect("insert");
            transaction
                .execute(
                    "INSERT INTO items VALUES (?1, 'n', ?2, 1.0, '2024-01-01')",
                    rusqlite::params![id, if id % 4 == 0 { "tools" } else { "books" }],
                )
                .expect("insert");
        }
        transaction.commit().expect("commit");
        path
    }

    #[test]
    fn series_colors_follow_the_design_order() {
        let theme = Theme::from_dark(false);
        let colors = series_colors(&theme);
        assert_eq!(colors[1], theme.success);
        assert_eq!(colors[2], theme.warning);
        assert_eq!(colors[3], theme.danger);
    }

    #[test]
    fn the_tables_load_and_the_sparkline_follows_the_spec() {
        let path = database("load");
        let metrics = load_metrics(&path).expect("metrics");
        assert_eq!(
            metrics.series.iter().map(Vec::len).collect::<Vec<_>>(),
            [SERIES_LEN; 4]
        );
        // id 5: series 1, starting at t = 5.
        let spark = metrics.sparkline(5);
        assert_eq!(spark.len(), SPARK_POINTS);
        assert_eq!(spark[0], 15.0);
        // The start wraps at 19,968 so 32 points always exist: id 19,969 starts at t = 1.
        assert_eq!(metrics.sparkline(19_969).len(), SPARK_POINTS);
        assert_eq!(
            load_categories(&path).expect("categories"),
            [("books".to_string(), 150), ("tools".to_string(), 50)]
        );
        let scatter = load_points(&path).expect("points");
        assert_eq!((scatter.points.len(), scatter.categories.len()), (200, 2));
    }

    #[test]
    fn live_keeps_a_window_of_ten_thousand_points_and_reads_the_next_rows() {
        let path = database("live");
        let metrics = load_metrics(&path).expect("metrics");
        let mut live = Live::new(&metrics);
        assert_eq!(live.window[2].len(), HISTORY);
        assert_eq!(live.window[2].back(), Some(&metrics.series[2][HISTORY - 1]));
        live.append(&metrics, 60);
        assert_eq!((live.window[2].len(), live.appended), (HISTORY, 60));
        assert_eq!(
            live.window[2].back(),
            Some(&metrics.series[2][HISTORY + 59])
        );
        assert_eq!(live.window[2].front(), Some(&metrics.series[2][60]));
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer_and_pan_moves_the_view() {
        let view = Viewport::FULL;
        let (w, h) = (400.0, 300.0);
        let before = view.to_data(100.0, 50.0, w, h);
        let zoomed = view.zoom(2.0, 100.0, 50.0, w, h);
        let after = zoomed.to_data(100.0, 50.0, w, h);
        assert!((before.0 - after.0).abs() < 0.001 && (before.1 - after.1).abs() < 0.001);
        assert!((zoomed.x1 - zoomed.x0 - (view.x1 - view.x0) / 2.0).abs() < 0.001);
        // Dragging right by 40 px shows data further left.
        let panned = zoomed.pan(40.0, 0.0, w, h);
        assert!(panned.x0 < zoomed.x0);
        assert!((panned.x1 - panned.x0 - (zoomed.x1 - zoomed.x0)).abs() < 0.001);
        // The view stays inside the data, and zoom stops at 1x and at the maximum.
        assert_eq!(view.pan(40.0, 40.0, w, h), view, "no room to pan at 1x");
        let edge = zoomed.pan(-1e6, 1e6, w, h);
        assert_eq!((edge.x1, edge.y1), (100.0, 100.0));
        let (mut far, mut near) = (zoomed, zoomed);
        for _ in 0..20 {
            far = far.zoom(0.5, 100.0, 50.0, w, h);
            near = near.zoom(2.0, 100.0, 50.0, w, h);
        }
        assert_eq!(far, view);
        assert!((near.zoom_factor() - MAX_ZOOM).abs() < 0.1);
    }

    #[test]
    fn the_nearest_point_is_found_within_the_radius_only() {
        let points = [
            DataPoint {
                id: 1,
                x: 10.0,
                y: 10.0,
                category: 0,
            },
            DataPoint {
                id: 2,
                x: 50.0,
                y: 50.0,
                category: 0,
            },
        ];
        let view = Viewport {
            x0: 0.0,
            x1: 100.0,
            y0: 0.0,
            y1: 100.0,
        };
        let target = view.to_screen(50.0, 50.0, 200.0, 200.0);
        assert_eq!(
            nearest(
                &points,
                &view,
                200.0,
                200.0,
                (target.0 + 3.0, target.1 - 2.0),
                8.0
            ),
            Some(1)
        );
        assert_eq!(
            nearest(
                &points,
                &view,
                200.0,
                200.0,
                (target.0 + 30.0, target.1),
                8.0
            ),
            None
        );
    }

    #[gpui::test]
    fn the_window_loads_draws_and_streams(cx: &mut gpui::TestAppContext) {
        let path = database("window");
        cx.update(|cx| {
            cx.set_global(crate::fonts::Fonts::system());
            cx.set_global(crate::actions::UiState::default());
        });
        let window =
            crate::tests::open_window_in(cx, gpui::WindowOptions::default(), move |window, cx| {
                cx.new(|cx| {
                    let mut view = ChartsView::new(Some(path), false);
                    view.load(window, cx);
                    view
                })
            });
        let visual = gpui::VisualTestContext::from_window(window.into(), cx).into_mut();
        visual.run_until_parked();
        // Draw once so the scatter knows its size, then tick the live chart and hover a point.
        visual.update(|window, cx| window.draw(cx).clear(cx));
        window
            .update(visual, |view, _, cx| {
                view.restart_clock();
                view.tick(Instant::now() + std::time::Duration::from_secs(1), cx);
                let target = view.point_position(10).expect("a position");
                view.hover_at(target, cx);
            })
            .expect("update");
        let (loaded, appended, window_len, tooltip) = window
            .read_with(visual, |view, _| {
                (
                    view.points_len(),
                    view.appended(),
                    view.live_len(),
                    view.tooltip_id(),
                )
            })
            .expect("read");
        assert_eq!(loaded, 200);
        assert!((59..=61).contains(&appended), "appended {appended}");
        assert_eq!(window_len, HISTORY);
        assert!(
            tooltip.is_some(),
            "the tooltip finds a point under the pointer"
        );
    }
}
