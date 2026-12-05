//! The Images window (View > Images) and the grid of the `images` scenario: 1,000 thumbnails
//! from `scripts/image-fixtures.sh`, decoded on the background executor with GPUI's own PNG
//! decoder (`Image::to_image_data`) and shown with `gpui::img` in a `uniform_list` of grid rows.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::Context as _;
use gpui::{
    AnyElement, Context, FontWeight, Image, ImageFormat, ObjectFit, Render, RenderImage,
    ScrollStrategy, SharedString, StyledImage as _, Task, UniformListScrollHandle, Window, div,
    img, prelude::*, px, uniform_list,
};

use crate::fonts::Fonts;
use crate::format;
use crate::theme::Theme;

/// Thumbnails are drawn at this size (the files are 256 px squares).
pub const THUMB: f32 = 96.0;
const GAP: f32 = 8.0;
const PAD: f32 = 16.0;
const ROW: f32 = THUMB + GAP;
const STATUS_BAR: f32 = 28.0;
/// Grid rows per second the `images` scenario scrolls (time based, like the data grid).
pub const ROWS_PER_SECOND: f64 = 20.0;

/// What the decode of a folder produced, sent to the scenario driver.
pub struct ImagesReport {
    pub started: Instant,
    /// When the last thumbnail finished decoding (taken on a worker thread).
    pub decoded_at: Instant,
    /// When the first presented frame with thumbnails was reached.
    pub first_visible: Option<Instant>,
    pub images: usize,
    pub failed: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Idle,
    /// Listing and decoding.
    Decoding,
    Done,
    /// The folder holds no thumbnails.
    Empty,
}

pub struct ImagesView {
    dir: PathBuf,
    images: Vec<Option<Arc<RenderImage>>>,
    total: usize,
    loaded: usize,
    failed: usize,
    state: State,
    decode_ms: Option<f64>,
    scroll: UniformListScrollHandle,
    bar: crate::scrollbar::ScrollbarState,
    /// Width of what sits left of the grid (the sidebar when the grid replaces a page).
    left_inset: f32,
    /// Thumbnails per grid row at the last render (depends on the window width).
    columns: Cell<usize>,
    pub report_tx: Option<async_channel::Sender<ImagesReport>>,
    task: Option<Task<()>>,
}

type Decoded = (usize, anyhow::Result<Arc<RenderImage>>, Instant);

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

/// Reads and decodes one PNG. `convert` is `Image::to_image_data` with the app's SVG renderer
/// (the type is not exported by GPUI 0.2.2, so the caller supplies the closure).
pub fn decode_file(
    path: &Path,
    convert: &dyn Fn(&Image) -> anyhow::Result<Arc<RenderImage>>,
) -> anyhow::Result<Arc<RenderImage>> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    convert(&Image::from_bytes(ImageFormat::Png, bytes))
}

impl ImagesView {
    pub fn new(dir: PathBuf, left_inset: f32) -> Self {
        Self {
            dir,
            images: Vec::new(),
            total: 0,
            loaded: 0,
            failed: 0,
            state: State::Idle,
            decode_ms: None,
            scroll: UniformListScrollHandle::new(),
            bar: Default::default(),
            left_inset,
            columns: Cell::new(1),
            report_tx: None,
            task: None,
        }
    }

    #[cfg(test)]
    pub fn state(&self) -> State {
        self.state
    }

    #[cfg(test)]
    pub fn loaded(&self) -> usize {
        self.loaded
    }

    /// Scrolls the grid so that grid row `row` is at the top.
    pub fn scroll_to_row(&self, row: usize) {
        self.scroll.scroll_to_item(row, ScrollStrategy::Top);
    }

    /// Grid rows at the current window width.
    pub fn row_count(&self) -> usize {
        self.total.div_ceil(self.columns.get().max(1))
    }

