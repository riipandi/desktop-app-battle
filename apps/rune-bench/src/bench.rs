//! Measurement helpers and the scenario state machines.
//!
//! Definitions (documented in docs/research/rune.md, "Bench app implementation"):
//!
//! * frame time: interval between the `presented_at()` timestamps of two consecutive presented
//!   frames of the main window (`App::on_frame_presented`) inside a recorded window;
//! * dropped frame: interval greater than 2x the display refresh interval (refresh rate from
//!   `FrameEncoded::refresh_hz`, 60 Hz when the platform does not report one);
//! * percentiles: nearest rank.
//!
//! Rune draws only when something changes, so every scenario except `idle` keeps the window
//! drawing with a per-frame heartbeat (`Tx::wake_after(Duration::ZERO)` plus a visible tick
//! counter). `idle` requests no frames at all.

use std::cell::{Cell, RefCell};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rune::{FrameEncoded, FrameOutcome, FramePresented, Key, KeyEvent, Mods, Tx};
use serde_json::{Map, Value, json};

use crate::app::{MAX_CHILDREN, ROW_H, State};
use crate::update;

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
    pub fn parse(name: &str) -> Option<Scenario> {
        Some(match name {
            "idle" => Scenario::Idle,
            "scroll" => Scenario::Scroll,
            "multiwindow" => Scenario::Multiwindow,
            "db-load" => Scenario::DbLoad,
            "db-search" => Scenario::DbSearch,
            "db-write" => Scenario::DbWrite,
            "http-load" => Scenario::HttpLoad,
            "http-concurrent" => Scenario::HttpConcurrent,
            "http-slow" => Scenario::HttpSlow,
            "update-check" => Scenario::UpdateCheck,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Scenario::Idle => "idle",
            Scenario::Scroll => "scroll",
            Scenario::Multiwindow => "multiwindow",
            Scenario::DbLoad => "db-load",
            Scenario::DbSearch => "db-search",
            Scenario::DbWrite => "db-write",
            Scenario::HttpLoad => "http-load",
            Scenario::HttpConcurrent => "http-concurrent",
            Scenario::HttpSlow => "http-slow",
            Scenario::UpdateCheck => "update-check",
        }
    }
}

// ---- frame recorder ---------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    active: bool,
    started: Option<Instant>,
    last_presented: Option<Instant>,
    intervals_ms: Vec<f64>,
    drawn: u64,
    refresh_hz: Option<f64>,
}

/// "Rows landed, tell me when they are on screen" bookkeeping.
#[derive(Default)]
struct Mark {
    landed: bool,
    seq: Option<u64>,
    encoded_at: Option<Instant>,
    visible_at: Option<Instant>,
}

thread_local! {
    static REC: RefCell<Recorder> = RefCell::new(Recorder::default());
    static MARK: RefCell<Mark> = RefCell::new(Mark::default());
    static ENCODED: Cell<u64> = const { Cell::new(0) };
}

static CHILD_READY: AtomicUsize = AtomicUsize::new(0);
static CHILD_READY_AT: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

pub fn child_ready() {
    CHILD_READY_AT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Instant::now());
    CHILD_READY.fetch_add(1, Ordering::SeqCst);
}

fn rec_start() {
    REC.with(|r| {
        let mut r = r.borrow_mut();
        let refresh = r.refresh_hz;
        *r = Recorder {
            active: true,
            started: Some(Instant::now()),
            refresh_hz: refresh,
            ..Recorder::default()
        };
    });
}

/// Called from `App::on_frame_encoded`.
pub fn on_encoded(f: &FrameEncoded) {
    ENCODED.with(|c| c.set(c.get() + 1));
    REC.with(|r| {
        let mut r = r.borrow_mut();
        if let Some(hz) = f.refresh_hz() {
            r.refresh_hz = Some(hz);
        }
        if r.active && f.outcome() == FrameOutcome::Drawn {
            r.drawn += 1;
        }
    });
    if f.outcome() == FrameOutcome::Drawn {
        MARK.with(|m| {
            let mut m = m.borrow_mut();
            if m.landed {
                m.landed = false;
                m.seq = Some(f.seq());
                m.encoded_at = Some(f.at());
            }
        });
    }
}

