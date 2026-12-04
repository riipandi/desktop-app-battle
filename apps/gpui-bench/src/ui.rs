//! Views: main window, child windows and the fonts window.

use std::ops::Range;
use std::path::PathBuf;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, Div, Entity, FocusHandle, FontWeight,
    MouseButton, Pixels, Point, Render, Rgba, ScrollStrategy, SharedString, Stateful, Subscription,
    Task, TitlebarOptions, UniformListScrollHandle, Window, WindowAppearance,
    WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowHandle, WindowId,
    WindowKind, WindowOptions, anchored, deferred, div, point, prelude::*, px, rgb, rgba, size,
    uniform_list,
};

use crate::actions::{self, CHILD_CONTEXT, LIST_CONTEXT, UiState};
use crate::bench::{FALLBACK_REFRESH_MS, FrameRecorder};
use crate::db::Row;
use crate::fonts::Fonts;
use crate::ops::{CancelGuard, OpReport};
use crate::platform;
use crate::text_input::{TextInput, TextInputEvent};

pub const MAX_CHILDREN: usize = 5;
/// Rows the grid shows at start (the first rows of `items`).
pub const INITIAL_ROWS: usize = 10_000;
/// Rows "Load" brings in.
pub const LOAD_ROWS: usize = 100_000;
pub const ROW_HEIGHT: f32 = 24.0;
/// Rows per second the scroll phases advance (time based, so slow frames skip rows).
pub const SCROLL_ROWS_PER_SECOND: f64 = 2_000.0;

/// Colors of the UI. Chosen from the window appearance on every render, so a change of the
/// system light/dark setting is picked up live (`observe_window_appearance` notifies the view).
#[derive(Clone, Copy)]
pub struct Theme {
    pub background: Rgba,
    pub translucent_background: Rgba,
    pub text: Rgba,
    pub row_even: Rgba,
    pub row_odd: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub input_background: Rgba,
    pub border: Rgba,
}

impl Theme {
    /// Effective theme: the in-app override (View > Toggle Dark Mode) or the system setting.
    pub fn current(cx: &App) -> Self {
        Self::from_dark(cx.global::<UiState>().is_dark())
    }

    pub fn is_dark_appearance(appearance: WindowAppearance) -> bool {
        matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        )
    }

    pub fn from_dark(dark: bool) -> Self {
        match dark {
            true => Self {
                background: rgba(0x111827ff),
                translucent_background: rgba(0x11182799),
                text: rgba(0xf3f4f6ff),
                row_even: rgba(0x111827ff),
                row_odd: rgba(0x1a2332ff),
                accent: rgba(0x3b82f6ff),
                accent_hover: rgba(0x60a5faff),
                input_background: rgba(0x1f2937ff),
                border: rgba(0x374151ff),
            },
            false => Self {
                background: rgba(0xf9fafbff),
                translucent_background: rgba(0xf9fafb99),
                text: rgba(0x111827ff),
                row_even: rgba(0xffffffff),
                row_odd: rgba(0xf3f4f6ff),
                accent: rgba(0x2563ebff),
                accent_hover: rgba(0x1d4ed8ff),
                input_background: rgba(0xffffffff),
                border: rgba(0xd1d5dbff),
            },
        }
    }
}

/// Fixed geometry of the main window controls. Fixed sizes keep the layout independent of
/// the font in use, which lets the tests click at known positions.
pub mod layout {
    #[cfg(test)]
    use gpui::{Pixels, Point, point, px};

    pub const WINDOW_WIDTH: f32 = 1024.0;
    pub const WINDOW_HEIGHT: f32 = 768.0;
    pub const PAD: f32 = 12.0;
    pub const GAP: f32 = 8.0;
    /// Height of the titlebar (custom or not) and of every control row.
    pub const ROW: f32 = 40.0;
    pub const BUTTON_HEIGHT: f32 = 28.0;
    /// Space left of the title for the native traffic lights (custom titlebar on macOS).
    pub const TRAFFIC_LIGHT_SPACE: f32 = 84.0;
    pub const OPEN_CHILD_WIDTH: f32 = 130.0;
    pub const FONTS_WIDTH: f32 = 70.0;
    pub const UPDATE_WIDTH: f32 = 150.0;
    pub const LOAD_WIDTH: f32 = 70.0;
    pub const INSERT_WIDTH: f32 = 100.0;
    pub const SEARCH_WIDTH: f32 = 240.0;
    pub const FETCH_WIDTH: f32 = 70.0;
    pub const FETCH_MANY_WIDTH: f32 = 100.0;

