//! `layout-stress` and `resize` (docs/scenario-schema.md).
//!
//! Rune lays out inside the frame, so the app cannot time layout alone. `*_layout_ms` is
//! `FrameEncoded::update_ms` of the first drawn frame that shows the change: the milliseconds from
//! the frame's start until the runtime had built it (events, `poll`, the view that builds the
//! 5,000 elements, layout and paint). It includes the view and paint, so it is an upper bound.

use std::cell::Cell;
use std::time::{Duration, Instant};

use rune::Tx;
use serde_json::json;

use crate::app::State;
use crate::bench::{self, Run, Scenario};
use crate::layout::Stress;

const SETTLE: Duration = Duration::from_millis(500);
const POLL: Duration = Duration::from_millis(5);
/// `layout-stress`: the window is resized once to this size (points).
const STRESS_RESIZE: (f32, f32) = (1200.0, 800.0);
/// `resize`: sizes of the sweep and steps per direction.
const FROM: (f32, f32) = (800.0, 600.0);
const TO: (f32, f32) = (1600.0, 1000.0);
const STEPS: usize = 60;

thread_local! {
    /// The window size before a requested resize; the view that first sees another size marks its
    /// frame.
    static WATCH_SIZE: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
}

/// Called by the stress view with the window size it builds for.
pub fn stress_viewport(size: (f32, f32)) {
    if let Some(old) = WATCH_SIZE.get()
        && size != old
    {
        WATCH_SIZE.set(None);
        bench::mark_rows_landed();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Waiting out the settle time.
    Settle,
    /// The first layout of the tree.
    First,
    /// One window resize with the tree on screen.
    Resize,
    /// One leaf's text changed.
    Leaf,
    /// `resize`: waiting for the window to reach the start size.
    Shrink,
    /// `resize`: the sweep.
    Sweep,
}

pub struct LayoutRun {
    pub stage: Stage,
    trigger: Option<Instant>,
    until: Option<Instant>,
    /// `(layout_ms, visible_ms)` of first, resize and leaf.
    marks: Vec<(Option<f64>, f64)>,
    nodes: usize,
    step: usize,
    max_size: (f32, f32),
}

impl LayoutRun {
    pub fn new() -> LayoutRun {
        LayoutRun {
            stage: Stage::Settle,
            trigger: None,
            until: None,
            marks: Vec::new(),
            nodes: 0,
            step: 0,
            max_size: (0.0, 0.0),
        }
    }
}

pub fn start(s: &mut State, tx: &mut Tx, run: &mut Run) {
    match run.scenario() {
        Scenario::LayoutStress => {
            bench::rec_start(false);
            begin_phase(run, Stage::First);
            s.stress = Some(Stress {
                leaf: "0".into(),
                nodes: Cell::new(0),
            });
            bench::reset_mark();
            bench::mark_rows_landed();
            run.set_dirty();
        }
        _ => {
            begin_phase(run, Stage::Shrink);
            tx.resize_window_instant(FROM);
            tx.wake_after(Duration::ZERO);
        }
    }
}

fn begin_phase(run: &mut Run, stage: Stage) {
    let l = run.layout_mut();
    l.stage = stage;
    l.trigger = Some(Instant::now());
}

/// Records the phase that just became visible. False while it is not on screen yet.
fn finish_phase(run: &mut Run) -> bool {
    let Some(at) = run.take_first_visible() else {
        return false;
    };
    let update = bench::take_mark_update_ms();
    let l = run.layout_mut();
    let trigger = l.trigger.unwrap_or(at);
    l.marks.push((
        update.map(bench::round2),
        bench::round2(at.saturating_duration_since(trigger).as_secs_f64() * 1000.0),
    ));
    true
}

pub fn step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    match run.scenario() {
        Scenario::LayoutStress => stress_step(s, tx, run),
        _ => resize_step(s, tx, run),
    }
}

fn pause(run: &mut Run, tx: &mut Tx) -> bool {
    if let Some(until) = run.layout_mut().until {
        if Instant::now() < until {
            tx.wake_after(until - Instant::now());
            return true;
        }
        run.layout_mut().until = None;
    }
    false
}

