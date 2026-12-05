//! The Images window (View > Images) and the grid of the `images` scenario: the 1,000 thumbnails of
//! `scripts/image-fixtures.sh`, decoded with cpui's own PNG decoder (`Bitmap::from_png`) on worker
//! threads and shown with `ui.image` in a virtual list of grid rows.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use cpui::{Bitmap, IconName, Ui, Waker};

use crate::app::{format_duration, thousands};

/// Thumbnails are drawn at this size (the files are 256 px squares).
pub const THUMB: f32 = 96.0;
const GAP: f32 = 8.0;
const PAD: f32 = 16.0;
const ROW: f32 = THUMB + GAP;
/// Grid rows per second the `images` scenario scrolls (the same rate in every app).
pub const ROWS_PER_SECOND: f64 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    /// Listing and decoding.
    Decoding,
    Done,
    /// The folder holds no thumbnails.
    Empty,
}

enum Msg {
    Listed(usize),
    /// Thumbnail `index` decoded (or the reason it was not), and when.
    Image(usize, Result<Bitmap, String>, Instant),
}

pub struct ImagesState {
    dir: Option<PathBuf>,
    pub state: State,
    pub bitmaps: Vec<Option<Bitmap>>,
    pub total: usize,
    pub loaded: usize,
    pub failed: usize,
    /// When decoding started, and when the last thumbnail finished (stamped on a worker).
    pub started: Option<Instant>,
    pub decoded_at: Option<Instant>,
    /// The first presented frame that drew a thumbnail.
    pub first_visible: Option<Instant>,
    /// A pass drew at least one thumbnail since the last presented frame.
    drawn: bool,
    columns: usize,
    /// The grid replaces the page of the main window (the `images` scenario).
    pub in_main: bool,
    /// Grid row the next frame scrolls to.
    pub scroll_to: Option<usize>,
    rx: Option<Receiver<Msg>>,
}

impl ImagesState {
    pub fn new(dir: Option<PathBuf>) -> ImagesState {
        ImagesState {
            dir,
            state: State::Idle,
            bitmaps: Vec::new(),
            total: 0,
            loaded: 0,
            failed: 0,
            started: None,
            decoded_at: None,
            first_visible: None,
            drawn: false,
            columns: 1,
            in_main: false,
            scroll_to: None,
            rx: None,
        }
    }

    /// Lists the folder and decodes every thumbnail on worker threads. Workers pull the next
    /// index from a shared counter, so the first rows are ready early and the UI thread only
    /// stores what arrived.
    pub fn start(&mut self, waker: Waker) {
        if self.state != State::Idle {
            return;
        }
        self.state = State::Decoding;
        self.started = Some(Instant::now());
        let Some(dir) =
            crate::editor::find_fixture(self.dir.as_deref(), "images", "thumb_0000.png")
        else {
            self.state = State::Empty;
            return;
        };
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let files = list_thumbnails(&dir);
            let _ = tx.send(Msg::Listed(files.len()));
            waker.wake();
            let next = AtomicUsize::new(0);
            let workers = std::thread::available_parallelism()
                .map_or(2, |n| n.get().saturating_sub(1).max(1));
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    let tx = tx.clone();
                    let (files, next, waker) = (&files, &next, &waker);
                    scope.spawn(move || {
                        loop {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            let Some(path) = files.get(index) else { break };
                            let decoded = decode_file(path);
                            let _ = tx.send(Msg::Image(index, decoded, Instant::now()));
                            // One wake-up per 8 thumbnails keeps the redraws to a few per second.
                            if index % 8 == 0 || index + 1 == files.len() {
                                waker.wake();
                            }
                        }
                    });
                }
            });
            waker.wake();
        });
    }

    /// Applies what the workers sent since the last call.
    pub fn drain(&mut self) {
        let Some(rx) = &self.rx else { return };
        let messages: Vec<Msg> = rx.try_iter().collect();
        for message in messages {
            match message {
                Msg::Listed(0) => self.state = State::Empty,
                Msg::Listed(total) => {
                    self.total = total;
                    self.bitmaps = vec![None; total];
                }
                Msg::Image(index, result, at) => {
                    match result {
                        Ok(bitmap) => {
                            if let Some(slot) = self.bitmaps.get_mut(index) {
                                *slot = Some(bitmap);
                            }
                            self.loaded += 1;
                        }
                        Err(_) => self.failed += 1,
                    }
                    self.decoded_at = Some(self.decoded_at.map_or(at, |last| last.max(at)));
                    if self.loaded + self.failed == self.total {
                        self.state = State::Done;
                    }
                }
            }
        }
    }

    /// Moves the stamp taken at paint time to the time the frame was presented.
    pub fn restamp(&mut self, fix: &dyn Fn(&mut Option<Instant>)) {
        fix(&mut self.first_visible);
    }

    /// Called when a frame is presented: the first one that drew a thumbnail is "visible".
    pub fn mark_visible(&mut self, now: Instant) {
        if self.first_visible.is_none() && self.drawn {
            self.first_visible = Some(now);
        }
        self.drawn = false;
    }

    /// Grid rows at the current window width.
    pub fn row_count(&self) -> usize {
        self.total.div_ceil(self.columns.max(1))
    }

    /// Milliseconds from the start of the decode to the last thumbnail.
    pub fn decode_ms(&self) -> Option<f64> {
        let (started, done) = (self.started?, self.decoded_at?);
        (self.state == State::Done)
            .then(|| done.saturating_duration_since(started).as_secs_f64() * 1000.0)
    }

    fn status(&self) -> String {
        match self.state {
            State::Idle | State::Decoding => format!(
                "Decoding {} of {} thumbnails…",
                thousands(self.loaded),
                thousands(self.total)
            ),
            State::Done => {
                let failed = if self.failed > 0 {
                    format!(" · {} failed", self.failed)
                } else {
                    String::new()
                };
                format!(
                    "{} thumbnails · Decoded in {}{failed}",
                    thousands(self.total),
                    format_duration(self.decode_ms().unwrap_or(0.0))
                )
            }
            State::Empty => String::new(),
        }
    }
}

