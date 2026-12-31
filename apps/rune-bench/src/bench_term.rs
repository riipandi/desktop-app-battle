//! The terminal scenarios (docs/scenario-schema.md): `term-flood` (10 MB of `cat` output through
//! the engine), `term-echo` (100 keys echoed by a PTY) and `term-resize` (reflow of 10,000
//! scrollback lines). The terminal fills the main window; the engine is rio-vt as in the app.

use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, Mods, Tx};
use serde_json::json;

use crate::app::State;
use crate::bench::{self, Run, Scenario, percentile, round2};
use crate::editor::fixture_dir;
use crate::terminal::SCROLLBACK;
use crate::terminal_ui::Command;
use crate::workload;

const KEYS: usize = 100;
const KEY_GAP: Duration = Duration::from_millis(100);
const SETTLE: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(2);
/// `term-flood`: the fixture cat'ed through the terminal.
const FLOOD_BYTES: u64 = 10_485_760;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Start,
    Wait,
    Settle,
    Send,
    Echo,
    Gap,
    Final,
}

pub struct TermRun {
    stage: Stage,
    until: Option<Instant>,
    sent_at: Option<Instant>,
    sent: usize,
    latencies: Vec<f64>,
    trigger: Option<Instant>,
    from: String,
    rss_full: Option<u64>,
}

impl TermRun {
    pub fn new() -> TermRun {
        TermRun {
            stage: Stage::Start,
            until: None,
            sent_at: None,
            sent: 0,
            latencies: Vec::new(),
            trigger: None,
            from: String::new(),
            rss_full: None,
        }
    }
}

fn program(path: &str, args: &[&str]) -> Command {
    Command::Program(path.into(), args.iter().map(|a| a.to_string()).collect())
}

pub fn start(s: &mut State, tx: &mut Tx, run: &mut Run) {
    s.terminal.scene = true;
    s.terminal.pending = Some(match run.scenario() {
        Scenario::TermFlood => {
            let Some(file) = fixture_dir(s.cfg.fixtures.as_deref(), "files", "term-10mb.txt")
                .map(|d| d.join("term-10mb.txt"))
                .filter(|p| p.is_file())
            else {
                bench::fail(run, "no term-10mb.txt (run scripts/file-fixtures.sh)");
            };
            let script = workload::flood_script(&file.to_string_lossy());
            program("/bin/sh", &["-c", &script])
        }
        Scenario::TermEcho => program("/bin/cat", &[]),
        _ => program("/usr/bin/awk", &[&workload::fill_program(SCROLLBACK)]),
    });
    run.term_mut().stage = Stage::Start;
    // An event-driven run draws only on change: the first view measures the window.
    run.set_dirty();
    tx.wake_after(POLL);
}