fn stress_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if pause(run, tx) {
        return false;
    }
    match run.layout_mut().stage {
        Stage::First | Stage::Resize | Stage::Leaf => {
            if !finish_phase(run) {
                tx.wake_after(Duration::from_millis(20));
                return false;
            }
            if let Some(stress) = &s.stress {
                run.layout_mut().nodes = stress.nodes.get();
            }
            let next = match run.layout_mut().stage {
                Stage::First => Stage::Resize,
                Stage::Resize => Stage::Leaf,
                _ => {
                    return finish_stress(s, tx, run);
                }
            };
            // Let the frame settle, then start the next change from the settled state.
            run.layout_mut().until = Some(Instant::now() + SETTLE);
            run.layout_mut().stage = Stage::Settle;
            run.layout_mut().step = if next == Stage::Resize { 1 } else { 2 };
            tx.wake_after(SETTLE);
            false
        }
        Stage::Settle => {
            bench::reset_mark();
            if run.layout_mut().step == 1 {
                WATCH_SIZE.set(Some(s.win_size.get()));
                begin_phase(run, Stage::Resize);
                tx.resize_window_instant(STRESS_RESIZE);
            } else {
                bench::mark_rows_landed();
                begin_phase(run, Stage::Leaf);
                if let Some(stress) = s.stress.as_mut() {
                    stress.leaf = "changed".into();
                }
                run.set_dirty();
            }
            false
        }
        _ => false,
    }
}

fn finish_stress(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    let mut f = bench::rec_stop();
    let l = run.layout_mut();
    let [first, resize, leaf] = [0, 1, 2].map(|i| l.marks.get(i).copied().unwrap_or((None, 0.0)));
    f.insert("nodes".into(), json!(l.nodes));
    f.insert("first_layout_ms".into(), json!(first.0));
    f.insert("first_visible_ms".into(), json!(first.1));
    f.insert("resize_layout_ms".into(), json!(resize.0));
    f.insert("resize_visible_ms".into(), json!(resize.1));
    f.insert("leaf_layout_ms".into(), json!(leaf.0));
    f.insert("leaf_visible_ms".into(), json!(leaf.1));
    f.insert(
        "resize_to".into(),
        json!(format!("{}x{}", s.win_size.get().0, s.win_size.get().1)),
    );
    bench::emit(Scenario::LayoutStress, f, tx);
    true
}

fn lerp(a: (f32, f32), b: (f32, f32), t: f32) -> (f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// resize: shrink to 800x600, then one size per frame to 1600x1000 and back.
fn resize_step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    match run.layout_mut().stage {
        Stage::Shrink => {
            let (w, h) = s.win_size.get();
            if (w - FROM.0).abs() < 1.0 && (h - FROM.1).abs() < 1.0 {
                let l = run.layout_mut();
                if l.until.is_none() {
                    l.until = Some(Instant::now() + SETTLE);
                } else if l.until.is_some_and(|u| Instant::now() >= u) {
                    l.until = None;
                    l.stage = Stage::Sweep;
                    l.trigger = Some(Instant::now());
                    bench::rec_start(true);
                }
            } else {
                tx.resize_window_instant(FROM);
            }
            tx.wake_after(POLL);
            false
        }
        Stage::Sweep => {
            let n = run.layout_mut().step;
            if n > 2 * STEPS {
                let l = run.layout_mut();
                let achieved = l.max_size;
                let mut f = bench::rec_stop();
                f.insert("from".into(), json!("800x600"));
                f.insert("to".into(), json!("1600x1000"));
                f.insert("steps".into(), json!(STEPS));
                f.insert("artifacts".into(), serde_json::Value::Null);
                f.insert(
                    "largest_size_reached".into(),
                    json!(format!("{}x{}", achieved.0.round(), achieved.1.round())),
                );
                bench::emit(Scenario::Resize, f, tx);
                return true;
            }
            let t = if n <= STEPS {
                n as f32 / STEPS as f32
            } else {
                (2 * STEPS - n) as f32 / STEPS as f32
            };
            tx.resize_window_instant(lerp(FROM, TO, t));
            let seen = s.win_size.get();
            let l = run.layout_mut();
            l.max_size = (l.max_size.0.max(seen.0), l.max_size.1.max(seen.1));
            l.step += 1;
            false
        }
        _ => false,
    }
}
