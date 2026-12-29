//! The Files window and route: state, background loading, sorting and watching. A CSV is parsed
//! with the `csv` crate on a worker and streamed to the UI thread in chunks of rows, so the first
//! rows are on screen while the rest still parse; a Markdown file is parsed and highlighted on a
//! worker (`markdown.rs`). The window can watch the file (`notify`) and reload when it changes.
//! The views are in `files_ui.rs`.

use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Instant, SystemTime};

use cpui::{Sort, Waker};

use crate::markdown::{self, Doc, Metrics, Row};

/// Rows in the first chunk (so something shows early) and in every later one.
const CHUNK_FIRST: usize = 500;
const CHUNK: usize = 8_192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// No file open.
    Empty,
    Loading,
    Ready,
    Failed(String),
    /// The Cancel button stopped the load.
    Cancelled,
}

/// Rows of a CSV as one string and the byte range of every field.
#[derive(Debug, Default)]
pub struct Chunk {
    text: String,
    fields: Vec<(u32, u32)>,
    pub rows: usize,
    cols: usize,
}

impl Chunk {
    fn new(cols: usize) -> Chunk {
        Chunk {
            cols,
            ..Chunk::default()
        }
    }

    pub fn cell(&self, row: usize, col: usize) -> &str {
        self.fields
            .get(row * self.cols + col)
            .and_then(|&(a, b)| self.text.get(a as usize..b as usize))
            .unwrap_or("")
    }
}

#[derive(Default)]
pub struct Csv {
    pub headers: Vec<String>,
    chunks: Vec<Arc<Chunk>>,
    starts: Vec<usize>,
    pub rows: usize,
    /// Per column: every sampled value is a number (right-aligned).
    pub numeric: Vec<bool>,
    /// Declared column widths from the first rows.
    pub widths: Vec<f32>,
    pub sort: Option<Sort>,
    pub order: Option<Vec<u32>>,
    /// A new order arrived: the next frame scrolls the table to its first row.
    pub to_top: bool,
    pub col_widths: Vec<f32>,
    pub selected: Option<usize>,
}

impl Csv {
    fn new(headers: Vec<String>) -> Csv {
        Csv {
            headers,
            ..Csv::default()
        }
    }

    fn push(&mut self, chunk: Chunk) {
        if self.chunks.is_empty() {
            self.measure(&chunk);
        }
        self.starts.push(self.rows);
        self.rows += chunk.rows;
        self.chunks.push(Arc::new(chunk));
    }

    /// Numeric columns and widths from the first rows.
    fn measure(&mut self, chunk: &Chunk) {
        let sample = chunk.rows.min(200);
        self.numeric = (0..self.headers.len())
            .map(|col| {
                sample > 0
                    && (0..sample).all(|row| {
                        let cell = chunk.cell(row, col);
                        !cell.is_empty() && cell.parse::<f64>().is_ok()
                    })
            })
            .collect();
        self.widths = (0..self.headers.len())
            .map(|col| {
                let longest = (0..sample)
                    .map(|row| {
                        chunk
                            .cell(row, col)
                            .lines()
                            .next()
                            .unwrap_or("")
                            .chars()
                            .count()
                    })
                    .max()
                    .unwrap_or(0)
                    .max(self.headers[col].chars().count() + 3);
                (longest as f32 * 7.5 + 24.0).clamp(64.0, 300.0)
            })
            .collect();
    }

    pub fn cell(&self, row: usize, col: usize) -> &str {
        let chunk = self.starts.partition_point(|&start| start <= row);
        let Some(index) = chunk.checked_sub(1) else {
            return "";
        };
        self.chunks[index].cell(row - self.starts[index], col)
    }

    pub fn is_empty(&self) -> bool {
        self.rows == 0
    }
}

/// A parsed document and its layout for the latest width.
#[derive(Default)]
pub struct MdState {
    pub doc: Option<Arc<Doc>>,
    metrics: Option<Metrics>,
    laid_out: Option<(i32, Vec<Row>)>,
}

impl MdState {
    /// The rows for `width`, laid out again when the width changed.
    pub fn row_count(&self) -> usize {
        self.laid_out.as_ref().map_or(0, |(_, rows)| rows.len())
    }

