//! Scenario runner: `--scenario=<name>` drives the app through one scripted run, prints one
//! JSON line with the metrics and exits. The scripted actions call the same methods the buttons
//! call (`start_query`, `start_insert`, `ui.open_window`, ...); typing is simulated by setting
//! the search string, because a windowed cpui app cannot inject key events.

use std::time::{Duration, Instant};

use cpui::Ui;
use serde_json::{Map, Value, json};

use crate::app::{Bench, child_options, child_window};
use crate::cli::{Scenario, State};
use crate::cmd::Cmd;
use crate::metrics::{self, ms};

/// Time between the first frame and the first scripted action.
const SETTLE: Duration = Duration::from_millis(500);
/// A scenario that has not finished by now is aborted with exit status 1.
const TIMEOUT: Duration = Duration::from_secs(120);
const SEARCH_QUERIES: [&str; 8] = [
    "a", "al", "alp", "alph", "alpha", "alpha-", "alpha-0", "alpha-00",
];
const SLOW_DELAY_MS: u32 = 2000;

pub struct Run {
    pub kind: Scenario,
    t0: Instant,
    stage: u32,
    stage_at: Instant,
    mark: Option<Instant>,
    index: usize,
    data: Map<String, Value>,
    list: Vec<Value>,
    cpu0: f64,
    rss_probe: Option<u64>,
    cpu_probe: Option<(f64, Instant)>,
    finished: bool,
}

impl Run {
    fn new(kind: Scenario) -> Run {
        let now = Instant::now();
        Run {
            kind,
            t0: now,
            stage: 0,
            stage_at: now,
            mark: None,
            index: 0,
            data: Map::new(),
            list: Vec::new(),
            cpu0: metrics::cpu_seconds(),
            rss_probe: None,
            cpu_probe: None,
            finished: false,
        }
    }

    fn goto(&mut self, stage: u32) {
        self.stage = stage;
        self.stage_at = Instant::now();
    }
}

/// Progress of a `--state=<name>` run.
pub struct StateRun {
    stage: u32,
    stage_at: Instant,
    opened: usize,
}

impl Bench {
    /// Starts a `--state` run: theme, data, windows, then `STATE_READY`.
    pub fn begin_state(&mut self) {
        if self.cfg.state.is_none() && self.cfg.dark.is_none() {
            return;
        }
        self.state_run = Some(StateRun {
            stage: 0,
            stage_at: Instant::now(),
            opened: 0,
        });
    }

