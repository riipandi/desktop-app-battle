//! Views: main window, child windows and the fonts window.

use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, ClipboardItem, Context, Div, Entity,
    FocusHandle, FontWeight, Global, MouseButton, Pixels, Point, Render, ScrollStrategy,
    SharedString, Stateful, Subscription, Task, TitlebarOptions, UniformListScrollHandle, Window,
    WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowHandle, WindowId,
    WindowKind, WindowOptions, accesskit::Role, anchored, deferred, div, point, prelude::*, px,
    rgb, size, uniform_list,
};

use crate::actions::{self, CHILD_CONTEXT, LIST_CONTEXT, UiState};
use crate::bench::{FALLBACK_REFRESH_MS, FrameRecorder};
use crate::db::Row;
use crate::fonts::Fonts;
use crate::ops::{CancelGuard, OpReport};
use crate::platform;
use crate::router::{Route, Router};
use crate::routes::ItemPage;
use crate::text_input::{TextInput, TextInputEvent};

const CASCADE: f32 = 24.0;
pub const MAX_CHILDREN: usize = 5;
/// Rows the grid shows at start (the first rows of `items`).
pub const INITIAL_ROWS: usize = 10_000;
/// Rows "Load" brings in.
pub const LOAD_ROWS: usize = 100_000;
pub const ROW_HEIGHT: f32 = 28.0;
/// Rows per second the scroll phases advance (time based, so slow frames skip rows).
pub const SCROLL_ROWS_PER_SECOND: f64 = 2_000.0;

pub use crate::theme::Theme;
use crate::workload::sweep;

/// Fixed geometry of the main window controls. Fixed sizes keep the layout independent of
/// the font in use, which lets the tests click at known positions.
pub mod layout {
    use gpui::{Pixels, Point, point, px};

    pub const WINDOW_WIDTH: f32 = 1024.0;
    pub const SIDEBAR: f32 = crate::routes::SIDEBAR_WIDTH;
    pub const WINDOW_HEIGHT: f32 = 768.0;
    pub const MIN_WIDTH: f32 = 800.0;
    pub const MIN_HEIGHT: f32 = 560.0;
    /// Height of the titlebar (custom or not).
    pub const TITLEBAR: f32 = 40.0;
    pub const TOOLBAR: f32 = 44.0;
    pub const STATUS_BAR: f32 = 28.0;
    pub const BUTTON_HEIGHT: f32 = 28.0;
    /// Space left of the title for the native traffic lights (custom titlebar on macOS).
    pub const TRAFFIC_LIGHT_SPACE: f32 = 84.0;
    /// Horizontal padding of the titlebar and the toolbar.
    pub const PAD: f32 = 16.0;
    pub const SEARCH_WIDTH: f32 = 340.0;
    /// Gap between buttons of a group and between groups.
    pub const GAP: f32 = 8.0;
    pub const GROUP_GAP: f32 = 16.0;
    pub const LOAD_WIDTH: f32 = 160.0;
    pub const INSERT_WIDTH: f32 = 164.0;
    pub const FETCH_WIDTH: f32 = 150.0;
    pub const FETCH_MANY_WIDTH: f32 = 164.0;
    pub const OPEN_WIDTH: f32 = 112.0;
    pub const UPDATE_WIDTH: f32 = 164.0;
    pub const INSTALL_WIDTH: f32 = 172.0;

    #[cfg(test)]
    pub fn search() -> Point<Pixels> {
        point(px(WINDOW_WIDTH / 2.0), px(TITLEBAR / 2.0))
    }

    /// Center of the sidebar entry `ix` (30 px high, 2 px apart, 8 px padding).
    #[cfg(test)]
    pub fn sidebar_item(ix: usize) -> Point<Pixels> {
        point(
            px(SIDEBAR / 2.0),
            px(TITLEBAR + 8.0 + ix as f32 * 32.0 + 15.0),
        )
    }

    /// Height of the toolbar at the default window size: next to the sidebar the content is
    /// 824 px wide, so the third group wraps onto a second row (8 + 28 + 8 + 28 + 8).
    pub const TOOLBAR_WRAPPED: f32 = 80.0;

    /// Center of grid row `ix` at the default window size: below the titlebar, the wrapped
    /// toolbar, the 2 px focus frame and the header, in the content next to the sidebar.
    pub fn grid_row(ix: usize) -> Point<Pixels> {
        point(
            px(SIDEBAR + 300.0),
            px(TITLEBAR
                + TOOLBAR_WRAPPED
                + 2.0
                + crate::grid::HEADER_HEIGHT
                + ix as f32 * super::ROW_HEIGHT
                + super::ROW_HEIGHT / 2.0),
        )
    }

    /// Center of "Open Window", the first button of the second toolbar row.
    #[cfg(test)]
    pub fn open_child() -> Point<Pixels> {
        point(
            px(SIDEBAR + PAD + OPEN_WIDTH / 2.0),
            px(TITLEBAR + 8.0 + BUTTON_HEIGHT + 8.0 + BUTTON_HEIGHT / 2.0),
        )
    }

    /// Left edge of the grid: the sidebar's right edge (the grid has no horizontal padding).
    #[cfg(test)]
    pub const PAD_GRID: f32 = SIDEBAR;

    /// Vertical middle of the grid header.
    #[cfg(test)]
    pub fn header_y() -> f32 {
        TITLEBAR + TOOLBAR_WRAPPED + crate::grid::HEADER_HEIGHT / 2.0
    }

    #[cfg(test)]
    pub fn list() -> Point<Pixels> {
        point(px(500.0), px(TITLEBAR + TOOLBAR + 200.0))
    }
}

/// State shared between the main window and the child windows.
#[derive(Default)]
pub struct Shared {
    /// Not shown in the UI (docs/design.md child window content); the tests use it to check
    /// that an update in one window reaches the other.
    #[cfg_attr(not(test), allow(dead_code))]
    pub counter: u32,
    pub children: Vec<WindowId>,
    pub fonts_window: Option<WindowId>,
    pub about_window: Option<WindowId>,
    pub editor_window: Option<WindowId>,
    pub layout_window: Option<WindowId>,
    pub images_window: Option<WindowId>,
    pub charts_window: Option<WindowId>,
    pub terminal_window: Option<WindowId>,
    pub webview_window: Option<WindowId>,
    /// Window number (1 to `MAX_CHILDREN`) of every open child, so a freed number is reused.
    pub child_numbers: Vec<(WindowId, usize)>,
    /// Where the last child window was placed; the next one cascades from it.
    pub child_origin: Option<Point<Pixels>>,
    /// Numbers of children being opened: a window opens a turn of the main loop after the
    /// request (`open_window_then`), so a second request in the same turn must not reuse them.
    pub pending_children: Vec<usize>,
    pub tray_clicks: u32,
}

/// Where the main window gets its data from.
#[derive(Clone)]
pub struct Endpoints {
    pub db: Option<PathBuf>,
    pub http_base: String,
    pub fetcher: crate::net::Fetcher,
    pub update_url: String,
    /// Base64 minisign public key (`--update-pubkey`).
    pub update_pubkey: String,
    /// Standard window titlebar instead of the custom one (`--native-titlebar`).
    pub native_titlebar: bool,
    /// Route shown at start (`--route=<path>`).
    pub start_route: Route,
}

/// Error banner under the toolbar (docs/design.md "Labels").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Banner {
    Network,
    Database,
}

/// `(from, to, steps, next step)` of a running `resize`.
pub type WindowResizeState = ((f32, f32), (f32, f32), usize, usize);

/// How a measured window records frames.
#[derive(Clone, Copy, PartialEq)]
pub enum RecordMode {
    /// Redraw at every vsync and scroll the list at `SCROLL_ROWS_PER_SECOND` (`scroll`).
    Scroll,
    /// Redraw at every vsync without scrolling, so a blocked UI thread shows up as long
    /// frames (every scenario except `idle` and `scroll`).
    Redraw,
    /// Redraw at every vsync while one column is resized from `from` to `to` px over
    /// `seconds` (`table-resize`).
    Resize {
        column: crate::grid::Column,
        from: f32,
        to: f32,
        seconds: f64,
    },
    /// Redraw at every vsync while the code editor scrolls by wall-clock time
    /// (`editor-scroll`).
    EditorScroll,
    /// Redraw at every vsync while the thumbnail grid scrolls by wall-clock time (`images`).
    ImagesScroll,
    /// Redraw at every vsync while the live chart appends 60 points per second (`chart-stream`).
    ChartStream,
    /// Redraw at every vsync while the scatter plot pans for 1 s and zooms for 1 s
    /// (`chart-interact`), one step per frame.
    ChartInteract,
    /// Redraw at every vsync while the Markdown document scrolls by block (`md-scroll`).
    FilesScroll,
    /// Redraw at every vsync while the window is resized one step per frame from `from` to
    /// `to` and back (`resize`).
    WindowResize {
        from: (f32, f32),
        to: (f32, f32),
        steps: usize,
    },
    /// Do not force anything; count the frames the app draws by itself (`idle`).
    Passive,
}