    pub fn rows(&mut self, width: f32, measure: impl FnMut(bool, bool, &str) -> f32) -> &[Row] {
        let key = width.round() as i32;
        if self.laid_out.as_ref().is_none_or(|(w, _)| *w != key)
            && let Some(doc) = &self.doc
        {
            let metrics = self
                .metrics
                .get_or_insert_with(|| Metrics::measure(measure));
            self.laid_out = Some((key, markdown::layout(doc, width, metrics)));
        }
        self.laid_out.as_ref().map_or(&[], |(_, rows)| rows)
    }
}

/// A sort of the CSV rows: when it was asked for, finished, and first shown.
#[derive(Debug)]
pub struct SortTrack {
    seq: u64,
    pub requested: Instant,
    pub column: usize,
    pub rows: usize,
    pub done_at: Option<Instant>,
    pub visible: Option<Instant>,
}

/// A marker text the `file-watch` scenario waits for on screen.
#[derive(Debug)]
pub struct Probe {
    pub text: String,
    pub written: Instant,
    pub visible: Option<Instant>,
}

enum Msg {
    Header(u64, Vec<String>),
    Chunk(u64, Chunk, f32),
    Progress(u64, f32),
    CsvDone {
        seq: u64,
        at: Instant,
        bom: bool,
        invalid: bool,
    },
    MdDone {
        seq: u64,
        at: Instant,
        doc: Box<Doc>,
        bom: bool,
        invalid: bool,
        file_bytes: u64,
    },
    Failed(u64, String),
    Cancelled(u64),
    Sorted {
        seq: u64,
        order: Vec<u32>,
        at: Instant,
    },
    /// The watcher saw the file change.
    Changed,
}

pub struct FilesState {
    dir: Option<PathBuf>,
    pub path: Option<PathBuf>,
    pub kind: Option<Kind>,
    pub phase: Phase,
    pub progress: f32,
    pub file_bytes: u64,
    pub csv: Csv,
    pub md: MdState,
    /// The file started with a UTF-8 byte order mark (removed), or held bytes that are not UTF-8
    /// (shown as U+FFFD).
    pub bom: bool,
    pub invalid: bool,
    pub watch: bool,
    watcher: Option<notify::RecommendedWatcher>,
    stamp: Option<(u64, SystemTime)>,
    reload_again: bool,
    seq: u64,
    cancel: Arc<AtomicBool>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    waker: Option<Waker>,
    /// When the latest load started, when its worker finished, and the first presented frames
    /// that showed rows and all rows.
    pub started: Option<Instant>,
    pub done_at: Option<Instant>,
    pub first_visible: Option<Instant>,
    pub all_visible: Option<Instant>,
    drawn: bool,
    sort_seq: u64,
    pub sort_track: Option<SortTrack>,
    pub probe: Option<Probe>,
    probe_drawn: bool,
    /// Markdown row the next frame scrolls to.
    pub scroll_to: Option<usize>,
    /// Loads finished since the app started (the watch tests count reloads).
    pub loads: usize,
    /// A problem to show next to the status (watcher failed to start, and so on).
    pub warning: Option<String>,
    /// Languages syntect had no grammar for, from the latest Markdown file.
    pub plain_langs: Vec<String>,
    pub images: usize,
}

impl FilesState {
    pub fn new(dir: Option<PathBuf>) -> FilesState {
        let (tx, rx) = channel();
        FilesState {
            dir,
            path: None,
            kind: None,
            phase: Phase::Empty,
            progress: 0.0,
            file_bytes: 0,
            csv: Csv::default(),
            md: MdState::default(),
            bom: false,
            invalid: false,
            watch: false,
            watcher: None,
            stamp: None,
            reload_again: false,
            seq: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            tx,
            rx,
            waker: None,
            started: None,
            done_at: None,
            first_visible: None,
            all_visible: None,
            drawn: false,
            sort_seq: 0,
            sort_track: None,
            probe: None,
            probe_drawn: false,
            scroll_to: None,
            loads: 0,
            warning: None,
            plain_langs: Vec::new(),
            images: 0,
        }
    }

