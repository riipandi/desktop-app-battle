//! The file scenarios (docs/scenario-schema.md): `csv-load`, `csv-sort`, `md-load`, `md-scroll`
//! and `file-watch`, driven through the same `State` calls the Open File… button, a header click
//! and the Watch switch run.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rune::Tx;
use rune_kit::SortDir;
use serde_json::{Value, json};

use crate::app::State;
use crate::bench::{self, Run, Scenario, percentile, round2};
use crate::editor::fixture_dir;
use crate::files::Load;

/// `csv-sort`: the column sorted by the synthetic header click.
const SORT_COLUMN: &str = "score";
/// `md-scroll`: pixels scrolled per second (schema).
const PX_PER_S: f64 = 2000.0;
/// `file-watch`: writes, and the gap between them (schema).
const WRITES: usize = 20;
const WRITE_GAP: Duration = Duration::from_millis(250);
const SETTLE: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Open,
    /// Waiting for the last rows (or the sorted rows) to reach a presented frame.
    AllRows,
    Settle,
    Run,
    /// `file-watch`: a write is out, waiting for the frame that shows it.
    Written,
    Gap,
}

pub struct FilesRun {
    stage: Stage,
    until: Option<Instant>,
    rss_before: Option<u64>,
    scroll_start: Option<Instant>,
    dir: Option<PathBuf>,
    path: Option<PathBuf>,
    writes: usize,
    written_at: Option<Instant>,
    to_visible: Vec<f64>,
    to_done: Vec<f64>,
    to_event: Vec<f64>,
}

impl FilesRun {
    pub fn new() -> FilesRun {
        FilesRun {
            stage: Stage::Open,
            until: None,
            rss_before: None,
            scroll_start: None,
            dir: None,
            path: None,
            writes: 0,
            written_at: None,
            to_visible: Vec::new(),
            to_done: Vec::new(),
            to_event: Vec::new(),
        }
    }
}

fn fixture(s: &State, name: &str) -> Option<PathBuf> {
    fixture_dir(s.cfg.fixtures.as_deref(), "files", name).map(|d| d.join(name))
}

/// The CSV the `file-watch` scenario rewrites: a header and `rows` data rows.
fn watch_csv(rows: usize) -> String {
    let mut text = String::from("id,name,value\n");
    for id in 1..=rows {
        text.push_str(&format!("{id},row-{id},{}\n", id * 7));
    }
    text
}

fn since(at: Option<Instant>, from: Instant) -> Value {
    at.map_or(Value::Null, |t| {
        json!(round2(
            t.saturating_duration_since(from).as_secs_f64() * 1000.0
        ))
    })
}

pub fn start(s: &mut State, tx: &mut Tx, run: &mut Run) {
    let scenario = run.scenario();
    let f = run.files_mut();
    f.rss_before = bench::rss_bytes();
    bench::reset_mark();
    let name = match scenario {
        Scenario::CsvLoad | Scenario::CsvSort => "data.csv",
        Scenario::MdLoad | Scenario::MdScroll => "doc.md",
        _ => "",
    };
    let path = if scenario == Scenario::FileWatch {
        // A small file of the scenario's own, in a folder of its own.
        let dir = std::env::temp_dir().join(format!("rune-bench-watch-{}", std::process::id()));
        let path = dir.join("watch.csv");
        if std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&path, watch_csv(1)))
            .is_err()
        {
            bench::fail(run, "cannot write the watched file");
        }
        run.files_mut().dir = Some(dir);
        path
    } else {
        match fixture(s, name) {
            Some(p) if p.is_file() => p,
            _ => bench::fail(
                run,
                "no file fixtures (run scripts/file-fixtures.sh or pass --fixtures)",
            ),
        }
    };
    run.files_mut().path = Some(path.clone());
    bench::rec_start(!matches!(scenario, Scenario::FileWatch | Scenario::CsvSort));
    run.restart_clock();
    s.open_path(path, tx);
    if scenario == Scenario::FileWatch {
        s.set_files_watch(true);
    }
    tx.wake_after(POLL);
}

