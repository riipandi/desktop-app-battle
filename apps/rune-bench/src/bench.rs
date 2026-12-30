//! Measurement helpers and the scenario state machines.
//!
//! Output format and field definitions: docs/scenario-schema.md (`schema: 1`). Rune-specific
//! choices (documented in docs/research/rune.md, "Bench app implementation"):
//!
//! * frame time: interval between the `presented_at()` timestamps of two consecutive presented
//!   frames of the main window (`App::on_frame_presented`, which fires from Metal's presented
//!   handler on macOS) inside the measured window;
//! * dropped frame: interval greater than 2x the display refresh interval (refresh rate from
//!   `FrameEncoded::refresh_hz`, the display link's, 60 Hz when the platform does not report one);
//! * percentiles: nearest rank;
//! * `*_visible_ms`: trigger to the presented timestamp of the first frame drawn after the state
//!   that shows the result changed; `*_done_ms`: trigger to the end of the work on its thread.
//!
//! Rune draws only when something changes, so the scenarios that report frame times keep the
//! window drawing with a per-frame heartbeat (`Tx::wake_after(Duration::ZERO)` plus a visible
//! tick counter). `idle` and `db-search` are event driven instead (no heartbeat), so their frame
//! intervals are reported as `null`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rune::{FrameEncoded, FrameOutcome, FramePresented, Key, KeyEvent, Mods, Tx};
use serde_json::{Map, Value, json};

use crate::app::{MAX_CHILDREN, ROW_H, State};
use crate::bench_charts::{self, ChartsRun};
use crate::bench_editor::{self, EditorRun};
use crate::bench_files::{self, FilesRun};
use crate::bench_images::{self, ImagesRun};
use crate::bench_layout::{self, LayoutRun};
use crate::bench_term::{self, TermRun};
use crate::bench_web::{self, WebRun};
use crate::crash;
use crate::router::Route;
use crate::theme::Tokens;
use crate::update;

/// Version of `docs/scenario-schema.md` this output follows.
pub const SCHEMA: u32 = 1;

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
    TableSort,
    TableResize,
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
    Images,
    PanicBg,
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
    Webview,
}

impl Scenario {
    pub const ALL: [Scenario; 36] = [
        Scenario::Idle,
        Scenario::Scroll,
        Scenario::Multiwindow,
        Scenario::DbLoad,
        Scenario::DbSearch,
        Scenario::DbWrite,
        Scenario::HttpLoad,
        Scenario::HttpConcurrent,
        Scenario::HttpSlow,
        Scenario::UpdateCheck,
        Scenario::TableSort,
        Scenario::TableResize,
        Scenario::TrayAnim,
        Scenario::Routes,
        Scenario::ThemeSwitch,
        Scenario::TextareaType,
        Scenario::EditorOpen,
        Scenario::EditorType,
        Scenario::EditorScroll,
        Scenario::InputLatency,
        Scenario::LayoutStress,
        Scenario::Resize,
        Scenario::Images,
        Scenario::PanicBg,
        Scenario::SidebarToggle,
        Scenario::CsvLoad,
        Scenario::CsvSort,
        Scenario::MdLoad,
        Scenario::MdScroll,
        Scenario::FileWatch,
        Scenario::ChartStream,
        Scenario::ChartInteract,
        Scenario::TermFlood,
        Scenario::TermEcho,
        Scenario::TermResize,
        Scenario::Webview,
    ];

