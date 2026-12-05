//! The Files page (File > Open File..., Opt+Cmd+O, or a file dropped on the window): a CSV file
//! in a sortable, virtualized table, or a Markdown file as rich text. Reading and parsing run on
//! the background executor and stream their result to the view in batches, with a progress bar
//! and a Cancel button. The Watch switch reloads the file when it changes on disk (`notify`).

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, ListAlignment, ListState, PathPromptOptions, Render,
    ScrollHandle, SharedString, Task, UniformListScrollHandle, Window, div, prelude::*, px,
    uniform_list,
};
use notify::{RecursiveMode, Watcher as _};

use crate::filedata::{self, Chunk, CsvParser, CsvTable};
use crate::fonts::Fonts;
use crate::format;
use crate::markdown::{self, Block, Style};
use crate::ops::{CancelGuard, elapsed_ms};
use crate::scrollbar::{self, Axis, ScrollbarState};
use crate::theme::Theme;
use crate::ui::{ROW_HEIGHT, button, enabled_when, frame_presented, progress_bar};

const TOOLBAR: f32 = 44.0;
const STATUS_BAR: f32 = 28.0;
const HEADER_HEIGHT: f32 = 28.0;
/// Pixels per character used to size CSV columns (Allo at 14 px), plus cell padding.
const CHAR_WIDTH: f32 = 7.6;
const CELL_PADDING: f32 = 24.0;
const MIN_COLUMN: f32 = 72.0;
const MAX_COLUMN: f32 = 360.0;
/// Rows of the table looked at to size the columns and to tell numbers from text.
const SAMPLE_ROWS: usize = 200;
/// Pixels per second the `md-scroll` scenario scrolls the document.
pub const PX_PER_SECOND: f64 = 2_000.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Csv,
    Markdown,
}