    /// The `--files-dir` folder or the first `results/tmp/files` found, if it holds `name`.
    pub fn fixture(&self, name: &str) -> Option<PathBuf> {
        crate::editor::find_fixture(self.dir.as_deref(), "files", name).map(|dir| dir.join(name))
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker.get_or_insert(waker);
    }

    /// Opens `path`: the content is replaced and the watcher (if on) follows the new file.
    pub fn open(&mut self, path: PathBuf) {
        let Some(kind) = Kind::of(&path) else {
            self.phase = Phase::Failed(format!(
                "{} is not a CSV or Markdown file.",
                path.file_name()
                    .map_or(Cow::Borrowed("The file"), |n| n.to_string_lossy())
            ));
            return;
        };
        log::info!("file open: {}", path.display());
        self.path = Some(path);
        self.kind = Some(kind);
        self.csv = Csv::default();
        self.md = MdState::default();
        self.bom = false;
        self.invalid = false;
        self.first_visible = None;
        self.all_visible = None;
        self.sort_track = None;
        if self.watch {
            self.start_watch();
        }
        self.start_load();
    }

    /// Loads the open file again (Try Again, a change seen by the watcher).
    pub fn reload(&mut self) {
        if self.path.is_some() {
            self.start_load();
        }
    }

    fn start_load(&mut self) {
        let (Some(path), Some(kind), Some(waker)) =
            (self.path.clone(), self.kind, self.waker.clone())
        else {
            return;
        };
        // A load still running is stopped; its messages are ignored by their old number.
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.seq += 1;
        self.phase = Phase::Loading;
        self.progress = 0.0;
        self.started = Some(Instant::now());
        self.done_at = None;
        self.stamp = file_stamp(&path);
        if kind == Kind::Csv {
            self.file_bytes = self.stamp.map_or(0, |(len, _)| len);
        }
        self.reload_again = false;
        self.warning = None;
        let (seq, cancel, tx) = (self.seq, Arc::clone(&self.cancel), self.tx.clone());
        let spawned = std::thread::Builder::new()
            .name("files-load".into())
            .spawn(move || {
                let result = match kind {
                    Kind::Csv => load_csv(&path, seq, &cancel, &tx, &waker),
                    Kind::Markdown => load_markdown(&path, seq, &cancel, &tx),
                };
                match result {
                    Ok(true) => {}
                    Ok(false) => {
                        let _ = tx.send(Msg::Cancelled(seq));
                    }
                    Err(message) => {
                        let _ = tx.send(Msg::Failed(seq, message));
                    }
                }
                waker.wake();
            });
        if let Err(error) = spawned {
            self.phase = Phase::Failed(format!("Could not start the loader: {error}"));
        }
    }

    /// The Cancel button: stops the load. A document already shown stays.
    pub fn cancel_load(&mut self) {
        if self.phase == Phase::Loading {
            self.cancel.store(true, Ordering::Relaxed);
            self.seq += 1;
            self.phase = Phase::Cancelled;
        }
    }

    pub fn loading(&self) -> bool {
        self.phase == Phase::Loading
    }

    pub fn has_content(&self) -> bool {
        !self.csv.is_empty() || self.md.doc.is_some()
    }

    // ---- watching ---------------------------------------------------------------------------

    pub fn set_watch(&mut self, on: bool) {
        self.watch = on;
        if on {
            self.start_watch();
        } else {
            self.watcher = None;
        }
    }

