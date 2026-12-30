//! The editor and input scenarios: `textarea-type`, `editor-open`, `editor-type`, `editor-scroll`
//! and `input-latency` (docs/scenario-schema.md).
//!
//! Keys are typed at a fixed 30 per second while earlier ones are still on their way to the screen,
//! so a keystroke cannot be timed to "the next frame". Instead every drawn frame records what the
//! views showed when they built it (the length of the edited text, of the search text), and a key
//! is timed to the first presented frame whose view already held its effect.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, Mods, Tx};
use serde_json::{Map, Value, json};

use crate::app::State;
use crate::bench::{self, Run, Scenario};
use crate::editor::{LINE_PX, Load, Tab};
use crate::router::Route;

const KEYS: usize = 300;
const KEYS_PER_S: f64 = 30.0;
const TARGET_LINE: usize = 5_000;
const SCROLL_LINES_PER_S: f64 = 2000.0;
const CLICKS: usize = 100;
const LATENCY_KEYS: usize = 100;
const LATENCY_PAUSE: Duration = Duration::from_millis(50);
const POLL: Duration = Duration::from_millis(5);

// ---- what each drawn frame showed -------------------------------------------------------------

static VIEW_DOC_LEN: AtomicUsize = AtomicUsize::new(0);
static VIEW_QUERY_LEN: AtomicUsize = AtomicUsize::new(0);
static VIEW_SIDEBAR_W: AtomicU32 = AtomicU32::new(0);
/// Set when an editor or input scenario starts. Without it `frame_presented` is true for every
/// frame and the wake it triggers makes Rune draw the next one: the window never rests (KI-133).
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Called by the sidebar's layout hook: the width layout gave the pane in the frame being built.
pub fn view_sidebar_width(width: f32) {
    VIEW_SIDEBAR_W.store(width.to_bits(), Ordering::Relaxed);
}

/// Called by the editor view each time it builds: the byte length of the text it shows.
pub fn view_doc_len(len: usize) {
    VIEW_DOC_LEN.store(len, Ordering::Relaxed);
}

/// Called by the main view each time it builds: the byte length of the search text.
pub fn view_query_len(len: usize) {
    VIEW_QUERY_LEN.store(len, Ordering::Relaxed);
}

/// A drawn frame that reached the screen, with what its view showed.
#[derive(Clone, Copy)]
struct Shown {
    doc: usize,
    query: usize,
    /// Width of the sidebar pane in that frame (points).
    side: f32,
    at: Instant,
}

#[derive(Default)]
struct Frames {
    /// Encoded, not yet presented: `(seq, doc, query, encoded at)`.
    pending: VecDeque<(u64, usize, usize, f32, Instant)>,
    shown: Vec<Shown>,
}

static FRAMES: Mutex<Frames> = Mutex::new(Frames {
    pending: VecDeque::new(),
    shown: Vec::new(),
});