    /// Called from the main window's `ui`. Stays quiet once the state is ready.
    pub fn state_step(&mut self, ui: &mut Ui<'_>) {
        let Some(run) = &self.state_run else { return };
        let (stage, age) = (run.stage, run.stage_at.elapsed());
        let state = self.cfg.state;
        ui.request_repaint();
        let goto = |bench: &mut Bench, stage: u32| {
            if let Some(run) = bench.state_run.as_mut() {
                run.stage = stage;
                run.stage_at = Instant::now();
            }
        };
        match stage {
            0 if age >= SETTLE => {
                if let Some(dark) = self.cfg.dark {
                    self.set_appearance(if dark {
                        cpui::Appearance::Dark
                    } else {
                        cpui::Appearance::Light
                    });
                }
                let wants_data = !matches!(state, Some(State::Fonts) | None);
                if wants_data && self.cfg.db.is_some() {
                    self.start_query(None);
                    goto(self, 1);
                } else {
                    goto(self, 2);
                }
            }
            1 => {
                let loaded = self
                    .track
                    .as_ref()
                    .is_some_and(|t| t.done.is_some() && t.visible.is_some());
                if loaded {
                    goto(self, 2);
                }
            }
            2 => match state {
                Some(State::Children) => {
                    let opened = self.state_run.as_ref().map_or(0, |r| r.opened);
                    if opened >= 3 {
                        goto(self, 3);
                    } else if opened == 0 || self.child_first_ui[opened - 1].is_some() {
                        self.apply_cmd(Cmd::OpenChild, ui);
                        if let Some(run) = self.state_run.as_mut() {
                            run.opened += 1;
                        }
                    }
                }
                Some(State::Fonts) => {
                    if !self.fonts_seen {
                        if age >= Duration::from_millis(50) {
                            self.apply_cmd(Cmd::ShowFonts, ui);
                        }
                    } else {
                        goto(self, 3);
                    }
                }
                Some(State::Context) => {
                    self.selected = 2;
                    goto(self, 3);
                }
                _ => goto(self, 3),
            },
            3 if age >= Duration::from_millis(800) => {
                println!("STATE_READY");
                crate::flush_stdout();
                self.state_run = None;
            }
            _ => {}
        }
    }
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

impl Bench {
    /// Called from the first `update`, right after the first frame.
    pub fn begin_scenario(&mut self) {
        let Some(kind) = self.cfg.scenario else {
            return;
        };
        let needs_db = matches!(
            kind,
            Scenario::DbLoad | Scenario::DbSearch | Scenario::DbWrite
        );
        if needs_db && self.cfg.db.is_none() {
            fail("--scenario needs --db=<path>");
        }
        if kind == Scenario::UpdateCheck && self.cfg.update_url.is_none() {
            fail("--scenario=update-check needs --update-url=<url>");
        }
        self.scenario = Some(Run::new(kind));
        if kind == Scenario::Idle {
            // The idle scenario draws nothing, so two wake-ups from a timer thread are what
            // run `update` to take the probes and to end the run.
            if let Some(waker) = self.waker.clone() {
                let duration = self.cfg.duration;
                let probe = duration.min(5.0);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs_f64(probe));
                    waker.wake();
                    std::thread::sleep(Duration::from_secs_f64(duration - probe));
                    waker.wake();
                });
            }
        }
    }

    /// Idle scenario, called from `update`.
    pub fn idle_step(&mut self) {
        let duration = self.cfg.duration;
        let Some(run) = self.scenario.as_mut() else {
            return;
        };
        if run.kind != Scenario::Idle || run.finished {
            return;
        }
        let mut probed = false;
        let elapsed = run.t0.elapsed().as_secs_f64();
        let probe_at = duration.min(5.0);
        if run.rss_probe.is_none() && elapsed >= probe_at - 0.01 {
            run.rss_probe = metrics::rss_bytes();
            run.cpu_probe = Some((metrics::cpu_seconds(), Instant::now()));
            probed = true;
        }
        if elapsed >= duration - 0.01 {
            let cpu_total = metrics::cpu_seconds() - run.cpu0;
            let mut extra = Map::new();
            extra.insert("duration_s".into(), json!(duration));
            extra.insert("rss_bytes_at_5s".into(), json!(run.rss_probe));
            extra.insert("cpu_seconds".into(), json!(round3(cpu_total)));
            extra.insert(
                "cpu_percent".into(),
                json!(round3(cpu_total / elapsed * 100.0)),
            );
            if let Some((cpu_at_probe, at)) = run.cpu_probe
                && duration > 5.0
            {
                let window = at.elapsed().as_secs_f64();
                let cpu = metrics::cpu_seconds() - cpu_at_probe;
                extra.insert(
                    "cpu_percent_after_5s".into(),
                    json!(round3(cpu / window * 100.0)),
                );
            }
            self.finish(None, extra);
        }
        if probed {
            self.trace_tray();
        }
    }

    /// With `CPUI_BENCH_TRACE` set, prints where the tray status item is on screen.
    fn trace_tray(&self) {
        if std::env::var_os("CPUI_BENCH_TRACE").is_some() {
            let rect = self.tray_screen_rect();
            eprintln!("tray: status item screen rect after 5 s {rect:?}");
        }
    }

    /// Frame-driven scenarios, called from the main window's `ui`.
    pub fn scenario_step(&mut self, ui: &mut Ui<'_>) {
        let Some(run) = &self.scenario else { return };
        if run.kind == Scenario::Idle || run.finished {
            return;
        }
        let (kind, stage) = (run.kind, run.stage);
        let settled = run.stage_at.elapsed() >= SETTLE;
        if run.t0.elapsed() > TIMEOUT {
            fail("scenario timed out");
        }
        ui.request_repaint();
        let now = Instant::now();
        match (kind, stage) {
            (Scenario::Idle, _) => {}

            // Scroll the 10,000-row list to the end at a constant speed.
            (Scenario::Scroll, 0) if settled => {
                self.frames.start();
                let run = self.run();
                run.mark = Some(now);
                run.goto(1);
            }
            (Scenario::Scroll, 1) => {
                let started = self.run().mark.unwrap_or(now);
                let elapsed = now.duration_since(started).as_secs_f64();
                let last = crate::data::PLACEHOLDER_ROWS - 1;
                let target = ((elapsed / self.cfg.duration) * last as f64) as usize;
                self.scroll_target = Some(target.min(last));
                if elapsed >= self.cfg.duration {
                    let mut extra = Map::new();
                    extra.insert("rows".into(), json!(last + 1));
                    extra.insert("duration_s".into(), json!(self.cfg.duration));
                    extra.insert(
                        "rows_per_second".into(),
                        json!(round3(last as f64 / self.cfg.duration)),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // Open five child windows one after the other.
            (Scenario::Multiwindow, 0) if run_age(&self.scenario) >= Duration::from_secs(1) => {
                let rss = metrics::rss_bytes();
                let run = self.run();
                run.data.insert("rss_main_only_bytes".into(), json!(rss));
                run.index = 0;
                run.goto(1);
            }
            (Scenario::Multiwindow, 1) => {
                let n = self.run().index as u32 + 1;
                ui.open_window(child_window(n), child_options(n));
                let run = self.run();
                run.mark = Some(now);
                run.goto(2);
            }
            (Scenario::Multiwindow, 2) => {
                let index = self.run().index;
                if self.child_first_ui[index].is_some() {
                    let run = self.run();
                    let opened = now.duration_since(run.mark.unwrap_or(now));
                    run.list.push(json!(ms(opened)));
                    run.index += 1;
                    let next = if run.index >= crate::app::MAX_CHILDREN as usize {
                        3
                    } else {
                        1
                    };
                    run.goto(next);
                }
            }
            (Scenario::Multiwindow, 3) if settled_for(&self.scenario, Duration::from_secs(1)) => {
                let rss = metrics::rss_bytes();
                let run = self.run();
                let total: f64 = run.list.iter().filter_map(Value::as_f64).sum();
                let mut extra = std::mem::take(&mut run.data);
                extra.insert("children".into(), json!(run.list.len()));
                extra.insert(
                    "open_ms".into(),
                    Value::Array(std::mem::take(&mut run.list)),
                );
                extra.insert("open_total_ms".into(), json!(round3(total)));
                extra.insert("rss_with_children_bytes".into(), json!(rss));
                extra.insert(
                    "vibrancy_applied".into(),
                    json!(self.vibrancy.iter().filter(|v| **v).count()),
                );
                self.finish(Some(ui), extra);
            }

            // db-load: click Load, measure until the rows are painted.
            (Scenario::DbLoad, 0) if settled => {
                self.frames.start();
                self.start_query(None);
                self.run().goto(1);
            }
            (Scenario::DbLoad, 1) => {
                if let Some(extra) = self.query_summary() {
                    self.finish(Some(ui), extra);
                }
            }

            // db-search: load everything, then type "alpha-00" one character at a time.
            (Scenario::DbSearch, 0) if settled => {
                self.start_query(None);
                self.run().goto(1);
            }
            (Scenario::DbSearch, 1) => {
                if self.query_summary().is_some() {
                    self.run().goto(2);
                }
            }
            (Scenario::DbSearch, 2) if settled => {
                self.frames.start();
                self.run().goto(3);
            }
            (Scenario::DbSearch, 3) => {
                let index = self.run().index;
                self.search = SEARCH_QUERIES[index].to_string();
                self.on_search_changed();
                self.run().goto(4);
            }
            (Scenario::DbSearch, 4) => {
                if let Some(mut summary) = self.query_summary() {
                    let index = self.run().index;
                    summary.insert("query".into(), json!(SEARCH_QUERIES[index]));
                    let run = self.run();
                    run.list.push(Value::Object(summary));
                    run.index += 1;
                    run.goto(5);
                }
            }
            (Scenario::DbSearch, 5)
                if run_stage_age(&self.scenario) >= Duration::from_millis(100) =>
            {
                if self.run().index < SEARCH_QUERIES.len() {
                    self.run().goto(3);
                } else {
                    let run = self.run();
                    let keystrokes = std::mem::take(&mut run.list);
                    let field = |name: &str| -> Vec<f64> {
                        keystrokes.iter().filter_map(|k| k[name].as_f64()).collect()
                    };
                    let first = field("first_rows_ms");
                    let visible = field("first_rows_visible_ms");
                    let done = field("done_ms");
                    let mut extra = Map::new();
                    for (name, values) in
                        [("update", &first), ("visible", &visible), ("done", &done)]
                    {
                        extra.insert(
                            format!("keystroke_to_{name}_ms_p50"),
                            json!(round3(metrics::percentile(values, 50.0))),
                        );
                        extra.insert(
                            format!("keystroke_to_{name}_ms_p95"),
                            json!(round3(metrics::percentile(values, 95.0))),
                        );
                        extra.insert(
                            format!("keystroke_to_{name}_ms_max"),
                            json!(round3(values.iter().copied().fold(0.0, f64::max))),
                        );
                    }
                    extra.insert("keystrokes".into(), Value::Array(keystrokes));
                    self.finish(Some(ui), extra);
                }
            }

            // db-write: click "Insert 10k", measure until the worker reports back.
            (Scenario::DbWrite, 0) if settled => {
                self.frames.start();
                self.start_insert();
                let run = self.run();
                run.mark = Some(now);
                run.goto(1);
            }
            (Scenario::DbWrite, 1) => {
                if let Some(done) = &self.insert_done {
                    let (at, inserted, insert_ms) = (done.at, done.inserted, done.insert_ms);
                    let started = self.run().mark.unwrap_or(now);
                    let mut extra = Map::new();
                    extra.insert("inserted".into(), json!(inserted));
                    extra.insert("insert_ms".into(), json!(round3(insert_ms)));
                    extra.insert(
                        "click_to_done_ms".into(),
                        json!(ms(at.duration_since(started))),
                    );
                    extra.insert("table_rows".into(), json!(self.table_rows));
                    self.finish(Some(ui), extra);
                }
            }

            // http-load and http-slow: click "Fetch", measure until the rows are painted.
            (Scenario::HttpLoad | Scenario::HttpSlow, 0) if settled => {
                self.frames.start();
                let delay = (kind == Scenario::HttpSlow).then_some(SLOW_DELAY_MS);
                self.start_http_items(delay);
                self.run().goto(1);
            }
            (Scenario::HttpLoad | Scenario::HttpSlow, 1) => {
                if let Some(error) = &self.http_error {
                    fail(&format!("http error: {error}"));
                }
                if let Some(track) = &self.http_track
                    && let Some(visible) = track.visible
                {
                    let mut extra = Map::new();
                    extra.insert("rows".into(), json!(track.rows));
                    extra.insert("bytes".into(), json!(track.bytes));
                    extra.insert("fetch_ms".into(), json!(round3(track.fetch_ms)));
                    extra.insert("parse_ms".into(), json!(round3(track.parse_ms)));
                    extra.insert(
                        "first_rows_visible_ms".into(),
                        json!(ms(visible.duration_since(track.requested))),
                    );
                    if kind == Scenario::HttpSlow {
                        extra.insert("delay_ms".into(), json!(SLOW_DELAY_MS));
                    }
                    self.finish(Some(ui), extra);
                }
            }

            // http-concurrent: click "Fetch 100", measure until all 100 answered.
            (Scenario::HttpConcurrent, 0) if settled => {
                self.frames.start();
                self.start_http_many();
                self.run().goto(1);
            }
            (Scenario::HttpConcurrent, 1) => {
                let progress = &self.progress;
                if let (Some(started), Some(finished)) = (progress.started, progress.finished) {
                    if progress.failed > 0 {
                        fail(&format!(
                            "http error: {} requests failed ({:?})",
                            progress.failed, self.http_error
                        ));
                    }
                    let mut extra = Map::new();
                    extra.insert("requests".into(), json!(progress.total));
                    extra.insert("ok".into(), json!(progress.done));
                    extra.insert("failed".into(), json!(progress.failed));
                    extra.insert("bytes".into(), json!(progress.bytes));
                    extra.insert("pool_size".into(), json!(crate::http::POOL_SIZE));
                    extra.insert(
                        "total_ms".into(),
                        json!(ms(finished.duration_since(started))),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // update-check: click "Check for updates", measure until the result is in.
            (Scenario::UpdateCheck, 0) if settled => {
                self.frames.start();
                self.start_update_check();
                self.run().goto(1);
            }
            (Scenario::UpdateCheck, 1) => {
                if let (Some(requested), Some((at, report))) =
                    (self.update_requested, &self.update_report)
                {
                    let mut extra = Map::new();
                    extra.insert("status".into(), json!(report.status.label()));
                    extra.insert("manifest_ms".into(), json!(round3(report.manifest_ms)));
                    extra.insert("verify_ms".into(), json!(report.verify_ms.map(round3)));
                    extra.insert("total_ms".into(), json!(ms(at.duration_since(requested))));
                    let failed = matches!(report.status, crate::update::Status::Failed(_));
                    if failed {
                        fail(&format!("update check failed: {}", report.status.label()));
                    }
                    self.finish(Some(ui), extra);
                }
            }
            _ => {}
        }
    }

    fn run(&mut self) -> &mut Run {
        self.scenario.as_mut().expect("a scenario is running")
    }

    /// Timing of the latest query once its rows are applied and painted.
    fn query_summary(&self) -> Option<Map<String, Value>> {
        let track = self.track.as_ref()?;
        let (done_at, total, query_ms) = track.done?;
        let first = track.first_update?;
        let visible = track.visible?;
        if self.db_status.starts_with("database error") {
            fail(&self.db_status);
        }
        let mut map = Map::new();
        map.insert("rows".into(), json!(total));
        map.insert("query_ms".into(), json!(round3(query_ms)));
        map.insert(
            "first_rows_ms".into(),
            json!(ms(first.duration_since(track.requested))),
        );
        map.insert(
            "first_rows_visible_ms".into(),
            json!(ms(visible.duration_since(track.requested))),
        );
        map.insert(
            "done_ms".into(),
            json!(ms(done_at.duration_since(track.requested))),
        );
        Some(map)
    }

    /// Prints the JSON line and asks the app to quit.
    fn finish(&mut self, ui: Option<&mut Ui<'_>>, extra: Map<String, Value>) {
        let first_frame_ms = self.first_frame_ms;
        let kind = match &mut self.scenario {
            Some(run) => {
                run.finished = true;
                run.kind
            }
            None => return,
        };
        let mut out = Map::new();
        out.insert("framework".into(), json!("cpui"));
        out.insert("scenario".into(), json!(kind.name()));
        out.insert("first_frame_ms".into(), json!(first_frame_ms.map(round3)));
        out.insert("start_basis".into(), json!(metrics::start_basis()));
        out.extend(extra);
        if self.frames.is_started() {
            out.extend(self.frames.stats(self.refresh_ms));
        }
        out.insert("rss_bytes".into(), json!(metrics::rss_bytes()));
        out.insert(
            "cpu_seconds_total".into(),
            json!(round3(metrics::cpu_seconds())),
        );
        println!("{}", Value::Object(out));
        crate::flush_stdout();
        self.want_quit = true;
        if let Some(ui) = ui {
            ui.quit();
        }
    }
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn run_age(run: &Option<Run>) -> Duration {
    run.as_ref().map_or(Duration::ZERO, |run| run.t0.elapsed())
}

fn run_stage_age(run: &Option<Run>) -> Duration {
    run.as_ref()
        .map_or(Duration::ZERO, |run| run.stage_at.elapsed())
}

fn settled_for(run: &Option<Run>, wait: Duration) -> bool {
    run_stage_age(run) >= wait
}