    fn start_watch(&mut self) {
        use notify::{RecursiveMode, Watcher};
        self.watcher = None;
        let (Some(path), Some(waker)) = (self.path.clone(), self.waker.clone()) else {
            return;
        };
        let (Some(dir), Some(name)) = (path.parent(), path.file_name().map(|n| n.to_owned()))
        else {
            return;
        };
        let tx = self.tx.clone();
        let handler = move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else { return };
            let relevant = matches!(
                event.kind,
                notify::EventKind::Create(_)
                    | notify::EventKind::Modify(_)
                    | notify::EventKind::Remove(_)
            ) && event
                .paths
                .iter()
                .any(|p| p.file_name().is_some_and(|n| *n == name));
            if relevant {
                let _ = tx.send(Msg::Changed);
                waker.wake();
            }
        };
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        match notify::recommended_watcher(handler).and_then(|mut watcher| {
            watcher.watch(dir, RecursiveMode::NonRecursive)?;
            Ok(watcher)
        }) {
            Ok(watcher) => self.watcher = Some(watcher),
            Err(error) => self.warning = Some(format!("Could not watch the file: {error}")),
        }
    }

    // ---- sorting ----------------------------------------------------------------------------

    /// Sorts the CSV rows by `csv.sort` on a thread; the table keeps its old order until the new
    /// one arrives.
    pub fn start_sort(&mut self) {
        let (Some(sort), Some(waker)) = (self.csv.sort, self.waker.clone()) else {
            self.csv.order = None;
            self.sort_track = None;
            return;
        };
        if self.csv.is_empty() {
            return;
        }
        self.sort_seq += 1;
        let seq = self.sort_seq;
        self.sort_track = Some(SortTrack {
            seq,
            requested: Instant::now(),
            column: sort.column,
            rows: self.csv.rows,
            done_at: None,
            visible: None,
        });
        let (chunks, starts, rows) = (
            self.csv.chunks.clone(),
            self.csv.starts.clone(),
            self.csv.rows,
        );
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new()
            .name("files-sort".into())
            .spawn(move || {
                let order = sorted_order(&chunks, &starts, rows, sort);
                let _ = tx.send(Msg::Sorted {
                    seq,
                    order,
                    at: Instant::now(),
                });
                waker.wake();
            });
        if let Err(error) = spawned {
            log::error!("cannot start the sort thread: {error}");
        }
    }

    // ---- messages ---------------------------------------------------------------------------

    /// Applies what the workers sent since the last call.
    pub fn drain(&mut self) {
        let messages: Vec<Msg> = self.rx.try_iter().collect();
        for message in messages {
            self.apply(message);
        }
    }

    fn apply(&mut self, message: Msg) {
        match message {
            Msg::Header(seq, headers) if seq == self.seq => {
                let sort = self.csv.sort;
                self.csv = Csv::new(headers);
                self.csv.sort = sort;
                self.md = MdState::default();
            }
            Msg::Chunk(seq, chunk, progress) if seq == self.seq => {
                self.csv.push(chunk);
                self.progress = progress;
            }
            Msg::Progress(seq, progress) if seq == self.seq => self.progress = progress,
            Msg::CsvDone {
                seq,
                at,
                bom,
                invalid,
            } if seq == self.seq => {
                self.bom = bom;
                self.invalid = invalid;
                self.finish(at);
                if self.csv.sort.is_some() {
                    self.start_sort();
                }
            }
            Msg::MdDone {
                seq,
                at,
                doc,
                bom,
                invalid,
                file_bytes,
            } if seq == self.seq => {
                self.bom = bom;
                self.invalid = invalid;
                self.file_bytes = file_bytes;
                self.plain_langs = doc.plain_langs.clone();
                self.images = doc.images;
                self.csv = Csv::default();
                self.md = MdState {
                    doc: Some(Arc::new(*doc)),
                    ..MdState::default()
                };
                self.finish(at);
            }
            Msg::Failed(seq, message) if seq == self.seq => {
                log::error!("file load failed: {message}");
                self.phase = Phase::Failed(message);
            }
            Msg::Cancelled(seq) if seq == self.seq => self.phase = Phase::Cancelled,
            Msg::Sorted { seq, order, at } => {
                if let Some(track) = self.sort_track.as_mut().filter(|t| t.seq == seq) {
                    track.done_at = Some(at);
                    self.csv.order = Some(order);
                    self.csv.to_top = true;
                }
            }
            Msg::Changed => self.changed(),
            _ => {}
        }
    }

    fn finish(&mut self, at: Instant) {
        log::info!(
            "file loaded: {} in {:.0} ms",
            self.path
                .as_ref()
                .map_or_else(String::new, |p| p.display().to_string()),
            self.started
                .map_or(0.0, |s| at.saturating_duration_since(s).as_secs_f64()
                    * 1000.0)
        );
        self.phase = Phase::Ready;
        self.progress = 1.0;
        self.done_at = Some(at);
        self.loads += 1;
        if self.reload_again {
            self.changed();
        }
    }

    /// The watcher saw a change: load again unless the size and time are the ones already loaded
    /// (metadata-only events), or a load is running (then once more after it).
    fn changed(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if self.loading() {
            self.reload_again = true;
            return;
        }
        self.reload_again = false;
        if self.watch && file_stamp(&path) != self.stamp {
            self.start_load();
        }
    }

    // ---- frames -----------------------------------------------------------------------------

    /// A view drew rows this pass.
    pub fn note_drawn(&mut self) {
        self.drawn = true;
    }

    /// A view drew a Markdown row with this text.
    pub fn note_text(&mut self, text: &str) {
        if let Some(probe) = &self.probe
            && probe.visible.is_none()
            && text.contains(&probe.text)
        {
            self.probe_drawn = true;
        }
    }

    /// Moves the stamps taken at paint time to the time the frame was presented.
    pub fn restamp(&mut self, fix: &dyn Fn(&mut Option<Instant>)) {
        fix(&mut self.first_visible);
        fix(&mut self.all_visible);
        if let Some(track) = &mut self.sort_track {
            fix(&mut track.visible);
        }
        if let Some(probe) = &mut self.probe {
            fix(&mut probe.visible);
        }
    }

    /// Called when a frame is presented.
    pub fn mark_visible(&mut self, now: Instant) {
        if self.drawn {
            self.first_visible.get_or_insert(now);
            if self.phase == Phase::Ready {
                self.all_visible.get_or_insert(now);
            }
            if let Some(track) = &mut self.sort_track
                && track.visible.is_none()
                && track.done_at.is_some()
            {
                track.visible = Some(now);
            }
        }
        if std::mem::take(&mut self.probe_drawn)
            && let Some(probe) = &mut self.probe
        {
            probe.visible.get_or_insert(now);
        }
        self.drawn = false;
    }

    /// Milliseconds from the start of the latest load to its worker finishing.
    pub fn parse_ms(&self) -> Option<f64> {
        let (started, done) = (self.started?, self.done_at?);
        Some(done.saturating_duration_since(started).as_secs_f64() * 1000.0)
    }

    pub fn status(&self) -> String {
        use crate::app::{format_duration, thousands};
        let mut parts = Vec::new();
        match &self.phase {
            Phase::Empty => return String::new(),
            Phase::Loading => {
                let done = match self.kind {
                    Some(Kind::Csv) if self.csv.rows > 0 => {
                        format!("Loading\u{2026} {} rows", thousands(self.csv.rows))
                    }
                    _ => "Loading\u{2026}".to_string(),
                };
                parts.push(format!("{done} {:.0}%", self.progress * 100.0));
            }
            Phase::Failed(_) => return "Could not open the file".into(),
            Phase::Cancelled => parts.push("Cancelled".into()),
            Phase::Ready => {
                if self.kind == Some(Kind::Csv) {
                    parts.push(format!("{} rows", thousands(self.csv.rows)));
                    parts.push(format!("{} columns", self.csv.headers.len()));
                } else if let Some(doc) = &self.md.doc {
                    parts.push(format!("{} blocks", thousands(doc.top_level)));
                }
                if let Some(ms) = self.parse_ms() {
                    parts.push(format!("Opened in {}", format_duration(ms)));
                }
                if let Some(track) = &self.sort_track
                    && let Some(done) = track.done_at
                    && let Some(name) = self.csv.headers.get(track.column)
                {
                    let ms = done.duration_since(track.requested).as_secs_f64() * 1000.0;
                    parts.push(format!("Sorted by {name} in {}", format_duration(ms)));
                }
            }
        }
        if self.bom {
            parts.push("BOM removed".into());
        }
        if self.invalid {
            parts.push("Invalid bytes shown as \u{fffd}".into());
        }
        parts.join(" \u{b7} ")
    }
}