/// A programmatic column resize that runs while frames are recorded.
#[derive(Clone, Copy)]
pub struct ResizeAnim {
    column: crate::grid::Column,
    from: f32,
    to: f32,
    seconds: f64,
    started: Instant,
}

/// Resolves when the next frame after `window` was created or invalidated has been presented:
/// the outer callback runs at the start of the first frame request (just before that frame is
/// presented), the inner one at the start of the following request, so the first present has
/// happened by then. Sends the `Instant` taken in the inner callback.
pub fn frame_presented(window: &mut Window) -> async_channel::Receiver<Instant> {
    let (sender, receiver) = async_channel::bounded(1);
    frame_presented_into(window, sender);
    receiver
}

/// `frame_presented` with the channel supplied by the caller (for a window that does not exist
/// yet when the receiver is needed).
pub fn frame_presented_into(window: &mut Window, sender: async_channel::Sender<Instant>) {
    window.on_next_frame(move |window, _cx| {
        window.on_next_frame(move |_window, _cx| {
            sender.try_send(Instant::now()).ok();
        });
    });
}

/// `App::open_window` is asynchronous in GPUI 0.3: it returns a `Task` and the window exists a
/// turn of the main loop later. Runs `done` with the handle once the window is open (or the
/// request failed).
pub fn open_window_then<V: Render + 'static>(
    cx: &mut App,
    options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    done: impl FnOnce(anyhow::Result<WindowHandle<V>>, &mut App) + 'static,
) {
    let task = cx.open_window(options, build);
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| done(result, cx));
    })
    .detach();
}

/// The display refresh interval, measured the same way in both GPUI apps
/// (`Window::refresh_interval` exists since 0.3.0, but switching would change what earlier
/// results were judged against): the median gap between 31 consecutive idle next-frame callbacks
/// is the refresh interval (ms).
pub fn measure_refresh(window: &mut Window) -> async_channel::Receiver<f64> {
    const SAMPLES: usize = 31;
    fn step(window: &Window, mut samples: Vec<Instant>, sender: async_channel::Sender<f64>) {
        window.on_next_frame(move |window, _cx| {
            samples.push(Instant::now());
            if samples.len() < SAMPLES {
                step(window, samples, sender);
                return;
            }
            let gaps: Vec<f64> = samples
                .windows(2)
                .map(|pair| pair[1].duration_since(pair[0]).as_secs_f64() * 1000.0)
                .collect();
            let median = crate::bench::percentile(&gaps, 50.0);
            sender
                .try_send(if median > 0.0 {
                    median
                } else {
                    FALLBACK_REFRESH_MS
                })
                .ok();
        });
    }
    let (sender, receiver) = async_channel::bounded(1);
    step(window, Vec::new(), sender);
    receiver
}

pub struct MainView {
    pub(crate) shared: Entity<Shared>,
    pub(crate) endpoints: Endpoints,
    pub(crate) rows: Vec<Row>,
    /// Display order after a sort (indices into `rows`); empty while unsorted.
    pub(crate) order: Vec<u32>,
    pub(crate) sort: Option<(crate::grid::Column, bool)>,
    pub(crate) col_widths: [f32; 5],
    pub(crate) resizing: Option<crate::grid::ResizeDrag>,
    pub(crate) sort_task: Option<Task<()>>,
    /// Bumped whenever the rows change, so a finished sort can tell its input is stale.
    pub(crate) data_version: u64,
    pub(crate) scroll: UniformListScrollHandle,
    /// The sideways scroll of the grid (header and rows) and the two scrollbars.
    pub(crate) grid_h_scroll: gpui::ScrollHandle,
    pub(crate) grid_v_bar: crate::scrollbar::ScrollbarState,
    pub(crate) grid_h_bar: crate::scrollbar::ScrollbarState,
    pub(crate) last_visible: Range<usize>,
    pub(crate) search: Entity<TextInput>,
    pub(crate) status: SharedString,
    /// Work is running: the status bar shows a progress bar and the buttons are disabled.
    pub(crate) busy: bool,
    /// Fraction done (0 to 1) when known; the bar slides otherwise.
    pub(crate) progress: Option<f32>,
    pub(crate) banner: Option<Banner>,
    /// A verified update that "Install and Relaunch" in the toolbar installs.
    pub(crate) pending_update: Option<cargo_packager_updater::Update>,
    pub(crate) progress_task: Option<Task<()>>,
    pub(crate) cancel: CancelGuard,
    pub(crate) op_task: Option<Task<()>>,
    pub(crate) report_tx: Option<async_channel::Sender<OpReport>>,
    pub(crate) next_origin: Option<Instant>,
    pub(crate) recorder: FrameRecorder,
    pub(crate) recording: bool,
    pub(crate) scroll_started: Option<Instant>,
    pub(crate) editor_scroll_started: Option<Instant>,
    pub(crate) images_scroll_started: Option<Instant>,
    /// Time of the previous frame while `md-scroll` scrolls.
    pub(crate) files_scroll_started: Option<Instant>,
    /// The thumbnail grid shown instead of the page (`images`).
    pub(crate) images: Option<Entity<crate::images::ImagesView>>,
    /// The charts shown instead of the page (`chart-stream`, `chart-interact`).
    pub(crate) charts: Option<Entity<crate::charts::ChartsView>>,
    /// The terminal shown instead of the page (`term-*`).
    pub(crate) terminal: Option<Entity<crate::terminal::TerminalView>>,
    /// The web view shown instead of the page (`webview`).
    pub(crate) webview: Option<Entity<crate::webview::WebViewPanel>>,
    pub(crate) charts_mode: Option<(RecordMode, Instant)>,
    /// Rows of `metrics` for the sparkline column, once read.
    pub(crate) metrics: Option<std::sync::Arc<crate::charts::Metrics>>,
    pub(crate) metrics_task: Option<Task<()>>,
    /// `(from, to, steps, next step)` of a running `resize`.
    pub(crate) window_resize: Option<WindowResizeState>,
    pub(crate) resize_anim: Option<ResizeAnim>,
    pub(crate) startup_task: Option<Task<()>>,
    pub(crate) router: Router,
    pub(crate) swipe: crate::swipe::Swipe,
    pub(crate) about_page: Option<Entity<crate::about::AboutView>>,
    pub(crate) settings_page: Option<Entity<crate::routes::SettingsView>>,
    pub(crate) item: Option<ItemPage>,
    pub(crate) item_task: Option<Task<()>>,
    pub(crate) sidebar: crate::sidebar::Sidebar,
    pub(crate) import_task: Option<Task<()>>,
    /// A dialog is open (confirm, save or open panel): another one must not start.
    pub(crate) dialog_task: Option<Task<()>>,
    /// Row and position of the last left press on a grid row (a drag out starts from it).
    pub(crate) drag_from: Option<(usize, Point<Pixels>)>,
    /// The 5,000-node tree shown instead of the window's content (`layout-stress`).
    pub(crate) stress: Option<crate::layout_demo::Stress>,
    /// A panic on a background thread: shown as a banner (`crash.rs`).
    pub(crate) crash: Option<crate::crash::PanicReport>,
    /// Told when a crash report reached the view (`panic-bg` waits for it).
    pub(crate) crash_signal: Option<async_channel::Sender<()>>,
    pub(crate) editor_panel: Option<Entity<crate::editor::EditorPanel>>,
    pub(crate) files_page: Option<Entity<crate::files::FilesView>>,
    /// Tab the Editor route opens with.
    pub(crate) editor_tab: crate::editor::Kind,
    pub(crate) selected: Option<usize>,
    /// Told when a grid row handled a click (`input-latency` waits for it).
    pub(crate) click_signal: Option<async_channel::Sender<()>>,
    pub(crate) context_menu: Option<(usize, Point<Pixels>)>,
    root_focus: FocusHandle,
    pub(crate) list_focus: FocusHandle,
    /// Where the main window is on screen: the first child opens centered over it.
    window_bounds: Bounds<Pixels>,
    _subscriptions: Vec<Subscription>,
}

