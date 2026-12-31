//! Charts: the data and the state behind the Charts window and the sparkline column. All data
//! comes from the seed database: `metrics` (4 series of 20,000 points) for the live line chart
//! and the sparklines, `items` (counts per category) for the bar chart and `points` (100,000
//! rows) for the scatter plot. "Live" data is the next rows of `metrics`, read from SQLite by a
//! thread at 60 rows per second per series. Drawing is in `charts_ui.rs`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use cpui::{Color, Rect, Waker};
use rusqlite::{Connection, OpenFlags};

pub const SERIES: usize = 4;
/// Points per series shown by the live chart: the history it starts with, and the window size.
pub const HISTORY: usize = 10_000;
/// New points per second per series.
pub const POINTS_PER_S: f64 = 60.0;
/// Points in one sparkline, and the number of start positions (`t = id % 19968`).
pub const SPARK_POINTS: usize = 32;
const SPARK_STARTS: usize = 19_968;
pub const CATEGORIES: usize = 8;
/// Both axes of the scatter plot run from 0 to 100 in the seed data.
pub const DOMAIN: f32 = 100.0;
/// The most the scatter plot zooms in: a view this many times narrower than the domain.
pub const MAX_ZOOM: f32 = 64.0;

/// Every point of the four `metrics` series, for the sparklines.
pub struct MetricsData {
    pub series: [Vec<f32>; SERIES],
}

impl MetricsData {
    /// The 32 points of series `id % 4` from `t = id % 19968`.
    pub fn spark(&self, id: i64) -> Option<&[f32]> {
        let id = usize::try_from(id).ok()?;
        let start = id % SPARK_STARTS;
        self.series[id % SERIES].get(start..start + SPARK_POINTS)
    }
}

/// The scatter plot's points as parallel arrays.
pub struct ScatterData {
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
    /// Index into `names` for each point.
    pub cats: Vec<u8>,
    pub names: Vec<String>,
}

/// The part of the scatter plot's data space that is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
}

impl View {
    pub const FULL: View = View {
        x0: 0.0,
        x1: DOMAIN,
        y0: 0.0,
        y1: DOMAIN,
    };

    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    /// Moves the view by `dx`, `dy` in data units, staying inside the domain.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let (w, h) = (self.width(), self.height());
        self.x0 = (self.x0 + dx).clamp(0.0, DOMAIN - w);
        self.y0 = (self.y0 + dy).clamp(0.0, DOMAIN - h);
        self.x1 = self.x0 + w;
        self.y1 = self.y0 + h;
    }

    /// Scales the view by `factor` (below 1 zooms in) around the data point `about`, which keeps
    /// its place on screen. The size stays between the whole domain and `1 / MAX_ZOOM` of it.
    pub fn zoom(&mut self, factor: f32, about: (f32, f32)) {
        let size = (self.width() * factor).clamp(DOMAIN / MAX_ZOOM, DOMAIN);
        let factor = size / self.width();
        let fx = (about.0 - self.x0) / self.width();
        let fy = (about.1 - self.y0) / self.height();
        let (w, h) = (size, self.height() * factor);
        self.x0 = (about.0 - fx * w).clamp(0.0, DOMAIN - w);
        self.y0 = (about.1 - fy * h).clamp(0.0, DOMAIN - h);
        self.x1 = self.x0 + w;
        self.y1 = self.y0 + h;
    }

    /// The window position of data point `(x, y)` in `plot` (y grows upwards in the data).
    pub fn to_screen(self, plot: Rect, x: f32, y: f32) -> (f32, f32) {
        (
            plot.x + (x - self.x0) / self.width() * plot.w,
            plot.y + plot.h - (y - self.y0) / self.height() * plot.h,
        )
    }

    /// The data point under window position `(sx, sy)`.
    pub fn to_data(self, plot: Rect, sx: f32, sy: f32) -> (f32, f32) {
        (
            self.x0 + (sx - plot.x) / plot.w * self.width(),
            self.y0 + (plot.y + plot.h - sy) / plot.h * self.height(),
        )
    }
}

/// Colors the charts draw with, taken from the theme on each pass.
#[derive(Clone, Copy)]
pub struct Palette {
    pub series: [Color; SERIES],
    pub categories: [Color; CATEGORIES],
    pub muted: Color,
    pub grid: Color,
    pub surface: Color,
}