fn file_stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

// ---- workers --------------------------------------------------------------------------------

/// What `parse_csv` produces for its caller.
#[derive(Debug, PartialEq)]
pub enum CsvEvent {
    Header(Vec<String>),
    /// A chunk of rows and the fraction of the file read so far.
    Chunk(usize, f32),
}

/// What a finished CSV parse found in the bytes.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CsvReport {
    pub rows: usize,
    pub bom: bool,
    pub invalid: bool,
}

fn lossy<'a>(bytes: &'a [u8], invalid: &mut bool) -> Cow<'a, str> {
    let text = String::from_utf8_lossy(bytes);
    *invalid |= matches!(text, Cow::Owned(_));
    text
}

/// Parses CSV from `source` (`total` bytes), calling `sink` with the header and with each chunk
/// of rows. `Ok(None)` means `cancel` was set. Rows with fewer fields than the header are padded
/// with empty cells and extra fields are dropped.
pub fn parse_csv<R: Read + Seek>(
    mut source: R,
    total: u64,
    cancel: &AtomicBool,
    mut sink: impl FnMut(CsvEvent, Chunk),
) -> Result<Option<CsvReport>, String> {
    let mut head = [0u8; 3];
    let read = source.read(&mut head).map_err(|e| e.to_string())?;
    let bom = read == 3 && head == [0xEF, 0xBB, 0xBF];
    source
        .seek(SeekFrom::Start(if bom { 3 } else { 0 }))
        .map_err(|e| e.to_string())?;
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(std::io::BufReader::with_capacity(1 << 20, source));
    let mut invalid = false;
    let headers: Vec<String> = reader
        .byte_headers()
        .map_err(|e| e.to_string())?
        .iter()
        .map(|field| lossy(field, &mut invalid).into_owned())
        .collect();
    if headers.is_empty() {
        return Err("The file has no header row.".into());
    }
    let cols = headers.len();
    sink(CsvEvent::Header(headers), Chunk::default());
    let mut chunk = Chunk::new(cols);
    let mut limit = CHUNK_FIRST;
    let mut rows = 0;
    let mut record = csv::ByteRecord::new();
    while reader
        .read_byte_record(&mut record)
        .map_err(|e| e.to_string())?
    {
        if rows % 256 == 0 && cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        for col in 0..cols {
            let text = lossy(record.get(col).unwrap_or(b""), &mut invalid);
            let start = chunk.text.len() as u32;
            chunk.text.push_str(&text);
            chunk.fields.push((start, chunk.text.len() as u32));
        }
        chunk.rows += 1;
        rows += 1;
        if chunk.rows >= limit {
            limit = CHUNK;
            let fraction = reader.position().byte() as f32 / total.max(1) as f32;
            let full = std::mem::replace(&mut chunk, Chunk::new(cols));
            sink(CsvEvent::Chunk(full.rows, fraction.min(1.0)), full);
        }
    }
    if chunk.rows > 0 {
        sink(CsvEvent::Chunk(chunk.rows, 1.0), chunk);
    }
    Ok(Some(CsvReport { rows, bom, invalid }))
}