fn frames<R>(f: impl FnOnce(&mut Frames) -> R) -> R {
    f(&mut FRAMES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A frame of the main window was drawn and encoded (`App::on_frame_encoded`).
pub fn frame_encoded(seq: u64, at: Instant) {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let doc = VIEW_DOC_LEN.load(Ordering::Relaxed);
    let query = VIEW_QUERY_LEN.load(Ordering::Relaxed);
    let side = f32::from_bits(VIEW_SIDEBAR_W.load(Ordering::Relaxed));
    frames(|f| {
        f.pending.push_back((seq, doc, query, side, at));
        // Never grows without bound when nothing presents (a covered window).
        while f.pending.len() > 512 {
            f.pending.pop_front();
        }
    });
}

/// A frame reached the screen (`App::on_frame_presented`). A frame the system skipped counts at
/// the time of the next one that did arrive. True when a view state became visible.
pub fn frame_presented(seq: u64, at: Option<Instant>) -> bool {
    if !ACTIVE.load(Ordering::Relaxed) {
        return false;
    }
    frames(|f| {
        let mut any = false;
        while let Some(&(pending_seq, doc, query, side, encoded)) = f.pending.front() {
            if pending_seq > seq {
                break;
            }
            f.pending.pop_front();
            f.shown.push(Shown {
                doc,
                query,
                side,
                at: at.unwrap_or(encoded),
            });
            any = true;
        }
        any
    })
}

fn frames_reset() {
    frames(|f| {
        f.pending.clear();
        f.shown.clear();
    });
}

/// The first presented frame at or after `sent` whose view satisfies `shows`.
fn shown_at(sent: Instant, shows: impl Fn(&Shown) -> bool) -> Option<Instant> {
    frames(|f| {
        f.shown
            .iter()
            .find(|s| s.at >= sent && shows(s))
            .map(|s| s.at)
    })
}

// ---- state of one run -------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Go to the Editor route and wait for the buffers.
    Open,
    /// Caret in the middle of the file, focus, then the 1 s settle.
    Settle,
    Typing,
    /// Waiting for the last key's frame.
    Drain,
    Delete,
    Undo,
    Scroll,
    Clicks,
    FocusSearch,
    Keys,
    /// sidebar-toggle: wait for the pane to settle, then toggle again.
    SideToggle,
    Done,
}

pub struct EditorRun {
    pub stage: Stage,
    /// Typing: when the schedule started, keys sent, and `(sent at, text length it must show)`.
    schedule: Option<Instant>,
    sent: Vec<(Instant, usize)>,
    base_len: usize,
    until: Option<Instant>,
    /// Timed single actions: sent at, and the latencies collected so far.
    action_at: Option<Instant>,
    latencies_ms: Vec<f64>,
    key_ms: Vec<f64>,
    bulk_delete_ms: Option<f64>,
    bulk_undo_ms: Option<f64>,
    len_before_delete: usize,
    count: usize,
    /// sidebar-toggle: the pane width before a toggle, the width it goes to, and the first frame
    /// that differed from the old width.
    side_from: f32,
    side_target: f32,
    side_first: Option<f64>,
}

impl EditorRun {
    pub fn new() -> EditorRun {
        EditorRun {
            stage: Stage::Open,
            schedule: None,
            sent: Vec::new(),
            base_len: 0,
            until: None,
            action_at: None,
            latencies_ms: Vec::new(),
            key_ms: Vec::new(),
            bulk_delete_ms: None,
            bulk_undo_ms: None,
            len_before_delete: 0,
            count: 0,
            side_from: 0.0,
            side_target: 0.0,
            side_first: None,
        }
    }
}

fn tab_of(scenario: Scenario) -> Tab {
    match scenario {
        Scenario::TextareaType => Tab::Plain,
        _ => Tab::Code,
    }
}

fn char_key(n: usize) -> KeyEvent {
    KeyEvent {
        key: Key::Text(((b'a' + (n % 26) as u8) as char).to_string()),
        mods: Mods::default(),
    }
}

fn cmd_key(c: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    }
}

/// The byte offset where the 1-based `line` starts (the end of the text past the last line).
pub(crate) fn byte_of_line(text: &str, line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    text.char_indices()
        .filter(|(_, c)| *c == '\n')
        .nth(line - 2)
        .map_or(text.len(), |(i, _)| i + 1)
}

fn ms_between(from: Instant, to: Instant) -> f64 {
    to.saturating_duration_since(from).as_secs_f64() * 1000.0
}

fn pct(prefix: &str, values: &[f64], f: &mut Map<String, Value>) {
    for (name, p) in [("p50", 50.0), ("p95", 95.0), ("p99", 99.0), ("max", 100.0)] {
        f.insert(
            format!("{prefix}_{name}"),
            json!(bench::round2(bench::percentile(values, p))),
        );
    }
}

/// Starts the work of an editor scenario (called from `start_work`).
pub fn start(s: &mut State, tx: &mut Tx, run: &mut Run) {
    ACTIVE.store(true, Ordering::Relaxed);
    frames_reset();
    let scenario = run.scenario();
    let ed = run.ed_mut();
    match scenario {
        Scenario::EditorOpen => {
            bench::rec_start(false);
            s.editor.tab = Tab::Code;
            s.navigate(Route::Editor, tx);
            s.ensure_editor();
        }
        Scenario::InputLatency => {
            ed.stage = Stage::Clicks;
            bench::rec_start(false);
        }
        Scenario::SidebarToggle => {
            ed.stage = Stage::SideToggle;
            bench::rec_start(true);
        }
        _ => {
            // Typing and scrolling record only after the editor is open and has settled.
            s.editor.tab = tab_of(scenario);
            s.navigate(Route::Editor, tx);
            s.ensure_editor();
        }
    }
    tx.wake_after(Duration::ZERO);
}