impl Palette {
    pub fn of(theme: &cpui::Theme) -> Palette {
        let series = [theme.accent, theme.success, theme.warning, theme.danger];
        let mut categories = [theme.accent; CATEGORIES];
        for (n, color) in categories.iter_mut().enumerate() {
            let base = series[n % SERIES];
            *color = if n < SERIES { base } else { base.alpha(0.55) };
        }
        Palette {
            series,
            categories,
            muted: theme.muted_foreground,
            grid: theme.border,
            surface: theme.surface,
        }
    }
}

enum Msg {
    Metrics(Arc<MetricsData>),
    Bars(Vec<(String, u32)>),
    Scatter(ScatterData),
    History([Vec<f32>; SERIES]),
    Tick([f32; SERIES]),
    Failed(String),
}

/// A hover probe of `chart-interact`: when the pointer was placed, and when a frame showed the
/// tooltip.
#[derive(Debug)]
pub struct HoverProbe {
    pub at: Instant,
    pub visible: Option<Instant>,
}

pub struct ChartsState {
    db: Option<PathBuf>,
    waker: Option<Waker>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// All metrics, loaded when the grid first needs a sparkline.
    pub metrics: Option<Arc<MetricsData>>,
    metrics_requested: bool,
    /// The newest `HISTORY` points of each series, oldest first.
    pub live: [VecDeque<f32>; SERIES],
    /// Points appended since the history arrived (per series).
    pub appended: usize,
    pub history_at: Option<Instant>,
    pub bars: Vec<(String, u32)>,
    /// When the bars last (re)loaded: they grow from zero over `BAR_SECONDS`.
    pub bars_at: Option<Instant>,
    pub scatter: Option<Arc<ScatterData>>,
    pub view: View,
    pub palette: Option<Palette>,
    /// The window rectangles of the line chart, bar chart and scatter plot at their last paint.
    pub rects: [Option<Rect>; 3],
    /// The scatter point under the pointer, as of the latest pass.
    pub hover: Option<usize>,
    pub pointer: Option<(f32, f32)>,
    /// A pointer position that replaces the real one (the `chart-interact` scenario).
    pub pointer_override: Option<(f32, f32)>,
    pub probe: Option<HoverProbe>,
    pub dragging: Option<(f32, f32)>,
    pub error: Option<String>,
    /// The chart a scenario shows alone instead of the page of the main window.
    pub scene: Option<Scene>,
    pub reduce_motion: bool,
    /// Draw the live lines with one segment pair per pixel column instead of one per point.
    pub decimate: bool,
    /// Presented frames that drew a part of the charts (the scenario waits for the first).
    pub drawn_frames: u64,
    drawn: bool,
    started: Instant,
    seen: Arc<AtomicU64>,
    feed: Option<Arc<AtomicBool>>,
    /// Scratch buffers reused every frame.
    pub scratch: Vec<cpui::Stroke>,
}

/// The chart `chart-stream` or `chart-interact` measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Live,
    Scatter,
}

pub const BAR_SECONDS: f32 = 0.6;

impl ChartsState {
    pub fn new(db: Option<PathBuf>, decimate: bool) -> ChartsState {
        let (tx, rx) = channel();
        ChartsState {
            db,
            waker: None,
            tx,
            rx,
            metrics: None,
            metrics_requested: false,
            live: Default::default(),
            appended: 0,
            history_at: None,
            bars: Vec::new(),
            bars_at: None,
            scatter: None,
            view: View::FULL,
            palette: None,
            rects: [None; 3],
            hover: None,
            pointer: None,
            pointer_override: None,
            probe: None,
            dragging: None,
            error: None,
            scene: None,
            reduce_motion: false,
            decimate,
            drawn_frames: 0,
            drawn: false,
            started: Instant::now(),
            seen: Arc::new(AtomicU64::new(0)),
            feed: None,
            scratch: Vec::new(),
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker.get_or_insert(waker);
    }

    fn spawn(&self, name: &str, job: impl FnOnce(Connection, &Sender<Msg>) + Send + 'static) {
        let (Some(path), Some(waker)) = (self.db.clone(), self.waker.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let _ = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                match open(&path) {
                    Ok(connection) => job(connection, &tx),
                    Err(error) => {
                        let _ = tx.send(Msg::Failed(error));
                    }
                }
                waker.wake();
            });
    }

    /// Another database was chosen: the next pass reads everything from it.
    pub fn set_db(&mut self, path: PathBuf) {
        if let Some(stop) = self.feed.take() {
            stop.store(true, Ordering::Relaxed);
        }
        // A new channel, so late answers from the old file are dropped.
        (self.tx, self.rx) = channel();
        self.db = Some(path);
        self.metrics = None;
        self.metrics_requested = false;
        self.live = Default::default();
        self.bars = Vec::new();
        self.bars_at = None;
        self.scatter = None;
        self.hover = None;
        self.error = None;
    }