    /// Lists the folder and decodes every thumbnail on the background executor. Workers pull
    /// the next index from a shared counter, so the first rows are ready early; the UI thread
    /// stores what arrived and redraws.
    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let started = Instant::now();
        self.state = State::Decoding;
        let dir = self.dir.clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let files = cx
                .background_executor()
                .spawn(async move { list_thumbnails(&dir) })
                .await;
            let total = files.len();
            if total == 0 {
                this.update(cx, |view, cx| {
                    view.state = State::Empty;
                    cx.notify();
                })
                .ok();
                return;
            }
            if this
                .update(cx, |view, cx| {
                    view.images = vec![None; total];
                    view.total = total;
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
            let Ok(renderer) = cx.update(|_, cx| cx.svg_renderer()) else {
                return;
            };
            let files = Arc::new(files);
            let next = Arc::new(AtomicUsize::new(0));
            let (sender, receiver) = async_channel::unbounded::<Decoded>();
            let workers = std::thread::available_parallelism()
                .map_or(2, |n| n.get().saturating_sub(1).max(1));
            for _ in 0..workers {
                let (files, next, sender, renderer) = (
                    files.clone(),
                    next.clone(),
                    sender.clone(),
                    renderer.clone(),
                );
                cx.background_executor()
                    .spawn(async move {
                        let convert = |image: &Image| image.to_image_data(renderer.clone());
                        loop {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            let Some(path) = files.get(index) else { break };
                            let result = decode_file(path, &convert);
                            sender.try_send((index, result, Instant::now())).ok();
                        }
                    })
                    .detach();
            }
            drop(sender);

            let mut decoded_at = started;
            let mut first_presented = None;
            while let Ok(first) = receiver.recv().await {
                let mut batch = vec![first];
                while let Ok(more) = receiver.try_recv() {
                    batch.push(more);
                }
                for (_, _, stamp) in &batch {
                    decoded_at = decoded_at.max(*stamp);
                }
                let applied = this.update_in(cx, |view, window, cx| {
                    for (index, result, _) in batch {
                        match result {
                            Ok(image) => view.images[index] = Some(image),
                            Err(error) => {
                                log::warn!("images: {error:#}");
                                view.failed += 1;
                            }
                        }
                        view.loaded += 1;
                    }
                    cx.notify();
                    first_presented
                        .is_none()
                        .then(|| crate::ui::frame_presented(window))
                });
                match applied {
                    Ok(Some(presented)) => first_presented = Some(presented),
                    Ok(None) => {}
                    Err(_) => return,
                }
            }
            let decode_ms = crate::ops::elapsed_ms(started, decoded_at);
            let failed = this
                .update(cx, |view, cx| {
                    view.state = State::Done;
                    view.decode_ms = Some(decode_ms);
                    cx.notify();
                    view.failed
                })
                .unwrap_or(0);
            let first_visible = match first_presented {
                Some(presented) => presented.recv().await.ok(),
                None => None,
            };
            let sender = this.update(cx, |view, _| view.report_tx.clone());
            if let Ok(Some(sender)) = sender {
                sender
                    .send(ImagesReport {
                        started,
                        decoded_at,
                        first_visible,
                        images: total,
                        failed,
                    })
                    .await
                    .ok();
            }
        }));
    }

    fn status(&self) -> SharedString {
        match self.state {
            State::Idle => "".into(),
            State::Decoding if self.total == 0 => "Looking for images\u{2026}".into(),
            State::Decoding => {
                format!("Decoding {} images\u{2026}", format::count(self.total)).into()
            }
            State::Empty => "0 images".into(),
            State::Done => {
                let time = format::duration(self.decode_ms.unwrap_or(0.0));
                if self.failed > 0 {
                    format!(
                        "{} images \u{b7} Decoded in {time} \u{b7} {} could not be decoded",
                        format::count(self.total - self.failed),
                        format::count(self.failed)
                    )
                    .into()
                } else {
                    format!(
                        "{} images \u{b7} Decoded in {time}",
                        format::count(self.total)
                    )
                    .into()
                }
            }
        }
    }

    fn render_cell(&self, index: usize, theme: Theme) -> AnyElement {
        let cell = div()
            .size(px(THUMB))
            .flex_none()
            .rounded(px(theme.radius_md))
            .overflow_hidden()
            .bg(theme.surface_alt);
        match self.images.get(index).and_then(Option::as_ref) {
            Some(image) => cell
                .child(img(image.clone()).size_full().object_fit(ObjectFit::Cover))
                .into_any_element(),
            None => cell.into_any_element(),
        }
    }
}