/// Per-poll driver; true when the scenario finished.
pub fn step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if let Some(e) = &s.terminal.error {
        let e = e.clone();
        bench::fail(run, e.as_str());
    }
    match (run.scenario(), run.term_mut().stage) {
        (_, Stage::Start) => {
            if s.terminal.engine.is_some() {
                run.term_mut().stage = Stage::Wait;
                bench::rec_start(false);
            } else {
                run.set_dirty();
            }
            tx.wake_after(POLL);
            false
        }
        (Scenario::TermFlood, Stage::Settle) => {
            let until = run.term_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            bench::rec_start(true);
            let t = run.term_mut();
            t.trigger = Some(Instant::now());
            t.stage = Stage::Send;
            if let Some(engine) = &s.terminal.engine {
                engine.write(b"\n".to_vec());
            }
            // The waiting terminal draws nothing: ask for the first frame of the heartbeat.
            run.set_dirty();
            tx.wake_after(POLL);
            false
        }
        (Scenario::TermFlood, Stage::Send) => {
            // Marks of the chunks on the way are not the final screen.
            run.take_first_visible();
            if !s.terminal.final_marked {
                tx.wake_after(POLL);
                return false;
            }
            bench::reset_mark();
            bench::mark_rows_landed();
            run.term_mut().stage = Stage::Final;
            tx.wake_after(POLL);
            false
        }
        (Scenario::TermFlood, Stage::Final) => {
            let Some(at) = run.take_first_visible() else {
                tx.wake_after(POLL);
                return false;
            };
            let t = run.term_mut();
            let trigger = t.trigger.unwrap_or_else(Instant::now);
            let exited = s.terminal.engine.as_ref().and_then(|e| e.exited_at());
            let ms = |x: Option<Instant>| {
                x.map(|x| round2(x.saturating_duration_since(trigger).as_secs_f64() * 1000.0))
            };
            let mut f = bench::rec_stop();
            f.insert("bytes".into(), json!(FLOOD_BYTES));
            f.insert("scrollback_lines".into(), json!(SCROLLBACK));
            f.insert("drain_done_ms".into(), json!(ms(exited)));
            f.insert("drain_visible_ms".into(), json!(ms(Some(at))));
            f.insert(
                "history_lines".into(),
                json!(s.terminal.engine.as_ref().map(|e| e.history)),
            );
            bench::emit(Scenario::TermFlood, f, tx);
            true
        }
        (Scenario::TermFlood | Scenario::TermEcho, Stage::Wait) => {
            if s.terminal.rows.is_empty() {
                tx.wake_after(POLL);
                return false;
            }
            let t = run.term_mut();
            t.stage = Stage::Settle;
            t.until = Some(Instant::now() + SETTLE);
            tx.wake_after(SETTLE);
            false
        }
        (Scenario::TermEcho, Stage::Settle | Stage::Gap) => {
            let until = run.term_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            if run.term_mut().sent >= KEYS {
                let lat = std::mem::take(&mut run.term_mut().latencies);
                let mut f = bench::rec_stop();
                f.insert("keystrokes".into(), json!(KEYS));
                for (name, p) in [("p50", 50.0), ("p95", 95.0), ("p99", 99.0)] {
                    f.insert(
                        format!("key_to_glyph_ms_{name}"),
                        json!(round2(percentile(&lat, p))),
                    );
                }
                f.insert(
                    "key_to_glyph_ms_max".into(),
                    json!(round2(lat.iter().copied().fold(0.0, f64::max))),
                );
                bench::emit(Scenario::TermEcho, f, tx);
                return true;
            }
            run.term_mut().stage = Stage::Send;
            tx.wake_after(Duration::ZERO);
            false
        }
        (Scenario::TermEcho, Stage::Send) => {
            if run.term_mut().sent == 0 {
                tx.focus("terminal", false);
                s.terminal.count_x = Some(0);
                bench::rec_start(false);
            }
            bench::reset_mark();
            run.take_first_visible();
            let t = run.term_mut();
            t.sent += 1;
            t.sent_at = Some(Instant::now());
            t.stage = Stage::Echo;
            // The same path as the keyboard (KI-085: Rune cannot inject an input-method event).
            tx.send_key(KeyEvent {
                key: Key::Text("x".into()),
                mods: Mods::default(),
            });
            tx.wake_after(POLL);
            false
        }
        (Scenario::TermEcho, Stage::Echo) => {
            let expected = run.term_mut().sent;
            let shown = s.terminal.count_x.is_some_and(|n| n >= expected);
            let Some(at) = shown.then(|| run.take_first_visible()).flatten() else {
                tx.wake_after(POLL);
                return false;
            };
            let t = run.term_mut();
            let sent = t.sent_at.unwrap_or_else(Instant::now);
            t.latencies
                .push(at.saturating_duration_since(sent).as_secs_f64() * 1000.0);
            t.stage = Stage::Gap;
            t.until = Some(Instant::now() + KEY_GAP);
            tx.wake_after(KEY_GAP);
            false
        }
        (Scenario::TermResize, Stage::Wait) => {
            let full = s.terminal.final_marked
                && s.terminal
                    .engine
                    .as_ref()
                    .is_some_and(|e| e.history >= SCROLLBACK);
            if !full {
                tx.wake_after(POLL);
                return false;
            }
            let t = run.term_mut();
            t.stage = Stage::Settle;
            t.until = Some(Instant::now() + SETTLE);
            tx.wake_after(SETTLE);
            false
        }
        (Scenario::TermResize, Stage::Settle) => {
            let until = run.term_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            let (cols, lines) = s
                .terminal
                .engine
                .as_ref()
                .map_or((100, 30), |e| (e.cols, e.lines));
            s.terminal.reflow = None;
            bench::reset_mark();
            run.take_first_visible();
            let t = run.term_mut();
            t.rss_full = bench::rss_bytes();
            t.from = format!("{cols}x{lines}");
            t.trigger = Some(Instant::now());
            t.stage = Stage::Final;
            // Narrower columns wrap every long line again: the whole scrollback reflows.
            let (w, h) = s.win_size.get();
            tx.resize_window_instant((w - workload::TERM_SHRINK, h));
            tx.wake_after(POLL);
            false
        }
        (Scenario::TermResize, Stage::Final) => {
            let trigger = run.term_mut().trigger.unwrap_or_else(Instant::now);
            // A mark counts once the grid has the new size.
            let Some((at, (reflow_ms, done_at))) = s
                .terminal
                .reflow
                .and_then(|reflow| Some((run.take_first_visible()?, reflow)))
            else {
                tx.wake_after(POLL);
                return false;
            };
            let t = run.term_mut();
            let (from, rss_full) = (t.from.clone(), t.rss_full);
            let (cols, lines) = s
                .terminal
                .engine
                .as_ref()
                .map_or((0, 0), |e| (e.cols, e.lines));
            let mut f = bench::rec_stop();
            f.insert("scrollback_lines".into(), json!(SCROLLBACK));
            f.insert("from".into(), json!(from));
            f.insert("to".into(), json!(format!("{cols}x{lines}")));
            f.insert("resize_reflow_ms".into(), json!(round2(reflow_ms)));
            f.insert(
                "resize_done_ms".into(),
                json!(round2(
                    done_at.saturating_duration_since(trigger).as_secs_f64() * 1000.0
                )),
            );
            f.insert(
                "resize_visible_ms".into(),
                json!(round2(
                    at.saturating_duration_since(trigger).as_secs_f64() * 1000.0
                )),
            );
            f.insert("rss_full_bytes".into(), json!(rss_full));
            bench::emit(Scenario::TermResize, f, tx);
            true
        }
        _ => false,
    }
}