/// Returns `Ok(false)` when cancelled.
fn load_csv(
    path: &Path,
    seq: u64,
    cancel: &AtomicBool,
    tx: &Sender<Msg>,
    waker: &Waker,
) -> Result<bool, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let total = file.metadata().map_err(|e| e.to_string())?.len();
    let report = parse_csv(file, total, cancel, |event, chunk| {
        match event {
            CsvEvent::Header(headers) => {
                let _ = tx.send(Msg::Header(seq, headers));
            }
            CsvEvent::Chunk(_, fraction) => {
                let _ = tx.send(Msg::Chunk(seq, chunk, fraction));
            }
        }
        waker.wake();
    })?;
    let Some(report) = report else {
        return Ok(false);
    };
    let _ = tx.send(Msg::CsvDone {
        seq,
        at: Instant::now(),
        bom: report.bom,
        invalid: report.invalid,
    });
    Ok(true)
}

fn load_markdown(
    path: &Path,
    seq: u64,
    cancel: &AtomicBool,
    tx: &Sender<Msg>,
) -> Result<bool, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file_bytes = bytes.len() as u64;
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let body = if bom { &bytes[3..] } else { &bytes[..] };
    let mut invalid = false;
    let text = lossy(body, &mut invalid);
    let dir = path.parent().unwrap_or(Path::new("."));
    let progress_tx = tx.clone();
    let parsed = markdown::parse(&text, dir, cancel, |fraction| {
        let _ = progress_tx.send(Msg::Progress(seq, fraction));
    });
    let Ok(doc) = parsed else {
        return Ok(false);
    };
    let _ = tx.send(Msg::MdDone {
        seq,
        at: Instant::now(),
        doc: Box::new(doc),
        bom,
        invalid,
        file_bytes,
    });
    Ok(true)
}

