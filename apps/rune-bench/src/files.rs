//! The Files page (File > Open File…, Opt+Cmd+O, or a file dropped on the window): a CSV opens in a
//! sortable table, a Markdown file as rich text. Rune-kit ships both widgets (`Table`, with 12
//! columns here, and `Markdown`, which wraps pulldown-cmark and highlights fenced code itself);
//! the app reads and parses on a task thread with a progress bar and a Cancel button, watches the
//! file with `notify` and decodes the encoding (UTF-8 with a BOM, invalid bytes).
//!
//! Rune-kit's `Markdown` parses on the UI thread (its parse cache is thread local), so the task
//! thread parses once more for the block count and the image list; see `docs/research/rune.md`.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use notify::{RecursiveMode, Watcher};
use rune::{Align, Color, El, FileDialogOptions, Image, ScrollSpec, Tx, col, el, row};
use rune_kit::markdown::Block;
use rune_kit::{
    Cell as GridCell, Markdown, ScrollBar, SortDir, Switch, Table, TableColumn, TableState,
};

use crate::app::State;
use crate::bench;
use crate::router::Route;
use crate::theme::{self, Tokens};
use crate::ui::{action, fmt_count, fmt_duration, label, muted, title};

/// Rows parsed before a chunk is handed to the view.
const CHUNK_ROWS: usize = 4096;
/// Widest a text column starts, in points.
const MAX_COLUMN: f32 = 320.0;
/// Rows looked at to pick column widths and alignment.
const SAMPLE_ROWS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Csv,
    Markdown,
}

impl Kind {
    pub fn of(path: &Path) -> Option<Kind> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "csv" => Some(Kind::Csv),
            "md" | "markdown" => Some(Kind::Markdown),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Load {
    Idle,
    Loading,
    Ready,
    Cancelled,
    Failed(String),
}

/// The rows of a CSV: every cell is a string, row after row.
#[derive(Clone, Default)]
pub struct Csv {
    pub headers: Vec<String>,
    cells: Vec<Box<str>>,
    pub numeric: Vec<bool>,
    pub widths: Vec<f32>,
}

impl Csv {
    pub fn rows(&self) -> usize {
        self.cells
            .len()
            .checked_div(self.headers.len())
            .unwrap_or(0)
    }

    pub fn cell(&self, row: usize, column: usize) -> &str {
        self.cells
            .get(row * self.headers.len() + column)
            .map_or("", |c| c)
    }

    pub fn column(&self, name: &str) -> Option<usize> {
        self.headers.iter().position(|h| h == name)
    }