/// The kind of file by extension; `None` for anything else.
pub fn kind_of(path: &Path) -> Option<FileKind> {
    match path
        .extension()?
        .to_string_lossy()
        .to_ascii_lowercase()
        .as_str()
    {
        "csv" => Some(FileKind::Csv),
        "md" | "markdown" => Some(FileKind::Markdown),
        _ => None,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Empty,
    Loading,
    Ready,
    Cancelled,
    Failed,
}

/// What the worker thread sends while it reads a file.
enum Event {
    Meta {
        bytes: usize,
        bom: bool,
        invalid: usize,
    },
    Headers(Vec<String>),
    Rows(Chunk, f32),
    Blocks(Vec<Block>, f32),
    Done(Instant),
    Cancelled,
    Failed(String),
}

/// Timestamps and counts of one finished load, sent to a scenario driver.
pub struct LoadReport {
    pub started: Instant,
    /// When the worker finished parsing (taken on the worker thread).
    pub parsed_at: Instant,
    /// The first presented frame that showed rows or blocks.
    pub first_visible: Option<Instant>,
    /// The presented frame after the last batch was applied.
    pub all_visible: Option<Instant>,
    /// When the file watcher's event for this load reached the app (reloads only).
    pub event_at: Option<Instant>,
    pub rows: usize,
    pub columns: usize,
    pub blocks: usize,
    /// Local images in the document.
    pub images: usize,
    pub bytes: usize,
}

/// A finished column sort, sent to a scenario driver.
pub struct SortReport {
    pub started: Instant,
    pub done_at: Instant,
    pub visible: Instant,
    pub rows: usize,
}

struct CsvState {
    table: Arc<CsvTable>,
    /// Display order after a sort (indices into the table); empty while unsorted.
    order: Vec<u32>,
    sort: Option<(usize, bool)>,
    widths: Vec<f32>,
    numeric: Vec<bool>,
    scroll: UniformListScrollHandle,
    /// The sideways scroll of the whole table (header and rows).
    h_scroll: ScrollHandle,
    v_bar: ScrollbarState,
    h_bar: ScrollbarState,
}

struct MarkdownState {
    blocks: Vec<Block>,
    list: ListState,
    bar: ScrollbarState,
}

enum Content {
    None,
    Csv(CsvState),
    Markdown(MarkdownState),
}

pub struct FilesView {
    path: Option<PathBuf>,
    content: Content,
    phase: Phase,
    /// The next batch of data replaces the content on screen (a load just started).
    replace_pending: bool,
    progress: f32,
    error: Option<String>,
    bytes: usize,
    bom: bool,
    invalid: usize,
    parse_ms: Option<f64>,
    sort_ms: Option<f64>,
    sorting: bool,
    watch: bool,
    watcher: Option<notify::RecommendedWatcher>,
    watch_task: Option<Task<()>>,
    cancel: CancelGuard,
    task: Option<Task<()>>,
    sort_task: Option<Task<()>>,
    dialog_task: Option<Task<()>>,
    pub report_tx: Option<async_channel::Sender<LoadReport>>,
    pub sort_report_tx: Option<async_channel::Sender<SortReport>>,
}

impl FilesView {
    pub fn new() -> Self {
        Self {
            path: None,
            content: Content::None,
            phase: Phase::Empty,
            replace_pending: false,
            progress: 0.0,
            error: None,
            bytes: 0,
            bom: false,
            invalid: 0,
            parse_ms: None,
            sort_ms: None,
            sorting: false,
            watch: false,
            watcher: None,
            watch_task: None,
            cancel: CancelGuard::new(),
            task: None,
            sort_task: None,
            dialog_task: None,
            report_tx: None,
            sort_report_tx: None,
        }
    }

    #[cfg(test)]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Rows of the open CSV file that have been read so far.
    pub fn csv_rows(&self) -> usize {
        match &self.content {
            Content::Csv(csv) => csv.table.rows(),
            _ => 0,
        }
    }

    /// Local images (blocks with a path) in the open Markdown file.
    pub fn image_count(&self) -> usize {
        match &self.content {
            Content::Markdown(markdown) => markdown
                .blocks
                .iter()
                .filter(|block| matches!(block, Block::Image { path: Some(_), .. }))
                .count(),
            _ => 0,
        }
    }

    /// Scrolls the open Markdown file down by `pixels`.
    pub fn scroll_by(&self, pixels: f32) {
        if let Content::Markdown(markdown) = &self.content {
            markdown.list.scroll_by(px(pixels));
        }
    }

    /// Index of the CSV column called `name`.
    pub fn column_index(&self, name: &str) -> Option<usize> {
        match &self.content {
            Content::Csv(csv) => csv.table.headers.iter().position(|header| header == name),
            _ => None,
        }
    }

    /// Top-level blocks of the open Markdown file read so far.
    pub fn block_count(&self) -> usize {
        match &self.content {
            Content::Markdown(markdown) => markdown.blocks.len(),
            _ => 0,
        }
    }

    #[cfg(test)]
    pub fn markdown_text(&self) -> String {
        match &self.content {
            Content::Markdown(markdown) => markdown
                .blocks
                .iter()
                .map(Block::plain_text)
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        }
    }

    /// The cell shown at display row `row` (after a sort), for tests.
    #[cfg(test)]
    pub fn csv_cell(&self, row: usize, column: usize) -> Option<String> {
        let Content::Csv(csv) = &self.content else {
            return None;
        };
        let underlying = if csv.order.is_empty() {
            row
        } else {
            *csv.order.get(row)? as usize
        };
        Some(csv.table.cell(underlying, column).to_string())
    }

    /// Stops a running load (the Cancel button). Whatever was read stays on screen.
    pub fn cancel_load(&mut self, cx: &mut Context<Self>) {
        if self.phase == Phase::Loading {
            self.cancel
                .flag()
                .store(true, std::sync::atomic::Ordering::Relaxed);
            self.task = None;
            self.phase = Phase::Cancelled;
            cx.notify();
        }
    }

    /// The native open panel, then `open`. The panel has no type filter in GPUI 0.2.2, so
    /// another file type is refused after it is chosen.
    pub fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_task.is_some() {
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        self.dialog_task = Some(cx.spawn_in(window, async move |this, cx| {
            let picked = chosen.await;
            this.update_in(cx, |view, window, cx| {
                view.dialog_task = None;
                if let Ok(Ok(Some(paths))) = picked
                    && let Some(path) = paths.into_iter().next()
                {
                    view.open(path, window, cx);
                }
            })
            .ok();
        }));
    }

    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.load(path, None, window, cx);
    }

    /// Reads `path` on the background executor and streams the result into the view. A load
    /// that is already running is cancelled. The old content stays on screen until the first
    /// batch of the new one arrives, so a reload does not flash.
    fn load(
        &mut self,
        path: PathBuf,
        event_at: Option<Instant>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let started = Instant::now();
        let Some(kind) = kind_of(&path) else {
            self.cancel = CancelGuard::new();
            self.task = None;
            self.phase = Phase::Failed;
            self.error = Some(format!(
                "\u{201c}{}\u{201d} is not a CSV or Markdown file.",
                file_name(&path)
            ));
            self.path = Some(path);
            cx.notify();
            return;
        };
        self.path = Some(path.clone());
        self.error = None;
        self.phase = Phase::Loading;
        self.replace_pending = true;
        self.progress = 0.0;
        self.parse_ms = None;
        self.sort_ms = None;
        // Replacing the guard sets the flag of the load it replaces.
        self.cancel = CancelGuard::new();
        let cancel = self.cancel.flag();
        if self.watch {
            self.start_watching(window, cx);
        }
        let (sender, receiver) = async_channel::unbounded::<Event>();
        let label = path.display().to_string();
        log::info!("files: opening {label}");
        cx.background_executor()
            .spawn(async move { read_file(&path, kind, &cancel, &sender) })
            .detach();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut first_presented = None;
            let mut parsed_at = started;
            let mut finished = false;
            while !finished {
                let Ok(first) = receiver.recv().await else {
                    return;
                };
                let mut batch = vec![first];
                while let Ok(more) = receiver.try_recv() {
                    batch.push(more);
                }
                let applied = this.update_in(cx, |view, window, cx| {
                    let mut gained_data = false;
                    for event in batch {
                        match &event {
                            Event::Done(at) => {
                                parsed_at = *at;
                                finished = true;
                                log::info!(
                                    "files: {label} parsed in {:.0} ms",
                                    at.duration_since(started).as_secs_f64() * 1000.0
                                );
                            }
                            Event::Cancelled => {
                                finished = true;
                                log::info!("files: {label} cancelled");
                            }
                            Event::Failed(error) => {
                                finished = true;
                                log::error!("files: {label} failed: {error}");
                            }
                            Event::Rows(..) | Event::Blocks(..) => gained_data = true,
                            _ => {}
                        }
                        view.apply(event, started);
                    }
                    cx.notify();
                    (gained_data && first_presented.is_none()).then(|| frame_presented(window))
                });
                match applied {
                    Ok(Some(presented)) => first_presented = Some(presented),
                    Ok(None) => {}
                    Err(_) => return,
                }
            }
            let last = this.update_in(cx, |_, window, _| frame_presented(window));
            let Ok(last) = last else { return };
            let first_visible = match first_presented {
                Some(presented) => presented.recv().await.ok(),
                None => None,
            };
            let all_visible = last.recv().await.ok();
            let report = this.update(cx, |view, _| {
                view.report_tx.clone().map(|sender| {
                    (
                        sender,
                        LoadReport {
                            started,
                            parsed_at,
                            first_visible,
                            all_visible,
                            event_at,
                            rows: view.csv_rows(),
                            columns: match &view.content {
                                Content::Csv(csv) => csv.table.columns(),
                                _ => 0,
                            },
                            blocks: view.block_count(),
                            images: view.image_count(),
                            bytes: view.bytes,
                        },
                    )
                })
            });
            if let Ok(Some((sender, report))) = report {
                sender.send(report).await.ok();
            }
        }));
        cx.notify();
    }

    /// Applies one event of the worker to the view (runs on the UI thread).
    fn apply(&mut self, event: Event, started: Instant) {
        match event {
            Event::Meta {
                bytes,
                bom,
                invalid,
            } => {
                self.bytes = bytes;
                self.bom = bom;
                self.invalid = invalid;
            }
            Event::Headers(headers) => {
                self.replace_pending = false;
                self.content = Content::Csv(CsvState {
                    widths: headers
                        .iter()
                        .map(|name| (name.chars().count() as f32 + 3.0) * CHAR_WIDTH + CELL_PADDING)
                        .map(|width| width.clamp(MIN_COLUMN, MAX_COLUMN))
                        .collect(),
                    numeric: vec![false; headers.len()],
                    table: Arc::new(CsvTable::new(headers)),
                    order: Vec::new(),
                    sort: None,
                    scroll: UniformListScrollHandle::new(),
                    h_scroll: ScrollHandle::new(),
                    v_bar: ScrollbarState::default(),
                    h_bar: ScrollbarState::default(),
                });
            }
            Event::Rows(chunk, progress) => {
                if let Content::Csv(csv) = &mut self.content
                    && let Some(table) = Arc::get_mut(&mut csv.table)
                {
                    let first = table.rows() == 0;
                    table.push(chunk);
                    if first || table.rows() <= SAMPLE_ROWS * 2 {
                        fit_columns(csv);
                    }
                }
                self.progress = progress;
            }
            Event::Blocks(blocks, progress) => {
                if self.replace_pending || !matches!(self.content, Content::Markdown(_)) {
                    self.replace_pending = false;
                    self.content = empty_markdown();
                }
                if let Content::Markdown(markdown) = &mut self.content {
                    let before = markdown.blocks.len();
                    markdown.blocks.extend(blocks);
                    markdown
                        .list
                        .splice(before..before, markdown.blocks.len() - before);
                }
                self.progress = progress;
            }
            Event::Done(at) => {
                self.phase = Phase::Ready;
                self.progress = 1.0;
                self.parse_ms = Some(elapsed_ms(started, at));
                // An empty Markdown file still has an (empty) document.
                if self.replace_pending
                    && self.path.as_deref().and_then(kind_of) == Some(FileKind::Markdown)
                {
                    self.content = empty_markdown();
                }
                self.replace_pending = false;
                if let Content::Csv(csv) = &mut self.content {
                    fit_columns(csv);
                }
            }
            Event::Cancelled => self.phase = Phase::Cancelled,
            Event::Failed(message) => {
                self.phase = Phase::Failed;
                self.error = Some(message);
            }
        }
    }

    /// Header click: ascending first, descending when the same column is clicked again. The
    /// sort runs on the background executor and swaps one `Vec<u32>` when it is ready.
    pub fn sort_by(&mut self, column: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Content::Csv(csv) = &self.content else {
            return;
        };
        if self.sorting || self.phase == Phase::Loading || column >= csv.table.columns() {
            return;
        }
        let ascending = !matches!(csv.sort, Some((current, true)) if current == column);
        let table = csv.table.clone();
        self.sorting = true;
        cx.notify();
        self.sort_task = Some(cx.spawn_in(window, async move |this, cx| {
            let started = Instant::now();
            let (order, done_at) = cx
                .background_executor()
                .spawn(async move {
                    // A sort of 100,000 rows takes well under a second: it is not cancellable.
                    let never = std::sync::atomic::AtomicBool::new(false);
                    let order = filedata::sort_rows(&table, column, ascending, &never);
                    (order, Instant::now())
                })
                .await;
            let applied = this.update_in(cx, |view, window, cx| {
                view.sorting = false;
                if let (Some(order), Content::Csv(csv)) = (order, &mut view.content) {
                    csv.order = order;
                    csv.sort = Some((column, ascending));
                    csv.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
                    view.sort_ms = Some(elapsed_ms(started, done_at));
                }
                cx.notify();
                (frame_presented(window), view.csv_rows())
            });
            let Ok((presented, rows)) = applied else {
                return;
            };
            let Ok(visible) = presented.recv().await else {
                return;
            };
            let sender = this.update(cx, |view, _| view.sort_report_tx.clone());
            if let Ok(Some(sender)) = sender {
                sender
                    .send(SortReport {
                        started,
                        done_at,
                        visible,
                        rows,
                    })
                    .await
                    .ok();
            }
        }));
    }

    /// The Watch switch: reload the file whenever it changes on disk.
    pub fn set_watch(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.watch = on;
        if on {
            self.start_watching(window, cx);
        } else {
            self.watcher = None;
            self.watch_task = None;
        }
        cx.notify();
    }

    /// Watches the folder of the open file (so editors that replace the file are seen) and
    /// reloads on every event for that file name. No debounce: a burst of events restarts the
    /// load each time.
    fn start_watching(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let name = path.file_name().map(ToOwned::to_owned);
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_path_buf();
        let (sender, receiver) = async_channel::unbounded();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if let Ok(event) = event
                && !matches!(event.kind, notify::EventKind::Access(_))
                && event
                    .paths
                    .iter()
                    .any(|changed| changed.file_name() == name.as_deref())
            {
                sender.try_send(Instant::now()).ok();
            }
        })
        .and_then(|mut watcher| {
            watcher.watch(&directory, RecursiveMode::NonRecursive)?;
            Ok(watcher)
        });
        match watcher {
            Ok(watcher) => self.watcher = Some(watcher),
            Err(error) => {
                log::warn!("files: {} is not watched: {error}", path.display());
                self.watcher = None;
                self.watch_task = None;
                return;
            }
        }
        self.watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(at) = receiver.recv().await {
                let reloaded = this.update_in(cx, |view, window, cx| {
                    if let Some(path) = view.path.clone() {
                        view.load(path, Some(at), window, cx);
                    }
                });
                if reloaded.is_err() {
                    break;
                }
            }
        }));
    }

    pub(crate) fn status(&self) -> SharedString {
        let name = self.path.as_deref().map(file_name).unwrap_or_default();
        match self.phase {
            Phase::Empty => "No file open".into(),
            Phase::Loading => format!(
                "Reading \u{201c}{name}\u{201d}\u{2026} {}%",
                (self.progress * 100.0) as u32
            )
            .into(),
            Phase::Cancelled => "Loading cancelled".into(),
            Phase::Failed => "Could not open the file".into(),
            Phase::Ready => {
                let time = format::duration(self.parse_ms.unwrap_or(0.0));
                let mut text = match &self.content {
                    Content::Csv(csv) => format!(
                        "{} rows \u{b7} {} columns \u{b7} Parsed in {time}",
                        format::count(csv.table.rows()),
                        csv.table.columns()
                    ),
                    Content::Markdown(markdown) => format!(
                        "{} blocks \u{b7} Rendered in {time}",
                        format::count(markdown.blocks.len())
                    ),
                    Content::None => String::new(),
                };
                if self.bom {
                    text.push_str(" \u{b7} Byte order mark removed");
                }
                if self.invalid > 0 {
                    text.push_str(&format!(
                        " \u{b7} {} invalid byte {} replaced",
                        format::count(self.invalid),
                        if self.invalid == 1 {
                            "sequence"
                        } else {
                            "sequences"
                        }
                    ));
                }
                if let (Content::Csv(csv), Some(ms)) = (&self.content, self.sort_ms)
                    && let Some((column, _)) = csv.sort
                {
                    text.push_str(&format!(
                        " \u{b7} Sorted by {} in {}",
                        csv.table.headers[column],
                        format::duration(ms)
                    ));
                }
                text.into()
            }
        }
    }

    fn render_toolbar(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.phase == Phase::Loading;
        let name = self.path.as_deref().map(file_name).unwrap_or_default();
        let watch = self.watch;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(theme.spacing_md))
            .h(px(TOOLBAR))
            .px(px(theme.spacing_lg))
            .border_b_1()
            .border_color(theme.border)
            .child(
                enabled_when(
                    button("files-open", "Open File\u{2026}", 120.0, 30, theme),
                    !loading,
                )
                .on_click(cx.listener(|this, _, window, cx| this.choose_file(window, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(name),
            )
            .when(loading, |bar| {
                bar.child(
                    button("files-cancel", "Cancel", 80.0, 31, theme)
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_load(cx))),
                )
            })
            .child(
                div()
                    .id("files-watch")
                    .tab_index(32)
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(theme.spacing_sm))
                    .cursor_pointer()
                    .child(
                        div()
                            .size(px(16.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(if watch { theme.accent } else { theme.border })
                            .bg(if watch { theme.accent } else { theme.surface })
                            .text_size(px(theme.font_sm))
                            .text_color(theme.background)
                            .child(if watch { "\u{2713}" } else { "" }),
                    )
                    .child("Watch for Changes")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let on = !this.watch;
                        this.set_watch(on, window, cx)
                    })),
            )
            .into_any_element()
    }

    fn render_empty(
        &self,
        theme: Theme,
        title: String,
        text: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(theme.spacing_sm))
            .child(
                div()
                    .text_size(px(theme.font_lg))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(div().text_color(theme.text_muted).child(text))
            .child(
                div().mt(px(theme.spacing_md)).child(
                    button("files-empty-open", "Open File\u{2026}", 120.0, 33, theme)
                        .on_click(cx.listener(|this, _, window, cx| this.choose_file(window, cx))),
                ),
            )
            .into_any_element()
    }

    fn render_csv(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let Content::Csv(csv) = &self.content else {
            return div().into_any_element();
        };
        let table = csv.table.clone();
        let widths = csv.widths.clone();
        let numeric = csv.numeric.clone();
        let total: f32 = widths.iter().sum();
        let sort = csv.sort;
        let header = div()
            .id("csv-header")
            .flex()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .bg(theme.surface)
            .border_b_1()
            .border_color(theme.border)
            .text_color(theme.text_muted)
            .text_size(px(theme.font_sm))
            .font_weight(FontWeight::SEMIBOLD)
            .children(table.headers.iter().enumerate().map(|(column, name)| {
                let arrow = match sort {
                    Some((sorted, true)) if sorted == column => " \u{25b4}",
                    Some((sorted, false)) if sorted == column => " \u{25be}",
                    _ => "",
                };
                div()
                    .id(("csv-head", column))
                    .h_full()
                    .w(px(widths[column]))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px_2()
                    .truncate()
                    .cursor_pointer()
                    .when(numeric[column], |cell| cell.justify_end())
                    .child(format!("{name}{arrow}"))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.sort_by(column, window, cx)),
                    )
            }));
        let rows = table.rows();
        let body = uniform_list(
            "csv-rows",
            rows,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, _cx| {
                let Content::Csv(csv) = &this.content else {
                    return Vec::new();
                };
                range
                    .map(|ix| {
                        let underlying = if csv.order.is_empty() {
                            ix
                        } else {
                            csv.order.get(ix).map_or(ix, |row| *row as usize)
                        };
                        div()
                            .id(("csv-row", ix))
                            .h(px(ROW_HEIGHT))
                            .flex()
                            .items_center()
                            .bg(if ix.is_multiple_of(2) {
                                theme.background
                            } else {
                                theme.surface
                            })
                            .children((0..csv.table.columns()).map(|column| {
                                div()
                                    .w(px(csv.widths[column]))
                                    .flex_none()
                                    .flex()
                                    .px_2()
                                    .truncate()
                                    .when(csv.numeric[column], |cell| cell.justify_end())
                                    .child(csv.table.cell(underlying, column).to_string())
                            }))
                    })
                    .collect()
            }),
        )
        .track_scroll(csv.scroll.clone())
        .h_full();
        let (v_bar, h_bar) = (csv.v_bar.clone(), csv.h_bar.clone());
        let (scroll, h_scroll) = (csv.scroll.clone(), csv.h_scroll.clone());
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("csv-scroll")
                    .size_full()
                    .overflow_x_scroll()
                    .track_scroll(&csv.h_scroll)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .h_full()
                            .w(px(total))
                            .min_w_full()
                            .child(header)
                            .child(div().flex_1().min_h_0().child(body)),
                    ),
            )
            // The vertical bar starts under the sticky header and leaves the corner free.
            .child(scrollbar::scrollbar(
                Axis::Vertical,
                scroll,
                &v_bar,
                theme,
                HEADER_HEIGHT,
                scrollbar::BAR,
            ))
            .child(scrollbar::scrollbar(
                Axis::Horizontal,
                h_scroll,
                &h_bar,
                theme,
                0.0,
                scrollbar::BAR,
            ))
            .into_any_element()
    }

    fn render_markdown(&self, theme: Theme, style: Style, cx: &mut Context<Self>) -> AnyElement {
        let Content::Markdown(markdown) = &self.content else {
            return div().into_any_element();
        };
        let list = gpui::list(
            markdown.list.clone(),
            cx.processor(move |this, ix: usize, _window, _cx| {
                let Content::Markdown(markdown) = &this.content else {
                    return div().into_any_element();
                };
                let Some(block) = markdown.blocks.get(ix) else {
                    return div().into_any_element();
                };
                let id = Cell::new(ix * 10_000);
                div()
                    .w_full()
                    .px(px(theme.spacing_lg * 1.5))
                    .pb(px(theme.spacing_md))
                    .child(markdown::render_block(block, &style, &id))
                    .into_any_element()
            }),
        )
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .pt(px(theme.spacing_lg))
            .child(
                div()
                    .h_full()
                    .w_full()
                    .max_w(px(860.0))
                    .mx_auto()
                    .child(list),
            )
            .child(scrollbar::scrollbar(
                Axis::Vertical,
                markdown.list.clone(),
                &markdown.bar,
                theme,
                0.0,
                0.0,
            ))
            .into_any_element()
    }
}

