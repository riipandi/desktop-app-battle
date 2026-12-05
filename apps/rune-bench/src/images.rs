//! The Images window (View > Images): 1,000 thumbnails from `scripts/image-fixtures.sh` in a
//! scrolling grid. Rune ships the pieces: `ImageCache::file_scaled` decodes on its own decoder
//! threads (downsampled to the display size, with mipmaps), `El::pixels_fit` draws the result and
//! `El::virtual_grid` builds only the visible tiles; the app lists the files and counts what is
//! ready.

use std::path::PathBuf;
use std::time::Instant;

use rune::{
    Color, Cx, El, Image, ImageCache, ScrollSpec, SharedWindowSpec, SurfaceFit, Tx, Waker, col, el,
    row,
};

use crate::app::{State, window_on_key};
use crate::bench;
use crate::editor::fixture_dir;
use crate::theme::Tokens;
use crate::ui::{fmt_count, fmt_duration, muted, theme_for, title};
use rune_kit::ScrollBar;

/// Thumbnail size in points (the files are 256 px squares) and the gap between tiles.
pub const THUMB: f32 = 96.0;
pub const GAP: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Idle,
    Decoding,
    Done,
    Empty,
}

pub struct Images {
    /// Created from the waker `AppSpec::setup` hands over, so a finished decode wakes the loop.
    pub waker: Option<Waker>,
    cache: Option<ImageCache>,
    pub list: Vec<Image>,
    pub load: Load,
    pub started: Option<Instant>,
    pub decode_ms: Option<f64>,
    pub ready: usize,
    pub bytes: usize,
    /// The grid replaces the page of the main window (the `images` scenario).
    pub scene: bool,
    pub window_open: bool,
}

impl Images {
    pub fn new() -> Images {
        Images {
            waker: None,
            cache: None,
            list: Vec::new(),
            load: Load::Idle,
            started: None,
            decode_ms: None,
            ready: 0,
            bytes: 0,
            scene: false,
            window_open: false,
        }
    }
}

/// The `thumb_*.png` files of a folder, in name order.
pub fn list_thumbs(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("thumb_") && n.ends_with(".png"))
        })
        .collect();
    files.sort();
    files
}

impl State {
    /// The image cache (made on first use from the waker `setup` gave).
    pub fn cache(&mut self) -> Option<&ImageCache> {
        let waker = self.images.waker.clone()?;
        Some(
            self.images
                .cache
                .get_or_insert_with(|| ImageCache::new(waker)),
        )
    }

    /// Asks the cache for every thumbnail (they decode on the decoder threads) at the display
    /// scale `scale`. The first call only.
    pub fn start_images(&mut self, scale: f32) {
        if self.images.load != Load::Idle {
            return;
        }
        let dir = fixture_dir(self.cfg.fixtures.as_deref(), "images", "thumb_0000.png");
        let files = dir.map(|d| list_thumbs(&d)).unwrap_or_default();
        self.images.started = Some(Instant::now());
        let Some(waker) = self.images.waker.clone().filter(|_| !files.is_empty()) else {
            self.images.load = Load::Empty;
            return;
        };
        let cache = self
            .images
            .cache
            .get_or_insert_with(|| ImageCache::new(waker));
        self.images.list = files
            .iter()
            .map(|path| cache.file_scaled(path, THUMB, scale))
            .collect();
        self.images.load = Load::Decoding;
    }

    /// Counts the decoded thumbnails; true when what the view shows changed.
    pub fn images_poll(&mut self) -> bool {
        if self.images.load != Load::Decoding {
            return false;
        }
        let ready = self.images.list.iter().filter(|i| i.is_ready()).count();
        let changed = ready != self.images.ready;
        if ready > 0 && self.images.ready == 0 {
            // The next drawn frame holds thumbnails.
            bench::mark_rows_landed();
        }
        self.images.ready = ready;
        if ready == self.images.list.len() {
            self.images.bytes = self.images.list.iter().map(Image::decoded_bytes).sum();
            self.images.decode_ms = self
                .images
                .started
                .map(|t| t.elapsed().as_secs_f64() * 1000.0);
            self.images.load = Load::Done;
            return true;
        }
        changed
    }

    /// View > Images.
    pub fn open_images(&mut self, tx: &mut Tx) {
        self.start_images(tx.scale());
        if self.images.window_open {
            return;
        }
        self.images.window_open = true;
        let spec = SharedWindowSpec::new("images", "Images", (760.0, 600.0), images_view)
            .min_size((320.0, 260.0))
            .chrome(rune::Chrome {
                full_size_content: false,
                ..rune::Chrome::DEFAULT
            })
            .on_key(window_on_key)
            .on_ready(bench::announce_window)
            .on_close(|s: &mut State, _| {
                s.images.window_open = false;
                s.sync_policy();
            });
        tx.open_shared_window(spec);
    }
}

pub fn images_view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    col().w_full().h_full().fill(t.background).child(content(
        s,
        t,
        t.accent_or(cx.accent()),
        s.zoom,
    ))
}

/// The header (title, status, progress) and the grid.
pub fn content(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let images = &s.images;
    let status = match images.load {
        Load::Idle | Load::Decoding => format!("Decoding {} images…", fmt_count(images.list.len())),
        Load::Done => format!(
            "{} images · Decoded in {}",
            fmt_count(images.list.len()),
            fmt_duration(images.decode_ms.unwrap_or(0.0))
        ),
        Load::Empty => String::new(),
    };
    let mut header = row()
        .key("images-header")
        .w_full()
        .h(44.0 * z)
        .items_center()
        .gap(t.space_md)
        .px(t.space_lg)
        .child(title(t, z, "Images"))
        .child(el().grow(1.0))
        .child(muted(t, z, status));
    if images.load == Load::Decoding {
        let track = 120.0;
        let done = images.ready as f32 / images.list.len().max(1) as f32;
        header = header.child(
            el().key("images-progress")
                .role("progressbar")
                .label("Decoding progress")
                .w(track)
                .h(6.0)
                .radius(3.0)
                .fill(t.border)
                .child(el().w(track * done).h(6.0).radius(3.0).fill(accent)),
        );
    }
    let body = if images.load == Load::Empty {
        col()
            .grow(1.0)
            .center()
            .gap(t.space_sm)
            .child(title(t, z, "No images found"))
            .child(muted(t, z, "Run scripts/image-fixtures.sh to create them."))
    } else {
        grid(s, t, accent)
    };
    col()
        .key("images")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(header)
        .child(body)
}

fn grid(s: &State, t: &Tokens, accent: Color) -> El {
    let (fill, radius) = (t.surface_alt, t.radius_md);
    let tiles = col().key("images-grid").w_full().gap(GAP).virtual_grid(
        s.images.list.len(),
        (THUMB, THUMB),
        |_: &State, i| format!("thumb-{i}").into(),
        move |s: &State, i| {
            let tile = el()
                .size(THUMB, THUMB)
                .radius(radius)
                .fill(fill)
                .role("image")
                .label(format!("Thumbnail {}", i + 1));
            match s.images.list.get(i) {
                Some(image) if image.is_ready() => {
                    tile.pixels_fit(image.pixels(), SurfaceFit::Fill)
                }
                _ => tile,
            }
        },
    );
    col()
        .key("scroll")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(t.space_lg)
        .child(tiles)
        .scroll_bar_styled(crate::theme::scrollbar(t, &crate::theme::kit(t, accent)))
}