/// `thumb_*.png` files of `dir`, sorted by name.
pub fn list_thumbnails(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "png")
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("thumb_"))
        })
        .collect();
    files.sort();
    files
}

/// Reads and decodes one PNG with cpui's decoder.
pub fn decode_file(path: &Path) -> Result<Bitmap, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Bitmap::from_png(&bytes).map_err(|error| error.to_string())
}

/// The grid, `left` px from the window edge (the sidebar and its divider when the grid replaces a
/// page of the main window): a title row with the decode status, then a virtual list of grid rows. Starts the
/// decode on the first call.
pub fn show(ui: &mut Ui<'_>, images: &mut ImagesState, left: f32) {
    images.start(ui.waker());
    let status = images.status();
    let theme = ui.theme();
    // Thumbnails per row at this width, so the grid fills the window.
    let width = ui.window_size().0 - left - 2.0 * PAD;
    images.columns = (((width + GAP) / (THUMB + GAP)).floor() as usize).max(1);
    let columns = images.columns;
    ui.column().fill().children(|ui| {
        ui.row()
            .w_fill()
            .h(44)
            .px(PAD)
            .items_center()
            .bg(theme.surface)
            .children(|ui| {
                ui.text("Images").font_bold();
                ui.spacer();
                ui.text(status.as_str()).muted().text_sm();
            });
        ui.separator();
        if images.state == State::Empty {
            ui.empty("No thumbnails")
                .icon(IconName::Image)
                .description("Generate them with scripts/image-fixtures.sh.");
            return;
        }
        let mut drew = false;
        let rows = images.row_count();
        let bitmaps = &images.bitmaps;
        let list = ui.list(rows).row_height(ROW).h_fill().show(|ui, row| {
            ui.row().px(PAD).gap(GAP).children(|ui| {
                let first = row * columns;
                for (index, slot) in bitmaps.iter().enumerate().skip(first).take(columns) {
                    match slot {
                        Some(bitmap) => {
                            drew = true;
                            ui.image(bitmap)
                                .size(THUMB, THUMB)
                                .alt(format_args!("Thumbnail {}", index + 1));
                        }
                        None => {
                            ui.column()
                                .w(THUMB)
                                .h(THUMB)
                                .bg(theme.muted)
                                .rounded(theme.radius)
                                .children(|_| {});
                        }
                    }
                }
            });
        });
        images.drawn |= drew;
        if let Some(row) = images.scroll_to.take() {
            ui.scroll_to_row(&list, row);
        }
    });
}