impl Default for FilesView {
    fn default() -> Self {
        Self::new()
    }
}

fn empty_markdown() -> Content {
    Content::Markdown(MarkdownState {
        blocks: Vec::new(),
        list: ListState::new(0, ListAlignment::Top, px(400.0)),
        bar: ScrollbarState::default(),
    })
}

/// Sizes the columns from the first rows read, and marks the numeric ones.
fn fit_columns(csv: &mut CsvState) {
    let table = &csv.table;
    for column in 0..table.columns() {
        let longest = (0..table.rows().min(SAMPLE_ROWS))
            .map(|row| table.cell(row, column).chars().take(60).count())
            .max()
            .unwrap_or(0)
            .max(table.headers[column].chars().count() + 3);
        csv.widths[column] =
            (longest as f32 * CHAR_WIDTH + CELL_PADDING).clamp(MIN_COLUMN, MAX_COLUMN);
        csv.numeric[column] = table.looks_numeric(column, SAMPLE_ROWS);
    }
}

/// Worker: reads, decodes and parses the file, sending events. Runs on a background thread.
fn read_file(
    path: &Path,
    kind: FileKind,
    cancel: &std::sync::atomic::AtomicBool,
    sender: &async_channel::Sender<Event>,
) {
    use std::sync::atomic::Ordering;
    let send = |event: Event| {
        sender.try_send(event).ok();
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            send(Event::Failed(format!(
                "\u{201c}{}\u{201d} could not be read: {error}.",
                file_name(path)
            )));
            return;
        }
    };
    let size = bytes.len();
    let decoded = filedata::decode_text(&bytes);
    drop(bytes);
    send(Event::Meta {
        bytes: size,
        bom: decoded.bom,
        invalid: decoded.invalid,
    });
    match kind {
        FileKind::Csv => {
            let mut parser = CsvParser::new(&decoded.text);
            let headers = parser.headers();
            if headers.is_empty() {
                send(Event::Failed(format!(
                    "\u{201c}{}\u{201d} is empty.",
                    file_name(path)
                )));
                return;
            }
            let columns = headers.len();
            send(Event::Headers(headers));
            while let Some(chunk) = parser.next_chunk(columns) {
                if cancel.load(Ordering::Relaxed) {
                    send(Event::Cancelled);
                    return;
                }
                send(Event::Rows(chunk, parser.progress()));
            }
        }
        FileKind::Markdown => {
            let base = path.parent().unwrap_or(Path::new("."));
            let finished =
                markdown::parse_markdown(&decoded.text, base, cancel, &mut |blocks, progress| {
                    send(Event::Blocks(blocks, progress))
                });
            if !finished {
                send(Event::Cancelled);
                return;
            }
        }
    }
    send(Event::Done(Instant::now()));
}