/// Called from `App::on_frame_presented`. True when the frame that shows the marked rows reached
/// the screen (an event-driven scenario needs a poll then, because nothing else would run one).
pub fn on_presented(p: &FramePresented) -> bool {
    let at = p.presented_at();
    REC.with(|r| {
        let mut r = r.borrow_mut();
        if let (true, Some(at)) = (r.active, at) {
            if let Some(last) = r.last_presented {
                r.intervals_ms
                    .push(at.saturating_duration_since(last).as_secs_f64() * 1000.0);
            }
            r.last_presented = Some(at);
        }
    });
    MARK.with(|m| {
        let mut m = m.borrow_mut();
        if m.seq == Some(p.seq()) && m.visible_at.is_none() {
            m.visible_at = at.or(m.encoded_at);
            return true;
        }
        false
    })
}

/// The state that fills the list just changed; the next drawn frame shows it.
pub fn mark_rows_landed() {
    MARK.with(|m| {
        let mut m = m.borrow_mut();
        if m.visible_at.is_none() && m.seq.is_none() {
            m.landed = true;
        }
    });
}

fn reset_mark() {
    MARK.with(|m| *m.borrow_mut() = Mark::default());
}

fn take_visible() -> Option<Instant> {
    MARK.with(|m| {
        let mut m = m.borrow_mut();
        let at = m.visible_at;
        if at.is_some() {
            *m = Mark::default();
        }
        at
    })
}

pub fn percentile(values: &[f64], percent: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((percent / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Stops the recorder and returns its statistics as JSON fields.
fn rec_stop() -> Map<String, Value> {
    REC.with(|r| {
        let mut r = r.borrow_mut();
        r.active = false;
        let refresh_reported = r.refresh_hz.is_some();
        let hz = r.refresh_hz.filter(|h| *h > 1.0).unwrap_or(60.0);
        let threshold = 2.0 * 1000.0 / hz;
        let iv = &r.intervals_ms;
        let mean = if iv.is_empty() {
            0.0
        } else {
            iv.iter().sum::<f64>() / iv.len() as f64
        };
        let dropped = iv.iter().filter(|x| **x > threshold).count();
        let window_ms = r
            .started
            .map_or(0.0, |s| s.elapsed().as_secs_f64() * 1000.0);
        let mut m = Map::new();
        m.insert(
            "frames".into(),
            json!(iv.len() + usize::from(!iv.is_empty())),
        );
        m.insert("frames_drawn".into(), json!(r.drawn));
        m.insert("frame_window_ms".into(), json!(round2(window_ms)));
        m.insert("frame_ms_mean".into(), json!(round2(mean)));
        m.insert("frame_ms_p50".into(), json!(round2(percentile(iv, 50.0))));
        m.insert("frame_ms_p95".into(), json!(round2(percentile(iv, 95.0))));
        m.insert("frame_ms_p99".into(), json!(round2(percentile(iv, 99.0))));
        m.insert(
            "frame_ms_max".into(),
            json!(round2(iv.iter().copied().fold(0.0, f64::max))),
        );
        m.insert("dropped_frames".into(), json!(dropped));
        m.insert("dropped_threshold_ms".into(), json!(round2(threshold)));
        m.insert("refresh_hz".into(), json!(hz));
        m.insert("refresh_hz_reported".into(), json!(refresh_reported));
        m
    })
}

/// Resident set size of this process right now, from `ps -o rss=` (KiB * 1024).
pub fn rss_bytes() -> Option<u64> {
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    let kib: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    Some(kib * 1024)
}

/// User + system CPU seconds used by this process so far.
pub fn cpu_seconds() -> f64 {
    // SAFETY: getrusage only writes into the zeroed struct we pass.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut usage) != 0 {
            return 0.0;
        }
        usage
    };
    let secs = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1_000_000.0;
    secs(usage.ru_utime) + secs(usage.ru_stime)
}

fn ms(d: Duration) -> f64 {
    round2(d.as_secs_f64() * 1000.0)
}

// ---- scenario state ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Scenario work is running and is being recorded.
    Running,
    /// db-search: loading the table before typing starts.
    Loading,
    /// db-search: waiting for the search field to take focus.
    Focusing,
    /// db-search: waiting for the result of the last key.
    Typing,
    /// db-search: pause between keys. multiwindow: settle after the last child.
    Pause,
}