    pub fn parse(name: &str) -> Option<Scenario> {
        Scenario::ALL.into_iter().find(|s| s.name() == name)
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
            Scenario::TableSort => "table-sort",
            Scenario::TableResize => "table-resize",
            Scenario::TrayAnim => "tray-anim",
            Scenario::Routes => "routes",
            Scenario::ThemeSwitch => "theme-switch",
            Scenario::TextareaType => "textarea-type",
            Scenario::EditorOpen => "editor-open",
            Scenario::EditorType => "editor-type",
            Scenario::EditorScroll => "editor-scroll",
            Scenario::InputLatency => "input-latency",
            Scenario::LayoutStress => "layout-stress",
            Scenario::Resize => "resize",
            Scenario::Images => "images",
            Scenario::PanicBg => "panic-bg",
            Scenario::SidebarToggle => "sidebar-toggle",
            Scenario::CsvLoad => "csv-load",
            Scenario::CsvSort => "csv-sort",
            Scenario::MdLoad => "md-load",
            Scenario::MdScroll => "md-scroll",
            Scenario::FileWatch => "file-watch",
            Scenario::ChartStream => "chart-stream",
            Scenario::ChartInteract => "chart-interact",
            Scenario::TermFlood => "term-flood",
            Scenario::TermEcho => "term-echo",
            Scenario::TermResize => "term-resize",
            Scenario::Webview => "webview",
        }
    }

    /// No heartbeat: the window draws only when state changes, so frame intervals are input
    /// gaps, not frame times.
    fn event_driven(self) -> bool {
        matches!(
            self,
            Scenario::Idle
                | Scenario::DbSearch
                | Scenario::TrayAnim
                | Scenario::Routes
                | Scenario::ThemeSwitch
                | Scenario::TextareaType
                | Scenario::EditorOpen
                | Scenario::EditorType
                | Scenario::InputLatency
                | Scenario::LayoutStress
                | Scenario::PanicBg
                | Scenario::FileWatch
                | Scenario::MdScroll
                | Scenario::ChartInteract
                | Scenario::TermEcho
                | Scenario::TermResize
        )
    }

    /// What differs from the schema for this scenario, for the `notes` field.
    fn note(self) -> &'static str {
        match self {
            Scenario::Idle => {
                "event driven: Rune requests no frames while idle, frame_ms_* are null"
            }
            Scenario::DbSearch => {
                "event driven, no debounce (Latest debounce is zero): the window draws only on \
                 change, so frame_ms_* and dropped_frames are null; the first query is cold"
            }
            Scenario::Scroll => {
                "per-frame heartbeat; the sweep goes down and back up at rows_per_s over the \
                 synthetic rows (the list is not loaded from SQLite)"
            }
            Scenario::Multiwindow => {
                "per-frame heartbeat (adds about one frame to open_ms_each, KI-004); window_ms ends at the last child's first presented frame, \
                 rss_after_bytes is read 1.5 s later; open_ms_total is first request to last \
                 presented frame"
            }
            Scenario::DbLoad => {
                "per-frame heartbeat (adds about one frame to *_visible_ms, KI-004); rows_visible_ms is the first chunk (200 rows) presented, \
                 query_done_ms is all rows read"
            }
            Scenario::DbWrite => {
                "per-frame heartbeat (adds about one frame to *_visible_ms, KI-004); the result shown is the status line with the new row count \
                 (the list is not reloaded)"
            }
            Scenario::HttpLoad => {
                "per-frame heartbeat (adds about one frame to *_visible_ms, KI-004); fetch_done_ms includes JSON parsing"
            }
            Scenario::HttpConcurrent => {
                "per-frame heartbeat (adds about one frame to *_visible_ms, KI-004); 8 task threads, one ureq agent"
            }
            Scenario::HttpSlow => {
                "per-frame heartbeat (adds about one frame to rows_visible_ms, KI-004); the frame fields cover the 2,000 ms wait"
            }
            Scenario::TableSort => {
                "per-frame heartbeat (adds about one frame to rows_visible_ms, KI-004); loads \
                 100,000 rows, settles 1 s, then runs the header-click handler on `price` \
                 (ascending); the sort runs on a task thread over a shared row list and returns \
                 an index order"
            }
            Scenario::TableResize => {
                "per-frame heartbeat; the `name` column is resized with \
                 TableState::set_column_width every frame for 1 s (not a pointer drag), which \
                 relays out the grid each frame"
            }
            Scenario::TrayAnim => {
                "event driven, frame_ms_* are null (frames counts the main-window frames Rune \
                 drew on the 10 Hz wake-ups, not display frames); each tick swaps the icon and \
                 sets the title and tooltip, tray_updates counts the icon swaps; progress sweeps \
                 0-100% every 6 s"
            }
            Scenario::Routes => {
                "event driven, no heartbeat, so frame_ms_* are null: each navigation runs \
                 State::navigate (what a sidebar click runs) and ends at the presented timestamp \
                 of the first frame drawn after it; the next one starts when that frame was \
                 presented; Home restores its scroll one frame later (not timed)"
            }
            Scenario::ThemeSwitch => {
                "event driven, no heartbeat, so frame_ms_* are null: a switch calls \
                 State::set_theme (what the View > Theme items run) and ends at the last of the \
                 six windows (main and five children, each one's own presented timestamp of the \
                 first frame drawn after the change); the next starts after that. file_visible_ms \
                 starts at the write to disk and includes the notify watcher's latency (a window \
                 the new accent does not touch counts when its unchanged frame is done); the \
                 children open one at a time first and are not timed"
            }
            Scenario::TextareaType | Scenario::EditorType => {
                "event driven, so frame_ms_* and dropped_frames are null: 300 keys on a fixed \
                 30 per second schedule go through Tx::send_key (Rune has no input-method \
                 injection) into the Rune-kit TextArea or CodeEditor of the Editor route, the \
                 caret on line 5,000; each key is timed to the first presented frame whose view \
                 already held its character, several keys can be in flight. editor-type also \
                 times Cmd+A with Backspace and then Cmd+Z, each to the frame whose view holds an \
                 empty buffer or the whole text again"
            }
            Scenario::EditorOpen => {
                "event driven, so frame_ms_* are null: the trigger opens the Editor route on the \
                 Code tab; open_done_ms covers the file reads on a task thread, building both \
                 TextEdit buffers and the first syntax highlight (rune-highlights, 128 KiB), and \
                 open_visible_ms ends at the first presented frame that holds the code editor"
            }
            Scenario::EditorScroll => {
                "per-frame heartbeat; the code editor (Rune-kit CodeEditor, highlighted, 10,000 \
                 lines) is scrolled with Tx::scroll_to_y along a triangle wave at lines_per_s over \
                 the whole file"
            }
            Scenario::InputLatency => {
                "event driven, so frame_ms_* are null: Rune has no pointer event injection into the \
                 window's input pipeline, so a click is the grid row's selection call \
                 (TableState::select) timed to the next presented frame; the 100 keys go through \
                 Tx::send_key into the focused search box and each is timed to the first \
                 presented frame whose view showed it (the 100 queries run as in normal use); 50 \
                 ms pause between actions"
            }
            Scenario::LayoutStress => {
                "event driven, so frame_ms_* are null: the main window shows a 5,000-element tree \
                 (grids with 1fr columns, columns and rows, text leaves) instead of the app. \
                 Rune cannot time layout apart from the frame, so *_layout_ms is \
                 FrameEncoded::update_ms of the first drawn frame showing the change (events, \
                 poll, the view that builds the elements, layout and paint: an upper bound); \
                 *_visible_ms ends at its presented timestamp. first: the tree appears; resize: \
                 the window goes from its size to 1200x800 (resize_window_instant); leaf: the \
                 text of one leaf changes"
            }
            Scenario::SidebarToggle => {
                "per-frame heartbeat (adds up to one frame to *_visible_ms, KI-004); ten toggles \
                 through State::toggle_sidebar (what the button, the menu item and Ctrl+Cmd+S \
                 run) with a 200 ms Tx::motion_curve; each is timed to the first presented frame \
                 whose sidebar width (read from the pane's layout hook when the frame was built) \
                 differs from the width before, and waited out until a frame shows the final \
                 width, then 150 ms apart; the frame fields cover the whole run"
            }
            Scenario::PanicBg => {
                "event driven until the banner is on screen, so error_visible_ms has no heartbeat \
                 frame in it: a Rune task thread panics on purpose; the process panic hook (still \
                 running the default one) posts the report with AppHandle::update and the app shows \
                 the banner; error_visible_ms is the spawn to the presented frame with the banner; \
                 ui_alive is true when 10 more frames are presented afterwards (a heartbeat then \
                 drives them); the frame fields cover those frames"
            }
            Scenario::Images => {
                "per-frame heartbeat; the 1,000 thumbnails (256 px PNG) are requested from \
                 rune::ImageCache::file_scaled at 96 pt (decoded and downsampled on Rune's decoder \
                 threads) and the grid replaces the page next to the sidebar; decode_done_ms ends \
                 at the first poll that finds every image ready (2 ms polls); first_visible_ms \
                 ends at the presented frame after the first thumbnail was ready; after 1 s the \
                 grid scrolls 20 rows per second down and back for --duration, which the frame \
                 fields cover"
            }
            Scenario::Resize => {
                "per-frame heartbeat; one Tx::resize_window_instant per frame, 60 steps from \
                 800x600 to 1600x1000 and 60 back, the normal UI on screen; the display may \
                 clamp the largest size (see largest_size_reached); artifacts are not counted \
                 by the app"
            }
            Scenario::CsvLoad => {
                "per-frame heartbeat (adds about one frame to *_visible_ms, KI-004); the open \
                 handler (Open File…) reads data.csv and parses it with the csv crate on a task \
                 thread in chunks of 4,096 rows that each reach the Rune-kit Table as they are \
                 ready; parse_done_ms is the trigger to the last row parsed, first_visible_ms \
                 the first presented frame with rows, rows_visible_ms the frame after the last \
                 chunk; the whole file is read into memory first"
            }
            Scenario::CsvSort => {
                "per-frame heartbeat (adds about one frame to rows_visible_ms, KI-004); the file \
                 is opened and settled for 0.5 s, then the header-click handler runs on score \
                 (ascending): the keys are parsed and the row order built on a task thread over \
                 the shared rows, and rows_visible_ms ends at the first presented frame after \
                 the new order was applied"
            }
            Scenario::MdLoad => {
                "per-frame heartbeat (adds about one frame to first_visible_ms, KI-004); a task \
                 thread reads doc.md and parses it once for the block and image counts \
                 (parse_done_ms), then Rune-kit's Markdown parses it again on the UI thread \
                 (its cache is thread local) and builds the whole document as one element tree \
                 before the first frame; first_visible_ms ends at the first presented frame \
                 with the document; images are decoded by Rune's decoder threads, rss_after_bytes \
                 is read 1 s later"
            }
            Scenario::MdScroll => {
                "no heartbeat, the driver asks for one frame per scroll step; the 1 MB document is \
                 one Rune-kit Markdown element tree in a scroll container (nothing is \
                 virtualized), scrolled with Tx::scroll_to_y along a triangle wave at px_per_s \
                 over the height read from the layout; the view is not rebuilt"
            }
            Scenario::FileWatch => {
                "event driven, so frame_ms_* are null; 20 atomic rewrites (side file renamed over \
                 a small CSV, 250 ms apart) of a file opened on the Files page with Watch on; \
                 the notify 9 watcher watches the folder, each event restarts a full read and \
                 parse on a task thread, no debounce; write_to_visible_ms ends at the first \
                 presented frame whose table holds the new row count, write_to_reload_done_ms \
                 at the end of the parse and write_to_event_ms at the watcher event"
            }
            Scenario::ChartStream => {
                "per-frame heartbeat (the live chart keeps asking for frames itself); the live line \
                 chart alone in the main window: 4 series of Rune Shape strokes with 10,000 points \
                 each, built from the series on every paint; 60 points per series per second are \
                 appended (the rows of metrics after the first 10,000) and the oldest dropped so \
                 the window stays at 10,000; no decimation"
            }
            Scenario::ChartInteract => {
                "event driven during the 100 probes, so hover_to_visible_ms has no heartbeat \
                 frame in it; per-frame during the pan and zoom (frame fields cover those 2 s). \
                 Rune cannot inject a pointer event (KI-085): a probe calls the hover handler \
                 with the screen position of a data point, 100 ms apart, timed to the first \
                 presented frame with the tooltip; the plot is drawn as 100,000 Shape rects \
                 rebuilt for the visible range on every change; pan is 6 px per frame for 1 s \
                 at 4x, then zoom steps of 3% in and out about the centre for 1 s"
            }
            Scenario::TermFlood => {
                "per-frame heartbeat; the terminal fills the main window and runs `cat` on the \
                 10 MB fixture through rio-vt 0.6.0 (reader thread, 10,000 lines of scrollback); \
                 the trigger is the spawn, drain_done_ms ends at the child-exited event (every \
                 byte parsed), drain_visible_ms at the first presented frame drawn after the \
                 refresh that follows it; the frames in between redraw only the rows the engine \
                 reports dirty"
            }
            Scenario::TermEcho => {
                "event driven, so frame_ms_* are null: `cat` on a PTY, 100 keys of x 100 ms apart \
                 through Tx::send_key into the focused terminal (its on_key handler and the shared \
                 encoder, the keyboard's path); each is timed from the send to the first presented \
                 frame whose grid shows that many x characters (the PTY's echo)"
            }
            Scenario::TermResize => {
                "event driven, so frame_ms_* are null: awk prints 6,000 lines of 190 characters \
                 (two rows each at about 100 columns) until the scrollback holds 10,000 lines; \
                 after 1 s the terminal goes to 60 percent of its columns with the view's own \
                 resize path (reflow, a full snapshot, every row built again); resize_done_ms is \
                 the call's duration, resize_reflow_ms the engine's reflow alone, \
                 resize_visible_ms ends at the first presented frame at the new size"
            }
            Scenario::Webview => {
                "per-frame heartbeat; needs the internet. A wry WKWebView is added as a child view \
                 of the main window (Rune lends the raw handle) over an empty area of the layout \
                 next to the sidebar, under a Rune toolbar; load_ms runs from the scenario's \
                 request to the page load event and the frame fields cover that span (the main \
                 window's frames); rss_*_bytes are the app only, helpers_rss_* the WebKit XPC \
                 helpers counted by name across the machine (another browser would be counted \
                 too); processes_* are 1 plus those helpers"
            }
            Scenario::UpdateCheck => {
                "per-frame heartbeat (adds about one frame to *_visible_ms, KI-004); check_ms is the manifest fetch and parse, verify_ms is \
                 the payload download plus minisign verification (the updater does not verify \
                 the manifest itself, KI-032); both are null when no update is available"
            }
        }
    }
}

