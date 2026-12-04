//! The `images` scenario (docs/scenario-schema.md): decode the 1,000 thumbnails, then scroll the
//! grid for `--duration` seconds.

use std::time::{Duration, Instant};

use rune::Tx;
use serde_json::json;

use crate::app::State;
use crate::bench::{self, Run, Scenario};
use crate::images::{GAP, Load, THUMB};

/// Grid rows scrolled per second.
const ROWS_PER_S: f64 = 20.0;
const PAUSE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Decode,
    Pause,
    Scroll,
}

pub struct ImagesRun {
    pub stage: Stage,
    until: Option<Instant>,
    scroll_start: Option<Instant>,
    rss_before: Option<u64>,
}

impl ImagesRun {
    pub fn new() -> ImagesRun {
        ImagesRun {
            stage: Stage::Decode,
            until: None,
            scroll_start: None,
            rss_before: None,
        }
    }
}

pub fn start(s: &mut State, tx: &mut Tx, run: &mut Run) {
    run.img_mut().rss_before = bench::rss_bytes();
    s.images.scene = true;
    s.start_images(tx.scale());
    tx.wake_after(Duration::ZERO);
}

/// Per-poll driver; true when the scenario finished.
pub fn step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    match run.img_mut().stage {
        Stage::Decode => {
            match s.images.load {
                Load::Empty => bench::fail(
                    run,
                    "no thumbnails found (run scripts/image-fixtures.sh or pass --fixtures)",
                ),
                Load::Done => {
                    let img = run.img_mut();
                    img.stage = Stage::Pause;
                    img.until = Some(Instant::now() + PAUSE);
                }
                _ => {}
            }
            tx.wake_after(Duration::from_millis(2));
            false
        }
        Stage::Pause => {
            let img = run.img_mut();
            let until = img.until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            img.stage = Stage::Scroll;
            img.scroll_start = Some(Instant::now());
            bench::rec_start(true);
            false
        }
        Stage::Scroll => {
            let duration = run.duration();
            let elapsed = run
                .img_mut()
                .scroll_start
                .map_or(Duration::ZERO, |t| t.elapsed());
            if elapsed >= duration {
                let rss_before = run.img_mut().rss_before;
                let mut f = bench::rec_stop();
                f.insert("images".into(), json!(s.images.list.len()));
                f.insert(
                    "decode_done_ms".into(),
                    json!(s.images.decode_ms.map(bench::round2)),
                );
                f.insert("first_visible_ms".into(), run.first_visible_ms());
                f.insert("rss_before_bytes".into(), json!(rss_before));
                f.insert("rss_after_bytes".into(), json!(bench::rss_bytes()));
                f.insert("decoded_bytes".into(), json!(s.images.bytes));
                f.insert("grid_rows_per_s".into(), json!(ROWS_PER_S));
                bench::emit(Scenario::Images, f, tx);
                return true;
            }
            // The tile columns follow the width of the page next to the 200 px sidebar.
            let width = s.win_size.get().0 - 201.0 - 32.0;
            let cols = (((width + GAP) / (THUMB + GAP)).floor() as usize).max(1);
            let rows = s.images.list.len().div_ceil(cols) as f64;
            let row_h = f64::from(THUMB + GAP);
            let max = (rows * row_h - 400.0).max(row_h);
            // Triangle wave down the grid and back at a fixed number of rows per second.
            let at = (elapsed.as_secs_f64() * ROWS_PER_S * row_h) % (2.0 * max);
            let y = if at <= max { at } else { 2.0 * max - at };
            tx.scroll_to_y("scroll", y as f32);
            false
        }
    }
}