pub struct Run {
    scenario: Scenario,
    phase: Phase,
    started: Instant,
    duration: Duration,
    cpu_start: f64,
    rss_before: Option<u64>,
    first_visible: Option<Instant>,
    pause_until: Option<Instant>,
    // db-search
    typed: usize,
    sent_at: Option<Instant>,
    latencies_ms: Vec<f64>,
    done_ms: Vec<f64>,
    search_started: Option<Instant>,
    // results set by async work (app.rs)
    pub load_finished: Option<Instant>,
    pub load_db_ms: Option<f64>,
    pub write_ms: Option<f64>,
    pub write_total: Option<u64>,
    pub write_finished: Option<Instant>,
    pub http_ms: Option<f64>,
    pub http_rows: Option<usize>,
    pub http_finished: Option<Instant>,
    pub many: Option<(usize, usize)>,
    pub update: Option<update::Outcome>,
    pub update_finished: Option<Instant>,
    pub error: Option<String>,
}

const QUERY: &str = "alpha-00";
const PAUSE: Duration = Duration::from_millis(120);
const FOCUS_SETTLE: Duration = Duration::from_millis(300);
const MULTI_SETTLE: Duration = Duration::from_millis(1500);
const SCENARIO_TIMEOUT: Duration = Duration::from_secs(90);

impl Run {
    fn new(scenario: Scenario, duration: Duration) -> Run {
        Run {
            scenario,
            phase: Phase::Running,
            started: Instant::now(),
            duration,
            cpu_start: cpu_seconds(),
            rss_before: rss_bytes(),
            first_visible: None,
            pause_until: None,
            typed: 0,
            sent_at: None,
            latencies_ms: Vec::new(),
            done_ms: Vec::new(),
            search_started: None,
            load_finished: None,
            load_db_ms: None,
            write_ms: None,
            write_total: None,
            write_finished: None,
            http_ms: None,
            http_rows: None,
            http_finished: None,
            many: None,
            update: None,
            update_finished: None,
            error: None,
        }
    }
}

/// Starts the scenario once the first frame is up (called from the `on_ready` hook, on the UI
/// thread, through `AppHandle::update`).
pub fn begin(s: &mut State, tx: &mut Tx, scenario: Scenario) {
    let duration = Duration::from_secs_f64(s.cfg.duration_s.max(0.1));
    // The run exists before the work starts, so the async results can find it.
    s.bench = Some(Run::new(scenario, duration));
    reset_mark();
    match scenario {
        Scenario::Idle => {
            rec_start();
            tx.wake_after(duration);
        }
        Scenario::Scroll => rec_start(),
        Scenario::Multiwindow => {
            rec_start();
            for _ in 0..MAX_CHILDREN {
                s.open_child(tx);
            }
        }
        Scenario::DbLoad => {
            rec_start();
            s.start_load();
        }
        Scenario::DbSearch => {
            if let Some(run) = s.bench.as_mut() {
                run.phase = Phase::Loading;
            }
            s.start_load();
        }
        Scenario::DbWrite => {
            rec_start();
            s.start_insert();
        }
        Scenario::HttpLoad => {
            rec_start();
            s.start_fetch(None);
        }
        Scenario::HttpConcurrent => {
            rec_start();
            s.start_fetch_many();
        }
        Scenario::HttpSlow => {
            rec_start();
            s.start_fetch(Some(2000));
        }
        Scenario::UpdateCheck => {
            rec_start();
            s.start_update_check();
        }
    }
    tx.wake_after(Duration::ZERO);
}

/// Per-frame scenario driver, called from `poll`. True when state the view reads changed.
pub fn step(s: &mut State, tx: &mut Tx) -> bool {
    let Some(mut run) = s.bench.take() else {
        return false;
    };
    if run_step(s, tx, &mut run) {
        return true;
    }
    // db-search is event driven: a heartbeat keeps a frame in flight behind the one that shows
    // the answer, which adds about one refresh interval to every keystroke (KI-004).
    let event_driven = run.scenario == Scenario::DbSearch;
    if run.scenario != Scenario::Idle && !event_driven {
        // Keep drawing: one frame per display refresh, with a visible tick.
        s.beat += 1;
        tx.wake_after(Duration::ZERO);
    }
    s.bench = Some(run);
    !event_driven
}