// ---- frame recorder ---------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    active: bool,
    /// Frame intervals are frame times (the heartbeat keeps the window drawing).
    continuous: bool,
    started: Option<Instant>,
    cpu_start: f64,
    last_presented: Option<Instant>,
    intervals_ms: Vec<f64>,
    presented: u64,
    drawn: u64,
    /// Encode-complete timestamps of the drawn frames, the fallback when the system reports no
    /// presented timestamps (live resize).
    last_encoded: Option<Instant>,
    encoded_intervals_ms: Vec<f64>,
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
    /// `update_ms` of the frame that showed the marked change (`layout-stress`).
    static MARK_UPDATE_MS: Cell<Option<f64>> = const { Cell::new(None) };
    static NOTES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// First presented frame of each child window (key -> presented timestamp), written from the
/// window's `on_frame_presented` hook.
static CHILD_PRESENTED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
static FIRST_FRAME_MS: Mutex<Option<f64>> = Mutex::new(None);

/// Records the first-frame time that goes into every scenario's JSON.
pub fn set_first_frame(ms: f64) {
    *FIRST_FRAME_MS.lock().unwrap_or_else(|e| e.into_inner()) = Some(ms);
}

/// Records a child's first presented frame. True when this was the first.
pub fn child_presented(key: &str, at: Instant) -> bool {
    use std::collections::hash_map::Entry;
    match CHILD_PRESENTED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .entry(key.to_string())
    {
        Entry::Vacant(v) => {
            v.insert(at);
            true
        }
        Entry::Occupied(_) => false,
    }
}

/// Forgets a child's first presented frame (called when its window is requested).
pub fn child_presented_reset(key: &str) {
    if let Some(map) = CHILD_PRESENTED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
    {
        map.remove(key);
    }
}

fn child_presented_at(key: &str) -> Option<Instant> {
    CHILD_PRESENTED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(key).copied())
}

fn note(text: impl Into<String>) {
    NOTES.with(|n| n.borrow_mut().push(text.into()));
}

pub(crate) fn rec_start(continuous: bool) {
    REC.with(|r| {
        let mut r = r.borrow_mut();
        let refresh = r.refresh_hz;
        *r = Recorder {
            active: true,
            continuous,
            started: Some(Instant::now()),
            cpu_start: cpu_seconds(),
            refresh_hz: refresh,
            ..Recorder::default()
        };
    });
}

/// Called from `App::on_frame_encoded`.
pub fn on_encoded(f: &FrameEncoded) {
    wmark_encoded("main", f);
    if f.outcome() == FrameOutcome::Drawn {
        bench_editor::frame_encoded(f.seq(), f.at());
    }
    ENCODED.with(|c| c.set(c.get() + 1));
    REC.with(|r| {
        let mut r = r.borrow_mut();
        if let Some(hz) = f.refresh_hz() {
            r.refresh_hz = Some(hz);
        }
        if r.active && f.outcome() == FrameOutcome::Drawn {
            r.drawn += 1;
            if let Some(last) = r.last_encoded {
                r.encoded_intervals_ms
                    .push(f.at().saturating_duration_since(last).as_secs_f64() * 1000.0);
            }
            r.last_encoded = Some(f.at());
        }
    });
    if f.outcome() == FrameOutcome::Drawn {
        MARK.with(|m| {
            let mut m = m.borrow_mut();
            if m.landed {
                m.landed = false;
                m.seq = Some(f.seq());
                m.encoded_at = Some(f.at());
                MARK_UPDATE_MS.set(f.update_ms());
            }
        });
    }
}