    /// Alignment and width of each column, from the first rows (a number is right-aligned).
    fn measure(&mut self) {
        let cols = self.headers.len();
        let sample = self.rows().min(SAMPLE_ROWS);
        self.numeric = (0..cols)
            .map(|c| sample > 0 && (0..sample).all(|r| self.cell(r, c).parse::<f64>().is_ok()))
            .collect();
        self.widths = (0..cols)
            .map(|c| {
                let longest = (0..sample)
                    .map(|r| self.cell(r, c).chars().take(60).count())
                    .chain([self.headers[c].chars().count() + 3])
                    .max()
                    .unwrap_or(8);
                // A number later in the file can be longer than the first rows show.
                let floor = if self.numeric[c] { 104.0 } else { 64.0 };
                (longest as f32 * 8.4 + 24.0).clamp(floor, MAX_COLUMN)
            })
            .collect();
    }
}

/// A Markdown document and what the task thread found in it.
pub struct MdDoc {
    pub text: Arc<str>,
    pub bytes: usize,
    pub blocks: usize,
    pub images: usize,
    pub sources: Vec<String>,
}

pub struct Files {
    pub path: Option<PathBuf>,
    pub kind: Option<Kind>,
    pub load: Load,
    /// Bumped by every load, so a slower worker's answer for an older one is dropped.
    pub seq: u64,
    pub cancel: Arc<AtomicBool>,
    pub progress: f32,
    pub csv: Arc<Csv>,
    /// Rows in sorted order (indices into `csv`); `None` is the file's order.
    pub order: Option<Vec<u32>>,
    pub sort_seq: u64,
    pub table: TableState,
    pub md: Option<Arc<MdDoc>>,
    pub md_images: Vec<(String, Image)>,
    pub watch: bool,
    watcher: Option<notify::RecommendedWatcher>,
    pub lossy: bool,
    pub bytes: u64,
    /// Loads of a watched file replace the table without a progress bar.
    pub reloading: bool,
    pub started: Option<Instant>,
    pub parsed_at: Option<Instant>,
    pub parse_ms: Option<f64>,
    /// When the watcher reported the last change.
    pub event_at: Option<Instant>,
    /// `(trigger, worker finished)` of the last sort (the `csv-sort` scenario).
    pub sort_done: Option<f64>,
    /// Sort by this column once the load finishes (`--state=files-csv`).
    pub then_sort: Option<&'static str>,
    /// Layout of the Markdown viewport and content (height of each), read by `md-scroll`.
    pub md_heights: (f32, f32),
}

impl Files {
    pub fn new() -> Files {
        Files {
            path: None,
            kind: None,
            load: Load::Idle,
            seq: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            progress: 0.0,
            csv: Arc::default(),
            order: None,
            sort_seq: 0,
            table: TableState::new().key("csv-table"),
            md: None,
            md_images: Vec::new(),
            watch: false,
            watcher: None,
            lossy: false,
            bytes: 0,
            reloading: false,
            started: None,
            parsed_at: None,
            parse_ms: None,
            event_at: None,
            sort_done: None,
            then_sort: None,
            md_heights: (0.0, 0.0),
        }
    }

    pub fn row_count(&self) -> usize {
        self.csv.rows()
    }

    /// The file row shown at table row `i`.
    pub fn row_index(&self, i: usize) -> usize {
        self.order.as_ref().map_or(i, |o| o[i] as usize)
    }

    pub fn name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or(String::new(), |n| n.to_string_lossy().into_owned())
    }
}

// ---- reading and parsing (task thread) ------------------------------------------------------

enum Msg {
    /// A chunk of rows; the first one carries the headers.
    Rows {
        headers: Option<Vec<String>>,
        cells: Vec<Box<str>>,
        progress: f32,
    },
    Progress(f32),
    Markdown(MdDoc),
}

enum Outcome {
    Finished {
        lossy: bool,
        bytes: u64,
        parsed_at: Instant,
    },
    Cancelled,
}

fn decode(bytes: &[u8], lossy: &mut bool) -> String {
    match String::from_utf8_lossy(bytes) {
        Cow::Borrowed(s) => s.to_string(),
        Cow::Owned(s) => {
            *lossy = true;
            s
        }
    }
}

fn read_csv(
    path: &Path,
    cancel: &AtomicBool,
    sink: &mut dyn FnMut(Msg),
) -> Result<Outcome, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let total = bytes.len() as u64;
    // A UTF-8 byte order mark is not part of the first header.
    let data = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(data);
    let mut lossy = false;
    let headers: Vec<String> = reader
        .byte_headers()
        .map_err(|e| e.to_string())?
        .iter()
        .map(|h| decode(h, &mut lossy))
        .collect();
    let cols = headers.len();
    if cols == 0 {
        return Err("The file has no columns.".into());
    }
    let mut headers = Some(headers);
    let mut record = csv::ByteRecord::new();
    let mut cells: Vec<Box<str>> = Vec::with_capacity(CHUNK_ROWS * cols);
    let mut in_chunk = 0;
    while reader
        .read_byte_record(&mut record)
        .map_err(|e| e.to_string())?
    {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Outcome::Cancelled);
        }
        for i in 0..cols {
            cells.push(decode(record.get(i).unwrap_or(b""), &mut lossy).into_boxed_str());
        }
        in_chunk += 1;
        if in_chunk == CHUNK_ROWS {
            sink(Msg::Rows {
                headers: headers.take(),
                cells: std::mem::take(&mut cells),
                progress: reader.position().byte() as f32 / total.max(1) as f32,
            });
            in_chunk = 0;
        }
    }
    sink(Msg::Rows {
        headers: headers.take(),
        cells,
        progress: 1.0,
    });
    Ok(Outcome::Finished {
        lossy,
        bytes: total,
        parsed_at: Instant::now(),
    })
}