    #[cfg(test)]
    fn center(row: usize, x: f32, width: f32) -> Point<Pixels> {
        point(px(x + width / 2.0), px(ROW * row as f32 + ROW / 2.0))
    }

    #[cfg(test)]
    pub fn search() -> Point<Pixels> {
        center(0, WINDOW_WIDTH - PAD - SEARCH_WIDTH, SEARCH_WIDTH)
    }

    #[cfg(test)]
    pub fn open_child() -> Point<Pixels> {
        center(1, PAD, OPEN_CHILD_WIDTH)
    }

    /// Left edge of the grid (it has no horizontal padding).
    #[cfg(test)]
    pub const PAD_GRID: f32 = 0.0;

    /// Vertical middle of the grid header (titlebar plus three control rows).
    #[cfg(test)]
    pub fn header_y() -> f32 {
        ROW * 4.0 + crate::grid::HEADER_HEIGHT / 2.0
    }

    #[cfg(test)]
    pub fn list() -> Point<Pixels> {
        point(px(500.0), px(ROW * 4.0 + 200.0))
    }
}

/// State shared between the main window and the child windows.
#[derive(Default)]
pub struct Shared {
    pub counter: u32,
    pub children: Vec<WindowId>,
    pub fonts_window: Option<WindowId>,
    pub about_window: Option<WindowId>,
    pub next_child: usize,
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
}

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
    window.on_next_frame(move |window, _cx| {
        window.on_next_frame(move |_window, _cx| {
            sender.try_send(Instant::now()).ok();
        });
    });
    receiver
}