    /// Loads every metric for the sparklines, once.
    pub fn ensure_metrics(&mut self) {
        if self.metrics_requested {
            return;
        }
        self.metrics_requested = true;
        self.spawn("charts-metrics", move |db, tx| match load_metrics(&db) {
            Ok(data) => {
                let _ = tx.send(Msg::Metrics(Arc::new(data)));
            }
            Err(error) => {
                let _ = tx.send(Msg::Failed(error.to_string()));
            }
        });
    }

    /// Starts what the Charts window shows: the bar counts, the scatter points and the live feed.
    /// The feed stops by itself when no pass has drawn the charts for two seconds.
    pub fn ensure_window_data(&mut self) {
        if self.bars_at.is_none() && self.bars.is_empty() {
            self.reload_bars();
        }
        if self.scatter.is_none() && self.db.is_some() {
            self.spawn("charts-points", |db, tx| match load_points(&db) {
                Ok(data) => {
                    let _ = tx.send(Msg::Scatter(data));
                }
                Err(error) => {
                    let _ = tx.send(Msg::Failed(error.to_string()));
                }
            });
        }
        let running = self
            .feed
            .as_ref()
            .is_some_and(|stop| !stop.load(Ordering::Relaxed));
        if !running {
            self.start_feed();
        }
    }

    /// Reads the category counts again; the bars grow from zero when they arrive.
    pub fn reload_bars(&mut self) {
        self.spawn("charts-bars", |db, tx| match load_bars(&db) {
            Ok(bars) => {
                let _ = tx.send(Msg::Bars(bars));
            }
            Err(error) => {
                let _ = tx.send(Msg::Failed(error.to_string()));
            }
        });
    }

    fn start_feed(&mut self) {
        let (Some(path), Some(waker)) = (self.db.clone(), self.waker.clone()) else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.feed = Some(Arc::clone(&stop));
        self.live = Default::default();
        self.appended = 0;
        self.history_at = None;
        self.touch();
        let (tx, seen, started) = (self.tx.clone(), Arc::clone(&self.seen), self.started);
        let _ = std::thread::Builder::new()
            .name("charts-feed".into())
            .spawn(move || {
                feed(&path, &tx, &waker, &stop, &seen, started);
                stop.store(true, Ordering::Relaxed);
            });
    }

    /// Tells the feed thread that the charts were drawn just now.
    pub fn touch(&self) {
        self.seen
            .store(self.started.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    /// Applies what the threads sent since the last call.
    pub fn drain(&mut self) {
        let messages: Vec<Msg> = self.rx.try_iter().collect();
        for message in messages {
            match message {
                Msg::Metrics(data) => self.metrics = Some(data),
                Msg::Bars(bars) => {
                    self.bars = bars;
                    self.bars_at = Some(Instant::now());
                }
                Msg::Scatter(data) => self.scatter = Some(Arc::new(data)),
                Msg::History(history) => {
                    for (live, points) in self.live.iter_mut().zip(history) {
                        *live = points.into();
                    }
                    self.history_at = Some(Instant::now());
                }
                Msg::Tick(values) => {
                    for (live, value) in self.live.iter_mut().zip(values) {
                        if live.len() >= HISTORY {
                            live.pop_front();
                        }
                        live.push_back(value);
                    }
                    self.appended += 1;
                }
                Msg::Failed(error) => self.error = Some(error),
            }
        }
    }

    /// 0 to 1: how far the bars have grown since they loaded (an ease-out curve).
    pub fn bar_growth(&self) -> f32 {
        let Some(at) = self.bars_at else { return 0.0 };
        if self.reduce_motion {
            return 1.0;
        }
        let t = (at.elapsed().as_secs_f32() / BAR_SECONDS).min(1.0);
        1.0 - (1.0 - t).powi(3)
    }

    pub fn growing(&self) -> bool {
        self.bars_at
            .is_some_and(|at| at.elapsed().as_secs_f32() < BAR_SECONDS)
    }

    pub fn note_drawn(&mut self) {
        self.drawn = true;
    }

    /// Called when a frame is presented.
    pub fn mark_visible(&mut self, _now: Instant) {
        if std::mem::take(&mut self.drawn) {
            self.drawn_frames += 1;
        }
    }

    pub fn live_ready(&self) -> bool {
        self.live.iter().all(|series| series.len() >= HISTORY)
    }

    /// Index of the point nearest to window position `at`, within `radius` px.
    pub fn nearest(&self, plot: Rect, at: (f32, f32), radius: f32) -> Option<usize> {
        let data = self.scatter.as_ref()?;
        nearest_point(data, &self.view, plot, at, radius)
    }
}

/// The scatter point nearest to `at` in window pixels, within `radius`.
pub fn nearest_point(
    data: &ScatterData,
    view: &View,
    plot: Rect,
    at: (f32, f32),
    radius: f32,
) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    let limit = radius * radius;
    for (i, (&x, &y)) in data.xs.iter().zip(&data.ys).enumerate() {
        let (sx, sy) = view.to_screen(plot, x, y);
        let d = (sx - at.0).powi(2) + (sy - at.1).powi(2);
        if d <= limit && best.is_none_or(|(b, _)| d < b) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

fn open(path: &std::path::Path) -> Result<Connection, String> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn load_metrics(db: &Connection) -> rusqlite::Result<MetricsData> {
    let mut data = MetricsData {
        series: Default::default(),
    };
    let mut statement = db.prepare("SELECT series, value FROM metrics ORDER BY series, t")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let series: usize = row.get::<_, i64>(0)? as usize;
        if let Some(points) = data.series.get_mut(series) {
            points.push(row.get::<_, f64>(1)? as f32);
        }
    }
    Ok(data)
}

fn load_bars(db: &Connection) -> rusqlite::Result<Vec<(String, u32)>> {
    let mut statement =
        db.prepare("SELECT category, count(*) FROM items GROUP BY category ORDER BY category")?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?))
    })?;
    rows.collect()
}

