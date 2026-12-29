//! The file scenarios: `csv-load`, `csv-sort`, `md-load`, `md-scroll` and `file-watch`, and the
//! `files-csv` and `files-md` screenshot states. They open a fixture of `scripts/file-fixtures.sh`
//! through the same call the Open File… command makes (`FilesState::open`) and time what the
//! Files view shows.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use cpui::{Sort, Ui};
use serde_json::{Map, Value, json};

use super::{SETTLE, fail, run_stage_age};
use crate::app::Bench;
use crate::cli::{Scenario, State};
use crate::files::{Phase, Probe};
use crate::markdown::ROW_H;
use crate::metrics::{self, ms};

/// `md-scroll` moves the document this many pixels per second (wrapping at the end).
pub const SCROLL_PX_PER_S: f64 = 2_000.0;
/// `file-watch`: writes per run, and the pause before each.
const WATCH_WRITES: usize = 20;
const WATCH_PAUSE: Duration = Duration::from_millis(250);
/// Column the CSV scenarios sort (`score`, a float).
const SORT_COLUMN: usize = 5;
/// The column `--state=files-csv` sorts by: `name`, which is on screen.
const NAME_COLUMN: usize = 2;

impl Bench {
    /// The path of a fixture file, or the scenario fails with the script to run.
    fn files_fixture(&self, name: &str) -> PathBuf {
        self.files
            .fixture(name)
            .unwrap_or_else(|| fail("no file fixtures: run scripts/file-fixtures.sh"))
    }

    fn open_in_files(&mut self, ui: &Ui<'_>, path: PathBuf) {
        self.files.set_waker(ui.waker());
        self.files.open(path);
    }

    fn files_failed(&self) {
        if let Phase::Failed(message) = &self.files.phase {
            fail(&format!("the file did not load: {message}"));
        }
    }

    /// Fields every file scenario reports about the load.
    fn files_load_fields(&self) -> Map<String, Value> {
        let files = &self.files;
        let since = |at: Option<Instant>| {
            files
                .started
                .zip(at)
                .map(|(start, at)| ms(at.saturating_duration_since(start)))
        };
        let mut extra = Map::new();
        extra.insert(
            "parse_done_ms".into(),
            json!(files.parse_ms().map(super::round2)),
        );
        extra.insert("first_visible_ms".into(), json!(since(files.first_visible)));
        extra
    }