impl MainView {
    pub fn new(
        shared: Entity<Shared>,
        endpoints: Endpoints,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let start_route = endpoints.start_route;
        let search = cx.new(|cx| TextInput::new("Search items", cx));
        let subscriptions = vec![
            cx.observe(&shared, |_, shared, cx| {
                // The Dock badge counts the open child windows.
                platform::set_dock_badge(shared.read(cx).children.len());
                cx.notify();
            }),
            cx.observe_window_bounds(window, |view, window, _| {
                view.window_bounds = window.bounds();
            }),
            cx.observe_window_appearance(window, |_, window, cx| {
                actions::sync_system_appearance(cx, Theme::is_dark_appearance(window.appearance()));
                actions::refresh_system_settings(cx);
                cx.notify();
            }),
            // The accent color and "Increase contrast" are changed in System Settings, so the
            // app picks them up when it becomes active again.
            cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    actions::refresh_system_settings(cx);
                }
            }),
            cx.subscribe_in(
                &search,
                window,
                |this, input, _event: &TextInputEvent, window, cx| {
                    let pattern = input.read(cx).content().trim().to_string();
                    this.on_search_changed(pattern, window, cx);
                },
            ),
        ];
        let mut view = Self {
            shared,
            endpoints,
            rows: Vec::new(),
            order: Vec::new(),
            sort: None,
            col_widths: crate::grid::DEFAULT_WIDTHS,
            resizing: None,
            sort_task: None,
            data_version: 0,
            scroll: UniformListScrollHandle::new(),
            grid_h_scroll: gpui::ScrollHandle::new(),
            grid_v_bar: Default::default(),
            grid_h_bar: Default::default(),
            last_visible: 0..0,
            search,
            status: "0 rows".into(),
            busy: false,
            progress: None,
            banner: None,
            pending_update: None,
            progress_task: None,
            cancel: CancelGuard::new(),
            op_task: None,
            report_tx: None,
            next_origin: None,
            recorder: FrameRecorder::default(),
            recording: false,
            scroll_started: None,
            editor_scroll_started: None,
            images_scroll_started: None,
            files_scroll_started: None,
            images: None,
            charts: None,
            terminal: None,
            webview: None,
            charts_mode: None,
            metrics: None,
            metrics_task: None,
            window_resize: None,
            resize_anim: None,
            startup_task: None,
            router: Router::new(start_route),
            swipe: crate::swipe::Swipe::default(),
            about_page: None,
            settings_page: None,
            item: None,
            item_task: None,
            sidebar: crate::sidebar::Sidebar::new(cx.global::<UiState>().sidebar_collapsed),
            import_task: None,
            dialog_task: None,
            drag_from: None,
            stress: None,
            crash: None,
            crash_signal: None,
            editor_panel: None,
            files_page: None,
            editor_tab: crate::editor::Kind::Plain,
            selected: None,
            click_signal: None,
            context_menu: None,
            root_focus: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_index(20).tab_stop(true),
            window_bounds: window.bounds(),
            _subscriptions: subscriptions,
        };
        // The grid starts with the first rows of the database, loaded off the UI thread.
        if view.endpoints.db.is_some() {
            view.start_load_limit(INITIAL_ROWS, window, cx);
            view.load_metrics(window, cx);
        }
        if start_route != Route::Home {
            view.enter_route(window, cx);
        }
        view
    }

    /// Opens a child window (up to `MAX_CHILDREN`). The receiver resolves when the child's
    /// first frame has been presented.
    /// Shows a background panic as an error banner; the app keeps running.
    pub fn show_crash(&mut self, report: crate::crash::PanicReport, cx: &mut Context<Self>) {
        self.crash = Some(report);
        if let Some(signal) = self.crash_signal.take() {
            signal.try_send(()).ok();
        }
        cx.notify();
    }

    pub fn open_child(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Receiver<Instant>> {
        self.open_child_with(None, cx)
    }

    /// Like `open_child`; `detail` is shown in the child (used by Enter on a list row).
    pub fn open_child_with(
        &mut self,
        detail: Option<String>,
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Receiver<Instant>> {
        let (number, count, last_origin) = {
            let shared = self.shared.read(cx);
            let number = (1..=MAX_CHILDREN)
                .find(|number| {
                    !shared.pending_children.contains(number)
                        && shared.child_numbers.iter().all(|(_, used)| used != number)
                })
                .unwrap_or(MAX_CHILDREN);
            (
                number,
                shared.children.len() + shared.pending_children.len(),
                shared.child_origin,
            )
        };
        if count >= MAX_CHILDREN {
            return None;
        }
        let shared = self.shared.clone();
        let mut bounds = Bounds::centered_at(self.window_bounds.center(), size(px(400.), px(300.)));
        if let Some(last) = last_origin {
            // Cascade 24 px right and down from the previous child; start over when the next
            // one would leave the display.
            let next = last + point(px(CASCADE), px(CASCADE));
            let screen = cx.primary_display().map(|display| display.bounds());
            if screen.is_none_or(|screen| {
                screen.contains(&(next + point(bounds.size.width, bounds.size.height)))
            }) {
                bounds.origin = next;
            }
        }
        let index = number - 1;
        self.shared.update(cx, |shared, _| {
            shared.pending_children.push(number);
            shared.child_origin = Some(bounds.origin);
        });
        // The window opens a turn of the main loop later (see `open_window_then`), so the
        // presented-frame channel is made first and handed to the build closure.
        let (presented_tx, first_frame) = async_channel::bounded(1);
        let presented_rx = first_frame.clone();
        let requested = Instant::now();
        let handle_shared = shared.clone();
        let this = cx.weak_entity();
        open_window_then(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // Frameless: no titlebar options at all; the view draws its own controls.
                titlebar: None,
                kind: WindowKind::Floating,
                window_background: WindowBackgroundAppearance::Blurred,
                is_resizable: false,
                ..Default::default()
            },
            move |window, cx| {
                frame_presented_into(window, presented_tx);
                platform::hide_traffic_lights(window);
                platform::announce_window(window, cx, &format!("child-{}", index + 1));
                cx.new(|cx| ChildView::new(index, detail, shared, window, cx))
            },
            move |handle, cx| match handle {
                Ok(handle) => {
                    handle_shared.update(cx, |shared, cx| {
                        shared.pending_children.retain(|pending| *pending != number);
                        shared.children.push(handle.window_id());
                        shared.child_numbers.push((handle.window_id(), number));
                        cx.notify();
                    });
                    // The child shows how long it took to get its first frame on screen.
                    cx.spawn(async move |cx| {
                        if let Ok(at) = presented_rx.recv().await {
                            let ms = crate::bench::ms(at.duration_since(requested));
                            handle
                                .update(cx, |view, _, cx| {
                                    view.opened_ms = Some(ms);
                                    cx.notify();
                                })
                                .ok();
                        }
                    })
                    .detach();
                }
                Err(error) => {
                    handle_shared.update(cx, |shared, _| {
                        shared.pending_children.retain(|pending| *pending != number);
                    });
                    this.update(cx, |view, cx| {
                        view.status = format!("open child failed: {error:#}").into();
                        cx.notify();
                    })
                    .ok();
                }
            },
        );
        Some(first_frame)
    }

    /// "Choose Database…": a native open panel, then a reload from the chosen file.
    pub fn choose_database(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose Database".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            this.update_in(cx, |view, window, cx| {
                view.endpoints.db = paths.into_iter().next();
                view.banner = None;
                view.start_load_limit(INITIAL_ROWS, window, cx);
                view.metrics = None;
                view.load_metrics(window, cx);
                view.reload_charts_window(cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn open_fonts(&mut self, cx: &mut Context<Self>) {
        if self.shared.read(cx).fonts_window.is_some() {
            return;
        }
        let bounds = Bounds::centered(None, size(px(720.), px(560.)), cx);
        let shared = self.shared.clone();
        open_window_then(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Fonts".into()),
                    ..Default::default()
                }),
                kind: WindowKind::Floating,
                ..Default::default()
            },
            |window, cx| {
                platform::announce_window(window, cx, "fonts");
                cx.new(|cx| {
                    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                        .detach();
                    FontsView
                })
            },
            move |handle, cx| {
                if let Ok(handle) = handle {
                    shared.update(cx, |shared, _| {
                        shared.fonts_window = Some(handle.window_id());
                    });
                }
            },
        );
    }

    /// View > Layout Demo (one instance); `rtl` is the direction it starts in.
    pub fn open_layout_window(&mut self, rtl: bool, cx: &mut Context<Self>) {
        if let Some(id) = self.shared.read(cx).layout_window
            && let Some(existing) = cx.windows().into_iter().find(|w| w.window_id() == id)
        {
            existing
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            return;
        }
        let bounds = Bounds::centered(None, size(px(900.), px(680.)), cx);
        let shared = self.shared.clone();
        open_window_then(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Layout Demo".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(480.), px(360.))),
                ..Default::default()
            },
            move |window, cx| {
                platform::announce_window(window, cx, "layout");
                cx.new(|cx| {
                    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                        .detach();
                    crate::layout_demo::LayoutView::new(rtl)
                })
            },
            move |handle, cx| {
                if let Ok(handle) = handle {
                    shared.update(cx, |shared, _| {
                        shared.layout_window = Some(handle.window_id());
                    });
                }
            },
        );
    }

    /// Another database was chosen: an open Charts window reads it.
    fn reload_charts_window(&self, cx: &mut Context<Self>) {
        let id = self.shared.read(cx).charts_window;
        let db = self.endpoints.db.clone();
        if let Some(charts) = cx
            .windows()
            .into_iter()
            .find(|w| Some(w.window_id()) == id)
            .and_then(|w| w.downcast::<crate::charts::ChartsView>())
        {
            charts
                .update(cx, |view, window, cx| view.set_db(db, window, cx))
                .ok();
        }
    }

    /// View > Charts (one instance): the live chart, the bar chart and the scatter plot.
    pub fn open_charts_window(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.shared.read(cx).charts_window
            && let Some(existing) = cx.windows().into_iter().find(|w| w.window_id() == id)
        {
            existing
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            return;
        }
        let (width, height) = crate::charts::WINDOW_SIZE;
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let db = self.endpoints.db.clone();
        let shared = self.shared.clone();
        open_window_then(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(crate::charts::ChartsView::title()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(640.), px(560.))),
                ..Default::default()
            },
            |window, cx| {
                platform::announce_window(window, cx, "charts");
                cx.new(|cx| {
                    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                        .detach();
                    let mut view = crate::charts::ChartsView::new(db, true);
                    view.load(window, cx);
                    view
                })
            },
            move |handle, cx| {
                if let Ok(handle) = handle {
                    shared.update(cx, |shared, _| {
                        shared.charts_window = Some(handle.window_id());
                    });
                }
            },
        );
    }

    /// View > Web View (one instance): `browserleaks.com/webgl` in an embedded web view under a
    /// toolbar with Back, Forward, Reload and the address.
    pub fn open_webview_window(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.shared.read(cx).webview_window
            && let Some(existing) = cx.windows().into_iter().find(|w| w.window_id() == id)
        {
            existing
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            return;
        }
        let (width, height) = crate::webview::WINDOW_SIZE;
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let shared = self.shared.clone();
        open_window_then(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Web View".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(640.), px(420.))),
                ..Default::default()
            },
            |window, cx| {
                platform::announce_window(window, cx, "webview");
                cx.new(|cx| {
                    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                        .detach();
                    let mut view = crate::webview::WebViewPanel::new(crate::webview::URL);
                    view.start(window, cx);
                    view
                })
            },
            move |handle, cx| {
                if let Ok(handle) = handle {
                    shared.update(cx, |shared, _| {
                        shared.webview_window = Some(handle.window_id());
                    });
                }
            },
        );
    }

    /// View > Terminal (one instance): `command` (a program and its arguments) or, with `None`,
    /// the login shell.
    pub fn open_terminal_window(
        &mut self,
        command: Option<(String, Vec<String>)>,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.shared.read(cx).terminal_window
            && let Some(existing) = cx.windows().into_iter().find(|w| w.window_id() == id)
        {
            existing
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            return;
        }
        let (width, height) = crate::terminal::WINDOW_SIZE;
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let shared = self.shared.clone();
        open_window_then(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Terminal".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(480.), px(300.))),
                ..Default::default()
            },
            |window, cx| {
                platform::announce_window(window, cx, "terminal");
                cx.new(|cx| {
                    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                        .detach();
                    let mut view = crate::terminal::TerminalView::new(command, cx);
                    view.start(window, cx);
                    view
                })
            },
            move |handle, cx| {
                if let Ok(handle) = handle {
                    shared.update(cx, |shared, _| {
                        shared.terminal_window = Some(handle.window_id());
                    });
                }
            },
        );
    }

    /// Reads the `metrics` table once for the sparkline column of the grid.
    pub(crate) fn load_metrics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.endpoints.db.clone() else {
            return;
        };
        self.metrics_task = Some(cx.spawn_in(window, async move |this, cx| {
            let metrics = cx
                .background_executor()
                .spawn(async move { crate::charts::load_metrics(&path) })
                .await;
            this.update(cx, |view, cx| {
                view.metrics = metrics.ok().map(std::sync::Arc::new);
                cx.notify();
            })
            .ok();
        }));
    }

    /// View > Images (one instance): the thumbnail grid, decoded when the window opens.
    pub fn open_images_window(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.shared.read(cx).images_window
            && let Some(existing) = cx.windows().into_iter().find(|w| w.window_id() == id)
        {
            existing
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            return;
        }
        let bounds = Bounds::centered(None, size(px(900.), px(640.)), cx);
        let shared = self.shared.clone();
        open_window_then(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Images".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(480.), px(360.))),
                ..Default::default()
            },
            |window, cx| {
                platform::announce_window(window, cx, "images");
                cx.new(|cx| {
                    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                        .detach();
                    let mut view =
                        crate::images::ImagesView::new(crate::editor::fixture_path("images"), 0.0);
                    view.start(window, cx);
                    view
                })
            },
            move |handle, cx| {
                if let Ok(handle) = handle {
                    shared.update(cx, |shared, _| {
                        shared.images_window = Some(handle.window_id());
                    });
                }
            },
        );
    }

    /// File > Open Editor: the editor in its own window (one instance; a second request
    /// brings it to the front).
    pub fn open_editor_window(&mut self, tab: crate::editor::Kind, cx: &mut Context<Self>) {
        if let Some(id) = self.shared.read(cx).editor_window
            && let Some(existing) = cx.windows().into_iter().find(|w| w.window_id() == id)
        {
            existing
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            return;
        }
        let bounds = Bounds::centered(None, size(px(900.), px(640.)), cx);
        let shared = self.shared.clone();
        open_window_then(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Editor".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(480.), px(320.))),
                ..Default::default()
            },
            move |window, cx| {
                platform::announce_window(window, cx, "editor");
                let panel = cx.new(|cx| {
                    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                        .detach();
                    crate::editor::EditorPanel::new(tab, cx)
                });
                if let Some(editor) = panel.read(cx).current() {
                    let focus = editor.read(cx).focus_handle_ref().clone();
                    window.focus(&focus, cx);
                }
                panel
            },
            move |handle, cx| {
                if let Ok(handle) = handle {
                    shared.update(cx, |shared, _| {
                        shared.editor_window = Some(handle.window_id());
                    });
                }
            },
        );
    }

    /// Opens the custom About window, or brings it to the front when it is already open.
    pub fn open_about(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.shared.read(cx).about_window
            && let Some(existing) = cx.windows().into_iter().find(|w| w.window_id() == id)
        {
            existing
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            return;
        }
        let bounds = Bounds::centered(
            None,
            size(
                px(crate::about::WINDOW_WIDTH),
                px(crate::about::WINDOW_HEIGHT),
            ),
            cx,
        );
        let shared = self.shared.clone();
        open_window_then(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("About {}", actions::APP_NAME).into()),
                    ..Default::default()
                }),
                is_resizable: false,
                ..Default::default()
            },
            |window, cx| {
                platform::announce_window(window, cx, "about");
                cx.new(|cx| crate::about::AboutView::new(window, cx, false))
            },
            move |handle, cx| {
                if let Ok(handle) = handle {
                    shared.update(cx, |shared, _| {
                        shared.about_window = Some(handle.window_id());
                    });
                }
            },
        );
    }

    pub fn begin_recording(
        &mut self,
        refresh_ms: f64,
        mode: RecordMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.recorder
            .start(refresh_ms, matches!(mode, RecordMode::Passive));
        self.recording = true;
        self.scroll_started = matches!(mode, RecordMode::Scroll).then(Instant::now);
        self.editor_scroll_started = matches!(mode, RecordMode::EditorScroll).then(Instant::now);
        self.images_scroll_started = matches!(mode, RecordMode::ImagesScroll).then(Instant::now);
        self.files_scroll_started = matches!(mode, RecordMode::FilesScroll).then(Instant::now);
        self.charts_mode = matches!(mode, RecordMode::ChartStream | RecordMode::ChartInteract)
            .then(|| (mode, Instant::now()));
        self.window_resize = match mode {
            RecordMode::WindowResize { from, to, steps } => Some((from, to, steps, 0)),
            _ => None,
        };
        self.resize_anim = match mode {
            RecordMode::Resize {
                column,
                from,
                to,
                seconds,
            } => Some(ResizeAnim {
                column,
                from,
                to,
                seconds,
                started: Instant::now(),
            }),
            _ => None,
        };
        if !matches!(mode, RecordMode::Passive) {
            cx.on_next_frame(window, |this, window, cx| this.frame_tick(window, cx));
        }
    }

    pub fn end_recording(&mut self) {
        self.recording = false;
        if let Some(resize) = self.resize_anim.take() {
            self.set_column_width(resize.column, resize.to);
        }
    }

    /// Runs at the start of every frame request while recording: records the interval,
    /// scrolls the list by wall-clock time and invalidates the view so the frame is drawn.
    fn frame_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.recording {
            return;
        }
        let now = Instant::now();
        self.recorder.tick(now);
        if let Some(started) = self.scroll_started {
            let elapsed = now.duration_since(started).as_secs_f64();
            let last = self.rows.len().saturating_sub(1) as f64;
            let row = sweep(elapsed * SCROLL_ROWS_PER_SECOND, last) as usize;
            self.scroll.scroll_to_item(row, ScrollStrategy::Top);
        }
        if let Some((from, to, steps, step)) = self.window_resize
            && step <= 2 * steps
        {
            // Out and back: step 0 is `from`, `steps` is `to`, `2 * steps` is `from` again.
            let t = if step <= steps {
                step
            } else {
                2 * steps - step
            } as f32
                / steps as f32;
            window.resize(size(
                px(from.0 + (to.0 - from.0) * t),
                px(from.1 + (to.1 - from.1) * t),
            ));
            self.window_resize = Some((from, to, steps, step + 1));
        }
        if let Some(started) = self.editor_scroll_started
            && let Some(editor) = self
                .editor_panel
                .as_ref()
                .and_then(|panel| panel.read(cx).current())
        {
            let editor = editor.read(cx);
            let last = editor.line_count().saturating_sub(1) as f64;
            let elapsed = now.duration_since(started).as_secs_f64();
            editor.scroll_to_line(sweep(elapsed * SCROLL_ROWS_PER_SECOND, last) as usize);
        }
        if let Some(started) = self.images_scroll_started
            && let Some(images) = &self.images
        {
            let images = images.read(cx);
            let last = images.row_count().saturating_sub(1) as f64;
            let elapsed = now.duration_since(started).as_secs_f64();
            images.scroll_to_row(sweep(elapsed * crate::images::ROWS_PER_SECOND, last) as usize);
        }
        // The document moves by the time since the previous frame, so a slow frame scrolls
        // further and the speed stays `PX_PER_SECOND`.
        if let Some(last) = self.files_scroll_started
            && let Some(files) = &self.files_page
        {
            let pixels = now.duration_since(last).as_secs_f64() * crate::files::PX_PER_SECOND;
            files.read(cx).scroll_by(pixels as f32);
            self.files_scroll_started = Some(now);
        }
        if let Some((mode, started)) = self.charts_mode
            && let Some(charts) = self.charts.clone()
        {
            charts.update(cx, |charts, cx| match mode {
                RecordMode::ChartStream => charts.tick(now, cx),
                _ => {
                    let elapsed = now.duration_since(started).as_secs_f32();
                    let [x0, y0, size] = crate::scatter_view::at(elapsed);
                    charts.set_view(x0, y0, size, cx);
                }
            });
        }
        if let Some(resize) = self.resize_anim {
            let t = (now.duration_since(resize.started).as_secs_f64() / resize.seconds).min(1.0);
            let width = resize.from + (resize.to - resize.from) * t as f32;
            self.set_column_width(resize.column, width);
        }
        cx.notify();
        cx.on_next_frame(window, |this, window, cx| this.frame_tick(window, cx));
    }

    /// Moves the selection by `delta` rows (clamped) and scrolls it into view.
    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.row_count() == 0 {
            return;
        }
        let last = self.row_count() - 1;
        let target = match self.selected {
            Some(current) => current.saturating_add_signed(delta).min(last),
            None if delta >= 0 => 0,
            None => last,
        };
        self.select(target, cx);
    }

    pub(crate) fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        let index = index.min(self.row_count().saturating_sub(1));
        self.selected = Some(index);
        self.scroll.scroll_to_item(index, ScrollStrategy::Center);
        cx.notify();
    }

    fn visible_page(&self) -> isize {
        (self.last_visible.len().max(2) - 1) as isize
    }

    fn selected_row(&self) -> Option<&Row> {
        self.selected.and_then(|ix| self.row_at(ix))
    }

    pub(crate) fn copy_row(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.selected_row() {
            cx.write_to_clipboard(ClipboardItem::new_string(row.tab_separated()));
            self.status = "Copied row".into();
            cx.notify();
        }
    }

    pub(crate) fn copy_name(&mut self, cx: &mut Context<Self>) {
        if let Some(name) = self.selected_row().map(|row| row.name.to_string()) {
            cx.write_to_clipboard(ClipboardItem::new_string(name));
            self.status = "Copied name".into();
            cx.notify();
        }
    }

    pub(crate) fn copy_json(&mut self, cx: &mut Context<Self>) {
        if let Some(json) = self.selected_row().map(Row::json) {
            cx.write_to_clipboard(ClipboardItem::new_string(json));
            self.status = "Copied row as JSON".into();
            cx.notify();
        }
    }

    /// Removes the row from the grid in memory only; the database is not touched.
    pub(crate) fn delete_row(&mut self, cx: &mut Context<Self>) {
        if let Some(ix) = self.selected.filter(|ix| *ix < self.row_count()) {
            self.remove_row(ix);
            self.selected = (self.row_count() > 0).then(|| ix.min(self.row_count() - 1));
            self.status = "Deleted row from the list (database unchanged)".into();
            cx.notify();
        }
    }

    fn open_selected_row(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.selected_row() {
            let detail = row.tab_separated().replace('\t', "  ");
            self.open_child_with(Some(detail), cx);
        }
    }

    fn render_context_menu(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, position) = self.context_menu?;
        let item = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .role(Role::MenuItem)
                .aria_label(label)
                .px_3()
                .py_1()
                .cursor_pointer()
                .hover(move |style| style.bg(theme.accent).text_color(rgb(0xffffff)))
                .child(label)
        };
        let menu = div()
            .flex()
            .flex_col()
            .min_w(px(160.0))
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_color(theme.text)
            .shadow_md()
            .child(item("ctx-copy-name", "Copy Name").on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.context_menu = None;
                    this.copy_name(cx);
                }),
            ))
            .child(item("ctx-copy-json", "Copy as JSON").on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.context_menu = None;
                    this.copy_json(cx);
                }),
            ))
            .child(item("ctx-delete", "Delete Row").on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.context_menu = None;
                    this.confirm_delete_row(window, cx);
                }),
            ));
        // GPUI 0.3 has no context-menu widget: `deferred` + `anchored` place this div on top
        // of everything at the click position.
        Some(
            deferred(anchored().position(position).child(menu))
                .with_priority(1)
                .into_any_element(),
        )
    }
}