fn emit(scenario: Scenario, mut fields: Map<String, Value>, tx: &mut Tx) {
    fields.insert("scenario".into(), json!(scenario.name()));
    fields.insert("key".into(), json!("rune"));
    println!("{}", Value::Object(fields));
    use std::io::Write;
    let _ = std::io::stdout().flush();
    tx.quit();
}

fn fail(run: &Run, message: &str) -> ! {
    println!(
        "{}",
        json!({"scenario": run.scenario.name(), "key": "rune", "error": message})
    );
    use std::io::Write;
    let _ = std::io::stdout().flush();
    std::process::exit(1);
}

fn run_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if run.started.elapsed() > SCENARIO_TIMEOUT + run.duration {
        fail(run, "scenario timed out");
    }
    if let Some(e) = run.error.clone() {
        fail(run, &e);
    }
    if run.first_visible.is_none() {
        run.first_visible = take_visible();
    }
    match run.scenario {
        Scenario::Idle => {
            if run.started.elapsed() < run.duration {
                tx.wake_after(run.duration.saturating_sub(run.started.elapsed()));
                return false;
            }
            let wall = run.started.elapsed().as_secs_f64();
            let cpu = cpu_seconds() - run.cpu_start;
            let mut f = rec_stop();
            f.insert("duration_s".into(), json!(round2(wall)));
            f.insert("cpu_seconds".into(), json!(round2(cpu)));
            f.insert("cpu_percent".into(), json!(round2(100.0 * cpu / wall)));
            f.insert("rss_bytes".into(), json!(rss_bytes()));
            emit(run.scenario, f, tx);
            true
        }
        Scenario::Scroll => {
            let elapsed = run.started.elapsed();
            if elapsed >= run.duration {
                let mut f = rec_stop();
                f.insert("duration_s".into(), json!(round2(elapsed.as_secs_f64())));
                f.insert("rows".into(), json!(s.visible().len()));
                f.insert("rss_bytes".into(), json!(rss_bytes()));
                emit(run.scenario, f, tx);
                return true;
            }
            // Linear sweep from the first row to the last over the duration.
            let fraction = (elapsed.as_secs_f64() / run.duration.as_secs_f64()) as f32;
            let total = s.visible().len() as f32 * ROW_H;
            tx.scroll_to_y("list", fraction * total);
            false
        }
        Scenario::Multiwindow => {
            let ready = CHILD_READY.load(Ordering::SeqCst);
            match run.phase {
                Phase::Running if ready >= MAX_CHILDREN => {
                    run.phase = Phase::Pause;
                    run.pause_until = Some(Instant::now() + MULTI_SETTLE);
                }
                Phase::Pause if Instant::now() >= run.pause_until.unwrap_or(Instant::now()) => {
                    let times = CHILD_READY_AT
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone();
                    let each: Vec<f64> = times
                        .iter()
                        .map(|t| ms(t.saturating_duration_since(run.started)))
                        .collect();
                    let mut f = rec_stop();
                    f.insert("children".into(), json!(ready));
                    f.insert("open_ms_each".into(), json!(each));
                    f.insert(
                        "open_ms_total".into(),
                        json!(each.iter().copied().fold(0.0, f64::max)),
                    );
                    f.insert("rss_before_bytes".into(), json!(run.rss_before));
                    f.insert("rss_after_bytes".into(), json!(rss_bytes()));
                    emit(run.scenario, f, tx);
                    return true;
                }
                _ => {}
            }
            false
        }
        Scenario::DbLoad => {
            if let Some(done) = run.load_finished
                && run.first_visible.is_some()
            {
                let mut f = rec_stop();
                f.insert("rows".into(), json!(s.source.len()));
                f.insert(
                    "first_rows_ms".into(),
                    json!(ms(run.first_visible.map_or(Duration::ZERO, |t| t
                        .saturating_duration_since(run.started)))),
                );
                f.insert(
                    "total_ms".into(),
                    json!(ms(done.saturating_duration_since(run.started))),
                );
                f.insert("db_read_ms".into(), json!(run.load_db_ms.map(round2)));
                f.insert("rss_bytes".into(), json!(rss_bytes()));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
        Scenario::DbSearch => search_step(s, tx, run),
        Scenario::DbWrite => {
            if let (Some(done), Some(_)) = (run.write_finished, run.first_visible) {
                let mut f = rec_stop();
                f.insert("rows_inserted".into(), json!(crate::db::INSERT_ROWS));
                f.insert("write_ms".into(), json!(run.write_ms.map(round2)));
                f.insert(
                    "total_ms".into(),
                    json!(ms(done.saturating_duration_since(run.started))),
                );
                f.insert("table_rows".into(), json!(run.write_total));
                f.insert("rss_bytes".into(), json!(rss_bytes()));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
        Scenario::HttpLoad | Scenario::HttpSlow => {
            if let (Some(done), Some(_)) = (run.http_finished, run.first_visible) {
                let mut f = rec_stop();
                f.insert("rows".into(), json!(run.http_rows));
                f.insert("fetch_ms".into(), json!(run.http_ms.map(round2)));
                f.insert(
                    "first_rows_ms".into(),
                    json!(ms(run.first_visible.map_or(Duration::ZERO, |t| t
                        .saturating_duration_since(run.started)))),
                );
                f.insert(
                    "total_ms".into(),
                    json!(ms(done.saturating_duration_since(run.started))),
                );
                f.insert("rss_bytes".into(), json!(rss_bytes()));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
        Scenario::HttpConcurrent => {
            if let (Some(done), Some((ok, errors))) = (run.http_finished, run.many) {
                let mut f = rec_stop();
                f.insert("requests".into(), json!(crate::http::MANY));
                f.insert("workers".into(), json!(crate::http::WORKERS));
                f.insert("ok".into(), json!(ok));
                f.insert("errors".into(), json!(errors));
                f.insert(
                    "total_ms".into(),
                    json!(ms(done.saturating_duration_since(run.started))),
                );
                f.insert("rss_bytes".into(), json!(rss_bytes()));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
        Scenario::UpdateCheck => {
            if let (Some(done), Some(outcome)) = (run.update_finished, run.update.clone()) {
                if let Some(e) = &outcome.error {
                    fail(run, e);
                }
                let mut f = rec_stop();
                f.insert("update_available".into(), json!(outcome.available));
                f.insert("latest_version".into(), json!(outcome.version));
                f.insert("check_ms".into(), json!(round2(outcome.check_ms)));
                f.insert(
                    "payload_verify_ms".into(),
                    json!(outcome.verify_ms.map(round2)),
                );
                f.insert("payload_signature_ok".into(), json!(outcome.verify_ok));
                f.insert(
                    "total_ms".into(),
                    json!(ms(done.saturating_duration_since(run.started))),
                );
                f.insert("rss_bytes".into(), json!(rss_bytes()));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
    }
}

/// db-search: load the table, then type `QUERY` one key at a time through the real text field and
/// time each key from `Tx::send_key` until the frame that shows its result reached the screen.
fn search_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    match run.phase {
        Phase::Loading => {
            if run.load_finished.is_some() {
                tx.focus("search", false);
                run.pause_until = Some(Instant::now() + FOCUS_SETTLE);
                tx.wake_after(FOCUS_SETTLE);
                run.phase = Phase::Focusing;
            }
        }
        Phase::Focusing => {
            let until = run.pause_until.unwrap_or_else(Instant::now);
            if Instant::now() >= until {
                run.phase = Phase::Pause;
                run.pause_until = Some(Instant::now());
                reset_mark();
                run.search_started = Some(Instant::now());
                rec_start();
                tx.wake_after(Duration::ZERO);
            } else {
                tx.wake_after(until - Instant::now());
            }
        }
        Phase::Pause => {
            let until = run.pause_until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            if run.typed == QUERY.len() {
                let mut lat = std::mem::take(&mut run.latencies_ms);
                let mut done = std::mem::take(&mut run.done_ms);
                let mut f = rec_stop();
                f.insert("query".into(), json!(QUERY));
                f.insert("final_rows".into(), json!(s.visible().len()));
                f.insert("keystrokes".into(), json!(lat.len()));
                f.insert("key_to_visible_ms_each".into(), json!(lat));
                f.insert("key_to_done_ms_each".into(), json!(done));
                f.insert(
                    "key_to_visible_ms_p50".into(),
                    json!(round2(percentile(&lat, 50.0))),
                );
                f.insert(
                    "key_to_done_ms_p50".into(),
                    json!(round2(percentile(&done, 50.0))),
                );
                lat.sort_by(f64::total_cmp);
                done.sort_by(f64::total_cmp);
                f.insert(
                    "key_to_visible_ms_max".into(),
                    json!(round2(lat.last().copied().unwrap_or(0.0))),
                );
                f.insert("table_rows".into(), json!(s.source.len()));
                f.insert("rss_bytes".into(), json!(rss_bytes()));
                emit(run.scenario, f, tx);
                return true;
            }
            let c = QUERY[run.typed..=run.typed].to_string();
            run.typed += 1;
            reset_mark();
            s.last_answer_done = None;
            run.sent_at = Some(Instant::now());
            run.first_visible = None;
            tx.send_key(KeyEvent {
                key: Key::Text(c),
                mods: Mods::default(),
            });
            run.phase = Phase::Typing;
        }
        Phase::Typing => {
            let expected = &QUERY[..run.typed];
            if s.applied_query == expected
                && let (Some(at), Some(sent), Some(done)) =
                    (run.first_visible.take(), run.sent_at, s.last_answer_done)
            {
                run.latencies_ms
                    .push(ms(at.saturating_duration_since(sent)));
                run.done_ms.push(ms(done.saturating_duration_since(sent)));
                run.phase = Phase::Pause;
                run.pause_until = Some(Instant::now() + PAUSE);
                tx.wake_after(PAUSE);
            }
        }
        Phase::Running => {}
    }
    false
}

// ---- window ids and fixed UI states (screenshots) ----------------------------------------------

/// The platform window id of `window` (macOS: `NSWindow.windowNumber`), 0 when unknown.
#[cfg(target_os = "macos")]
fn window_number(window: &rune::WindowHandle) -> i64 {
    use rune::raw_window_handle::RawWindowHandle;
    window
        .with_raw_handle(|handle| match handle.as_raw() {
            RawWindowHandle::AppKit(h) => {
                // SAFETY: the view pointer comes from a live window handle, used on the UI thread.
                let view = unsafe { h.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
                view.window().map_or(0, |w| w.windowNumber() as i64)
            }
            _ => 0,
        })
        .unwrap_or(0)
}

#[cfg(not(target_os = "macos"))]
fn window_number(_window: &rune::WindowHandle) -> i64 {
    0
}

/// Prints `WINDOW_ID=<id> NAME=<key>` when a window is ready, for the screenshot script.
pub fn announce_window(window: &rune::WindowHandle) {
    use std::io::Write;
    println!("WINDOW_ID={} NAME={}", window_number(window), window.key());
    let _ = std::io::stdout().flush();
}

/// A fixed UI state for screenshots (`--state=<name>`).
pub struct StateRun {
    pub name: String,
    ready_at: Instant,
    announced: bool,
}

pub const STATES: &[&str] = &[
    "main",
    "main-native",
    "children",
    "fonts",
    "menu-app",
    "menu-file",
    "tray",
    "context",
];

pub fn begin_state(s: &mut State, tx: &mut Tx, name: &str) {
    let mut settle = Duration::from_millis(900);
    match name {
        "main" | "main-native" | "context" => s.start_load(),
        "children" => {
            s.start_load();
            for _ in 0..3 {
                s.open_child(tx);
            }
        }
        "fonts" => s.open_fonts(tx),
        // Native menus and the tray menu cannot be opened from app code: the state is the main
        // window ready, and the script clicks the menu bar / tray item.
        "menu-app" | "menu-file" | "tray" => settle = Duration::from_millis(600),
        _ => {}
    }
    s.state_run = Some(StateRun {
        name: name.to_string(),
        ready_at: Instant::now() + settle,
        announced: false,
    });
    tx.wake_after(settle);
}

/// Driven from `poll`: prints `STATE_READY` once the state has settled.
pub fn state_step(s: &mut State, tx: &mut Tx) -> bool {
    let loading = s.loading;
    let Some(run) = s.state_run.as_mut() else {
        return false;
    };
    if run.announced {
        return false;
    }
    if Instant::now() < run.ready_at || loading {
        tx.wake_after(Duration::from_millis(50));
        return false;
    }
    run.announced = true;
    println!("STATE_READY");
    use std::io::Write;
    let _ = std::io::stdout().flush();
    if run.name == "context" {
        // The native menu tracks the pointer until dismissed, so it opens after STATE_READY.
        s.open_row_context_menu(tx, 3);
    }
    true
}