impl Render for FilesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        let style = Style {
            theme,
            fonts,
            dark: theme.is_dark_theme(),
        };
        let name = self.path.as_deref().map(file_name).unwrap_or_default();
        let body = match (&self.content, self.phase) {
            (_, Phase::Failed) => self.render_empty(
                theme,
                format!("Could not open \u{201c}{name}\u{201d}"),
                self.error.clone().unwrap_or_default(),
                cx,
            ),
            (Content::None, Phase::Empty) => self.render_empty(
                theme,
                "No file open".into(),
                "Open a CSV or Markdown file, or drop one on the window.".into(),
                cx,
            ),
            (Content::None, _) => div().flex_1().into_any_element(),
            (Content::Csv(_), _) => self.render_csv(theme, cx),
            (Content::Markdown(_), _) => self.render_markdown(theme, style.clone(), cx),
        };
        let loading = self.phase == Phase::Loading;
        div()
            .id("files-page")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(self.render_toolbar(theme, cx))
            .child(body)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(STATUS_BAR))
                    .px(px(theme.spacing_lg))
                    .gap(px(theme.spacing_md))
                    .border_t_1()
                    .border_color(theme.border)
                    .text_size(px(theme.font_sm))
                    .text_color(theme.text_muted)
                    .child(div().flex_1().truncate().child(self.status()))
                    .when(loading || self.sorting, |bar| {
                        bar.child(progress_bar(
                            (!self.sorting).then_some(self.progress),
                            theme,
                        ))
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("gpui-bench-files-{}-{name}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("create dir");
        dir
    }

    fn open_view(
        cx: &mut gpui::TestAppContext,
        path: PathBuf,
    ) -> (gpui::WindowHandle<FilesView>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            cx.set_global(crate::fonts::Fonts::system());
            cx.set_global(crate::actions::UiState::default());
        });
        let window = cx.update(|cx| {
            cx.open_window(gpui::WindowOptions::default(), |window, cx| {
                cx.new(|cx| {
                    let mut view = FilesView::new();
                    view.open(path, window, cx);
                    view
                })
            })
            .expect("open window")
        });
        let visual = gpui::VisualTestContext::from_window(window.into(), cx).into_mut();
        visual.run_until_parked();
        (window, visual)
    }

    #[test]
    fn only_csv_and_markdown_are_opened() {
        assert_eq!(kind_of(Path::new("a/B.CSV")), Some(FileKind::Csv));
        assert_eq!(kind_of(Path::new("x.md")), Some(FileKind::Markdown));
        assert_eq!(kind_of(Path::new("x.markdown")), Some(FileKind::Markdown));
        assert_eq!(kind_of(Path::new("x.json")), None);
        assert_eq!(kind_of(Path::new("noext")), None);
    }

    #[gpui::test]
    fn a_csv_file_loads_in_chunks_and_sorts_in_both_directions(cx: &mut gpui::TestAppContext) {
        let dir = folder("csv");
        let mut text = String::from("id,name\n");
        for id in 0..filedata::CHUNK_ROWS + 10 {
            text.push_str(&format!("{id},n{}\n", (id * 7) % 100));
        }
        std::fs::write(dir.join("t.csv"), text).expect("write");
        let (window, visual) = open_view(cx, dir.join("t.csv"));
        let (phase, rows) = window
            .read_with(visual, |view, _| (view.phase(), view.csv_rows()))
            .expect("read");
        assert_eq!((phase, rows), (Phase::Ready, filedata::CHUNK_ROWS + 10));

        for (ascending, first) in [(true, "0"), (false, "4105")] {
            window
                .update(visual, |view, window, cx| view.sort_by(0, window, cx))
                .expect("sort");
            visual.run_until_parked();
            let cell = window
                .read_with(visual, |view, _| view.csv_cell(0, 0))
                .expect("read");
            assert_eq!(cell.as_deref(), Some(first), "ascending={ascending}");
        }
    }

    #[gpui::test]
    fn a_markdown_file_becomes_blocks(cx: &mut gpui::TestAppContext) {
        let dir = folder("md");
        std::fs::write(
            dir.join("t.md"),
            "# Title\n\ntext with **bold**\n\n```rust\nfn x() {}\n```\n",
        )
        .expect("write");
        let (window, visual) = open_view(cx, dir.join("t.md"));
        let (phase, text) = window
            .read_with(visual, |view, _| (view.phase(), view.markdown_text()))
            .expect("read");
        assert_eq!(phase, Phase::Ready);
        assert_eq!(text, "Title\ntext with bold\nfn x() {}");
    }

    #[gpui::test]
    fn a_byte_order_mark_and_invalid_bytes_do_not_stop_the_load(cx: &mut gpui::TestAppContext) {
        let dir = folder("encoding");
        std::fs::write(
            dir.join("a.csv"),
            b"\xEF\xBB\xBFid,city\n1,Z\xC3\xBCrich\n2,bad \xFF byte\n",
        )
        .expect("write");
        let (window, visual) = open_view(cx, dir.join("a.csv"));
        let (rows, header, bad, status) = window
            .read_with(visual, |view, _| {
                (
                    view.csv_rows(),
                    view.column_index("id"),
                    view.csv_cell(1, 1),
                    view.status().to_string(),
                )
            })
            .expect("read");
        // The mark is not part of the first header, and the bad byte became U+FFFD.
        assert_eq!((rows, header), (2, Some(0)));
        assert_eq!(bad.as_deref(), Some("bad \u{fffd} byte"));
        assert!(status.contains("Byte order mark removed"), "{status}");
        assert!(
            status.contains("1 invalid byte sequence replaced"),
            "{status}"
        );
    }

    #[gpui::test]
    fn another_file_type_and_a_missing_file_show_an_error(cx: &mut gpui::TestAppContext) {
        let dir = folder("errors");
        std::fs::write(dir.join("a.json"), "{}").expect("write");
        let (window, visual) = open_view(cx, dir.join("a.json"));
        assert_eq!(
            window
                .read_with(visual, |view, _| view.phase())
                .expect("read"),
            Phase::Failed
        );
        window
            .update(visual, |view, window, cx| {
                view.open(dir.join("missing.csv"), window, cx)
            })
            .expect("open");
        visual.run_until_parked();
        let (phase, error) = window
            .read_with(visual, |view, _| (view.phase(), view.error.clone()))
            .expect("read");
        assert_eq!(phase, Phase::Failed);
        assert!(error.is_some_and(|text| text.contains("could not be read")));
    }

    #[gpui::test]
    fn cancel_stops_a_load_and_keeps_what_was_read(cx: &mut gpui::TestAppContext) {
        let dir = folder("cancel");
        std::fs::write(dir.join("t.csv"), "a\n1\n").expect("write");
        let (window, visual) = open_view(cx, dir.join("t.csv"));
        // A second load, cancelled before the background task ran.
        window
            .update(visual, |view, window, cx| {
                view.open(dir.join("t.csv"), window, cx);
                view.cancel_load(cx);
            })
            .expect("open");
        visual.run_until_parked();
        let phase = window
            .read_with(visual, |view, _| view.phase())
            .expect("read");
        assert_eq!(phase, Phase::Cancelled);
    }

    /// The watcher reports a write from outside the app; the view reloads. Needs real
    /// file system events, so the test waits for them with the real clock.
    #[gpui::test]
    fn the_watch_switch_reloads_the_file_after_an_external_write(cx: &mut gpui::TestAppContext) {
        cx.executor().allow_parking();
        let dir = folder("watch");
        let path = dir.join("w.csv");
        std::fs::write(&path, "a\n1\n").expect("write");
        let (window, visual) = open_view(cx, path.clone());
        window
            .update(visual, |view, window, cx| view.set_watch(true, window, cx))
            .expect("watch");
        std::thread::sleep(std::time::Duration::from_millis(500));
        std::fs::write(&path, "a\n1\n2\n3\n").expect("rewrite");
        let mut rows = 0;
        for _ in 0..100 {
            visual.run_until_parked();
            rows = window
                .read_with(visual, |view, _| view.csv_rows())
                .expect("read");
            if rows == 3 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(rows, 3);
    }
}