/// Per-poll driver; true when the scenario finished.
pub fn step(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    if let Load::Failed(e) = &s.files.load {
        let e = e.clone();
        bench::fail(run, &e);
    }
    let scenario = run.scenario();
    let ready = s.files.load == Load::Ready;
    match (scenario, run.files_mut().stage) {
        (Scenario::CsvLoad, Stage::Open) => {
            if ready && run.first_visible().is_some() {
                // The frame after the last chunk shows every row.
                bench::reset_mark();
                bench::mark_rows_landed();
                run.files_mut().stage = Stage::AllRows;
            }
            tx.wake_after(POLL);
            false
        }
        (Scenario::CsvLoad, Stage::AllRows) => {
            let Some(at) = bench::take_visible() else {
                tx.wake_after(POLL);
                return false;
            };
            let rss_before = run.files_mut().rss_before;
            let mut f = bench::rec_stop();
            f.insert("rows".into(), json!(s.files.row_count()));
            f.insert("columns".into(), json!(s.files.csv.headers.len()));
            f.insert("file_bytes".into(), json!(s.files.bytes));
            f.insert("parse_done_ms".into(), json!(s.files.parse_ms.map(round2)));
            f.insert("first_visible_ms".into(), run.first_visible_ms());
            f.insert("rows_visible_ms".into(), since(Some(at), run.started()));
            f.insert("rss_before_bytes".into(), json!(rss_before));
            f.insert("rss_after_bytes".into(), json!(bench::rss_bytes()));
            f.insert("chunk_rows".into(), json!(4096));
            bench::emit(Scenario::CsvLoad, f, tx);
            true
        }
        (Scenario::CsvSort, Stage::Open) => {
            if ready {
                let f = run.files_mut();
                f.stage = Stage::Settle;
                f.until = Some(Instant::now() + SETTLE / 2);
                tx.wake_after(SETTLE / 2);
            }
            false
        }
        (Scenario::CsvSort, Stage::Settle) => {
            let until = run.files_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            bench::reset_mark();
            bench::rec_start(true);
            run.restart_clock();
            run.files_mut().stage = Stage::Run;
            s.files.table.set_sort(SORT_COLUMN, SortDir::Ascending);
            s.files_sort(SORT_COLUMN, SortDir::Ascending);
            false
        }
        (Scenario::CsvSort, Stage::Run) => {
            if s.files.sort_done.is_none() || run.first_visible().is_none() {
                tx.wake_after(POLL);
                return false;
            }
            let mut f = bench::rec_stop();
            f.insert("rows".into(), json!(s.files.row_count()));
            f.insert("column".into(), json!(SORT_COLUMN));
            f.insert("sort_done_ms".into(), json!(s.files.sort_done.map(round2)));
            f.insert("rows_visible_ms".into(), run.first_visible_ms());
            bench::emit(Scenario::CsvSort, f, tx);
            true
        }
        (Scenario::MdLoad | Scenario::MdScroll, Stage::Open) => {
            if ready && run.first_visible().is_some() {
                let f = run.files_mut();
                f.stage = Stage::Settle;
                f.until = Some(Instant::now() + SETTLE);
                tx.wake_after(SETTLE);
            } else {
                // The frame that shows the document wakes nothing: look again until it is out.
                tx.wake_after(POLL);
            }
            false
        }
        (Scenario::MdLoad, Stage::Settle) => {
            let until = run.files_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            let rss_before = run.files_mut().rss_before;
            let mut f = bench::rec_stop();
            let doc = s.files.md.clone();
            f.insert("bytes".into(), json!(doc.as_ref().map(|d| d.bytes)));
            f.insert("blocks".into(), json!(doc.as_ref().map(|d| d.blocks)));
            f.insert("images".into(), json!(doc.as_ref().map(|d| d.images)));
            f.insert("parse_done_ms".into(), json!(s.files.parse_ms.map(round2)));
            f.insert("first_visible_ms".into(), run.first_visible_ms());
            f.insert("rss_before_bytes".into(), json!(rss_before));
            f.insert("rss_after_bytes".into(), json!(bench::rss_bytes()));
            bench::emit(Scenario::MdLoad, f, tx);
            true
        }
        (Scenario::MdScroll, Stage::Settle) => {
            let until = run.files_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            let f = run.files_mut();
            f.stage = Stage::Run;
            f.scroll_start = Some(Instant::now());
            f.rss_before = bench::rss_bytes();
            bench::rec_start(true);
            // Nothing else draws in this scenario: ask for the first scroll frame.
            tx.wake_after(Duration::ZERO);
            false
        }
        (Scenario::MdScroll, Stage::Run) => {
            let started = run.files_mut().scroll_start.unwrap_or_else(Instant::now);
            let elapsed = started.elapsed();
            if elapsed >= run.duration() {
                let rss_before = run.files_mut().rss_before;
                let mut f = bench::rec_stop();
                f.insert("bytes".into(), json!(s.files.md.as_ref().map(|d| d.bytes)));
                f.insert("px_per_s".into(), json!(PX_PER_S));
                f.insert("duration_s".into(), json!(round2(elapsed.as_secs_f64())));
                f.insert("rss_before_bytes".into(), json!(rss_before));
                f.insert("rss_after_bytes".into(), json!(bench::rss_bytes()));
                f.insert(
                    "content_px".into(),
                    json!(round2(f64::from(s.files.md_heights.1))),
                );
                bench::emit(Scenario::MdScroll, f, tx);
                return true;
            }
            // The heights are read from the layout, so the sweep covers the whole document.
            tx.read_layout("md-scroll", |s: &mut State, r, _| {
                s.files.md_heights.0 = r.map_or(0.0, |r| r[3]);
            });
            tx.read_layout("md-content", |s: &mut State, r, _| {
                s.files.md_heights.1 = r.map_or(0.0, |r| r[3]);
            });
            let (viewport, content) = s.files.md_heights;
            let max = f64::from((content - viewport).max(1.0));
            // Triangle wave down the document and back at a fixed number of pixels per second.
            let at = (elapsed.as_secs_f64() * PX_PER_S) % (2.0 * max);
            let y = if at <= max { at } else { 2.0 * max - at };
            tx.scroll_to_y("md-scroll", y as f32);
            // No heartbeat (the view is not rebuilt): the driver asks for the next frame itself.
            tx.wake_after(Duration::ZERO);
            false
        }
        (Scenario::FileWatch, Stage::Open) => {
            if ready {
                let f = run.files_mut();
                f.stage = Stage::Settle;
                f.until = Some(Instant::now() + SETTLE);
                tx.wake_after(SETTLE);
            }
            false
        }
        (Scenario::FileWatch, Stage::Settle | Stage::Gap) => {
            let until = run.files_mut().until.unwrap_or_else(Instant::now);
            if Instant::now() < until {
                tx.wake_after(until - Instant::now());
                return false;
            }
            if run.files_mut().writes >= WRITES {
                return finish_watch(s, tx, run);
            }
            write_next(run);
            tx.wake_after(POLL);
            false
        }
        (Scenario::FileWatch, Stage::Written) => {
            let expected = run.files_mut().writes + 2;
            let shown = s.files.load == Load::Ready && s.files.row_count() == expected;
            let Some(at) = shown.then(bench::take_visible).flatten() else {
                tx.wake_after(POLL);
                return false;
            };
            let f = run.files_mut();
            let written = f.written_at.unwrap_or_else(Instant::now);
            let ms = |t: Instant| t.saturating_duration_since(written).as_secs_f64() * 1000.0;
            f.to_visible.push(ms(at));
            f.to_done.push(s.files.parsed_at.map_or(f64::NAN, ms));
            f.to_event.push(s.files.event_at.map_or(f64::NAN, ms));
            f.writes += 1;
            f.stage = Stage::Gap;
            f.until = Some(Instant::now() + WRITE_GAP);
            tx.wake_after(WRITE_GAP);
            false
        }
        _ => false,
    }
}