/// A button of the toolbar, the banners and the empty state: flat surface, accent focus ring
/// (2 px, always reserved so the layout does not shift).
pub fn button(
    id: &'static str,
    label: impl Into<SharedString>,
    width: f32,
    tab_index: isize,
    theme: Theme,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .tab_index(tab_index)
        .border_2()
        .border_color(theme.surface_alt)
        .focus(move |style| style.border_color(theme.accent))
        .w(px(width))
        .h(px(layout::BUTTON_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .px(px(theme.spacing_md))
        .rounded(px(theme.radius_md))
        .bg(theme.surface_alt)
        .text_color(theme.text)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.border))
        .child(label)
}

/// Dims a button and ignores its clicks while its work runs.
pub(crate) fn enabled_when(button: Stateful<Div>, enabled: bool) -> Stateful<Div> {
    if enabled {
        button
    } else {
        button.opacity(0.5).cursor_default()
    }
}

fn titlebar_drag(area: Div) -> Stateful<Div> {
    area.id("titlebar-drag")
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count == 2 {
                window.titlebar_double_click();
            } else {
                platform::start_window_drag(window);
            }
        })
}

/// Progress of the running work: a filled bar when the fraction is known, a sliding segment
/// otherwise.
pub(crate) fn progress_bar(progress: Option<f32>, theme: Theme) -> AnyElement {
    const WIDTH: f32 = 140.0;
    const SEGMENT: f32 = 48.0;
    let track = div()
        .id("progress")
        .relative()
        .w(px(WIDTH))
        .h(px(6.0))
        .flex_none()
        .rounded_full()
        .overflow_hidden()
        .bg(theme.surface_alt);
    match progress {
        Some(fraction) => track
            .child(
                div()
                    .h_full()
                    .w(px(WIDTH * fraction.clamp(0.0, 1.0)))
                    .bg(theme.accent),
            )
            .into_any_element(),
        None => track
            .child(
                div()
                    .id("progress-segment")
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(px(SEGMENT))
                    .rounded_full()
                    .bg(theme.accent)
                    .with_animation(
                        "progress-slide",
                        Animation::new(Duration::from_millis(1100)).repeat(),
                        |segment, t| segment.left(px(-SEGMENT + (WIDTH + SEGMENT) * t)),
                    ),
            )
            .into_any_element(),
    }
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.recording {
            self.recorder.tick_render(Instant::now());
        }
        // With `--features hotpatch`, `dx serve --hotpatch` can swap the code behind this call.
        #[cfg(feature = "hotpatch")]
        {
            subsecond::call(|| self.render_main(window, cx).into_any_element())
        }
        #[cfg(not(feature = "hotpatch"))]
        {
            self.render_main(window, cx)
        }
    }
}