/// GPUI 0.2.2 cannot report the display refresh interval, so it is measured: the macOS
/// display link requests a frame at every vsync even when nothing is dirty, so the median
/// gap between 31 consecutive idle next-frame callbacks is the refresh interval (ms).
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
    pub(crate) last_visible: Range<usize>,
    pub(crate) search: Entity<TextInput>,
    pub(crate) status: SharedString,
    pub(crate) cancel: CancelGuard,
    pub(crate) op_task: Option<Task<()>>,
    pub(crate) report_tx: Option<async_channel::Sender<OpReport>>,
    pub(crate) next_origin: Option<Instant>,
    pub(crate) recorder: FrameRecorder,
    pub(crate) recording: bool,
    pub(crate) scroll_started: Option<Instant>,
    pub(crate) resize_anim: Option<ResizeAnim>,
    pub(crate) startup_task: Option<Task<()>>,
    pub(crate) selected: Option<usize>,
    pub(crate) context_menu: Option<(usize, Point<Pixels>)>,
    root_focus: FocusHandle,
    pub(crate) list_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl MainView {
    pub fn new(
        shared: Entity<Shared>,
        endpoints: Endpoints,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextInput::new("Search name (LIKE)", cx));
        let subscriptions = vec![
            cx.observe(&shared, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, window, cx| {
                actions::sync_system_appearance(cx, Theme::is_dark_appearance(window.appearance()));
                cx.notify();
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
            last_visible: 0..0,
            search,
            status: "Ready".into(),
            cancel: CancelGuard::new(),
            op_task: None,
            report_tx: None,
            next_origin: None,
            recorder: FrameRecorder::default(),
            recording: false,
            scroll_started: None,
            resize_anim: None,
            startup_task: None,
            selected: None,
            context_menu: None,
            root_focus: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_index(20).tab_stop(true),
            _subscriptions: subscriptions,
        };
        // The grid starts with the first rows of the database, loaded off the UI thread.
        view.start_load_limit(INITIAL_ROWS, window, cx);
        view
    }

    /// Opens a child window (up to `MAX_CHILDREN`). The receiver resolves when the child's
    /// first frame has been presented.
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
        let (index, count) = {
            let shared = self.shared.read(cx);
            (shared.next_child, shared.children.len())
        };
        if count >= MAX_CHILDREN {
            return None;
        }
        let shared = self.shared.clone();
        let mut bounds = Bounds::centered(None, size(px(400.), px(300.)), cx);
        bounds.origin.x += px(30.0 * index as f32);
        bounds.origin.y += px(30.0 * index as f32);
        let mut first_frame = None;
        let handle = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // Frameless: no titlebar options at all; the view draws its own controls.
                titlebar: None,
                kind: WindowKind::Floating,
                window_background: WindowBackgroundAppearance::Blurred,
                is_resizable: false,
                ..Default::default()
            },
            |window, cx| {
                first_frame = Some(frame_presented(window));
                platform::hide_traffic_lights(window);
                platform::announce_window(window, &format!("child-{}", index + 1));
                cx.new(|cx| ChildView::new(index, detail, shared.clone(), window, cx))
            },
        );
        match handle {
            Ok(handle) => {
                self.shared.update(cx, |shared, cx| {
                    shared.children.push(handle.window_id());
                    shared.next_child += 1;
                    cx.notify();
                });
                first_frame
            }
            Err(error) => {
                self.status = format!("open child failed: {error:#}").into();
                cx.notify();
                None
            }
        }
    }

    pub fn open_fonts(&mut self, cx: &mut Context<Self>) {
        if self.shared.read(cx).fonts_window.is_some() {
            return;
        }
        let bounds = Bounds::centered(None, size(px(620.), px(400.)), cx);
        let handle = cx.open_window(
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
                platform::announce_window(window, "fonts");
                cx.new(|cx| {
                    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                        .detach();
                    FontsView
                })
            },
        );
        if let Ok(handle) = handle {
            self.shared.update(cx, |shared, _| {
                shared.fonts_window = Some(handle.window_id());
            });
        }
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
        let handle = cx.open_window(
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
                platform::announce_window(window, "about");
                cx.new(|cx| crate::about::AboutView::new(window, cx))
            },
        );
        if let Ok(handle) = handle {
            self.shared.update(cx, |shared, _| {
                shared.about_window = Some(handle.window_id());
            });
        }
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
            let row = (elapsed * SCROLL_ROWS_PER_SECOND) as usize % self.rows.len().max(1);
            self.scroll.scroll_to_item(row, ScrollStrategy::Top);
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

    fn copy_row(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.selected_row() {
            cx.write_to_clipboard(ClipboardItem::new_string(row.tab_separated()));
            self.status = "Copied row".into();
            cx.notify();
        }
    }

    fn copy_name(&mut self, cx: &mut Context<Self>) {
        if let Some(name) = self.selected_row().map(|row| row.name.to_string()) {
            cx.write_to_clipboard(ClipboardItem::new_string(name));
            self.status = "Copied name".into();
            cx.notify();
        }
    }

    fn copy_json(&mut self, cx: &mut Context<Self>) {
        if let Some(json) = self.selected_row().map(Row::json) {
            cx.write_to_clipboard(ClipboardItem::new_string(json));
            self.status = "Copied row as JSON".into();
            cx.notify();
        }
    }

    /// Removes the row from the grid in memory only; the database is not touched.
    fn delete_row(&mut self, cx: &mut Context<Self>) {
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
            .bg(theme.input_background)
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
                cx.listener(|this, _, _, cx| {
                    this.context_menu = None;
                    this.delete_row(cx);
                }),
            ));
        // GPUI 0.2.2 has no context-menu widget: `deferred` + `anchored` place this div on top
        // of everything at the click position.
        Some(
            deferred(anchored().position(position).child(menu))
                .with_priority(1)
                .into_any_element(),
        )
    }
}

pub fn button(
    id: &'static str,
    label: impl Into<SharedString>,
    width: f32,
    tab_index: isize,
    theme: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .tab_index(tab_index)
        .border_2()
        .border_color(theme.accent)
        .focus(move |style| style.border_color(theme.text))
        .w(px(width))
        .h(px(layout::BUTTON_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .bg(theme.accent)
        .text_color(rgb(0xffffff))
        .cursor_pointer()
        .hover(move |style| style.bg(theme.accent_hover))
        .child(label.into())
}

fn row_bar() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(layout::ROW))
        .px(px(layout::PAD))
        .gap(px(layout::GAP))
}