/// Per-poll driver. True when the scenario finished and printed its line (the state the view
/// reads changed is `Run::set_dirty`).
pub fn step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    let scenario = run.scenario();
    match scenario {
        Scenario::EditorOpen => open_step(s, tx, run),
        Scenario::InputLatency => latency_step(s, tx, run),
        Scenario::SidebarToggle => sidebar_step(s, tx, run),
        _ => typing_step(s, tx, run),
    }
}

fn open_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if s.editor.load == Load::Ready
        && let Some(visible) = run.first_visible()
    {
        let mut f = bench::rec_stop();
        f.insert("lines".into(), json!(s.editor.lines));
        f.insert(
            "open_done_ms".into(),
            json!(s.editor.done_ms.map(bench::round2)),
        );
        f.insert(
            "open_visible_ms".into(),
            json!(bench::round2(ms_between(run.started(), visible))),
        );
        bench::emit(run.scenario(), f, tx);
        return true;
    }
    if let Load::Failed(e) = &s.editor.load {
        bench::fail(run, e);
    }
    tx.wake_after(POLL);
    false
}

/// textarea-type, editor-type and editor-scroll: open the editor, put the caret in the middle,
/// settle, then type or scroll.
fn typing_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    let scenario = run.scenario();
    let tab = tab_of(scenario);
    let stage = run.ed_mut().stage;
    match stage {
        Stage::Open => {
            if let Load::Failed(e) = &s.editor.load {
                bench::fail(run, e);
            }
            if s.editor.load != Load::Ready {
                tx.wake_after(POLL);
                return false;
            }
            let edit = s.editor.edit_mut(tab);
            let at = byte_of_line(&edit.text, TARGET_LINE);
            edit.set_caret(at);
            edit.focused = true;
            let ed = run.ed_mut();
            ed.stage = Stage::Settle;
            ed.until = Some(Instant::now() + Duration::from_secs(1));
            tx.wake_after(Duration::from_secs(1));
            // The focus ring and caret are state the view reads.
            run.set_dirty();
            false
        }
        Stage::Settle => {
            let until = run.ed_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            frames_reset();
            bench::rec_start(scenario == Scenario::EditorScroll);
            let len = s.editor.current().text.len();
            let ed = run.ed_mut();
            ed.base_len = len;
            ed.schedule = Some(Instant::now());
            ed.stage = if scenario == Scenario::EditorScroll {
                Stage::Scroll
            } else {
                Stage::Typing
            };
            tx.wake_after(Duration::ZERO);
            false
        }
        Stage::Typing => {
            let now = Instant::now();
            let ed = run.ed_mut();
            let start = ed.schedule.unwrap_or(now);
            // Key i is due at i / 30 s on a fixed schedule, whatever the frames are doing.
            let due = ((now - start).as_secs_f64() * KEYS_PER_S) as usize + 1;
            while ed.sent.len() < KEYS.min(due) {
                let n = ed.sent.len();
                tx.send_key(char_key(n));
                ed.sent.push((now, ed.base_len + n + 1));
            }
            if ed.sent.len() >= KEYS {
                ed.stage = Stage::Drain;
                tx.wake_after(POLL);
            } else {
                let next = start + Duration::from_secs_f64(ed.sent.len() as f64 / KEYS_PER_S);
                tx.wake_after(next.saturating_duration_since(now));
            }
            false
        }
        Stage::Drain => {
            let sent = run.ed_mut().sent.clone();
            let mut latencies = Vec::new();
            for (at, len) in &sent {
                match shown_at(*at, |f| f.doc >= *len) {
                    Some(shown) => latencies.push(ms_between(*at, shown)),
                    None => {
                        tx.wake_after(POLL);
                        return false;
                    }
                }
            }
            let ed = run.ed_mut();
            ed.latencies_ms = latencies;
            if scenario == Scenario::EditorType {
                ed.len_before_delete = s.editor.current().text.len();
                ed.stage = Stage::Delete;
                ed.action_at = None;
                tx.wake_after(Duration::ZERO);
                return false;
            }
            finish_typing(s, tx, run)
        }
        Stage::Delete => {
            let ed = run.ed_mut();
            match ed.action_at {
                None => {
                    ed.action_at = Some(Instant::now());
                    // Select all and delete, as the keys do.
                    tx.send_key(cmd_key('a'));
                    tx.send_key(KeyEvent {
                        key: Key::Backspace,
                        mods: Mods::default(),
                    });
                }
                Some(at) => {
                    if let Some(shown) = shown_at(at, |f| f.doc == 0) {
                        ed.bulk_delete_ms = Some(ms_between(at, shown));
                        ed.stage = Stage::Undo;
                        ed.action_at = None;
                        tx.wake_after(Duration::from_millis(200));
                        return false;
                    }
                }
            }
            tx.wake_after(POLL);
            false
        }
        Stage::Undo => {
            let ed = run.ed_mut();
            if ed.until.is_none() {
                ed.until = Some(Instant::now() + Duration::from_millis(200));
            }
            let want = ed.len_before_delete;
            match ed.action_at {
                None => {
                    if Instant::now() < ed.until.unwrap_or_else(Instant::now) {
                        tx.wake_after(POLL);
                        return false;
                    }
                    ed.action_at = Some(Instant::now());
                    tx.send_key(cmd_key('z'));
                }
                Some(at) => {
                    if let Some(shown) = shown_at(at, |f| f.doc == want) {
                        ed.bulk_undo_ms = Some(ms_between(at, shown));
                        return finish_typing(s, tx, run);
                    }
                }
            }
            tx.wake_after(POLL);
            false
        }
        Stage::Scroll => {
            let ed = run.ed_mut();
            let elapsed = ed.schedule.map_or(Duration::ZERO, |t| t.elapsed());
            if elapsed >= run.duration() {
                let mut f = bench::rec_stop();
                f.insert("lines".into(), json!(s.editor.lines));
                f.insert("lines_per_s".into(), json!(SCROLL_LINES_PER_S as u32));
                f.insert(
                    "duration_s".into(),
                    json!(bench::round2(elapsed.as_secs_f64())),
                );
                bench::emit(scenario, f, tx);
                return true;
            }
            // Triangle wave over the file: down at a fixed rate, then back up.
            let lines = s.editor.lines.max(1) as f64;
            let at = (elapsed.as_secs_f64() * SCROLL_LINES_PER_S) % (2.0 * lines);
            let line = if at <= lines { at } else { 2.0 * lines - at };
            tx.scroll_to_y("scroll", line as f32 * LINE_PX);
            false
        }
        _ => false,
    }
}