impl MainView {
    fn render_titlebar(&self, theme: Theme, zoom: f32, cx: &mut Context<Self>) -> AnyElement {
        let custom = !self.endpoints.native_titlebar;
        let left_space = if custom {
            layout::TRAFFIC_LIGHT_SPACE
        } else {
            layout::PAD
        };
        let title = div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .text_size(px(theme.font_md * zoom))
            .font_weight(FontWeight::SEMIBOLD)
            .child(actions::APP_NAME);
        let framework = div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .justify_end()
            .text_size(px(theme.font_sm * zoom))
            .text_color(theme.text_muted)
            .child(format!("GPUI {}", crate::about::FRAMEWORK_VERSION));
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(layout::TITLEBAR))
            .pl(px(left_space))
            .pr(px(layout::PAD))
            .gap(px(layout::GAP))
            .border_b_1()
            .border_color(theme.border)
            .child(self.render_sidebar_toggle(theme, cx))
            .child(if custom {
                titlebar_drag(title).into_any_element()
            } else {
                title.into_any_element()
            })
            .child(
                div()
                    .w(px(layout::SEARCH_WIDTH))
                    .flex_none()
                    .child(self.search.clone()),
            )
            .child(if custom {
                titlebar_drag(framework).into_any_element()
            } else {
                framework.into_any_element()
            })
            .into_any_element()
    }

    fn render_toolbar(&self, theme: Theme, writing: bool, cx: &mut Context<Self>) -> Div {
        let idle = !self.busy && !writing;
        let group = || div().flex().flex_none().items_center().gap(px(layout::GAP));
        div()
            .flex()
            .flex_wrap()
            .flex_none()
            .items_center()
            .min_h(px(layout::TOOLBAR))
            .px(px(layout::PAD))
            .py(px(theme.spacing_sm))
            .gap_x(px(layout::GROUP_GAP))
            .gap_y(px(theme.spacing_sm))
            .border_b_1()
            .border_color(theme.border)
            .child(
                group()
                    .child(
                        enabled_when(
                            button("load", "Load from Database", layout::LOAD_WIDTH, 1, theme),
                            idle,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.busy {
                                this.start_load(window, cx)
                            }
                        })),
                    )
                    .child(
                        enabled_when(
                            button(
                                "insert",
                                "Insert 10,000 Rows",
                                layout::INSERT_WIDTH,
                                2,
                                theme,
                            ),
                            idle,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.busy && !cx.global::<UiState>().writing {
                                this.start_insert(window, cx)
                            }
                        })),
                    ),
            )
            .child(
                group()
                    .child(
                        enabled_when(
                            button("fetch", "Fetch from Server", layout::FETCH_WIDTH, 3, theme),
                            idle,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.busy {
                                this.start_http_fetch(None, window, cx)
                            }
                        })),
                    )
                    .child(
                        enabled_when(
                            button(
                                "fetch-many",
                                "Fetch 100 Requests",
                                layout::FETCH_MANY_WIDTH,
                                4,
                                theme,
                            ),
                            idle,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.busy {
                                this.start_http_many(window, cx)
                            }
                        })),
                    ),
            )
            .child(
                group()
                    .child(
                        button("open", "Open Window", layout::OPEN_WIDTH, 5, theme).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.open_child(cx);
                            }),
                        ),
                    )
                    .child(
                        enabled_when(
                            button(
                                "update",
                                "Check for Updates\u{2026}",
                                layout::UPDATE_WIDTH,
                                6,
                                theme,
                            ),
                            idle,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.busy {
                                this.start_update_check(window, cx)
                            }
                        })),
                    )
                    .when(self.pending_update.is_some(), |group| {
                        group.child(
                            enabled_when(
                                button(
                                    "install-update",
                                    "Install and Relaunch",
                                    layout::INSTALL_WIDTH,
                                    7,
                                    theme,
                                ),
                                idle,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if !this.busy {
                                        this.start_install(window, cx)
                                    }
                                },
                            )),
                        )
                    }),
            )
    }

    /// Error banner under the toolbar, with the action that fixes it.
    fn render_banner(&self, theme: Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(report) = &self.crash {
            return Some(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(theme.spacing_md))
                    .h(px(40.0))
                    .px(px(layout::PAD))
                    .bg(theme.surface)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_color(theme.danger)
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!(
                                "A background task ({}) failed: {}",
                                report.thread, report.message
                            )),
                    )
                    .child(button("crash-dismiss", "Dismiss", 88.0, 7, theme).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.crash = None;
                            cx.notify();
                        }),
                    ))
                    .into_any_element(),
            );
        }
        let banner = self.banner?;
        let (message, label, width) = match banner {
            Banner::Network => ("Could not reach the server.", "Try Again", 100.0),
            Banner::Database => (
                "Could not open the database.",
                "Choose Database\u{2026}",
                164.0,
            ),
        };
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(theme.spacing_md))
                .h(px(40.0))
                .px(px(layout::PAD))
                .bg(theme.surface)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex_1()
                        .text_color(theme.danger)
                        .font_weight(FontWeight::MEDIUM)
                        .child(message),
                )
                .child(
                    button("banner-action", label, width, 7, theme).on_click(cx.listener(
                        move |this, _, window, cx| match banner {
                            Banner::Network => this.start_http_fetch(None, window, cx),
                            Banner::Database => this.choose_database(window, cx),
                        },
                    )),
                )
                .into_any_element(),
        )
    }

    /// What the grid area shows while there are no rows.
    fn render_empty_state(&self, theme: Theme, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let searching = !query.is_empty();
        let (title, text): (SharedString, SharedString) = if searching {
            (
                format!("No items match \u{201c}{query}\u{201d}.").into(),
                "".into(),
            )
        } else {
            (
                "No data loaded".into(),
                "Load items from the database or fetch them from the server.".into(),
            )
        };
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
            .when(!searching, |empty| {
                empty
                    .child(div().text_color(theme.text_muted).child(text))
                    .child(
                        div()
                            .flex()
                            .gap(px(layout::GAP))
                            .mt(px(theme.spacing_md))
                            .child(
                                button(
                                    "empty-load",
                                    "Load from Database",
                                    layout::LOAD_WIDTH,
                                    8,
                                    theme,
                                )
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.start_load(window, cx)),
                                ),
                            )
                            .child(
                                button(
                                    "empty-fetch",
                                    "Fetch from Server",
                                    layout::FETCH_WIDTH,
                                    9,
                                    theme,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| this.start_http_fetch(None, window, cx),
                                )),
                            ),
                    )
            })
            .into_any_element()
    }

    pub(crate) fn render_status_bar(&self, theme: Theme, zoom: f32) -> AnyElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(layout::STATUS_BAR))
            .px(px(layout::PAD))
            .gap(px(theme.spacing_md))
            .border_t_1()
            .border_color(theme.border)
            .text_size(px(theme.font_sm * zoom))
            .text_color(theme.text_muted)
            .child(div().flex_1().truncate().child(self.status.clone()))
            .when(self.busy, |bar| {
                bar.child(progress_bar(self.progress, theme))
            })
            .into_any_element()
    }

    /// Home: toolbar, banner, grid, and status bar.
    pub(crate) fn render_home(
        &mut self,
        theme: Theme,
        query: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let zoom = cx.global::<UiState>().zoom();
        let writing = cx.global::<UiState>().writing;
        let fonts = cx.global::<Fonts>().clone();
        let row_count = self.row_count();
        let mono = fonts.mono.clone();
        let toolbar = self.render_toolbar(theme, writing, cx);
        let banner = self.render_banner(theme, cx);
        let header = self.render_header(theme, zoom, cx);
        // Widest the columns need: the four fixed ones, the flexible one's minimum and Trend.
        let grid_width = (self.col_widths[..4].iter().sum::<f32>()
            + crate::grid::LAST_MIN_WIDTH
            + crate::grid::SPARK_WIDTH)
            * zoom
            // The 2 px focus frame on each side of the list is not part of the viewport.
            - 4.0;
        let status_bar = self.render_status_bar(theme, zoom);
        let empty_state =
            (row_count == 0 && !self.busy).then(|| self.render_empty_state(theme, query, cx));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(toolbar)
            .children(banner)
            .child(
                div()
                    .id("list")
                    .role(Role::List)
                    .aria_label("Items")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.list_focus)
                    .key_context(LIST_CONTEXT)
                    // Visible focus ring: 2 px accent frame, always reserved.
                    .border_2()
                    .border_color(theme.background)
                    .focus(move |style| style.border_color(theme.accent))
                    // A JSON file dragged over the list shows the same frame; dropping imports it.
                    .drag_over::<gpui::ExternalPaths>(move |style, _, _, _| {
                        style.border_color(theme.accent)
                    })
                    .on_drop(
                        cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                            if let Some(path) = paths.paths().first() {
                                // JSON adds rows to the list; CSV and Markdown open in Files.
                                if crate::files::kind_of(path).is_some() {
                                    this.open_in_files(path.clone(), window, cx);
                                } else {
                                    this.import_file(path.clone(), window, cx);
                                }
                            }
                        }),
                    )
                    .on_action(cx.listener(|this, _: &actions::SelectNext, _, cx| {
                        this.move_selection(1, cx)
                    }))
                    .on_action(cx.listener(|this, _: &actions::SelectPrev, _, cx| {
                        this.move_selection(-1, cx)
                    }))
                    .on_action(cx.listener(|this, _: &actions::PageDown, _, cx| {
                        let page = this.visible_page();
                        this.move_selection(page, cx)
                    }))
                    .on_action(cx.listener(|this, _: &actions::PageUp, _, cx| {
                        let page = this.visible_page();
                        this.move_selection(-page, cx)
                    }))
                    .on_action(
                        cx.listener(|this, _: &actions::SelectFirst, _, cx| this.select(0, cx)),
                    )
                    .on_action(cx.listener(|this, _: &actions::SelectLast, _, cx| {
                        let last = this.row_count().saturating_sub(1);
                        this.select(last, cx)
                    }))
                    .on_action(
                        cx.listener(|this, _: &actions::OpenRow, _, cx| this.open_selected_row(cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &crate::text_input::Copy, _, cx| this.copy_row(cx)),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(
                                div()
                                    .id("grid-scroll")
                                    .size_full()
                                    .overflow_x_scroll()
                                    .track_scroll(&self.grid_h_scroll)
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .h_full()
                                            .min_w_full()
                                            .w(px(grid_width))
                                            .child(header)
                                .child(match empty_state {
                                    Some(empty) => empty,
                                    None => div()
                                        .flex_1()
                                        .min_h_0()
                                        .child(
                                            uniform_list(
                                                "rows",
                                                row_count,
                                                cx.processor(move |this, range: Range<usize>, _window, cx| {
                                                    this.last_visible = range.clone();
                                                    range
                                                        .map(|ix| this.render_row(ix, &mono, theme, zoom, cx))
                                                        .collect::<Vec<_>>()
                                                }),
                                            )
                                            .track_scroll(&self.scroll)
                                            .h_full(),
                                        )
                                        .into_any_element(),
                                })
                                    ),
                            )
                            .child(crate::scrollbar::scrollbar(
                                crate::scrollbar::Axis::Vertical,
                                self.scroll.clone(),
                                &self.grid_v_bar,
                                theme,
                                crate::grid::HEADER_HEIGHT * zoom,
                                crate::scrollbar::BAR,
                            ))
                            .child(crate::scrollbar::scrollbar(
                                crate::scrollbar::Axis::Horizontal,
                                self.grid_h_scroll.clone(),
                                &self.grid_h_bar,
                                theme,
                                0.0,
                                crate::scrollbar::BAR,
                            )),
                    )
            )
            .child(status_bar)
            .into_any_element()
    }

    fn render_main(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::current(cx);
        // The tree fills the window, as in every app.
        if let Some(stress) = &self.stress {
            return div()
                .size_full()
                .overflow_hidden()
                .bg(theme.background)
                .text_color(theme.text)
                .font_family(cx.global::<Fonts>().sans.clone())
                .child(stress.render(theme))
                .into_any_element();
        }
        let zoom = cx.global::<UiState>().zoom();
        let fonts = cx.global::<Fonts>().clone();
        let query = self.search.read(cx).content().trim().to_string();

        let titlebar = self.render_titlebar(theme, zoom, cx);
        let sidebar = self.render_sidebar(theme, window, cx);
        let content = if let Some(images) = &self.images {
            images.clone().into_any_element()
        } else if let Some(charts) = &self.charts {
            charts.clone().into_any_element()
        } else if let Some(terminal) = &self.terminal {
            terminal.clone().into_any_element()
        } else if let Some(webview) = &self.webview {
            webview.clone().into_any_element()
        } else {
            self.render_route(theme, &query, cx)
        };
        let context_menu = self.render_context_menu(theme, cx);
        crate::routes::on_navigation_buttons(div().id("main-root"), cx)
            .track_focus(&self.root_focus)
            // A file dropped anywhere else than on the Home list opens in Files.
            .on_drop(
                cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                    if let Some(path) = paths.paths().first() {
                        this.open_in_files(path.clone(), window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.context_menu.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, window, cx| {
                    this.drag_sidebar(event, cx);
                    if this.drag_resize(event, zoom) {
                        cx.notify();
                    }
                    this.maybe_drag_row(event, window, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.resizing = None;
                    this.drag_from = None;
                    this.end_sidebar_drag();
                }),
            )
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(fonts.sans)
            .text_size(px(theme.font_md * zoom))
            .child(titlebar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(sidebar)
                    .child(content),
            )
            .children(context_menu)
            .into_any_element()
    }
}

/// Frameless child window: custom drag bar with minimize and close buttons. The window
/// background is blurred (vibrancy), so the root fill is translucent.
pub struct ChildView {
    index: usize,
    /// Request to first presented frame, once known.
    opened_ms: Option<f64>,
    detail: Option<String>,
    focus: FocusHandle,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) shared: Entity<Shared>,
    _subscriptions: Vec<Subscription>,
}