/// Drag handling for a custom titlebar: native drag where the platform needs it, plus the
/// double-click action (zoom or minimize, following the system setting on macOS).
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
    fn render_main(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let zoom = cx.global::<UiState>().zoom();
        let writing = cx.global::<UiState>().writing;
        let fonts = cx.global::<Fonts>().clone();
        let (children, counter, clicks) = {
            let shared = self.shared.read(cx);
            (shared.children.len(), shared.counter, shared.tray_clicks)
        };
        let row_count = self.row_count();
        let mono = fonts.mono.clone();
        let custom_titlebar = !self.endpoints.native_titlebar;
        let left_space = if custom_titlebar {
            layout::TRAFFIC_LIGHT_SPACE
        } else {
            layout::PAD
        };

        let title = div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .font_weight(FontWeight::BOLD)
            .text_size(px(15.0 * zoom))
            .child("GPUI Bench");
        let titlebar = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(layout::ROW))
            .pl(px(left_space))
            .pr(px(layout::PAD))
            .gap(px(layout::GAP))
            .border_b_1()
            .border_color(theme.border)
            .child(if custom_titlebar {
                titlebar_drag(title).into_any_element()
            } else {
                title.into_any_element()
            })
            .child(
                div()
                    .w(px(layout::SEARCH_WIDTH))
                    .flex_none()
                    .child(self.search.clone()),
            );

        let header = self.render_header(theme, zoom, cx);
        let context_menu = self.render_context_menu(theme, cx);
        div()
            .id("main-root")
            .track_focus(&self.root_focus)
            .when(!writing, |root| {
                root.on_action(cx.listener(|this, _: &actions::InsertRows, window, cx| {
                    this.start_insert(window, cx)
                }))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.context_menu.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    if this.drag_resize(event, zoom) {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.resizing = None),
            )
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(fonts.sans)
            .text_size(px(14.0 * zoom))
            .child(titlebar)
            .child(
                row_bar()
                    .child(
                        button(
                            "open-child",
                            format!("Open child ({children}/{MAX_CHILDREN})"),
                            layout::OPEN_CHILD_WIDTH,
                            1,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_child(cx);
                        })),
                    )
                    .child(
                        button("fonts", "Fonts", layout::FONTS_WIDTH, 2, theme).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.open_fonts(cx);
                            }),
                        ),
                    )
                    .child(
                        button(
                            "update",
                            "Check for updates",
                            layout::UPDATE_WIDTH,
                            3,
                            theme,
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.start_update_check(window, cx)),
                        ),
                    )
                    .child(
                        div().child(format!("shared counter: {counter}   tray clicks: {clicks}")),
                    ),
            )
            .child(
                row_bar()
                    .child(
                        button("load", "Load", layout::LOAD_WIDTH, 4, theme).on_click(
                            cx.listener(|this, _, window, cx| this.start_load(window, cx)),
                        ),
                    )
                    .child(
                        button("insert", "Insert 10k", layout::INSERT_WIDTH, 5, theme)
                            .when(writing, |button| button.opacity(0.5))
                            .on_click(cx.listener(|this, _, window, cx| {
                                if !cx.global::<UiState>().writing {
                                    this.start_insert(window, cx)
                                }
                            })),
                    )
                    .child(div().child(format!("{row_count} rows"))),
            )
            .child(
                row_bar()
                    .child(
                        button("fetch", "Fetch", layout::FETCH_WIDTH, 6, theme).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.start_http_fetch(None, window, cx)
                            }),
                        ),
                    )
                    .child(
                        button(
                            "fetch-many",
                            "Fetch 100",
                            layout::FETCH_MANY_WIDTH,
                            7,
                            theme,
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.start_http_many(window, cx)),
                        ),
                    )
                    .child(div().flex_1().overflow_hidden().child(self.status.clone())),
            )
            .child(
                div()
                    .id("list")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.list_focus)
                    .key_context(LIST_CONTEXT)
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
                    .child(header)
                    .child(
                        div().flex_1().min_h_0().child(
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
                            .track_scroll(self.scroll.clone())
                            .h_full(),
                        ),
                    ),
            )
            .children(context_menu)
    }
}