/// Counts the images that stand as blocks of their own (the ones Rune-kit's `Markdown` draws).
fn count_images(blocks: &[Block], sources: &mut Vec<String>) -> usize {
    blocks
        .iter()
        .map(|block| match block {
            Block::Image { src, .. } => {
                if !sources.contains(src) {
                    sources.push(src.clone());
                }
                1
            }
            Block::List { items, .. } => items.iter().map(|i| count_images(i, sources)).sum(),
            Block::Quote(inner) => count_images(inner, sources),
            _ => 0,
        })
        .sum()
}

fn read_markdown(
    path: &Path,
    cancel: &AtomicBool,
    sink: &mut dyn FnMut(Msg),
) -> Result<Outcome, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    sink(Msg::Progress(0.3));
    let total = bytes.len() as u64;
    let mut lossy = false;
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let text = decode(body, &mut lossy);
    if cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Cancelled);
    }
    let blocks = rune_kit::markdown::parse(&text);
    let mut sources = Vec::new();
    let images = count_images(&blocks, &mut sources);
    sink(Msg::Markdown(MdDoc {
        bytes: text.len(),
        blocks: blocks.len(),
        images,
        sources,
        text: text.into(),
    }));
    Ok(Outcome::Finished {
        lossy,
        bytes: total,
        parsed_at: Instant::now(),
    })
}

/// Sorted row order for `column`: numbers by value, text by string, ties by file order. Pure, so
/// it runs on a task thread over the shared rows.
pub fn sort_order(csv: &Csv, column: &str, dir: SortDir) -> Vec<u32> {
    let rows = csv.rows();
    let mut order: Vec<u32> = (0..rows as u32).collect();
    let Some(c) = csv.column(column) else {
        return order;
    };
    if csv.numeric[c] {
        let keys: Vec<f64> = (0..rows)
            .map(|r| csv.cell(r, c).parse().unwrap_or(f64::NAN))
            .collect();
        order.sort_by(|&a, &b| {
            dir.apply(keys[a as usize].total_cmp(&keys[b as usize]))
                .then(a.cmp(&b))
        });
    } else {
        order.sort_by(|&a, &b| {
            dir.apply(csv.cell(a as usize, c).cmp(csv.cell(b as usize, c)))
                .then(a.cmp(&b))
        });
    }
    order
}

// ---- state transitions (UI thread) ---------------------------------------------------------

pub fn files_dialog() -> FileDialogOptions {
    let mut options =
        FileDialogOptions::new().filter("CSV and Markdown", &["csv", "md", "markdown"]);
    options.title = "Open File".into();
    options
}

impl State {
    /// File > Open File…: choose a file, then show it on the Files page.
    pub fn open_file_dialog(&mut self, tx: &mut Tx) {
        tx.open_file(files_dialog(), |s: &mut State, picked, tx: &mut Tx| {
            if let Some(path) = crate::interop::chosen(picked) {
                s.open_path(path, tx);
            }
        });
    }

    /// A file dropped on the window: the first CSV or Markdown file opens.
    pub fn open_dropped(&mut self, files: &[PathBuf], tx: &mut Tx) -> bool {
        match files.iter().find(|p| Kind::of(p).is_some()) {
            Some(path) => self.open_path(path.clone(), tx),
            None => false,
        }
    }

    /// Opens `path` on the Files page and starts reading it. False for a type that is not
    /// supported.
    pub fn open_path(&mut self, path: PathBuf, tx: &mut Tx) -> bool {
        self.navigate(Route::Files, tx);
        self.start_files_load(path, false)
    }