impl ChildView {
    fn new(
        index: usize,
        detail: Option<String>,
        shared: Entity<Shared>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe(&shared, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        ];
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            index,
            opened_ms: None,
            detail,
            focus,
            shared,
            _subscriptions: subscriptions,
        }
    }
}

fn control_button(id: &'static str, label: &'static str, theme: Theme) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(if id == "close" { "Close" } else { "Minimize" })
        .w(px(28.0))
        .h(px(24.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .text_color(theme.text)
        .hover(move |style| style.bg(theme.border))
        .child(label)
}

/// The content of a window that just opened: fades in and slides up (docs/design.md "Motion").
/// The animation belongs to the element, so it runs once when the window opens; a later render
/// does not restart it.
fn animated_content(theme: Theme, content: Div) -> impl IntoElement {
    let motion = crate::motion::Motion::normal(&theme);
    let slide = if motion.reduced { 0.0 } else { 12.0 };
    content.with_animation("child-open", motion.animation(&theme), move |element, t| {
        element.opacity(t).mt(px((1.0 - t) * slide))
    })
}

impl Render for ChildView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        div()
            .id("child-root")
            .track_focus(&self.focus)
            .key_context(CHILD_CONTEXT)
            .on_action(cx.listener(|_, _: &actions::CloseChild, window, _| window.remove_window()))
            .flex()
            .flex_col()
            .size_full()
            .rounded(px(theme.radius_window))
            .overflow_hidden()
            .border_1()
            .border_color(theme.border)
            .bg(theme.translucent_background)
            .text_color(theme.text)
            .font_family(fonts.sans)
            .text_size(px(theme.font_md))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(32.0))
                    .px(px(theme.spacing_sm))
                    .child(titlebar_drag(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .pl(px(theme.spacing_sm))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Window {}", self.index + 1)),
                    ))
                    .child(
                        control_button("minimize", "\u{2212}", theme)
                            .on_click(|_, window, _| window.minimize_window()),
                    )
                    .child(
                        control_button("close", "\u{00d7}", theme)
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
            .child(
                // The content fades in and slides up 12 px when the window opens (the title bar
                // stays put); with Reduce Motion it only fades, over the fast duration.
                animated_content(
                    theme,
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .gap(px(theme.spacing_sm))
                        .p(px(theme.spacing_lg))
                        .child(
                            div()
                                .text_size(px(theme.font_lg))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Window {} of {MAX_CHILDREN}", self.index + 1)),
                        )
                        .child(
                            div()
                                .text_color(theme.text_muted)
                                .text_size(px(theme.font_sm))
                                .child(match self.opened_ms {
                                    Some(ms) => {
                                        format!("Opened in {}", crate::format::duration(ms))
                                    }
                                    None => "Opening\u{2026}".to_string(),
                                }),
                        )
                        .children(
                            self.detail
                                .clone()
                                .map(|detail| div().truncate().child(detail)),
                        )
                        .child(div().flex_1())
                        .child(
                            div().flex().justify_end().child(
                                button("close-window", "Close", 80.0, 2, theme)
                                    .on_click(|_, window, _| window.remove_window()),
                            ),
                        ),
                ),
            )
    }
}