impl Render for ImagesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        let width = f32::from(window.viewport_size().width) - self.left_inset;
        let columns = (((width - 2.0 * PAD + GAP) / ROW).floor() as usize).max(1);
        self.columns.set(columns);
        let rows = self.row_count();
        let body = if self.state == State::Empty {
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
                        .child("No images found"),
                )
                .child(div().text_color(theme.text_muted).child(
                    "Create the thumbnails with scripts/image-fixtures.sh, or start the app with \
                     --fixtures=<folder>.",
                ))
                .into_any_element()
        } else {
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    uniform_list(
                        "thumbnails",
                        rows,
                        cx.processor(move |this, range: std::ops::Range<usize>, _window, _cx| {
                            range
                                .map(|row| {
                                    div()
                                        .flex()
                                        .gap(px(GAP))
                                        .px(px(PAD))
                                        .h(px(ROW))
                                        .pt(px(GAP))
                                        .children(
                                            (row * columns..((row + 1) * columns).min(this.total))
                                                .map(|index| this.render_cell(index, theme)),
                                        )
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(self.scroll.clone())
                    .h_full(),
                )
                .child(crate::scrollbar::scrollbar(
                    crate::scrollbar::Axis::Vertical,
                    self.scroll.clone(),
                    &self.bar,
                    theme,
                    0.0,
                    0.0,
                ))
                .into_any_element()
        };
        let progress = (self.state == State::Decoding && self.total > 0)
            .then(|| self.loaded as f32 / self.total as f32);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .size_full()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(fonts.sans)
            .text_size(px(theme.font_md))
            .child(body)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(STATUS_BAR))
                    .px(px(PAD))
                    .gap(px(theme.spacing_md))
                    .border_t_1()
                    .border_color(theme.border)
                    .text_size(px(theme.font_sm))
                    .text_color(theme.text_muted)
                    .child(div().flex_1().truncate().child(self.status()))
                    .when(self.state == State::Decoding, |bar| {
                        bar.child(crate::ui::progress_bar(progress, theme))
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_png(path: &Path, shade: u8) {
        let file = std::fs::File::create(path).expect("create png");
        let mut encoder = png::Encoder::new(file, 2, 2);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("header");
        writer
            .write_image_data(&[shade, 0, 255, shade, 0, 255, shade, 0, 255, shade, 0, 255])
            .expect("data");
    }

    fn folder(name: &str, count: usize) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("gpui-bench-images-{}-{name}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("create dir");
        for index in 0..count {
            write_png(&dir.join(format!("thumb_{index:04}.png")), index as u8);
        }
        // Not thumbnails: must be ignored.
        std::fs::write(dir.join("notes.txt"), "x").expect("write");
        write_png(&dir.join("other.png"), 1);
        dir
    }

    #[test]
    fn only_thumbnail_pngs_are_listed_in_name_order() {
        let dir = folder("list", 12);
        let names: Vec<String> = list_thumbnails(&dir)
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 12);
        assert_eq!(names.first().map(String::as_str), Some("thumb_0000.png"));
        assert_eq!(names.last().map(String::as_str), Some("thumb_0011.png"));
        assert!(list_thumbnails(&dir.join("missing")).is_empty());
    }

    #[gpui::test]
    fn a_png_decodes_to_bgra_pixels(cx: &mut gpui::TestAppContext) {
        let dir = folder("decode", 1);
        let renderer = cx.update(|cx| cx.svg_renderer());
        let convert = |image: &Image| image.to_image_data(renderer.clone());
        let image = decode_file(&dir.join("thumb_0000.png"), &convert).expect("decode");
        assert_eq!(image.size(0).width.0, 2);
        // RGB (0, 0, 255) becomes B, G, R, A = 255, 0, 0, 255.
        assert_eq!(&image.as_bytes(0).expect("pixels")[..4], &[255, 0, 0, 255]);
        let broken = dir.join("thumb_9999.png");
        std::fs::write(&broken, "not a png").expect("write");
        assert!(decode_file(&broken, &convert).is_err());
    }

    fn open_grid(
        cx: &mut gpui::TestAppContext,
        dir: PathBuf,
    ) -> (gpui::WindowHandle<ImagesView>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            cx.set_global(crate::fonts::Fonts::system());
            cx.set_global(crate::actions::UiState::default());
        });
        let window = cx.update(|cx| {
            cx.open_window(gpui::WindowOptions::default(), |window, cx| {
                cx.new(|cx| {
                    let mut view = ImagesView::new(dir, 0.0);
                    view.start(window, cx);
                    view
                })
            })
            .expect("open window")
        });
        let visual = gpui::VisualTestContext::from_window(window.into(), cx).into_mut();
        visual.run_until_parked();
        (window, visual)
    }

    #[gpui::test]
    fn the_window_decodes_every_thumbnail_and_reports(cx: &mut gpui::TestAppContext) {
        let dir = folder("window", 40);
        let (window, visual) = open_grid(cx, dir);
        let (state, loaded, rows) = window
            .read_with(visual, |view, _| {
                (view.state(), view.loaded(), view.row_count())
            })
            .expect("read");
        assert_eq!((state, loaded), (State::Done, 40));
        assert!(rows >= 1, "the grid has rows once images are listed");
    }

    #[gpui::test]
    fn an_empty_folder_shows_the_empty_state(cx: &mut gpui::TestAppContext) {
        let dir = folder("empty", 0);
        let (window, visual) = open_grid(cx, dir);
        let state = window
            .read_with(visual, |view, _| view.state())
            .expect("read");
        assert_eq!(state, State::Empty);
    }
}