    /// Reads the file on a task thread (inline in headless tests, which have no event loop).
    pub fn start_files_load(&mut self, path: PathBuf, reloading: bool) -> bool {
        let Some(kind) = Kind::of(&path) else {
            self.files.load = Load::Failed("Only CSV and Markdown files open here.".into());
            self.files.path = Some(path);
            return false;
        };
        let f = &mut self.files;
        f.cancel.store(true, Ordering::Relaxed);
        f.cancel = Arc::new(AtomicBool::new(false));
        f.seq += 1;
        f.path = Some(path.clone());
        f.kind = Some(kind);
        f.load = Load::Loading;
        f.progress = 0.0;
        f.reloading = reloading;
        f.started = Some(Instant::now());
        f.parsed_at = None;
        f.parse_ms = None;
        f.sort_done = None;
        f.lossy = false;
        let (seq, cancel, started) = (f.seq, f.cancel.clone(), Instant::now());
        let run = move |sink: &mut dyn FnMut(Msg)| match kind {
            Kind::Csv => read_csv(&path, &cancel, sink),
            Kind::Markdown => read_markdown(&path, &cancel, sink),
        };
        let Some(handle) = self.handle.clone() else {
            let mut msgs = Vec::new();
            let outcome = run(&mut |m| msgs.push(m));
            for m in msgs {
                self.files_apply(seq, m, 1.0);
            }
            self.files_finish(seq, outcome, started);
            return true;
        };
        let spawned = rune::task::spawn("files-load", move || {
            let sink_handle = handle.clone();
            let outcome = run(&mut |m| {
                sink_handle.update(move |s, tx| {
                    tx.instant();
                    let scale = tx.scale();
                    s.files_apply(seq, m, scale);
                });
            });
            handle.update(move |s, tx| {
                tx.instant();
                s.files_finish(seq, outcome, started);
            });
        });
        if let Err(e) = spawned {
            self.files.load = Load::Failed(format!("Could not start the task: {e}"));
        }
        true
    }