fn finish_typing(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    let scenario = run.scenario();
    let mut f = bench::rec_stop();
    let ed = run.ed_mut();
    f.insert("lines".into(), json!(s.editor.lines));
    f.insert("keystrokes".into(), json!(ed.latencies_ms.len()));
    f.insert("keys_per_s".into(), json!(KEYS_PER_S));
    pct("key_to_frame_ms", &ed.latencies_ms, &mut f);
    if scenario == Scenario::EditorType {
        f.insert(
            "bulk_delete_visible_ms".into(),
            json!(ed.bulk_delete_ms.map(bench::round2)),
        );
        f.insert(
            "bulk_undo_visible_ms".into(),
            json!(ed.bulk_undo_ms.map(bench::round2)),
        );
    }
    bench::emit(scenario, f, tx);
    true
}

const TOGGLES: usize = 10;
const SIDEBAR_PAUSE: Duration = Duration::from_millis(150);

/// sidebar-toggle: ten toggles through `State::toggle_sidebar` (what the button, the menu item and
/// the shortcut run), each timed to the first presented frame whose sidebar width differs from the
/// width before it, then waited out until a frame shows the final width.
fn sidebar_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    let ed = run.ed_mut();
    if let Some(until) = ed.until {
        if Instant::now() < until {
            return false;
        }
        ed.until = None;
    }
    match ed.action_at {
        None => {
            if ed.count >= TOGGLES {
                let first = ed.latencies_ms.clone();
                let mut f = bench::rec_stop();
                f.insert("toggles".into(), json!(first.len()));
                f.insert("animation_ms".into(), json!(crate::sidebar::ANIMATION_MS));
                f.insert(
                    "toggle_to_visible_ms_p50".into(),
                    json!(bench::round2(bench::percentile(&first, 50.0))),
                );
                f.insert(
                    "toggle_to_visible_ms_max".into(),
                    json!(bench::round2(bench::percentile(&first, 100.0))),
                );
                bench::emit(run.scenario(), f, tx);
                return true;
            }
            frames_reset();
            ed.side_from = s.sidebar.shown();
            ed.side_first = None;
            ed.action_at = Some(Instant::now());
            s.toggle_sidebar(tx);
            ed.side_target = s.sidebar.shown();
            run.set_dirty();
        }
        Some(sent) => {
            let (from, target) = (ed.side_from, ed.side_target);
            if ed.side_first.is_none()
                && let Some(at) = shown_at(sent, |f| (f.side - from).abs() > 0.5)
            {
                ed.side_first = Some(ms_between(sent, at));
            }
            if ed.side_first.is_some()
                && shown_at(sent, |f| (f.side - target).abs() < 0.5).is_some()
            {
                let first = ed.side_first.take().unwrap_or(0.0);
                ed.latencies_ms.push(first);
                ed.count += 1;
                ed.action_at = None;
                ed.until = Some(Instant::now() + SIDEBAR_PAUSE);
            }
        }
    }
    false
}