/// The order that lists the rows by `sort`: numbers compare as numbers when every value of the
/// column is one, otherwise as text. Equal values keep their file order.
pub fn sorted_order(chunks: &[Arc<Chunk>], starts: &[usize], rows: usize, sort: Sort) -> Vec<u32> {
    let cell = |row: usize| -> &str {
        let index = starts
            .partition_point(|&start| start <= row)
            .saturating_sub(1);
        chunks[index].cell(row - starts[index], sort.column)
    };
    let numbers: Option<Vec<f64>> = (0..rows)
        .map(|row| {
            let text = cell(row).trim();
            if text.is_empty() {
                Some(f64::NAN)
            } else {
                text.parse().ok()
            }
        })
        .collect();
    let mut order: Vec<u32> = (0..rows as u32).collect();
    match numbers {
        Some(values) => {
            order.sort_by(|&a, &b| sort.order(values[a as usize].total_cmp(&values[b as usize])))
        }
        None => order.sort_by(|&a, &b| sort.order(cell(a as usize).cmp(cell(b as usize)))),
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn parse(bytes: &[u8]) -> (Csv, CsvReport) {
        let mut csv = Csv::default();
        let report = parse_csv(
            Cursor::new(bytes.to_vec()),
            bytes.len() as u64,
            &AtomicBool::new(false),
            |event, chunk| match event {
                CsvEvent::Header(headers) => csv = Csv::new(headers),
                CsvEvent::Chunk(..) => csv.push(chunk),
            },
        )
        .unwrap()
        .unwrap();
        (csv, report)
    }

    #[test]
    fn quoted_fields_with_commas_quotes_and_newlines() {
        let (csv, report) =
            parse(b"id,note\n1,\"a, b\"\n2,\"say \"\"hi\"\"\nthen leave\"\n3,plain\n");
        assert_eq!(report.rows, 3);
        assert_eq!(csv.headers, ["id", "note"]);
        assert_eq!(csv.cell(0, 1), "a, b");
        assert_eq!(csv.cell(1, 1), "say \"hi\"\nthen leave");
        assert_eq!(csv.cell(2, 0), "3");
        assert_eq!(csv.cell(9, 0), "", "past the end is empty");
        assert_eq!(csv.numeric, [true, false]);
    }

    #[test]
    fn a_byte_order_mark_is_removed_and_invalid_bytes_are_replaced() {
        let (csv, report) = parse(b"\xEF\xBB\xBFname,city\nZo\xC3\xAB,Z\xC3\xBCrich\n");
        assert!(report.bom && !report.invalid);
        assert_eq!(csv.headers[0], "name", "no BOM in the first header");
        assert_eq!(csv.cell(0, 0), "Zo\u{eb}");
        let (csv, report) = parse(b"a,b\nbad \xFF\xFE bytes,ok\n");
        assert!(report.invalid && !report.bom);
        assert!(csv.cell(0, 0).contains('\u{fffd}'));
    }

    #[test]
    fn short_rows_are_padded_and_long_rows_trimmed() {
        let (csv, _) = parse(b"a,b,c\n1\n1,2,3,4\n");
        assert_eq!((csv.cell(0, 1), csv.cell(0, 2)), ("", ""));
        assert_eq!(csv.cell(1, 2), "3");
    }

    #[test]
    fn rows_arrive_in_chunks_and_cells_are_found_across_them() {
        let mut text = String::from("n\n");
        for n in 0..(CHUNK_FIRST + CHUNK + 5) {
            text.push_str(&format!("{n}\n"));
        }
        let mut sizes = Vec::new();
        let mut csv = Csv::default();
        parse_csv(
            Cursor::new(text.clone().into_bytes()),
            text.len() as u64,
            &AtomicBool::new(false),
            |event, chunk| match event {
                CsvEvent::Header(headers) => csv = Csv::new(headers),
                CsvEvent::Chunk(rows, _) => {
                    sizes.push(rows);
                    csv.push(chunk);
                }
            },
        )
        .unwrap();
        assert_eq!(sizes, [CHUNK_FIRST, CHUNK, 5]);
        for row in [0, CHUNK_FIRST - 1, CHUNK_FIRST, CHUNK_FIRST + CHUNK + 4] {
            assert_eq!(csv.cell(row, 0), row.to_string());
        }
    }

    #[test]
    fn cancel_stops_the_parse() {
        let text = "n\n1\n2\n";
        let done = parse_csv(
            Cursor::new(text.as_bytes().to_vec()),
            text.len() as u64,
            &AtomicBool::new(true),
            |_, _| {},
        )
        .unwrap();
        assert_eq!(done, None);
    }

    #[test]
    fn a_file_without_a_header_fails() {
        let error = parse_csv(
            Cursor::new(Vec::new()),
            0,
            &AtomicBool::new(false),
            |_, _| {},
        );
        assert!(error.is_err() || matches!(error, Ok(Some(CsvReport { rows: 0, .. }))));
    }

    fn csv_of(text: &str) -> Csv {
        parse(text.as_bytes()).0
    }

    #[test]
    fn sorting_is_numeric_for_numbers_and_stable() {
        let csv = csv_of("name,score\nb,10\na,9\nc,10\nd,\n");
        let order = |column, sort: fn(usize) -> Sort| {
            sorted_order(&csv.chunks, &csv.starts, csv.rows, sort(column))
        };
        // 9 < 10, the two 10s keep their file order, the empty value sorts last.
        assert_eq!(order(1, Sort::ascending), [1, 0, 2, 3]);
        assert_eq!(order(1, Sort::descending), [3, 0, 2, 1]);
        // Text column.
        assert_eq!(order(0, Sort::ascending), [1, 0, 2, 3]);
    }

    #[test]
    fn kinds_follow_the_extension() {
        assert_eq!(Kind::of(Path::new("a.CSV")), Some(Kind::Csv));
        assert_eq!(Kind::of(Path::new("a.md")), Some(Kind::Markdown));
        assert_eq!(Kind::of(Path::new("a.txt")), None);
        assert_eq!(Kind::of(Path::new("noext")), None);
    }

    fn wait_ready(files: &mut FilesState) {
        let started = Instant::now();
        while files.loading() && started.elapsed().as_secs() < 20 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            files.drain();
        }
    }

    #[test]
    fn loading_a_csv_off_the_ui_thread_and_sorting_it() {
        let dir = std::env::temp_dir().join(format!("cpui-files-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.csv");
        std::fs::write(&path, "k,v\nx,3\ny,1\nz,2\n").unwrap();
        let mut files = FilesState::new(None);
        files.set_waker(cpui::Waker::new(|| {}));
        files.open(path);
        wait_ready(&mut files);
        assert_eq!(files.phase, Phase::Ready);
        assert_eq!(files.csv.rows, 3);
        files.csv.sort = Some(Sort::ascending(1));
        files.start_sort();
        let started = Instant::now();
        while files.csv.order.is_none() && started.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            files.drain();
        }
        assert_eq!(files.csv.order.as_deref(), Some(&[1, 2, 0][..]));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_file_fails_and_an_unknown_type_is_refused() {
        let mut files = FilesState::new(None);
        files.set_waker(cpui::Waker::new(|| {}));
        files.open(PathBuf::from("/nonexistent/none.csv"));
        wait_ready(&mut files);
        assert!(matches!(files.phase, Phase::Failed(_)));
        files.open(PathBuf::from("/tmp/x.bin"));
        assert!(matches!(files.phase, Phase::Failed(ref m) if m.contains("x.bin")));
    }
}