    fn files_apply(&mut self, seq: u64, msg: Msg, scale: f32) {
        if seq != self.files.seq {
            return;
        }
        match msg {
            Msg::Progress(p) => self.files.progress = p,
            Msg::Rows {
                headers,
                cells,
                progress,
            } => {
                let f = &mut self.files;
                f.progress = progress;
                if let Some(headers) = headers {
                    // The first chunk replaces what was shown.
                    f.csv = Arc::new(Csv {
                        headers,
                        ..Csv::default()
                    });
                    f.order = None;
                    f.table.clear_sort();
                    f.table.clear_selection();
                    f.md = None;
                }
                let csv = Arc::make_mut(&mut f.csv);
                let first = csv.cells.is_empty();
                csv.cells.extend(cells);
                if first {
                    csv.measure();
                }
                bench::mark_rows_landed();
            }
            Msg::Markdown(doc) => {
                let dir = self
                    .files
                    .path
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf);
                let images = self.cache().map(|cache| {
                    doc.sources
                        .iter()
                        .filter(|src| !src.contains("://"))
                        .map(|src| {
                            let path = dir
                                .as_ref()
                                .map_or_else(|| PathBuf::from(src), |d| d.join(src));
                            (src.clone(), cache.file(path, 700.0, scale))
                        })
                        .collect::<Vec<_>>()
                });
                let f = &mut self.files;
                f.md_images = images.unwrap_or_default();
                f.md = Some(Arc::new(doc));
                f.csv = Arc::default();
                f.order = None;
                bench::mark_rows_landed();
            }
        }
    }

    fn files_finish(&mut self, seq: u64, outcome: Result<Outcome, String>, started: Instant) {
        if seq != self.files.seq {
            return;
        }
        let f = &mut self.files;
        f.reloading = false;
        let name = f
            .path
            .as_ref()
            .map_or_else(String::new, |p| p.display().to_string());
        let took = started.elapsed();
        match &outcome {
            Ok(Outcome::Finished { bytes, .. }) => log::info!(
                "file load {name}: {bytes} bytes in {:.1} ms",
                took.as_secs_f64() * 1000.0
            ),
            Ok(Outcome::Cancelled) => log::info!("file load {name}: cancelled"),
            Err(e) => log::error!("file load {name}: {e}"),
        }
        match outcome {
            Ok(Outcome::Finished {
                lossy,
                bytes,
                parsed_at,
            }) => {
                f.lossy = lossy;
                f.bytes = bytes;
                f.parsed_at = Some(parsed_at);
                f.parse_ms =
                    Some(parsed_at.saturating_duration_since(started).as_secs_f64() * 1000.0);
                f.progress = 1.0;
                f.load = Load::Ready;
                if let Some(column) = f.then_sort.take() {
                    f.table.set_sort(column, SortDir::Ascending);
                    self.files_sort(column, SortDir::Ascending);
                }
                // The frame after the last chunk is the one that shows every row.
                bench::mark_rows_landed();
            }
            Ok(Outcome::Cancelled) => f.load = Load::Cancelled,
            Err(e) => f.load = Load::Failed(e),
        }
    }

    /// The Cancel button.
    pub fn cancel_files_load(&mut self) {
        if self.files.load == Load::Loading {
            self.files.cancel.store(true, Ordering::Relaxed);
            self.files.seq += 1;
            self.files.load = Load::Cancelled;
        }
    }

    /// A header click on the CSV table: order the rows on a task thread.
    pub fn files_sort(&mut self, column: &str, dir: SortDir) {
        self.files.sort_seq += 1;
        let seq = self.files.sort_seq;
        let csv = self.files.csv.clone();
        let column = column.to_string();
        let trigger = Instant::now();
        let work = move || (sort_order(&csv, &column, dir), trigger);
        let Some(handle) = self.handle.clone() else {
            self.files.order = Some(work().0);
            return;
        };
        let spawned = rune::task::spawn("files-sort", move || {
            let (order, trigger) = work();
            let ms = trigger.elapsed().as_secs_f64() * 1000.0;
            handle.update(move |s, tx| {
                tx.instant();
                if seq != s.files.sort_seq {
                    return;
                }
                s.files.order = Some(order);
                s.files.sort_done = Some(ms);
                s.files.table.clear_selection();
                // The viewport follows the row that was on top; show the new first row instead.
                tx.scroll_to_y(CSV_VIEWPORT, 0.0);
                bench::mark_rows_landed();
            });
        });
        if let Err(e) = spawned {
            self.files.load = Load::Failed(format!("Could not start the task: {e}"));
        }
    }

    /// The Watch switch: reload the open file when it changes on disk.
    pub fn set_files_watch(&mut self, on: bool) {
        self.files.watch = on;
        self.files.watcher = None;
        let (Some(path), Some(handle)) = (self.files.path.clone(), self.handle.clone()) else {
            return;
        };
        if !on {
            return;
        }
        // The folder, not the file: an editor that saves by renaming a new file over the old one
        // replaces the inode a file watch would hold.
        let (Some(dir), Some(name)) = (
            path.parent().map(Path::to_path_buf),
            path.file_name().map(|n| n.to_os_string()),
        ) else {
            return;
        };
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else { return };
            if matches!(event.kind, notify::EventKind::Access(_)) {
                return;
            }
            if event.paths.iter().any(|p| p.file_name() == Some(&name)) {
                let at = Instant::now();
                handle.update(move |s, tx| {
                    tx.instant();
                    s.files_changed(at);
                });
            }
        })
        .and_then(|mut w| w.watch(&dir, RecursiveMode::NonRecursive).map(|()| w));
        match watcher {
            Ok(w) => self.files.watcher = Some(w),
            Err(e) => {
                self.files.watch = false;
                self.files.load = Load::Failed(format!("Could not watch the file: {e}"));
            }
        }
    }

    /// The watcher saw the file change: read it again (an older read still running is dropped).
    pub fn files_changed(&mut self, at: Instant) {
        if !self.files.watch {
            return;
        }
        let Some(path) = self.files.path.clone() else {
            return;
        };
        self.start_files_load(path, true);
        self.files.event_at = Some(at);
    }
}

// ---- views ----------------------------------------------------------------------------------

fn progress_bar(t: &Tokens, accent: Color, done: f32) -> El {
    let track = 160.0;
    el().key("files-progress")
        .role("progressbar")
        .label("Opening progress")
        .w(track)
        .h(6.0)
        .radius(3.0)
        .fill(t.border)
        .child(
            el().w(track * done.clamp(0.0, 1.0))
                .h(6.0)
                .radius(3.0)
                .fill(accent),
        )
}

