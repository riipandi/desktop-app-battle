//! The `webview` scenario (docs/scenario-schema.md): the web view replaces the page of the main
//! window, opens `https://browserleaks.com/webgl` (this needs the internet, unlike the other
//! scenarios) and is timed from the open request to the page's `load` event, while the native UI
//! keeps drawing.

use std::time::{Duration, Instant};

use rune::Tx;
use serde_json::{Map, Value, json};

use crate::app::State;
use crate::bench::{self, Run, Scenario, round2};
use crate::web::START_URL;

/// The page may take this long to load.
const LOAD_TIMEOUT: Duration = Duration::from_secs(60);
/// After the load, the messages get this long to arrive.
const MESSAGE_WAIT: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Open,
    Load,
    Messages,
}

pub struct WebRun {
    stage: Stage,
    trigger: Option<Instant>,
    helpers_before: (usize, u64),
    rss_before: Option<u64>,
    frames: Option<Map<String, Value>>,
    load_ms: Option<f64>,
    loaded: Option<Instant>,
}

impl WebRun {
    pub fn new() -> WebRun {
        WebRun {
            stage: Stage::Open,
            trigger: None,
            helpers_before: (0, 0),
            rss_before: None,
            frames: None,
            load_ms: None,
            loaded: None,
        }
    }
}

/// WebKit's helper processes (`com.apple.WebKit.WebContent`, `.Networking`, `.GPU`) are XPC
/// services, not children of the app, so they are counted by name across the machine: the count and
/// their resident memory. Another browser running at the same time is counted too.
pub fn webkit_helpers() -> (usize, u64) {
    let Ok(output) = std::process::Command::new("ps")
        .args(["-axo", "rss=,comm="])
        .output()
    else {
        return (0, 0);
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains("com.apple.WebKit."))
        .fold((0, 0), |(count, bytes), line| {
            let kb: u64 = line
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            (count + 1, bytes + kb * 1024)
        })
}

pub fn start(s: &mut State, tx: &mut Tx, run: &mut Run) {
    let w = run.web_mut();
    w.helpers_before = webkit_helpers();
    w.rss_before = bench::rss_bytes();
    w.trigger = Some(Instant::now());
    w.stage = Stage::Load;
    bench::rec_start(true);
    s.web.scene = true;
    run.set_dirty();
    tx.wake_after(Duration::ZERO);
}

/// Per-poll driver; true when the scenario finished.
pub fn step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if let Some(e) = &s.web.error {
        let e = e.clone();
        bench::fail(run, &format!("the web view could not open: {e}"));
    }
    let trigger = run.web_mut().trigger.unwrap_or_else(Instant::now);
    match run.web_mut().stage {
        Stage::Open => false,
        Stage::Load => {
            if let Some(at) = s.web.loaded_at {
                // The measured window (the native UI's frames) ends at the load event.
                let frames = bench::rec_stop();
                let w = run.web_mut();
                w.frames = Some(frames);
                w.loaded = Some(Instant::now());
                w.load_ms = Some(round2(
                    at.saturating_duration_since(trigger).as_secs_f64() * 1000.0,
                ));
                w.stage = Stage::Messages;
            } else if trigger.elapsed() > LOAD_TIMEOUT {
                bench::fail(run, "the page did not finish loading within 60 s");
            }
            false
        }
        Stage::Messages => {
            let both = s.web.js_to_rust_ok && s.web.rust_to_js_ok;
            let waited = run.web_mut().loaded.map_or(Duration::ZERO, |t| t.elapsed());
            if !(both && waited >= Duration::from_secs(1)) && waited < MESSAGE_WAIT {
                return false;
            }
            let (helpers, helper_bytes) = webkit_helpers();
            let w = run.web_mut();
            let (before, rss_before, load_ms) = (w.helpers_before, w.rss_before, w.load_ms);
            let mut f = w.frames.take().unwrap_or_default();
            f.insert("url".into(), json!(START_URL));
            f.insert("embedded".into(), json!(s.web.has_view()));
            f.insert("load_ms".into(), json!(load_ms));
            f.insert("rss_before_bytes".into(), json!(rss_before));
            f.insert("rss_after_bytes".into(), json!(bench::rss_bytes()));
            f.insert("processes_before".into(), json!(1 + before.0));
            f.insert("processes_after".into(), json!(1 + helpers));
            f.insert("js_to_rust_ok".into(), json!(s.web.js_to_rust_ok));
            f.insert("rust_to_js_ok".into(), json!(s.web.rust_to_js_ok));
            f.insert("helpers_rss_before_bytes".into(), json!(before.1));
            f.insert("helpers_rss_after_bytes".into(), json!(helper_bytes));
            f.insert("webgl_renderer".into(), json!(s.web.webgl));
            bench::emit(Scenario::Webview, f, tx);
            true
        }
    }
}