/// One atomic rewrite: the new content goes to a side file and is renamed over the watched one.
fn write_next(run: &mut Run) {
    let (dir, path, rows) = {
        let f = run.files_mut();
        (f.dir.clone(), f.path.clone(), f.writes + 2)
    };
    let (Some(dir), Some(path)) = (dir, path) else {
        bench::fail(run, "no watched file");
    };
    let side = dir.join("watch.csv.tmp");
    bench::reset_mark();
    let f = run.files_mut();
    f.written_at = Some(Instant::now());
    f.stage = Stage::Written;
    if std::fs::write(&side, watch_csv(rows))
        .and_then(|()| std::fs::rename(&side, &path))
        .is_err()
    {
        bench::fail(run, "cannot rewrite the watched file");
    }
}

fn finish_watch(s: &mut State, tx: &mut Tx, run: &mut Run) -> bool {
    s.set_files_watch(false);
    if let Some(dir) = run.files_mut().dir.take() {
        let _ = std::fs::remove_dir_all(dir);
    }
    let f = run.files_mut();
    let (visible, done, event) = (
        std::mem::take(&mut f.to_visible),
        std::mem::take(&mut f.to_done),
        std::mem::take(&mut f.to_event),
    );
    let mut out = bench::rec_stop();
    out.insert("writes".into(), json!(WRITES));
    out.insert("watcher".into(), json!("notify 9 (FSEvents)"));
    out.insert("file".into(), json!("csv"));
    for (name, values) in [
        ("write_to_visible_ms", &visible),
        ("write_to_reload_done_ms", &done),
        ("write_to_event_ms", &event),
    ] {
        out.insert(
            format!("{name}_p50"),
            json!(round2(percentile(values, 50.0))),
        );
        out.insert(
            format!("{name}_max"),
            json!(round2(values.iter().copied().fold(0.0, f64::max))),
        );
    }
    bench::emit(Scenario::FileWatch, out, tx);
    true
}