/// Window listing the four font families in three weights each.
pub struct FontsView;

const SAMPLE: &str = "Hamburgefonstiv 0123 \u{e4}\u{f6}\u{fc} \u{6f22}\u{5b57} \u{1f642}";

impl Render for FontsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        let families: [SharedString; 4] = [
            "Allo".into(),
            "Obel Mono".into(),
            "Helvetica Neue".into(),
            "Menlo".into(),
        ];
        let weights = [
            ("Regular", FontWeight::NORMAL),
            ("Medium", FontWeight::MEDIUM),
            ("Bold", FontWeight::BOLD),
        ];
        div()
            .flex()
            .flex_col()
            .gap(px(theme.spacing_md))
            .size_full()
            .p(px(theme.spacing_lg))
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(fonts.sans)
            .text_size(px(theme.font_md))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing_xs))
                    .child(
                        div()
                            .text_size(px(theme.font_sm))
                            .text_color(theme.text_muted)
                            .child("Mixed scripts"),
                    )
                    .child(
                        div()
                            .text_size(px(theme.font_lg))
                            .child(crate::fonts::MIXED_SCRIPTS),
                    ),
            )
            .children(families.into_iter().map(|family| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing_xs))
                    .children(weights.iter().map(|(label, weight)| {
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(theme.spacing_md))
                            .child(
                                div()
                                    .w(px(150.0))
                                    .flex_none()
                                    .text_size(px(theme.font_sm))
                                    .text_color(theme.text_muted)
                                    .child(format!("{family} {label}")),
                            )
                            .child(
                                div()
                                    .font_family(family.clone())
                                    .font_weight(*weight)
                                    .child(SAMPLE),
                            )
                    }))
            }))
    }
}