fn status_line(f: &Files) -> String {
    match (&f.load, f.kind) {
        (Load::Loading, _) => format!("Opening {}…", f.name()),
        (Load::Ready, Some(Kind::Csv)) => format!(
            "{} rows · {} columns · Opened in {}{}{}",
            fmt_count(f.row_count()),
            f.csv.headers.len(),
            fmt_duration(f.parse_ms.unwrap_or(0.0)),
            match (f.table.sort(), f.sort_done) {
                (Some((column, _)), Some(ms)) =>
                    format!(" · Sorted by {column} in {}", fmt_duration(ms)),
                _ => String::new(),
            },
            if f.lossy {
                " · Invalid bytes replaced"
            } else {
                ""
            }
        ),
        (Load::Ready, Some(Kind::Markdown)) => f.md.as_ref().map_or(String::new(), |d| {
            format!(
                "{} blocks · Opened in {}{}",
                fmt_count(d.blocks),
                fmt_duration(f.parse_ms.unwrap_or(0.0)),
                if f.lossy {
                    " · Invalid bytes replaced"
                } else {
                    ""
                }
            )
        }),
        (Load::Cancelled, _) => "Opening cancelled.".into(),
        _ => String::new(),
    }
}

/// The part of the CSV table that scrolls: in a table wider than the page (`scroll_wide`) it is
/// the kit's inner `viewport`, and the key of the table itself scrolls nothing.
pub const CSV_VIEWPORT: &str = "csv-list/viewport-scroll-area/viewport";

const TOOLBAR_H: f32 = 44.0;
const STATUS_H: f32 = 28.0;

/// The Files page of the main window.
pub fn page(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let f = &s.files;
    let busy = f.load == Load::Loading && !f.reloading;
    let has_file = f.path.is_some() && f.kind.is_some();
    let kit = theme::kit(t, accent);
    let watch = Switch::new(f.watch)
        .label("Watch")
        .on_toggle(|s: &mut State| s.set_files_watch(!s.files.watch))
        .build(&kit)
        .key("files-watch");
    let mut bar = row()
        .key("files-toolbar")
        .w_full()
        .h(TOOLBAR_H)
        .px(t.space_lg)
        .items_center()
        .gap(t.space_md)
        .child(action(
            t,
            accent,
            z,
            "files-open",
            "Open File…",
            !busy,
            |s, tx| s.open_file_dialog(tx),
        ))
        .children(has_file.then(|| label(t, z, f.name()).truncate().shrink()))
        .child(el().grow(1.0));
    if busy {
        bar = bar
            .child(action(
                t,
                accent,
                z,
                "files-cancel",
                "Cancel",
                true,
                |s, _| s.cancel_files_load(),
            ))
            .child(progress_bar(t, accent, f.progress));
    }
    if has_file {
        bar = bar.child(watch);
    }
    let body = match &f.load {
        Load::Failed(e) => message(t, accent, z, &format!("Could not open {}.", f.name()), e),
        Load::Cancelled => message(
            t,
            accent,
            z,
            "Opening cancelled.",
            "Open the file again to see it.",
        ),
        _ if !has_file => message(
            t,
            accent,
            z,
            "No file open",
            "Open a CSV or Markdown file to see it here.",
        ),
        _ => match (f.kind, &f.md) {
            (Some(Kind::Csv), _) if f.row_count() > 0 => csv_table(s, t, accent, z),
            (Some(Kind::Markdown), Some(doc)) => markdown_view(s, doc, t, accent),
            _ => message(t, accent, z, "Opening…", "Reading the file."),
        },
    };
    let status = row()
        .key("files-status")
        .w_full()
        .h(STATUS_H)
        .items_center()
        .px(t.space_lg)
        .child(muted(t, z, status_line(f)));
    col()
        .key("page-files")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(bar)
        .child(body)
        .child(status)
}

