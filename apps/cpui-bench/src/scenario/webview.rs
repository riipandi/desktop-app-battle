//! The `webview` scenario and state: the web view replaces the page of the main window, opens
//! `https://browserleaks.com/webgl` (this needs the internet, unlike the other scenarios) and is
//! timed from the open request to the page's `load` event, while the native UI keeps drawing.

use std::time::{Duration, Instant};

use cpui::Ui;
use serde_json::{Map, Value, json};

use super::{SETTLE, fail, run_stage_age};
use crate::app::{Bench, MAIN_TITLE};
use crate::cli::Scenario;
use crate::metrics::{self, ms};
use crate::webview::START_URL;

/// The page may take this long to load.
const LOAD_TIMEOUT: Duration = Duration::from_secs(60);
/// After the load, the messages get this long to arrive.
const MESSAGE_WAIT: Duration = Duration::from_secs(6);

/// WebKit's helper processes (`com.apple.WebKit.WebContent`, `.Networking`, `.GPU`) are XPC
/// services, not children of the app, so they are counted by name across the machine: the count
/// and their resident memory. Another browser running at the same time is counted too.
pub fn webkit_helpers() -> (usize, u64) {
    let Ok(output) = std::process::Command::new("ps")
        .args(["-axo", "rss=,comm="])
        .output()
    else {
        return (0, 0);
    };
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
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

impl Bench {
    pub(super) fn web_scenario(
        &mut self,
        ui: &mut Ui<'_>,
        kind: Scenario,
        stage: u32,
        settled: bool,
        now: Instant,
    ) -> bool {
        match (kind, stage) {
            (Scenario::Webview, 0) if settled => {
                let (helpers, helper_bytes) = webkit_helpers();
                let run = self.run();
                run.rss_before = metrics::rss_bytes();
                run.rows = helpers;
                run.base = helper_bytes;
                self.web.in_main = true;
                self.web.window_title = MAIN_TITLE.to_string();
                self.begin_window();
                self.run().mark = Some(now);
                self.run().goto(1);
            }
            (Scenario::Webview, 1) => {
                if let Some(error) = &self.web.error {
                    fail(&format!("the web view could not open: {error}"));
                }
                if self.web.loaded_at.is_some() {
                    // The measured window (the native UI's frames) ends at the load event.
                    self.end_window();
                    let start = self.run().mark.unwrap_or(now);
                    let load = self
                        .web
                        .loaded_at
                        .map_or(0.0, |at| ms(at.saturating_duration_since(start)));
                    self.run().mark_ms = load;
                    self.run().goto(2);
                } else if run_stage_age(&self.scenario) > LOAD_TIMEOUT {
                    fail("the page did not finish loading within 60 s");
                }
            }
            (Scenario::Webview, 2) => {
                let both = self.web.js_to_rust_ok && self.web.rust_to_js_ok;
                let age = run_stage_age(&self.scenario);
                if (both && age >= SETTLE) || age > MESSAGE_WAIT {
                    let (helpers, helper_bytes) = webkit_helpers();
                    let before = (self.run().rows, self.run().base);
                    let load = self.run().mark_ms;
                    let rss_before = self.run_ref_rss_before();
                    let mut extra = Map::new();
                    extra.insert("url".into(), json!(START_URL));
                    extra.insert("embedded".into(), json!(self.web.has_view()));
                    extra.insert("load_ms".into(), json!(load));
                    extra.insert("rss_before_bytes".into(), json!(rss_before));
                    extra.insert("rss_after_bytes".into(), json!(metrics::rss_bytes()));
                    extra.insert("processes_before".into(), json!(1 + before.0));
                    extra.insert("processes_after".into(), json!(1 + helpers));
                    extra.insert("js_to_rust_ok".into(), json!(self.web.js_to_rust_ok));
                    extra.insert("rust_to_js_ok".into(), json!(self.web.rust_to_js_ok));
                    extra.insert("helpers_rss_before_bytes".into(), json!(before.1));
                    extra.insert("helpers_rss_after_bytes".into(), json!(helper_bytes));
                    extra.insert(
                        "webgl_renderer".into(),
                        self.web.webgl.clone().map_or(Value::Null, Value::String),
                    );
                    self.run().notes.push(
                        "a wry WKWebView is added as a child view of the main window's content \
                         view over an empty area of the layout; load_ms runs from the scenario's \
                         request to the page load event and the frame fields cover that span; \
                         rss_*_bytes are the app only, helpers_rss_* the WebKit XPC helpers \
                         counted by name across the machine (another browser would be counted \
                         too); processes_* are 1 plus those helpers"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }
            _ => return false,
        }
        true
    }

    /// The `webview` state: the Web View window with the page loaded and both messages seen.
    pub(super) fn web_state_ready(&self) -> bool {
        self.web.error.is_some()
            || (self.web.loaded_at.is_some() && self.web.js_to_rust_ok && self.web.rust_to_js_ok)
    }
}