    /// One step of a file scenario; false when `kind` is not one.
    pub(super) fn files_scenario(
        &mut self,
        ui: &mut Ui<'_>,
        kind: Scenario,
        stage: u32,
        settled: bool,
        now: Instant,
    ) -> bool {
        match (kind, stage) {
            // csv-load: open the 100,000-row file; done when all rows are shown.
            (Scenario::CsvLoad, 0) if settled => {
                let path = self.files_fixture("data.csv");
                self.begin_window();
                self.open_in_files(ui, path);
                self.run().goto(1);
            }
            (Scenario::CsvLoad, 1) => {
                self.files_failed();
                if self.files.phase == Phase::Ready && self.files.all_visible.is_some() {
                    let mut extra = self.files_load_fields();
                    let files = &self.files;
                    extra.insert("rows".into(), json!(files.csv.rows));
                    extra.insert("columns".into(), json!(files.csv.headers.len()));
                    extra.insert("file_bytes".into(), json!(files.file_bytes));
                    let since = files
                        .started
                        .zip(files.all_visible)
                        .map(|(a, b)| ms(b.saturating_duration_since(a)));
                    extra.insert("rows_visible_ms".into(), json!(since));
                    self.run().notes.push(
                        "the csv crate parses on a worker and sends chunks of rows (the first \
                         500, then 8,192) that the table shows while the rest parse; \
                         first_visible_ms is the first frame with rows, rows_visible_ms the \
                         first frame after the last chunk; peak RSS comes from /usr/bin/time"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // csv-sort: click the Score header on the loaded file.
            (Scenario::CsvSort, 0) if settled => {
                let path = self.files_fixture("data.csv");
                self.open_in_files(ui, path);
                self.run().goto(1);
            }
            (Scenario::CsvSort, 1) => {
                self.files_failed();
                if self.files.phase == Phase::Ready
                    && self.files.all_visible.is_some()
                    && run_stage_age(&self.scenario) >= SETTLE
                {
                    self.begin_window();
                    // What a header click does: set the sort, start the sort thread.
                    self.files.csv.sort = Some(Sort::ascending(SORT_COLUMN));
                    self.files.start_sort();
                    self.run().goto(2);
                }
            }
            (Scenario::CsvSort, 2) => {
                if let Some(track) = &self.files.sort_track
                    && let (Some(done_at), Some(visible)) = (track.done_at, track.visible)
                {
                    let mut extra = Map::new();
                    extra.insert("rows".into(), json!(track.rows));
                    let column = self.files.csv.headers.get(track.column).cloned();
                    extra.insert("column".into(), json!(column.unwrap_or_default()));
                    extra.insert(
                        "sort_done_ms".into(),
                        json!(ms(done_at.saturating_duration_since(track.requested))),
                    );
                    extra.insert(
                        "rows_visible_ms".into(),
                        json!(ms(visible.saturating_duration_since(track.requested))),
                    );
                    self.run().notes.push(
                        "a stable ascending sort of 100,000 rows by score on a thread (numeric \
                         keys); rows_visible_ms is the first presented frame after the new \
                         order was applied"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // md-load: open the 1 MB document; done when its first rows are shown.
            (Scenario::MdLoad | Scenario::MdScroll, 0) if settled => {
                let path = self.files_fixture("doc.md");
                self.run().rss_before = metrics::rss_bytes();
                if kind == Scenario::MdLoad {
                    self.begin_window();
                }
                self.open_in_files(ui, path);
                self.run().goto(1);
            }
            (Scenario::MdLoad, 1) => {
                self.files_failed();
                if self.files.phase == Phase::Ready && self.files.first_visible.is_some() {
                    let extra = self.md_fields(metrics::rss_bytes());
                    self.run().notes.push(
                        "pulldown-cmark parses and syntect highlights (light and dark at once) \
                         on a worker; the layout into fixed-height rows runs on the first frame \
                         after the document arrives and is part of first_visible_ms"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // md-scroll: scroll the document at a fixed rate once it is shown.
            (Scenario::MdScroll, 1) => {
                self.files_failed();
                if self.files.phase == Phase::Ready
                    && self.files.first_visible.is_some()
                    && run_stage_age(&self.scenario) >= SETTLE
                {
                    let fields = self.md_fields(metrics::rss_bytes());
                    self.run().extra_pending = Some(fields);
                    self.begin_window();
                    self.run().mark = Some(now);
                    self.run().goto(2);
                }
            }
            (Scenario::MdScroll, 2) => {
                let started = self.run().mark.unwrap_or(now);
                let elapsed = now.duration_since(started).as_secs_f64();
                let rows = self.files.md.row_count().max(1);
                let row = (elapsed * SCROLL_PX_PER_S / f64::from(ROW_H)) as usize % rows;
                self.files.scroll_to = Some(row);
                if elapsed >= self.cfg.duration {
                    let mut extra = self.run().extra_pending.take().unwrap_or_default();
                    extra.insert("px_per_s".into(), json!(SCROLL_PX_PER_S));
                    extra.insert("duration_s".into(), json!(self.cfg.duration));
                    self.run().notes.push(
                        "the document is a virtual list of fixed-height rows scrolled by \
                         scroll_to_row at px_per_s; rss_after_bytes is read when the document \
                         is shown, before the scroll"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                }
            }

            // file-watch: rewrite the watched file twenty times, 250 ms apart, and time each
            // write to the first frame that shows its new heading.
            (Scenario::FileWatch, 0) if settled => {
                let dir =
                    std::env::temp_dir().join(format!("cpui-bench-watch-{}", std::process::id()));
                if std::fs::create_dir_all(&dir).is_err() {
                    fail("cannot create the watch folder");
                }
                let path = dir.join("watched.md");
                write_revision(&path, 0);
                self.run().scratch = Some(dir);
                self.files.probe = Some(Probe {
                    text: "revision 0.".into(),
                    written: now,
                    visible: None,
                });
                self.open_in_files(ui, path);
                self.files.set_watch(true);
                self.run().goto(1);
            }
            (Scenario::FileWatch, 1) => {
                self.files_failed();
                if self
                    .files
                    .probe
                    .as_ref()
                    .is_some_and(|p| p.visible.is_some())
                    && run_stage_age(&self.scenario) >= SETTLE
                {
                    self.begin_window();
                    self.run().index = 0;
                    self.run().goto(2);
                }
            }
            (Scenario::FileWatch, 2) if run_stage_age(&self.scenario) >= WATCH_PAUSE => {
                let n = self.run().index + 1;
                let Some(path) = self.files.path.clone() else {
                    fail("the watched file is gone")
                };
                self.files.probe = Some(Probe {
                    text: format!("revision {n}."),
                    written: Instant::now(),
                    visible: None,
                });
                write_revision(&path, n);
                self.run().goto(3);
            }
            (Scenario::FileWatch, 3) => {
                if let Some(probe) = &self.files.probe
                    && let Some(visible) = probe.visible
                {
                    let took = ms(visible.saturating_duration_since(probe.written));
                    let run = self.run();
                    run.list.push(json!(took));
                    run.index += 1;
                    if run.index >= WATCH_WRITES {
                        let times: Vec<f64> = run.list.iter().filter_map(Value::as_f64).collect();
                        let mut extra = Map::new();
                        extra.insert("writes".into(), json!(times.len()));
                        super::insert_percentiles(&mut extra, "write_to_visible_ms", &times, true);
                        extra.insert("watcher".into(), json!("notify"));
                        run.notes.push(
                            "each write is a temp file renamed over the watched Markdown file; \
                             the clock starts at the write call and stops at the first presented \
                             frame whose rows contain the new heading"
                                .into(),
                        );
                        if let Some(dir) = run.scratch.take() {
                            let _ = std::fs::remove_dir_all(dir);
                        }
                        self.finish(Some(ui), extra);
                    } else {
                        run.goto(2);
                    }
                } else if run_stage_age(&self.scenario) > Duration::from_secs(5) {
                    fail("the watcher did not report the change within 5 s");
                }
            }
            _ => return false,
        }
        true
    }

    fn md_fields(&self, rss_after: Option<u64>) -> Map<String, Value> {
        let mut extra = self.files_load_fields();
        let files = &self.files;
        extra.insert("bytes".into(), json!(files.file_bytes));
        extra.insert(
            "blocks".into(),
            json!(files.md.doc.as_ref().map_or(0, |d| d.top_level)),
        );
        extra.insert("images".into(), json!(files.images));
        extra.insert("rss_before_bytes".into(), json!(self.run_ref_rss_before()));
        extra.insert("rss_after_bytes".into(), json!(rss_after));
        extra
    }

    /// The `files-csv` and `files-md` states: open the fixture (the CSV sorted by Score) and wait
    /// until it is on screen. Returns true when ready.
    pub(super) fn files_state_ready(&mut self, ui: &Ui<'_>, state: State) -> bool {
        let csv = state == State::FilesCsv;
        if self.files.path.is_none() {
            let path = self.files_fixture(if csv { "data.csv" } else { "doc.md" });
            self.open_in_files(ui, path);
            if csv {
                self.files.csv.sort = Some(Sort::ascending(NAME_COLUMN));
            }
            return false;
        }
        self.files_failed();
        if self.files.phase != Phase::Ready {
            return false;
        }
        if csv {
            self.files
                .sort_track
                .as_ref()
                .is_some_and(|t| t.visible.is_some())
        } else {
            self.files.first_visible.is_some()
        }
    }
}

/// Rewrites the watched file as revision `n`: written next to it and renamed over it, which is
/// how most editors save, so a reader never sees half a file.
fn write_revision(path: &std::path::Path, n: usize) {
    let text = format!(
        "# Watch revision {n}.\n\nThis file is rewritten by the file-watch scenario. The heading \
         above names the revision the view must show.\n\n- written by the scenario\n- \
         watched with notify\n"
    );
    let tmp = path.with_extension("md.tmp");
    if std::fs::write(&tmp, text).is_err() || std::fs::rename(&tmp, path).is_err() {
        fail("cannot write the watched file");
    }
}