fn message(t: &Tokens, accent: Color, z: f32, head: &str, line: &str) -> El {
    col()
        .key("files-message")
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(t.space_sm)
        .child(title(t, z, head.to_string()))
        .child(muted(t, z, line.to_string()))
        .child(action(
            t,
            accent,
            z,
            "files-empty-open",
            "Open File…",
            true,
            |s, tx| s.open_file_dialog(tx),
        ))
}

fn csv_table(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let f = &s.files;
    let csv = f.csv.clone();
    let kit = theme::kit(t, accent);
    let mut table = Table::new(
        |s: &State| &s.files.table,
        |s: &mut State| &mut s.files.table,
        |s: &State| s.files.row_count(),
        |s: &State, i| Cow::Owned(s.files.row_index(i).to_string()),
    );
    for (i, header) in csv.headers.iter().enumerate() {
        let mut column = TableColumn::new(header.clone(), header.clone())
            .width(csv.widths.get(i).copied().unwrap_or(120.0))
            .min(48.0)
            .sortable();
        if csv.numeric.get(i).copied().unwrap_or(false) {
            column = column.align(Align::End);
        }
        table = table.column(column);
    }
    let style = rune_kit::TableStyle {
        row_height: t.row_height * z,
        header_height: 28.0 * z,
        cell_pad: t.space_md,
        font: rune::TextStyle::new(t.font_md * z, 400.0),
        mono: rune::TextStyle::new(t.font_md * z, 400.0)
            .family(rune::Family::Mono)
            .features("'tnum' 1"),
        header_font: rune::TextStyle::new(t.font_sm * z, 500.0),
        text: t.text,
        muted: t.text_muted,
        header_text: t.text_muted,
        rule: t.border,
        selected: t.selection,
        stripe: t.surface,
    };
    table
        .cell(|s: &State, i, column| {
            let f = &s.files;
            let c = f.csv.column(column).unwrap_or(0);
            GridCell::text(f.csv.cell(f.row_index(i), c))
        })
        .on_sort(|s: &mut State, column, dir, _| s.files_sort(column, dir))
        .scroll_wide(true)
        .scroll_bar_styled(theme::scrollbar(t, &kit))
        .zebra(true)
        .style(style)
        .name("CSV rows")
        .build(s, &kit)
        .key("csv-list")
        .grow(1.0)
        .min_h(0.0)
}