/// Called from `App::on_frame_presented`. True when the frame that shows the marked rows reached
/// the screen (an event-driven scenario needs a poll then, because nothing else would run one).
pub fn on_presented(p: &FramePresented) -> bool {
    let at = p.presented_at();
    let window_marked = wmark_presented("main", p) | bench_editor::frame_presented(p.seq(), at);
    REC.with(|r| {
        let mut r = r.borrow_mut();
        if let (true, Some(at)) = (r.active, at)
            && r.last_presented != Some(at)
        {
            if let Some(last) = r.last_presented {
                r.intervals_ms
                    .push(at.saturating_duration_since(last).as_secs_f64() * 1000.0);
            }
            r.last_presented = Some(at);
            r.presented += 1;
        }
    });
    MARK.with(|m| {
        let mut m = m.borrow_mut();
        if m.seq == Some(p.seq()) && m.visible_at.is_none() {
            m.visible_at = at.or(m.encoded_at);
            return true;
        }
        window_marked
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

/// `update_ms` of the frame that showed the last marked change, once.
pub(crate) fn take_mark_update_ms() -> Option<f64> {
    MARK_UPDATE_MS.take()
}

pub(crate) fn reset_mark() {
    MARK_UPDATE_MS.set(None);
    MARK.with(|m| *m.borrow_mut() = Mark::default());
}

pub(crate) fn take_visible() -> Option<Instant> {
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

pub(crate) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Stops the recorder and returns the window's fields of the schema's common table.
pub(crate) fn rec_stop() -> Map<String, Value> {
    REC.with(|r| {
        let mut r = r.borrow_mut();
        r.active = false;
        let reported = r.refresh_hz.filter(|h| *h > 1.0);
        if reported.is_none() {
            note("refresh_hz not reported by the display link, 60 assumed");
        }
        let hz = reported.unwrap_or(60.0);
        let threshold = 2.0 * 1000.0 / hz;
        // A window being resized gets few presented timestamps (the handler reports none for most
        // frames): then the intervals between drawn frames' encode times stand in for them.
        let fallback = r.continuous && r.drawn >= 10 && r.presented * 2 < r.drawn;
        if fallback {
            note(format!(
                "presented timestamps arrived for {} of {} drawn frames, so the frame fields use \
                 the intervals between encode-complete timestamps (frames is the drawn count)",
                r.presented, r.drawn
            ));
        }
        let iv = if fallback {
            &r.encoded_intervals_ms
        } else {
            &r.intervals_ms
        };
        let have_times = r.continuous && (r.presented >= 2 || fallback);
        let times = |v: f64| {
            if have_times {
                json!(round2(v))
            } else {
                Value::Null
            }
        };
        let mean = iv.iter().sum::<f64>() / iv.len().max(1) as f64;
        let window_ms = r
            .started
            .map_or(0.0, |s| s.elapsed().as_secs_f64() * 1000.0);
        let cpu = cpu_seconds() - r.cpu_start;
        let mut m = Map::new();
        m.insert("window_ms".into(), json!(round2(window_ms)));
        m.insert(
            "cpu_percent".into(),
            json!(round2(if window_ms > 0.0 {
                100.0 * cpu / (window_ms / 1000.0)
            } else {
                0.0
            })),
        );
        m.insert(
            "frames".into(),
            json!(if fallback { r.drawn } else { r.presented }),
        );
        m.insert("frame_ms_p50".into(), times(percentile(iv, 50.0)));
        m.insert("frame_ms_p95".into(), times(percentile(iv, 95.0)));
        m.insert("frame_ms_p99".into(), times(percentile(iv, 99.0)));
        m.insert(
            "frame_ms_max".into(),
            times(iv.iter().copied().fold(0.0, f64::max)),
        );
        m.insert(
            "dropped_frames".into(),
            if have_times {
                json!(iv.iter().filter(|x| **x > threshold).count())
            } else {
                Value::Null
            },
        );
        m.insert("refresh_hz".into(), json!(round2(hz)));
        m.insert("frames_drawn".into(), json!(r.drawn));
        m.insert("frame_ms_mean".into(), times(mean));
        m.insert("dropped_threshold_ms".into(), json!(round2(threshold)));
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
    /// Waiting out the settle time after the first frame.
    Settle,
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
    rss_before: Option<u64>,
    tray_updates_start: u64,
    first_visible: Option<Instant>,
    pause_until: Option<Instant>,
    // db-search
    typed: usize,
    sent_at: Option<Instant>,
    latencies_ms: Vec<f64>,
    done_ms: Vec<f64>,
    // multiwindow
    child_idx: usize,
    child_requested: Option<Instant>,
    first_request: Option<Instant>,
    last_presented: Option<Instant>,
    open_each_ms: Vec<f64>,
    window_stats: Option<Map<String, Value>>,
    // results set by async work (app.rs)
    pub load_finished: Option<Instant>,
    pub load_db_ms: Option<f64>,
    pub sort_ms: Option<f64>,
    pub sort_finished: Option<Instant>,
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
    // routes
    nav: usize,
    nav_started: Option<Instant>,
    cold_ms: Vec<f64>,
    warm_ms: Vec<f64>,
    // theme-switch
    theme_stage: ThemeStage,
    theme_ms: Vec<f64>,
    theme_file: Option<ThemeFile>,
    // editor scenarios
    ed: EditorRun,
    layout: LayoutRun,
    img: ImagesRun,
    files: FilesRun,
    charts: ChartsRun,
    term: TermRun,
    web: WebRun,
    // panic-bg
    panic_at: Option<Instant>,
    error_ms: Option<f64>,
    alive_from: u64,
    /// The scenario changed state in this step: ask for a frame.
    dirty: bool,
}

const QUERY: &str = "alpha-00";
const PAUSE: Duration = Duration::from_millis(120);
const FOCUS_SETTLE: Duration = Duration::from_millis(300);
/// Settle after the first frame before a scenario starts (schema: 1 s, `idle` 5 s).
const SETTLE: Duration = Duration::from_secs(1);
const IDLE_SETTLE: Duration = Duration::from_secs(5);
const MULTI_SETTLE: Duration = Duration::from_millis(1500);
const SCENARIO_TIMEOUT: Duration = Duration::from_secs(90);
/// `scroll`: rows scrolled per second (schema).
const SCROLL_ROWS_PER_S: f64 = 2000.0;
/// `table-resize`: the column, and its width before and after (points).
const RESIZE_COLUMN: &str = "name";
const RESIZE_FROM: f32 = 240.0;
const RESIZE_TO: f32 = 400.0;
/// `table-sort`: the column sorted by the synthetic header click.
const SORT_COLUMN: &str = "price";

impl Run {
    pub fn scenario(&self) -> Scenario {
        self.scenario
    }
    pub fn started(&self) -> Instant {
        self.started
    }
    pub fn duration(&self) -> Duration {
        self.duration
    }
    pub fn first_visible(&self) -> Option<Instant> {
        self.first_visible
    }
    pub fn take_first_visible(&mut self) -> Option<Instant> {
        self.first_visible.take()
    }
    pub fn set_dirty(&mut self) {
        self.dirty = true;
    }
    pub fn ed_mut(&mut self) -> &mut EditorRun {
        &mut self.ed
    }
    pub fn layout_mut(&mut self) -> &mut LayoutRun {
        &mut self.layout
    }
    pub fn img_mut(&mut self) -> &mut ImagesRun {
        &mut self.img
    }
    pub fn files_mut(&mut self) -> &mut FilesRun {
        &mut self.files
    }
    pub fn charts_mut(&mut self) -> &mut ChartsRun {
        &mut self.charts
    }
    pub fn term_mut(&mut self) -> &mut TermRun {
        &mut self.term
    }
    pub fn web_mut(&mut self) -> &mut WebRun {
        &mut self.web
    }
    /// Starts the scenario's clock again (the trigger moved after a settle).
    pub fn restart_clock(&mut self) {
        self.started = Instant::now();
        self.first_visible = None;
    }
    /// Trigger to the first presented frame the scenario waited for (`first_visible`), in ms.
    pub fn first_visible_ms(&self) -> Value {
        since(self, self.first_visible)
    }

    fn new(scenario: Scenario, duration: Duration) -> Run {
        Run {
            scenario,
            phase: Phase::Settle,
            started: Instant::now(),
            duration,
            rss_before: None,
            tray_updates_start: 0,
            first_visible: None,
            pause_until: None,
            typed: 0,
            sent_at: None,
            latencies_ms: Vec::new(),
            done_ms: Vec::new(),
            child_idx: 0,
            child_requested: None,
            first_request: None,
            last_presented: None,
            open_each_ms: Vec::new(),
            window_stats: None,
            load_finished: None,
            load_db_ms: None,
            sort_ms: None,
            sort_finished: None,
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
            nav: 0,
            nav_started: None,
            cold_ms: Vec::new(),
            warm_ms: Vec::new(),
            theme_stage: ThemeStage::Opening,
            theme_ms: Vec::new(),
            theme_file: None,
            ed: EditorRun::new(),
            layout: LayoutRun::new(),
            img: ImagesRun::new(),
            files: FilesRun::new(),
            charts: ChartsRun::new(),
            term: TermRun::new(),
            web: WebRun::new(),
            panic_at: None,
            error_ms: None,
            alive_from: 0,
            dirty: false,
        }
    }
}

/// Starts the scenario once the first frame is up (called from the `on_ready` hook, on the UI
/// thread, through `AppHandle::update`). The work itself starts after the settle time.
pub fn begin(s: &mut State, tx: &mut Tx, scenario: Scenario) {
    let duration = Duration::from_secs_f64(s.cfg.duration_s.max(0.1));
    // The run exists before the work starts, so the async results can find it.
    let mut run = Run::new(scenario, duration);
    let settle = if scenario == Scenario::Idle {
        IDLE_SETTLE
    } else {
        SETTLE
    };
    run.pause_until = Some(Instant::now() + settle);
    s.bench = Some(run);
    reset_mark();
    tx.wake_after(settle);
}

/// The trigger: the settle time is over, start recording and start the work.
fn start_work(s: &mut State, tx: &mut Tx, run: &mut Run) {
    run.started = Instant::now();
    run.rss_before = rss_bytes();
    run.phase = Phase::Running;
    run.pause_until = None;
    match run.scenario {
        Scenario::Idle => {
            rec_start(false);
            tx.wake_after(run.duration);
        }
        Scenario::Scroll => rec_start(true),
        Scenario::Multiwindow => rec_start(true),
        Scenario::DbLoad => {
            rec_start(true);
            s.start_load();
        }
        Scenario::DbSearch => {
            run.phase = Phase::Loading;
            s.start_load();
        }
        Scenario::DbWrite => {
            rec_start(true);
            s.start_insert();
        }
        Scenario::HttpLoad => {
            rec_start(true);
            s.start_fetch(None);
        }
        Scenario::HttpConcurrent => {
            rec_start(true);
            s.start_fetch_many();
        }
        Scenario::HttpSlow => {
            rec_start(true);
            s.start_fetch(Some(2000));
        }
        Scenario::UpdateCheck => {
            rec_start(true);
            s.start_update_check_with(true);
        }
        Scenario::TableSort => {
            run.phase = Phase::Loading;
            s.start_load();
        }
        Scenario::TableResize => rec_start(true),
        Scenario::Routes | Scenario::ThemeSwitch => rec_start(false),
        Scenario::TextareaType
        | Scenario::EditorOpen
        | Scenario::EditorType
        | Scenario::EditorScroll
        | Scenario::InputLatency
        | Scenario::SidebarToggle => bench_editor::start(s, tx, run),
        Scenario::LayoutStress | Scenario::Resize => bench_layout::start(s, tx, run),
        Scenario::Images => bench_images::start(s, tx, run),
        Scenario::CsvLoad
        | Scenario::CsvSort
        | Scenario::MdLoad
        | Scenario::MdScroll
        | Scenario::FileWatch => bench_files::start(s, tx, run),
        Scenario::ChartStream | Scenario::ChartInteract => bench_charts::start(s, tx, run),
        Scenario::TermFlood | Scenario::TermEcho | Scenario::TermResize => {
            bench_term::start(s, tx, run)
        }
        Scenario::Webview => bench_web::start(s, tx, run),
        Scenario::PanicBg => {
            rec_start(false);
            reset_mark();
            run.panic_at = Some(Instant::now());
            crash::panic_in_background();
        }
        Scenario::TrayAnim => {
            rec_start(false);
            run.tray_updates_start =
                crate::tray::UPDATES.load(std::sync::atomic::Ordering::Relaxed);
            s.tray_forced = true;
            tx.wake_after(Duration::ZERO);
        }
    }
}

/// Per-frame scenario driver, called from `poll`. True when state the view reads changed.
pub fn step(s: &mut State, tx: &mut Tx) -> bool {
    let Some(mut run) = s.bench.take() else {
        return false;
    };
    if run_step(s, tx, &mut run) {
        return true;
    }
    // Event-driven scenarios (idle, db-search) draw only when state changes: a heartbeat would
    // keep a frame in flight behind the one that shows the answer, which adds about one refresh
    // interval to every keystroke (KI-004) and is not idle.
    let quiet = run.scenario.event_driven();
    if !quiet {
        // Keep drawing: one frame per display refresh, with a visible tick.
        s.beat += 1;
        tx.wake_after(Duration::ZERO);
    }
    let forced = std::mem::take(&mut run.dirty);
    s.bench = Some(run);
    !quiet || forced
}

/// A recorded and stopped window with no frames (used by the schema test).
#[cfg(test)]
pub fn stopped_window() -> Map<String, Value> {
    rec_start(true);
    rec_stop()
}

/// Builds the one JSON object of a finished scenario: the scenario's fields plus the common ones
/// of the schema.
pub fn finalize(scenario: Scenario, mut fields: Map<String, Value>) -> Value {
    let notes: Vec<String> = NOTES.with(|n| n.borrow_mut().drain(..).collect());
    let notes = std::iter::once(scenario.note().to_string())
        .chain(notes)
        .collect::<Vec<_>>()
        .join("; ");
    fields.insert("key".into(), json!("rune"));
    fields.insert("scenario".into(), json!(scenario.name()));
    fields.insert("schema".into(), json!(SCHEMA));
    fields.insert(
        "first_frame_ms".into(),
        json!(
            FIRST_FRAME_MS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .map(round2)
        ),
    );
    fields.insert("rss_bytes".into(), json!(rss_bytes()));
    fields.insert("notes".into(), json!(notes));
    Value::Object(fields)
}

pub(crate) fn emit(scenario: Scenario, fields: Map<String, Value>, tx: &mut Tx) {
    println!("{}", finalize(scenario, fields));
    use std::io::Write;
    let _ = std::io::stdout().flush();
    tx.quit();
}

pub(crate) fn fail(run: &Run, message: &str) -> ! {
    // Also on stderr: the JSON line alone leaves an empty errors log (KI-069).
    eprintln!("rune-bench: {}: {message}", run.scenario.name());
    println!(
        "{}",
        json!({"scenario": run.scenario.name(), "key": "rune", "schema": SCHEMA, "error": message})
    );
    use std::io::Write;
    let _ = std::io::stdout().flush();
    std::process::exit(1);
}

fn since(run: &Run, at: Option<Instant>) -> Value {
    at.map_or(Value::Null, |t| {
        json!(ms(t.saturating_duration_since(run.started)))
    })
}

fn run_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if run.started.elapsed() > SCENARIO_TIMEOUT + run.duration {
        fail(run, "scenario timed out");
    }
    if let Some(e) = run.error.clone() {
        fail(run, &e);
    }
    if run.phase == Phase::Settle {
        let until = run.pause_until.unwrap_or_else(Instant::now);
        if Instant::now() < until {
            tx.wake_after(until - Instant::now());
        } else {
            start_work(s, tx, run);
            // Event-driven work has nothing else that would run its first step.
            tx.wake_after(Duration::ZERO);
        }
        return false;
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
            emit(run.scenario, rec_stop(), tx);
            true
        }
        Scenario::Scroll => {
            let elapsed = run.started.elapsed();
            if elapsed >= run.duration {
                let mut f = rec_stop();
                f.insert("rows".into(), json!(s.visible_len()));
                f.insert("rows_per_s".into(), json!(SCROLL_ROWS_PER_S as u32));
                emit(run.scenario, f, tx);
                return true;
            }
            // Triangle wave over the list: down at a fixed rate, then back up.
            let rows = s.visible_len().max(1) as f64;
            let at = (elapsed.as_secs_f64() * SCROLL_ROWS_PER_S) % (2.0 * rows);
            let row = if at <= rows { at } else { 2.0 * rows - at };
            tx.scroll_to_y(crate::ui::GRID_VIEWPORT, row as f32 * ROW_H);
            false
        }
        Scenario::Multiwindow => multiwindow_step(s, tx, run),
        Scenario::Routes => routes_step(s, tx, run),
        Scenario::ThemeSwitch => theme_switch_step(s, tx, run),
        Scenario::TextareaType
        | Scenario::EditorOpen
        | Scenario::EditorType
        | Scenario::EditorScroll
        | Scenario::InputLatency
        | Scenario::SidebarToggle => bench_editor::step(s, tx, run),
        Scenario::LayoutStress | Scenario::Resize => bench_layout::step(s, tx, run),
        Scenario::Images => bench_images::step(s, tx, run),
        Scenario::CsvLoad
        | Scenario::CsvSort
        | Scenario::MdLoad
        | Scenario::MdScroll
        | Scenario::FileWatch => bench_files::step(s, tx, run),
        Scenario::ChartStream | Scenario::ChartInteract => bench_charts::step(s, tx, run),
        Scenario::TermFlood | Scenario::TermEcho | Scenario::TermResize => {
            bench_term::step(s, tx, run)
        }
        Scenario::Webview => bench_web::step(s, tx, run),
        Scenario::PanicBg => panic_step(s, tx, run),
        Scenario::TableSort => table_sort_step(s, tx, run),
        Scenario::TableResize => {
            let t = run.started.elapsed().as_secs_f32().min(1.0);
            s.table
                .set_column_width(RESIZE_COLUMN, RESIZE_FROM + (RESIZE_TO - RESIZE_FROM) * t);
            if run.started.elapsed() >= Duration::from_secs(1) {
                let mut f = rec_stop();
                f.insert("column".into(), json!(RESIZE_COLUMN));
                f.insert("from_px".into(), json!(RESIZE_FROM));
                f.insert("to_px".into(), json!(RESIZE_TO));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
        Scenario::TrayAnim => {
            let elapsed = run.started.elapsed();
            if elapsed < run.duration {
                s.progress = (elapsed.as_secs_f32() % 6.0) / 6.0;
                tx.wake_after(crate::tray::FRAME_EVERY);
                return false;
            }
            s.tray_forced = false;
            let updates = crate::tray::UPDATES.load(std::sync::atomic::Ordering::Relaxed)
                - run.tray_updates_start;
            let secs = elapsed.as_secs_f64();
            let mut f = rec_stop();
            f.insert("duration_s".into(), json!(round2(secs)));
            f.insert("animation_fps_target".into(), json!(10));
            f.insert("animation_fps".into(), json!(round2(updates as f64 / secs)));
            f.insert("tray_updates".into(), json!(updates));
            f.insert("rss_start_bytes".into(), json!(run.rss_before));
            let growth = rss_bytes()
                .zip(run.rss_before)
                .map(|(a, b)| a as i64 - b as i64);
            f.insert("rss_growth_bytes".into(), json!(growth));
            emit(run.scenario, f, tx);
            true
        }
        Scenario::DbLoad => {
            if run.load_finished.is_some() && run.first_visible.is_some() {
                let mut f = rec_stop();
                f.insert("rows".into(), json!(s.source.len()));
                f.insert("query_done_ms".into(), json!(run.load_db_ms.map(round2)));
                f.insert("rows_visible_ms".into(), since(run, run.first_visible));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
        Scenario::DbSearch => search_step(s, tx, run),
        Scenario::DbWrite => {
            if run.write_finished.is_some() && run.first_visible.is_some() {
                let mut f = rec_stop();
                f.insert("rows_inserted".into(), json!(crate::db::INSERT_ROWS));
                f.insert("write_done_ms".into(), json!(run.write_ms.map(round2)));
                f.insert("rows_visible_ms".into(), since(run, run.first_visible));
                f.insert("table_rows".into(), json!(run.write_total));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
        Scenario::HttpLoad | Scenario::HttpSlow => {
            if run.http_finished.is_some() && run.first_visible.is_some() {
                let mut f = rec_stop();
                f.insert("rows".into(), json!(run.http_rows));
                f.insert("fetch_done_ms".into(), json!(run.http_ms.map(round2)));
                f.insert("rows_visible_ms".into(), since(run, run.first_visible));
                if run.scenario == Scenario::HttpSlow {
                    f.insert("delay_ms".into(), json!(2000));
                } else {
                    f.insert("client".into(), json!("ureq"));
                }
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
        Scenario::HttpConcurrent => {
            if let (Some(_), Some((ok, errors))) = (run.http_finished, run.many) {
                let mut f = rec_stop();
                f.insert("requests".into(), json!(crate::http::MANY));
                f.insert("concurrency".into(), json!(crate::http::WORKERS));
                f.insert("all_done_ms".into(), json!(run.http_ms.map(round2)));
                f.insert("client".into(), json!("ureq"));
                f.insert("ok".into(), json!(ok));
                f.insert("errors".into(), json!(errors));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
        Scenario::UpdateCheck => {
            if let (Some(_), Some(outcome)) = (run.update_finished, run.update.clone()) {
                if let Some(e) = &outcome.error {
                    fail(run, e);
                }
                let mut f = rec_stop();
                f.insert("check_ms".into(), json!(round2(outcome.check_ms)));
                f.insert("verify_ms".into(), json!(outcome.verify_ms.map(round2)));
                f.insert(
                    "result".into(),
                    json!(if outcome.available {
                        "update_available"
                    } else {
                        "up_to_date"
                    }),
                );
                f.insert("signature_valid".into(), json!(outcome.verify_ok));
                f.insert("latest_version".into(), json!(outcome.version));
                emit(run.scenario, f, tx);
                return true;
            }
            false
        }
    }
}

/// Routes of one pass, in order (the start route, Home, is the last stop of the pass).
const ROUTE_PASS: [Route; 7] = [
    Route::Data,
    Route::Files,
    Route::Editor,
    Route::Settings,
    Route::About,
    Route::Item(1),
    Route::Home,
];
const ROUTE_PASSES: usize = 100;

/// routes: 100 passes over the routes; each navigation is timed from the call to the presented
/// frame, and the next starts after that frame. Pass 1 is cold (Home, the start route, is not
/// timed there); passes 2 to 100 are warm.
fn routes_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if let Some(started) = run.nav_started {
        let Some(at) = run.first_visible.take() else {
            tx.wake_after(THEME_POLL);
            return false;
        };
        let took = ms(at.saturating_duration_since(started));
        let (pass, stop) = (run.nav / ROUTE_PASS.len(), run.nav % ROUTE_PASS.len());
        if pass > 0 {
            run.warm_ms.push(took);
        } else if stop < ROUTE_PASS.len() - 1 {
            run.cold_ms.push(took);
        }
        run.nav += 1;
        run.nav_started = None;
    }
    if run.nav >= ROUTE_PASS.len() * ROUTE_PASSES {
        let mut f = rec_stop();
        let warm = std::mem::take(&mut run.warm_ms);
        let cold = std::mem::take(&mut run.cold_ms);
        let max = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
        f.insert("routes".into(), json!(ROUTE_PASS.len()));
        f.insert("passes".into(), json!(ROUTE_PASSES));
        f.insert("cold_visible_ms_max".into(), json!(round2(max(&cold))));
        f.insert("cold_visible_ms_each".into(), json!(cold));
        f.insert(
            "warm_visible_ms_p50".into(),
            json!(round2(percentile(&warm, 50.0))),
        );
        f.insert(
            "warm_visible_ms_p95".into(),
            json!(round2(percentile(&warm, 95.0))),
        );
        f.insert("warm_visible_ms_max".into(), json!(round2(max(&warm))));
        let after = rss_bytes();
        f.insert("rss_start_bytes".into(), json!(run.rss_before));
        f.insert("rss_after_bytes".into(), json!(after));
        f.insert(
            "rss_growth_bytes".into(),
            json!(after.zip(run.rss_before).map(|(a, b)| a as i64 - b as i64)),
        );
        emit(run.scenario, f, tx);
        return true;
    }
    reset_mark();
    mark_rows_landed();
    run.nav_started = Some(Instant::now());
    s.navigate(ROUTE_PASS[run.nav % ROUTE_PASS.len()], tx);
    run.dirty = true;
    false
}

/// panic-bg: wait for the banner, then drive 10 more frames to show the UI still presents.
fn panic_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    const ALIVE_FRAMES: u64 = 10;
    if run.error_ms.is_none() {
        let (Some(at), Some(started)) = (run.first_visible, run.panic_at) else {
            return false;
        };
        if s.crash.is_none() {
            return false;
        }
        run.error_ms = Some(ms(at.saturating_duration_since(started)));
        // From here the heartbeat drives frames, and the recorder counts the ones that arrive.
        rec_start(true);
        run.alive_from = 0;
        run.panic_at = Some(Instant::now());
    }
    // Keep the window drawing and count what reaches the screen.
    s.beat += 1;
    tx.wake_after(Duration::ZERO);
    run.dirty = true;
    let presented = REC.with(|r| r.borrow().presented);
    let alive = presented >= run.alive_from + ALIVE_FRAMES;
    let gave_up = run
        .panic_at
        .is_some_and(|at| at.elapsed() > Duration::from_secs(3));
    if !alive && !gave_up {
        return false;
    }
    let mut f = rec_stop();
    f.insert("panicked".into(), json!(true));
    f.insert("ui_alive".into(), json!(alive));
    f.insert("error_shown".into(), json!(s.crash.is_some()));
    f.insert("error_visible_ms".into(), json!(run.error_ms));
    f.insert(
        "crash_report".into(),
        json!(s.crash.as_ref().map(|c| c.banner())),
    );
    emit(run.scenario, f, tx);
    true
}

/// multiwindow: open the children one after another, each timed from its request to its first
/// presented frame, then let the app settle before reading the memory.
fn multiwindow_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if run.phase == Phase::Pause {
        if Instant::now() < run.pause_until.unwrap_or_else(Instant::now) {
            return false;
        }
        let mut f = run.window_stats.take().unwrap_or_default();
        let total = match (run.first_request, run.last_presented) {
            (Some(a), Some(b)) => ms(b.saturating_duration_since(a)),
            _ => 0.0,
        };
        f.insert("children".into(), json!(run.child_idx));
        f.insert("open_ms_each".into(), json!(run.open_each_ms));
        f.insert("open_ms_total".into(), json!(total));
        f.insert("rss_before_bytes".into(), json!(run.rss_before));
        f.insert("rss_after_bytes".into(), json!(rss_bytes()));
        emit(run.scenario, f, tx);
        return true;
    }
    let key = format!("child-{}", run.child_idx);
    match run.child_requested {
        None => {
            child_presented_reset(&key);
            let now = Instant::now();
            run.child_requested = Some(now);
            run.first_request.get_or_insert(now);
            s.open_child(tx);
        }
        Some(requested) => {
            if let Some(at) = child_presented_at(&key) {
                run.open_each_ms
                    .push(ms(at.saturating_duration_since(requested)));
                run.last_presented = Some(at);
                run.child_idx += 1;
                run.child_requested = None;
                if run.child_idx >= MAX_CHILDREN {
                    run.window_stats = Some(rec_stop());
                    run.phase = Phase::Pause;
                    run.pause_until = Some(Instant::now() + MULTI_SETTLE);
                }
            }
        }
    }
    false
}

/// table-sort: load the 100,000 rows, settle, then click the `price` header (the same handler:
/// the table shows the sort, the worker orders the rows) and time it to the presented frame.
fn table_sort_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    match run.phase {
        Phase::Loading => {
            if run.load_finished.is_some() {
                run.pause_until = Some(Instant::now() + SETTLE);
                tx.wake_after(SETTLE);
                run.phase = Phase::Focusing;
            }
        }
        Phase::Focusing => {
            let until = run.pause_until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            reset_mark();
            rec_start(true);
            run.started = Instant::now();
            run.first_visible = None;
            run.phase = Phase::Running;
            s.table.set_sort(SORT_COLUMN, rune_kit::SortDir::Ascending);
            s.start_sort(SORT_COLUMN, rune_kit::SortDir::Ascending);
        }
        Phase::Running if run.sort_finished.is_some() && run.first_visible.is_some() => {
            let mut f = rec_stop();
            f.insert("rows".into(), json!(s.source.len()));
            f.insert("column".into(), json!(SORT_COLUMN));
            f.insert("sort_done_ms".into(), json!(run.sort_ms.map(round2)));
            f.insert("rows_visible_ms".into(), since(run, run.first_visible));
            emit(run.scenario, f, tx);
            return true;
        }
        _ => {}
    }
    false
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
                rec_start(false);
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
                f.insert("final_rows".into(), json!(s.visible_len()));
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
        Phase::Settle | Phase::Running => {}
    }
    false
}

// ---- per-window marks (theme-switch) ----------------------------------------------------------

/// "The state changed, tell me when this window shows it", one per window key. The main window
/// reports through `App::on_frame_encoded` and `on_frame_presented`, each child through its own
/// `SharedWindowSpec` hooks (which are `Send`), hence the mutex.
#[derive(Clone, Copy, Default)]
struct WinMark {
    armed: bool,
    /// A frame that drew nothing new also counts: this change may not touch the window.
    unchanged_ok: bool,
    seq: Option<u64>,
    encoded_at: Option<Instant>,
    visible_at: Option<Instant>,
}

static WMARKS: Mutex<Option<HashMap<String, WinMark>>> = Mutex::new(None);

fn wmarks<R>(f: impl FnOnce(&mut HashMap<String, WinMark>) -> R) -> R {
    f(WMARKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new))
}

/// The windows a theme switch must reach: the main window and the five children.
fn window_keys() -> Vec<String> {
    std::iter::once("main".to_string())
        .chain((0..MAX_CHILDREN).map(|n| format!("child-{n}")))
        .collect()
}

/// The next drawn frame of each window shows the change that is being made right now.
fn wmark_arm(keys: &[String]) {
    wmarks(|m| {
        for key in keys {
            m.insert(
                key.clone(),
                WinMark {
                    armed: true,
                    ..WinMark::default()
                },
            );
        }
    });
}

fn wmark_clear() {
    wmarks(HashMap::clear);
}

/// Called from a window's frame-encoded hook.
pub fn wmark_encoded(key: &str, f: &FrameEncoded) {
    let drawn = f.outcome() == FrameOutcome::Drawn;
    let unchanged = f.outcome() == FrameOutcome::Unchanged;
    wmarks(|m| {
        if let Some(w) = m.get_mut(key).filter(|w| w.armed) {
            if unchanged && w.unchanged_ok {
                w.armed = false;
                w.visible_at = Some(f.at());
            }
            if !drawn {
                return;
            }
            w.armed = false;
            w.seq = Some(f.seq());
            w.encoded_at = Some(f.at());
        }
    });
}

/// Called from a window's frame-presented hook. True when this frame completed the window's mark
/// (the event-driven scenario needs a poll then).
pub fn wmark_presented(key: &str, p: &FramePresented) -> bool {
    wmarks(|m| match m.get_mut(key) {
        Some(w) if w.seq == Some(p.seq()) && w.visible_at.is_none() => {
            w.visible_at = p.presented_at().or(w.encoded_at);
            true
        }
        _ => false,
    })
}

/// When the last window showed the change, once every one has.
fn wmark_done(keys: &[String]) -> Option<Instant> {
    wmarks(|m| {
        keys.iter()
            .map(|k| m.get(k).and_then(|w| w.visible_at))
            .collect::<Option<Vec<_>>>()
            .and_then(|all| all.into_iter().max())
    })
}

/// `theme-switch` rewrites its theme file with this accent and waits for it to be on screen.
const THEME_FILE_ACCENT: &str = "#00C8FF";
static THEME_FILE_WAIT: AtomicBool = AtomicBool::new(false);

/// Called when a theme file's tokens were applied: the rewritten file of `theme-switch` arms the
/// per-window marks, so the frame that shows it is the one timed.
pub fn theme_applied(tokens: &Tokens) {
    if THEME_FILE_WAIT.load(Ordering::Relaxed)
        && tokens.accent == rune::color::hex(THEME_FILE_ACCENT)
    {
        THEME_FILE_WAIT.store(false, Ordering::Relaxed);
        // The rewritten file changes the accent only, and Rune does not present a window whose
        // pixels stay the same (a child window without focus shows no accent).
        wmark_arm(&window_keys());
        wmarks(|m| m.values_mut().for_each(|w| w.unchanged_ok = true));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThemeStage {
    /// Opening the five children, one after another.
    Opening,
    Settling,
    /// 20 switches between light and dark, each timed to every window.
    Switching,
    /// Reading a theme file, then rewriting it and waiting for the watcher.
    File,
}

struct ThemeFile {
    path: PathBuf,
    load_ms: f64,
    /// When the file was rewritten (the `file_visible_ms` start).
    written_at: Option<Instant>,
}

const THEME_SWITCHES: usize = 20;
const THEME_SETTLE: Duration = Duration::from_millis(500);
const THEME_FILE_SETTLE: Duration = Duration::from_millis(200);
/// Polls while nothing presents a frame (opening windows, waiting out a pause).
const THEME_POLL: Duration = Duration::from_millis(5);

/// theme-switch: open the five children, switch light and dark 20 times (each timed from the
/// `set_theme` call to the last window's presented frame), then time reading a theme file and a
/// rewrite of it seen through the watcher.
fn theme_switch_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    let keys = window_keys();
    match run.theme_stage {
        ThemeStage::Opening => {
            let key = format!("child-{}", run.child_idx);
            match run.child_requested {
                None => {
                    child_presented_reset(&key);
                    run.child_requested = Some(Instant::now());
                    s.open_child(tx);
                }
                Some(_) if child_presented_at(&key).is_some() => {
                    run.child_idx += 1;
                    run.child_requested = None;
                    if run.child_idx >= MAX_CHILDREN {
                        run.theme_stage = ThemeStage::Settling;
                        run.pause_until = Some(Instant::now() + THEME_SETTLE);
                    }
                }
                Some(_) => {}
            }
            tx.wake_after(THEME_POLL);
        }
        ThemeStage::Settling => {
            let until = run.pause_until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(THEME_POLL);
            } else {
                run.theme_stage = ThemeStage::Switching;
                tx.wake_after(Duration::ZERO);
            }
        }
        ThemeStage::Switching => {
            if let Some(started) = run.nav_started {
                let Some(at) = wmark_done(&keys) else {
                    tx.wake_after(THEME_POLL);
                    return false;
                };
                run.theme_ms.push(ms(at.saturating_duration_since(started)));
                run.nav_started = None;
            }
            if run.theme_ms.len() >= THEME_SWITCHES {
                wmark_clear();
                run.theme_stage = ThemeStage::File;
                tx.wake_after(Duration::ZERO);
                return false;
            }
            wmark_arm(&keys);
            run.nav_started = Some(Instant::now());
            s.toggle_dark(tx);
            run.dirty = true;
        }
        ThemeStage::File => return theme_file_step(s, tx, run, &keys),
    }
    false
}

fn theme_file_step(s: &mut State, tx: &mut Tx, run: &mut Run, keys: &[String]) -> bool {
    let Some(file) = run.theme_file.as_mut() else {
        // The cost of a theme file: read it and parse it into tokens.
        let path =
            std::env::temp_dir().join(format!("rune-bench-theme-{}.json", std::process::id()));
        if let Err(e) = std::fs::write(&path, crate::theme::HIGH_CONTRAST) {
            fail(run, &format!("cannot write {}: {e}", path.display()));
        }
        let started = Instant::now();
        if let Err(e) = crate::theme_file::load(&path) {
            fail(run, &format!("cannot read the theme file: {e}"));
        }
        let load_ms = ms(started.elapsed());
        let Some(handle) = s.handle.clone() else {
            fail(run, "no app handle for the theme file watcher");
        };
        if let Err(e) = crate::theme_file::watch(path.clone(), handle) {
            fail(run, &format!("cannot watch the theme file: {e}"));
        }
        run.theme_file = Some(ThemeFile {
            path,
            load_ms,
            written_at: None,
        });
        run.pause_until = Some(Instant::now() + THEME_FILE_SETTLE);
        tx.wake_after(THEME_FILE_SETTLE);
        return false;
    };
    let Some(written) = file.written_at else {
        let until = run.pause_until.unwrap_or_else(Instant::now);
        if Instant::now() < until {
            tx.wake_after(until - Instant::now());
            return false;
        }
        // Rewrite the file with another accent; the watcher's update arms the window marks.
        THEME_FILE_WAIT.store(true, Ordering::Relaxed);
        file.written_at = Some(Instant::now());
        let changed = crate::theme::HIGH_CONTRAST.replace("#FFD60A", THEME_FILE_ACCENT);
        if let Err(e) = std::fs::write(&file.path, changed) {
            fail(run, &format!("cannot rewrite the theme file: {e}"));
        }
        return false;
    };
    let Some(at) = wmark_done(keys) else {
        tx.wake_after(THEME_POLL);
        return false;
    };
    let _ = std::fs::remove_file(&file.path);
    let mut f = rec_stop();
    let mut each = std::mem::take(&mut run.theme_ms);
    f.insert("windows".into(), json!(keys.len()));
    f.insert("switches".into(), json!(each.len()));
    f.insert(
        "switch_visible_ms_p50".into(),
        json!(round2(percentile(&each, 50.0))),
    );
    each.sort_by(f64::total_cmp);
    f.insert(
        "switch_visible_ms_max".into(),
        json!(each.last().copied().unwrap_or(0.0)),
    );
    f.insert("switch_visible_ms_each".into(), json!(each));
    f.insert("file_load_ms".into(), json!(file.load_ms));
    f.insert(
        "file_visible_ms".into(),
        json!(ms(at.saturating_duration_since(written))),
    );
    emit(run.scenario, f, tx);
    true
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
    crate::app::track_window(window);
    log::info!("window opened: {}", window.key());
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
    "tray-only",
    "about",
    "editor",
    "layout",
    "layout-rtl",
    "images",
    "crash",
    "files-csv",
    "files-md",
    "charts",
    "terminal",
    "webview",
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
        "tray-only" => s.set_hide_dock(true),
        "about" => crate::about::open(s, tx),
        "layout" | "layout-rtl" => {
            s.layout_rtl = name == "layout-rtl";
            s.open_layout(tx);
        }
        "images" => s.open_images(tx),
        "charts" => s.open_charts(tx),
        "webview" => s.open_web(tx),
        "terminal" => {
            s.open_terminal(tx);
            // `ls -la` with colors, then a prompt, so the screenshot does not depend on the shell
            // setup of whoever runs it.
            s.terminal.pending = Some(crate::terminal_ui::Command::Program(
                "/bin/sh".into(),
                vec!["-c".into(), TERMINAL_STATE.into()],
            ));
        }
        "files-csv" | "files-md" => {
            let csv = name == "files-csv";
            let file = if csv { "data.csv" } else { "doc.md" };
            let dir = crate::editor::fixture_dir(s.cfg.fixtures.as_deref(), "files", file);
            s.files.then_sort = csv.then_some("name");
            if let Some(path) = dir.map(|d| d.join(file)) {
                s.open_path(path, tx);
            }
        }
        "crash" => crash::panic_in_background(),
        "editor" => {
            s.editor.tab = crate::editor::Tab::Code;
            s.open_editor(tx);
        }
        // Native menus and the tray menu cannot be opened from app code: the state is the main
        // window ready (File > Recent has entries), and the script clicks the menu bar / tray item.
        "menu-app" | "menu-file" | "tray" => {
            for label in ["New Window", "Load from DB", "Fetch from HTTP"] {
                s.note_recent(label);
            }
            settle = Duration::from_millis(600);
        }
        _ => {}
    }
    s.state_run = Some(StateRun {
        name: name.to_string(),
        ready_at: Instant::now() + settle,
        announced: false,
    });
    tx.wake_after(settle);
}

/// What `--state=terminal` runs, the same in every app: a listing with colors, a line of text
/// styles, a line of ANSI colors, and a prompt.
const TERMINAL_STATE: &str = "CLICOLOR_FORCE=1 ls -laG /usr; \
    printf '\\033[38;2;255;100;0mtrue color\\033[0m \\033[1mbold\\033[0m \\033[4munderline\\033[0m \\033[7minverse\\033[0m\\n'; \
    printf 'ansi:'; for c in 1 2 3 4 5 6; do printf ' \\033[3%sm%s\\033[0m' $c color$c; done; printf '\\n$ '; exec cat";

/// Driven from `poll`: prints `STATE_READY` once the state has settled.
pub fn state_step(s: &mut State, tx: &mut Tx) -> bool {
    let loading = s.loading
        || s.editor.load == crate::editor::Load::Loading
        || s.images.load == crate::images::Load::Decoding
        || s.files.load == crate::files::Load::Loading
        || s.charts.load == crate::charts::Load::Loading
        || s.terminal.pending.is_some()
        || (s.web.window_open
            && !(s.web.loaded_at.is_some() && s.web.js_to_rust_ok && s.web.rust_to_js_ok)
            && s.web.error.is_none());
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
        s.open_row_context_menu(tx, 3, (260.0, 230.0));
    }
    true
}