/// input-latency: 100 selections of a grid row, then 100 keys into the search box, each timed to
/// the first presented frame that shows it, one at a time with a short pause.
fn latency_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    let stage = run.ed_mut().stage;
    // A pause between actions.
    if let Some(until) = run.ed_mut().until {
        if Instant::now() < until {
            tx.wake_after(until - Instant::now());
            return false;
        }
        run.ed_mut().until = None;
    }
    match stage {
        Stage::Clicks => {
            if s.source.is_empty() || s.visible_len() < 200 {
                tx.wake_after(POLL);
                return false;
            }
            if let Some(at) = run.ed_mut().action_at {
                let Some(shown) = run.take_first_visible() else {
                    tx.wake_after(POLL);
                    return false;
                };
                let ed = run.ed_mut();
                ed.latencies_ms.push(ms_between(at, shown));
                ed.action_at = None;
                ed.count += 1;
                ed.until = Some(Instant::now() + LATENCY_PAUSE);
                tx.wake_after(LATENCY_PAUSE);
                if ed.count >= CLICKS {
                    ed.stage = Stage::FocusSearch;
                    ed.until = Some(Instant::now() + Duration::from_millis(300));
                    tx.focus("search", false);
                }
                return false;
            }
            // The click: select a row the way a press on it does (Rune has no way to inject a
            // pointer event into the window's input pipeline).
            let ed = run.ed_mut();
            let n = ed.count;
            let id = s.row((n * 7) % 150).id.to_string();
            ed.action_at = Some(Instant::now());
            bench::reset_mark();
            bench::mark_rows_landed();
            s.table.select(id);
            run.set_dirty();
            // The report of the presented frame may come without a wake.
            tx.wake_after(POLL);
            false
        }
        Stage::FocusSearch => {
            frames_reset();
            let ed = run.ed_mut();
            ed.stage = Stage::Keys;
            ed.count = 0;
            tx.wake_after(Duration::ZERO);
            false
        }
        Stage::Keys => {
            let ed = run.ed_mut();
            if let Some(at) = ed.action_at {
                let want = ed.count + 1;
                let Some(shown) = shown_at(at, |f| f.query >= want) else {
                    tx.wake_after(POLL);
                    return false;
                };
                ed.key_ms.push(ms_between(at, shown));
                ed.action_at = None;
                ed.count += 1;
                ed.until = Some(Instant::now() + LATENCY_PAUSE);
                tx.wake_after(LATENCY_PAUSE);
                if ed.count >= LATENCY_KEYS {
                    let (clicks, keys) = (ed.latencies_ms.clone(), ed.key_ms.clone());
                    let mut f = bench::rec_stop();
                    f.insert("clicks".into(), json!(clicks.len()));
                    f.insert("keystrokes".into(), json!(keys.len()));
                    pct("click_to_frame_ms", &clicks, &mut f);
                    pct("key_to_frame_ms", &keys, &mut f);
                    bench::emit(run.scenario(), f, tx);
                    return true;
                }
                return false;
            }
            ed.action_at = Some(Instant::now());
            tx.send_key(KeyEvent {
                key: Key::Text("z".into()),
                mods: Mods::default(),
            });
            tx.wake_after(POLL);
            false
        }
        _ => false,
    }
}