fn markdown_view(s: &State, doc: &Arc<MdDoc>, t: &Tokens, accent: Color) -> El {
    let kit = theme::kit(t, accent);
    let images = s.files.md_images.clone();
    let view = Markdown::new(doc.text.to_string())
        .images(move |src| {
            images
                .iter()
                .find(|(source, _)| source == src)
                .map(|(_, image)| image.clone())
        })
        .on_link_tx(|_: &mut State, url, tx: &mut Tx| {
            let _ = tx.open_url(url);
        })
        .build(&kit)
        .key("md-doc")
        .w_full();
    col()
        .key("md-scroll")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .key("md-content")
                .w_full()
                .max_w(780.0)
                .px(t.space_lg)
                .py(t.space_md)
                .child(view),
        )
        .scroll_bar_styled(theme::scrollbar(t, &kit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Tx;

    fn temp_file(tag: &str, name: &str, bytes: &[u8]) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rune-bench-files-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("write");
        path
    }

    fn open(tag: &str, name: &str, bytes: &[u8]) -> State {
        let path = temp_file(tag, name, bytes);
        let mut s = State::new(Arc::default(), None);
        assert!(s.open_path(path, &mut Tx::default()));
        s
    }

    #[test]
    fn a_csv_keeps_quoted_commas_quotes_and_newlines() {
        let s = open(
            "quoted",
            "a.csv",
            b"id,note\n1,\"a, \"\"b\"\"\nc\"\n2,plain\n",
        );
        assert_eq!(s.files.load, Load::Ready);
        assert_eq!(s.files.csv.rows(), 2);
        assert_eq!(s.files.csv.cell(0, 1), "a, \"b\"\nc");
        assert_eq!(s.files.csv.numeric, [true, false]);
    }

    #[test]
    fn a_utf8_bom_is_not_part_of_the_first_header() {
        let s = open("bom", "bom.csv", b"\xEF\xBB\xBFid,name\n1,Zo\xC3\xAB\n");
        assert_eq!(s.files.csv.headers, ["id", "name"]);
        assert_eq!(s.files.csv.cell(0, 1), "Zo\u{eb}");
        assert!(!s.files.lossy);
    }

    #[test]
    fn invalid_bytes_are_replaced_and_reported() {
        let s = open("invalid", "bad.csv", b"id,name\n1,ab\xFFcd\n");
        assert_eq!(s.files.load, Load::Ready);
        assert_eq!(s.files.csv.cell(0, 1), "ab\u{fffd}cd");
        assert!(s.files.lossy);
    }

    #[test]
    fn sorting_orders_numbers_by_value_and_text_by_string() {
        let s = open("sort", "s.csv", b"id,score,name\n1,10,b\n2,9,a\n3,100,c\n");
        let csv = &s.files.csv;
        assert_eq!(sort_order(csv, "score", SortDir::Ascending), [1, 0, 2]);
        assert_eq!(sort_order(csv, "score", SortDir::Descending), [2, 0, 1]);
        assert_eq!(sort_order(csv, "name", SortDir::Ascending), [1, 0, 2]);
    }

    #[test]
    fn markdown_counts_blocks_and_block_images() {
        let text = "# Title\n\ntext\n\n![a](x.png)\n\n- item\n\n  ![b](y.png)\n\n![c](x.png)\n";
        let s = open("md", "d.md", text.as_bytes());
        let doc = s.files.md.as_ref().expect("document");
        assert_eq!((doc.images, doc.sources.len()), (3, 2));
        assert!(doc.blocks >= 4);
        assert_eq!(s.files.load, Load::Ready);
    }

    #[test]
    fn another_file_type_is_refused_with_a_reason() {
        let path = temp_file("txt", "a.txt", b"hello");
        let mut s = State::new(Arc::default(), None);
        assert!(!s.open_path(path, &mut Tx::default()));
        assert!(matches!(s.files.load, Load::Failed(_)));
    }

    #[test]
    fn cancel_drops_the_answer_of_a_load_in_flight() {
        let mut s = State::new(Arc::default(), None);
        s.files.load = Load::Loading;
        let seq = s.files.seq;
        s.cancel_files_load();
        assert_eq!(s.files.load, Load::Cancelled);
        s.files_finish(
            seq,
            Ok(Outcome::Finished {
                lossy: false,
                bytes: 1,
                parsed_at: Instant::now(),
            }),
            Instant::now(),
        );
        assert_eq!(s.files.load, Load::Cancelled, "a late answer is ignored");
    }

    #[test]
    fn a_change_on_disk_reloads_a_watched_file() {
        let path = temp_file("watch", "w.csv", b"id\n1\n");
        let mut s = State::new(Arc::default(), None);
        s.open_path(path.clone(), &mut Tx::default());
        s.files.watch = true;
        assert_eq!(s.files.csv.rows(), 1);
        std::fs::write(&path, b"id\n1\n2\n3\n").expect("rewrite");
        s.files_changed(Instant::now());
        assert_eq!(s.files.csv.rows(), 3);
        s.files.watch = false;
        std::fs::write(&path, b"id\n1\n").expect("rewrite");
        s.files_changed(Instant::now());
        assert_eq!(s.files.csv.rows(), 3, "Watch off: no reload");
    }

    #[test]
    fn the_fixtures_open_when_they_exist() {
        let Some(dir) = crate::editor::fixture_dir(None, "files", "data.csv") else {
            return;
        };
        let s = open_fixture(&dir.join("data-invalid.csv"));
        assert!(s.files.lossy);
        let s = open_fixture(&dir.join("data-bom.csv"));
        assert_eq!(s.files.csv.headers[0], "id");
    }

    fn open_fixture(path: &Path) -> State {
        let mut s = State::new(Arc::default(), None);
        assert!(s.open_path(path.to_path_buf(), &mut Tx::default()));
        s
    }
}