/// The live main window plus what is needed to open it again. In tray-only mode closing
/// main leaves the process running, so the tray and the hotkey must reach a recreated handle.
pub struct MainWindow {
    handle: WindowHandle<MainView>,
    shared: Entity<Shared>,
    endpoints: Endpoints,
}

impl Global for MainWindow {}

/// The current main window handle (it may be closed in tray-only mode: updates then fail).
pub fn main_handle(cx: &App) -> WindowHandle<MainView> {
    cx.global::<MainWindow>().handle
}

/// The main window, opened again if tray-only mode closed it. `done` runs with the handle: at
/// once when main is open, otherwise when the new window exists (GPUI 0.3 opens windows a turn
/// of the main loop later).
pub fn ensure_main(cx: &mut App, done: impl FnOnce(WindowHandle<MainView>, &mut App) + 'static) {
    let main = main_handle(cx);
    if cx
        .windows()
        .iter()
        .any(|w| w.window_id() == main.window_id())
    {
        done(main, cx);
        return;
    }
    let window = cx.global::<MainWindow>();
    let (shared, endpoints) = (window.shared.clone(), window.endpoints.clone());
    open_main_window(cx, shared, endpoints, move |result, cx| {
        let Ok(handle) = result else {
            return;
        };
        cx.update_global::<UiState, _>(|state, _| state.hidden = false);
        if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
            tray.set_hidden(false);
        }
        done(handle, cx);
    });
}

/// What closing the main window or choosing Quit does (docs/test-app.md "Closing and quitting").
#[derive(Debug, PartialEq, Eq)]
pub enum CloseEffect {
    Quit,
    /// Close the windows; the process, the tray icon (and the Dock icon in regular mode) stay.
    StayRunning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    /// The main window closed (button, Cmd+W, File > Close Window).
    MainWindow,
    /// Quit from the app menu or Cmd+Q.
    QuitAction,
}

pub fn close_effect(event: Closing, hide_from_dock: bool, keep_running: bool) -> CloseEffect {
    match event {
        // Tray-only always keeps running, whatever the checkbox says.
        _ if hide_from_dock => CloseEffect::StayRunning,
        Closing::MainWindow if keep_running => CloseEffect::StayRunning,
        _ => CloseEffect::Quit,
    }
}

fn close_effect_now(cx: &App, event: Closing) -> CloseEffect {
    let state = cx.try_global::<UiState>();
    close_effect(
        event,
        state.is_some_and(|s| s.hide_from_dock),
        state.is_some_and(|s| s.keep_running),
    )
}

fn close_all_windows(cx: &mut App) {
    for window in cx.windows() {
        window
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    }
}

/// Cmd+Q and the app menu Quit: exits in regular mode; in tray-only mode only the windows
/// close (the tray menu Quit exits).
pub fn quit_app(cx: &mut App) {
    match close_effect_now(cx, Closing::QuitAction) {
        CloseEffect::Quit => {
            log::info!("quit: Quit action");
            cx.quit()
        }
        CloseEffect::StayRunning => {
            log::info!("quit action in tray-only mode: windows closed, tray stays");
            // Deferred: Cmd+Q arrives inside the active window's update, which cannot close itself.
            cx.defer(close_all_windows)
        }
    }
}

/// Opens the main window and wires the lifecycle: closing it closes every other window and
/// quits, or when the app keeps running (tray-only, Keep Running When Closed) stays alive.
/// Child windows are not tied to the parent by GPUI, so this is done by hand.
pub fn open_main_window(
    cx: &mut App,
    shared: Entity<Shared>,
    endpoints: Endpoints,
    done: impl FnOnce(anyhow::Result<WindowHandle<MainView>>, &mut App) + 'static,
) {
    let bounds = Bounds::centered(
        None,
        size(px(layout::WINDOW_WIDTH), px(layout::WINDOW_HEIGHT)),
        cx,
    );
    let view_shared = shared.clone();
    let window_endpoints = endpoints.clone();
    let titlebar = if endpoints.native_titlebar {
        TitlebarOptions {
            title: Some(actions::APP_NAME.into()),
            ..Default::default()
        }
    } else {
        // Native titlebar hidden, content drawn into it; the traffic lights stay and are
        // moved to the vertical middle of the 40 px bar.
        TitlebarOptions {
            title: Some(actions::APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.0), px((layout::TITLEBAR - 14.0) / 2.0))),
        }
    };
    open_window_then(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(layout::MIN_WIDTH), px(layout::MIN_HEIGHT))),
            titlebar: Some(titlebar),
            ..Default::default()
        },
        |window, cx| {
            platform::announce_window(window, cx, "main");
            cx.new(|cx| MainView::new(view_shared, window_endpoints, window, cx))
        },
        move |result, cx| match result {
            Ok(handle) => {
                register_main(cx, handle, shared, endpoints);
                done(Ok(handle), cx);
            }
            Err(error) => done(Err(error), cx),
        },
    );
}

/// Records the opened main window and, the first time, installs the close handler.
fn register_main(
    cx: &mut App,
    handle: WindowHandle<MainView>,
    shared: Entity<Shared>,
    endpoints: Endpoints,
) {
    // One observer for the whole run: it reads the current main id, so a recreated main works.
    let first = !cx.has_global::<MainWindow>();
    cx.set_global(MainWindow {
        handle,
        shared: shared.clone(),
        endpoints,
    });
    if !first {
        return;
    }
    // The callback also gets the id of the closed window; comparing against the live windows
    // keeps the logic the same as in the other GPUI app.
    cx.on_window_closed(move |cx, _closed| {
        let main_id = main_handle(cx).window_id();
        log::info!("window closed");
        let mut open: Vec<WindowId> = cx
            .windows()
            .iter()
            .map(|window| window.window_id())
            .collect();
        if !open.contains(&main_id) {
            if close_effect_now(cx, Closing::MainWindow) == CloseEffect::Quit {
                log::info!("quit: main window closed");
                close_all_windows(cx);
                cx.quit();
                return;
            }
            log::info!("main window closed: the app keeps running");
            close_all_windows(cx);
            open.clear();
            // Nothing is shown: the tray offers "Show", and the hotkey opens main again.
            cx.update_global::<UiState, _>(|state, _| state.hidden = true);
            if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
                tray.set_hidden(true);
            }
        }
        // Tray-only: with the last window gone the app turns Accessory (no menu bar, no Dock).
        crate::actions::sync_activation_policy(cx, open.len(), "last window closed");
        shared.update(cx, |shared, cx| {
            shared.children.retain(|child| open.contains(child));
            shared
                .child_numbers
                .retain(|(child, _)| open.contains(child));
            if shared.children.is_empty() && shared.pending_children.is_empty() {
                shared.child_origin = None;
            }
            if shared.fonts_window.is_some_and(|id| !open.contains(&id)) {
                shared.fonts_window = None;
            }
            if shared.about_window.is_some_and(|id| !open.contains(&id)) {
                shared.about_window = None;
            }
            if shared.editor_window.is_some_and(|id| !open.contains(&id)) {
                shared.editor_window = None;
            }
            if shared.webview_window.is_some_and(|id| !open.contains(&id)) {
                shared.webview_window = None;
            }
            if shared.terminal_window.is_some_and(|id| !open.contains(&id)) {
                shared.terminal_window = None;
            }
            if shared.charts_window.is_some_and(|id| !open.contains(&id)) {
                shared.charts_window = None;
            }
            if shared.layout_window.is_some_and(|id| !open.contains(&id)) {
                shared.layout_window = None;
            }
            if shared.images_window.is_some_and(|id| !open.contains(&id)) {
                shared.images_window = None;
            }
            cx.notify();
        });
    })
    .detach();
}