fn load_points(db: &Connection) -> rusqlite::Result<ScatterData> {
    let mut data = ScatterData {
        xs: Vec::with_capacity(100_000),
        ys: Vec::with_capacity(100_000),
        cats: Vec::with_capacity(100_000),
        names: Vec::new(),
    };
    let mut statement = db.prepare("SELECT x, y, category FROM points ORDER BY id")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(2)?;
        let cat = match data.names.iter().position(|n| *n == name) {
            Some(cat) => cat,
            None => {
                data.names.push(name);
                data.names.len() - 1
            }
        };
        data.xs.push(row.get::<_, f64>(0)? as f32);
        data.ys.push(row.get::<_, f64>(1)? as f32);
        data.cats.push(cat.min(CATEGORIES - 1) as u8);
    }
    Ok(data)
}

/// The feed thread: the first `HISTORY` rows of each series at once, then the following rows,
/// one `t` (four values) every 1/60 s on a fixed schedule, read from SQLite.
fn feed(
    path: &std::path::Path,
    tx: &Sender<Msg>,
    waker: &Waker,
    stop: &AtomicBool,
    seen: &AtomicU64,
    started: Instant,
) {
    let fail = |message: String| {
        let _ = tx.send(Msg::Failed(message));
        waker.wake();
    };
    let db = match open(path) {
        Ok(db) => db,
        Err(error) => return fail(error),
    };
    let history = (|| -> rusqlite::Result<[Vec<f32>; SERIES]> {
        let mut history: [Vec<f32>; SERIES] = Default::default();
        let mut statement =
            db.prepare("SELECT series, value FROM metrics WHERE t < ?1 ORDER BY series, t")?;
        let mut rows = statement.query([HISTORY as i64])?;
        while let Some(row) = rows.next()? {
            if let Some(points) = history.get_mut(row.get::<_, i64>(0)? as usize) {
                points.push(row.get::<_, f64>(1)? as f32);
            }
        }
        Ok(history)
    })();
    match history {
        Ok(history) => {
            let _ = tx.send(Msg::History(history));
            waker.wake();
        }
        Err(error) => return fail(error.to_string()),
    }
    let Ok(mut next) = db.prepare("SELECT series, value FROM metrics WHERE t = ?1") else {
        return fail("cannot prepare the live query".into());
    };
    let start = Instant::now();
    let mut t = HISTORY as i64;
    let mut count = 0u64;
    while !stop.load(Ordering::Relaxed) {
        // Nobody has drawn the charts for two seconds: the window is closed or hidden.
        let idle =
            (started.elapsed().as_millis() as u64).saturating_sub(seen.load(Ordering::Relaxed));
        if idle > 2_000 {
            break;
        }
        let due = start + Duration::from_secs_f64(count as f64 / POINTS_PER_S);
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        let mut values = [0.0f32; SERIES];
        let read = next.query_map([t], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
        });
        match read {
            Ok(rows) => {
                for (series, value) in rows.flatten() {
                    if let Some(slot) = values.get_mut(series as usize) {
                        *slot = value as f32;
                    }
                }
            }
            Err(error) => return fail(error.to_string()),
        }
        let _ = tx.send(Msg::Tick(values));
        waker.wake();
        count += 1;
        t = if t + 1 >= 20_000 {
            HISTORY as i64
        } else {
            t + 1
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparklines_start_at_id_mod_19968_in_series_id_mod_4() {
        let data = MetricsData {
            series: std::array::from_fn(|s| {
                (0..20_000).map(|t| (s * 100_000 + t) as f32).collect()
            }),
        };
        let spark = data.spark(5).unwrap();
        assert_eq!(spark.len(), 32);
        assert_eq!(spark[0], 100_005.0, "series 1, t = 5");
        // The last start position still has 32 points.
        let last = data.spark(19_967).unwrap();
        assert_eq!(last[0], (3 * 100_000 + 19_967) as f32);
        // 19968 wraps to t = 0.
        assert_eq!(data.spark(19_968).unwrap()[0], 0.0);
        assert!(data.spark(-1).is_none());
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer_and_stays_in_the_domain() {
        let mut view = View::FULL;
        view.zoom(0.5, (25.0, 75.0));
        assert!((view.width() - 50.0).abs() < 1e-4);
        // The point (25, 75) is still a quarter from the left and a quarter from the top.
        assert!(((25.0 - view.x0) / view.width() - 0.25).abs() < 1e-4);
        assert!(((75.0 - view.y0) / view.height() - 0.75).abs() < 1e-4);
        for _ in 0..20 {
            view.zoom(0.5, (0.0, 0.0));
        }
        assert!(
            (view.width() - DOMAIN / MAX_ZOOM).abs() < 1e-3,
            "zoom stops"
        );
        view.pan(1e6, -1e6);
        assert_eq!((view.x1, view.y0), (DOMAIN, 0.0));
        for _ in 0..20 {
            view.zoom(2.0, (50.0, 50.0));
        }
        assert_eq!(view, View::FULL, "zoom out stops at the whole domain");
    }

    #[test]
    fn screen_and_data_positions_round_trip() {
        let plot = Rect::new(40.0, 10.0, 400.0, 200.0);
        let view = View {
            x0: 10.0,
            x1: 60.0,
            y0: 20.0,
            y1: 70.0,
        };
        let (sx, sy) = view.to_screen(plot, 35.0, 45.0);
        assert_eq!((sx, sy), (240.0, 110.0));
        let (x, y) = view.to_data(plot, sx, sy);
        assert!((x - 35.0).abs() < 1e-4 && (y - 45.0).abs() < 1e-4);
    }

    #[test]
    fn the_nearest_point_is_found_within_the_radius_only() {
        let data = ScatterData {
            xs: vec![10.0, 50.0, 90.0],
            ys: vec![10.0, 50.0, 90.0],
            cats: vec![0, 1, 2],
            names: vec!["a".into(), "b".into(), "c".into()],
        };
        let plot = Rect::new(0.0, 0.0, 100.0, 100.0);
        let view = View::FULL;
        let (sx, sy) = view.to_screen(plot, 50.0, 50.0);
        assert_eq!(
            nearest_point(&data, &view, plot, (sx + 2.0, sy - 2.0), 8.0),
            Some(1)
        );
        assert_eq!(
            nearest_point(&data, &view, plot, (sx + 20.0, sy), 8.0),
            None
        );
    }

    fn seeded_db() -> Option<PathBuf> {
        crate::editor::find_fixture(None, "", "seed.db").map(|dir| dir.join("seed.db"))
    }

    #[test]
    fn the_loaders_read_the_seed_tables_when_present() {
        let Some(path) = seeded_db().filter(|p| p.is_file()) else {
            return;
        };
        let db = open(&path).unwrap();
        let metrics = load_metrics(&db).unwrap();
        assert!(metrics.series.iter().all(|s| s.len() == 20_000));
        let bars = load_bars(&db).unwrap();
        assert_eq!(bars.len(), CATEGORIES);
        let points = load_points(&db).unwrap();
        assert_eq!(points.xs.len(), 100_000);
        assert_eq!(points.names.len(), CATEGORIES);
    }
}