/// Frameless child window: custom drag bar with minimize and close buttons. The window
/// background is blurred (vibrancy), so the root fill is translucent.
pub struct ChildView {
    index: usize,
    detail: Option<String>,
    focus: FocusHandle,
    shared: Entity<Shared>,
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
        window.focus(&focus);
        Self {
            index,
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

impl Render for ChildView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        let (counter, children) = {
            let shared = self.shared.read(cx);
            (shared.counter, shared.children.len())
        };
        div()
            .id("child-root")
            .track_focus(&self.focus)
            .key_context(CHILD_CONTEXT)
            .on_action(cx.listener(|_, _: &actions::CloseChild, window, _| window.remove_window()))
            .flex()
            .flex_col()
            .size_full()
            .rounded(px(12.0))
            .overflow_hidden()
            .border_1()
            .border_color(theme.border)
            .bg(theme.translucent_background)
            .text_color(theme.text)
            .font_family(fonts.sans)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(32.0))
                    .px(px(8.0))
                    .child(titlebar_drag(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Child {}", self.index + 1)),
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
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .children(self.detail.clone().map(|detail| format!("Row: {detail}")))
                    .child(format!("Open children: {children}"))
                    .child(format!("Shared counter: {counter}"))
                    .child(
                        button("increment", "Increment shared", 150.0, 1, theme).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.shared.update(cx, |shared, cx| {
                                    shared.counter += 1;
                                    cx.notify();
                                });
                            }),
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
            .gap_2()
            .size_full()
            .p_3()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(fonts.sans)
            .children(families.into_iter().map(|family| {
                div()
                    .flex()
                    .flex_col()
                    .children(weights.iter().map(|(label, weight)| {
                        div()
                            .font_family(family.clone())
                            .font_weight(*weight)
                            .text_size(px(15.0))
                            .child(format!("{family} {label}: {SAMPLE}"))
                    }))
            }))
    }
}

/// Opens the main window and wires the lifecycle: closing it closes every other window and
/// quits (child windows are not tied to the parent by GPUI, so this is done by hand).
pub fn open_main_window(
    cx: &mut App,
    shared: Entity<Shared>,
    endpoints: Endpoints,
) -> anyhow::Result<WindowHandle<MainView>> {
    let bounds = Bounds::centered(
        None,
        size(px(layout::WINDOW_WIDTH), px(layout::WINDOW_HEIGHT)),
        cx,
    );
    let view_shared = shared.clone();
    let titlebar = if endpoints.native_titlebar {
        TitlebarOptions {
            title: Some("GPUI Bench".into()),
            ..Default::default()
        }
    } else {
        // Native titlebar hidden, content drawn into it; the traffic lights stay and are
        // moved to the vertical middle of the 40 px bar.
        TitlebarOptions {
            title: Some("GPUI Bench".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.0), px((layout::ROW - 14.0) / 2.0))),
        }
    };
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(titlebar),
            ..Default::default()
        },
        |window, cx| {
            platform::announce_window(window, "main");
            cx.new(|cx| MainView::new(view_shared, endpoints, window, cx))
        },
    )?;
    let main_id = handle.window_id();
    // GPUI 0.2.2 reports no window id to this callback, so compare against the live windows.
    cx.on_window_closed(move |cx| {
        let open: Vec<WindowId> = cx
            .windows()
            .iter()
            .map(|window| window.window_id())
            .collect();
        if !open.contains(&main_id) {
            for window in cx.windows() {
                window
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
            cx.quit();
            return;
        }
        shared.update(cx, |shared, cx| {
            shared.children.retain(|child| open.contains(child));
            if shared.fonts_window.is_some_and(|id| !open.contains(&id)) {
                shared.fonts_window = None;
            }
            if shared.about_window.is_some_and(|id| !open.contains(&id)) {
                shared.about_window = None;
            }
            cx.notify();
        });
    })
    .detach();
    Ok(handle)
}
