//! macOS-style scrollbars (docs/design.md "Scrollbars"). GPUI 0.2.2 draws none: it only exposes
//! the numbers (`ScrollHandle::offset`/`max_offset`, `ListState::*_for_scrollbar`), so the bar is
//! a `canvas` that reads them and handles the mouse itself.
//!
//! Overlay mode (the default): the thumb shows while the content scrolls or the pointer is over
//! the bar, then fades out; there is no track. Legacy mode (System Settings > Appearance > "Show
//! scroll bars" is "Always", or a mouse is connected and the setting is "Automatic"): the bar
//! and its track stay visible. The thumb length follows the visible fraction (24 px minimum),
//! the thumb can be dragged, a click on the track pages (Option-click jumps to the spot), and
//! the thumb widens under the pointer.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, DispatchPhase, Hitbox, HitboxBehavior, ListState, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle, Size, UniformListScrollHandle,
    canvas, fill, point, prelude::*, px, size,
};

use crate::theme::Theme;

/// Width of the grab area (and the legacy track).
pub const BAR: f32 = 14.0;
const THUMB: f32 = 7.0;
const THUMB_HOVER: f32 = 11.0;
const MIN_THUMB: f32 = 24.0;
/// How long the thumb stays after the last scroll, and how long it takes to fade.
const LINGER: Duration = Duration::from_millis(900);
const FADE: Duration = Duration::from_millis(400);

/// What a scrollbar needs from a scrollable thing. Offsets follow GPUI: zero at the start and
/// negative while scrolled.
pub trait ScrollSource {
    fn viewport(&self) -> Size<Pixels>;
    /// How far the content can move (`content - viewport`, never negative).
    fn max_offset(&self) -> Size<Pixels>;
    fn offset(&self) -> Point<Pixels>;
    fn set_offset(&self, offset: Point<Pixels>);
    /// The thumb is grabbed (`true`) or released.
    fn drag(&self, _grabbed: bool) {}
}

impl ScrollSource for ScrollHandle {
    fn viewport(&self) -> Size<Pixels> {
        self.bounds().size
    }
    fn max_offset(&self) -> Size<Pixels> {
        let offset = ScrollHandle::max_offset(self);
        size(offset.x, offset.y)
    }
    fn offset(&self) -> Point<Pixels> {
        ScrollHandle::offset(self)
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        ScrollHandle::set_offset(self, offset)
    }
}

impl ScrollSource for UniformListScrollHandle {
    fn viewport(&self) -> Size<Pixels> {
        self.0.borrow().base_handle.bounds().size
    }
    fn max_offset(&self) -> Size<Pixels> {
        let offset = self.0.borrow().base_handle.max_offset();
        size(offset.x, offset.y)
    }
    fn offset(&self) -> Point<Pixels> {
        self.0.borrow().base_handle.offset()
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        self.0.borrow().base_handle.set_offset(offset)
    }
}

impl ScrollSource for ListState {
    fn viewport(&self) -> Size<Pixels> {
        self.viewport_bounds().size
    }
    fn max_offset(&self) -> Size<Pixels> {
        let offset = self.max_offset_for_scrollbar();
        size(offset.x, offset.y)
    }
    fn offset(&self) -> Point<Pixels> {
        self.scroll_px_offset_for_scrollbar()
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        self.set_offset_from_scrollbar(offset)
    }
    fn drag(&self, grabbed: bool) {
        if grabbed {
            self.scrollbar_drag_started();
        } else {
            self.scrollbar_drag_ended();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Axis {
    Vertical,
    Horizontal,
}

#[derive(Default)]
struct Inner {
    /// Scrolled distance at the last paint.
    last_scrolled: f32,
    last_activity: Option<Instant>,
    /// Pointer offset inside the thumb while it is dragged.
    grab: Option<f32>,
    hovered: bool,
}

/// State of one bar (keep it in the view next to the scroll handle).
#[derive(Clone, Default)]
pub struct ScrollbarState(Rc<RefCell<Inner>>);

impl ScrollbarState {
    /// Marks the content as just scrolled (shows the thumb).
    pub fn touch(&self) {
        self.0.borrow_mut().last_activity = Some(Instant::now());
    }

    #[cfg(test)]
    pub fn dragging(&self) -> bool {
        self.0.borrow().grab.is_some()
    }
}

/// Thumb length and position along a track of `track` px for content that shows `viewport` px of
/// `viewport + max` and is scrolled by `scrolled` px. `None` when everything fits.
pub fn thumb(track: f32, viewport: f32, max: f32, scrolled: f32) -> Option<(f32, f32)> {
    if max <= 0.5 || track <= 0.0 || viewport <= 0.0 {
        return None;
    }
    let length = (track * viewport / (viewport + max)).clamp(MIN_THUMB.min(track), track);
    let position = (track - length) * (scrolled / max).clamp(0.0, 1.0);
    Some((length, position))
}

/// The scrolled distance that puts the thumb's start at `position` (the inverse of `thumb`).
pub fn scrolled_for(track: f32, length: f32, max: f32, position: f32) -> f32 {
    let room = (track - length).max(f32::EPSILON);
    (position / room).clamp(0.0, 1.0) * max
}

/// Opacity of the overlay thumb `idle` after the last activity (1 while active, then a fade).
pub fn overlay_alpha(idle: Option<Duration>) -> f32 {
    match idle {
        None => 0.0,
        Some(idle) if idle < LINGER => 1.0,
        Some(idle) if idle < LINGER + FADE => {
            1.0 - (idle - LINGER).as_secs_f32() / FADE.as_secs_f32()
        }
        Some(_) => 0.0,
    }
}

fn along(axis: Axis, value: Point<Pixels>) -> f32 {
    f32::from(match axis {
        Axis::Vertical => value.y,
        Axis::Horizontal => value.x,
    })
}

fn along_size(axis: Axis, value: Size<Pixels>) -> f32 {
    f32::from(match axis {
        Axis::Vertical => value.height,
        Axis::Horizontal => value.width,
    })
}

/// A scrollbar for `source`, to be placed in a `relative()` container over the scrolled area.
/// The element positions itself on the right edge (vertical) or the bottom edge (horizontal);
/// `start` and `end` leave room before and after it (a sticky header above a vertical bar, the
/// other bar's width at the end when both are shown).
pub fn scrollbar(
    axis: Axis,
    source: impl ScrollSource + Clone + 'static,
    state: &ScrollbarState,
    theme: Theme,
    start: f32,
    end: f32,
) -> impl IntoElement {
    let state = state.clone();
    let bar = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            paint(axis, &source, &state, theme, bounds, &hitbox, window)
        },
    );
    match axis {
        Axis::Vertical => bar
            .absolute()
            .top(px(start))
            .right_0()
            .bottom(px(end))
            .w(px(BAR)),
        Axis::Horizontal => bar
            .absolute()
            .left(px(start))
            .bottom_0()
            .right(px(end))
            .h(px(BAR)),
    }
}

fn paint(
    axis: Axis,
    source: &(impl ScrollSource + Clone + 'static),
    state: &ScrollbarState,
    theme: Theme,
    bounds: Bounds<Pixels>,
    hitbox: &Hitbox,
    window: &mut gpui::Window,
) {
    let viewport = along_size(axis, source.viewport());
    let max = along_size(axis, source.max_offset());
    let track = along_size(axis, bounds.size);
    let scrolled = (-along(axis, source.offset())).clamp(0.0, max.max(0.0));
    let Some((length, position)) = thumb(track, viewport, max, scrolled) else {
        let mut inner = state.0.borrow_mut();
        inner.grab = None;
        inner.hovered = false;
        return;
    };
    let always = crate::platform::scrollers_always_visible();
    let now = Instant::now();
    {
        let mut inner = state.0.borrow_mut();
        if (inner.last_scrolled - scrolled).abs() > 0.01 {
            inner.last_scrolled = scrolled;
            inner.last_activity = Some(now);
        }
        inner.hovered = hitbox.is_hovered(window);
    }
    let (grabbed, hovered, idle) = {
        let inner = state.0.borrow();
        (
            inner.grab.is_some(),
            inner.hovered,
            inner.last_activity.map(|at| now.duration_since(at)),
        )
    };
    let alpha = if always || grabbed || hovered {
        1.0
    } else {
        overlay_alpha(idle)
    };
    if !always && !grabbed && !hovered && idle.is_some_and(|idle| idle < LINGER + FADE) {
        // Keep drawing until the thumb has faded out; an idle bar costs no frames.
        window.request_animation_frame();
    }
    let rect = |start: f32, len: f32, thickness: f32| {
        let (x, y, w, h) = match axis {
            Axis::Vertical => (
                f32::from(bounds.right()) - thickness - 2.0,
                f32::from(bounds.top()) + start,
                thickness,
                len,
            ),
            Axis::Horizontal => (
                f32::from(bounds.left()) + start,
                f32::from(bounds.bottom()) - thickness - 2.0,
                len,
                thickness,
            ),
        };
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    };
    if always {
        window.paint_quad(fill(bounds, theme.surface_alt));
    }
    if alpha > 0.0 {
        let thickness = if hovered || grabbed {
            THUMB_HOVER
        } else {
            THUMB
        };
        let mut color = theme.text_muted;
        color.a *= if grabbed { 0.8 } else { 0.5 } * alpha;
        window.paint_quad(
            fill(rect(position, length, thickness), color).corner_radii(px(thickness / 2.0)),
        );
    }

    let origin = move |p: Point<Pixels>| along(axis, p) - along(axis, bounds.origin);
    let source_down = source.clone();
    let state_down = state.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !bounds.contains(&event.position)
        {
            return;
        }
        cx.stop_propagation();
        let pointer = origin(event.position);
        if pointer >= position && pointer <= position + length {
            state_down.0.borrow_mut().grab = Some(pointer - position);
            source_down.drag(true);
        } else {
            let target = if event.modifiers.alt {
                // Option-click: the thumb's middle goes to the spot.
                scrolled_for(track, length, max, pointer - length / 2.0)
            } else if pointer < position {
                (scrolled - viewport).max(0.0)
            } else {
                (scrolled + viewport).min(max)
            };
            set_scrolled(axis, &source_down, target);
        }
        state_down.touch();
        window.refresh();
    });
    let source_move = source.clone();
    let state_move = state.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, _, window, _| {
        let Some(grab) = state_move.0.borrow().grab else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let target = origin(event.position) - grab;
        set_scrolled(axis, &source_move, scrolled_for(track, length, max, target));
        state_move.touch();
        window.refresh();
    });
    let source_up = source.clone();
    let state_up = state.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, _, window, _| {
        if event.button == MouseButton::Left && state_up.0.borrow_mut().grab.take().is_some() {
            source_up.drag(false);
            window.refresh();
        }
    });
    // Hover changes redraw the bar (the thumb widens, the overlay shows).
    let state_hover = state.clone();
    let hitbox = hitbox.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, _, window, _| {
        let over = bounds.contains(&event.position) && hitbox.is_hovered(window);
        let mut inner = state_hover.0.borrow_mut();
        if inner.hovered != over {
            inner.hovered = over;
            drop(inner);
            window.refresh();
        }
    });
}

fn set_scrolled(axis: Axis, source: &impl ScrollSource, scrolled: f32) {
    let current = source.offset();
    source.set_offset(match axis {
        Axis::Vertical => point(current.x, px(-scrolled)),
        Axis::Horizontal => point(px(-scrolled), current.y),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_is_proportional_with_a_minimum_and_none_when_everything_fits() {
        assert_eq!(thumb(400.0, 400.0, 0.0, 0.0), None);
        // Half of the content is visible: half of the track, at the start and the end.
        assert_eq!(thumb(400.0, 400.0, 400.0, 0.0), Some((200.0, 0.0)));
        assert_eq!(thumb(400.0, 400.0, 400.0, 400.0), Some((200.0, 200.0)));
        assert_eq!(thumb(400.0, 400.0, 400.0, 200.0), Some((200.0, 100.0)));
        // 10,000 rows: the thumb stops shrinking at 24 px.
        let (length, _) = thumb(600.0, 600.0, 280_000.0, 0.0).expect("thumb");
        assert_eq!(length, MIN_THUMB);
        // A track shorter than the minimum is filled.
        assert_eq!(thumb(10.0, 10.0, 100.0, 0.0).map(|t| t.0), Some(10.0));
    }

    #[test]
    fn dragging_maps_the_thumb_position_back_to_the_scroll_distance() {
        let (track, viewport, max) = (500.0, 400.0, 1_600.0);
        let (length, _) = thumb(track, viewport, max, 0.0).expect("thumb");
        for scrolled in [0.0, 400.0, 1_234.0, 1_600.0] {
            let (_, position) = thumb(track, viewport, max, scrolled).expect("thumb");
            let back = scrolled_for(track, length, max, position);
            assert!((back - scrolled).abs() < 0.01, "{scrolled} -> {back}");
        }
        // Past either end clamps.
        assert_eq!(scrolled_for(track, length, max, -50.0), 0.0);
        assert_eq!(scrolled_for(track, length, max, 10_000.0), max);
    }

    #[test]
    fn the_overlay_thumb_lingers_then_fades() {
        assert_eq!(overlay_alpha(None), 0.0);
        assert_eq!(overlay_alpha(Some(Duration::from_millis(100))), 1.0);
        let mid = overlay_alpha(Some(LINGER + FADE / 2));
        assert!((mid - 0.5).abs() < 0.01);
        assert_eq!(overlay_alpha(Some(LINGER + FADE)), 0.0);
    }

    /// A 200 px high box with 1,000 px of content and a bar on its right edge.
    struct Probe {
        scroll: ScrollHandle,
        bar: ScrollbarState,
    }

    impl gpui::Render for Probe {
        fn render(
            &mut self,
            _window: &mut gpui::Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            use gpui::{InteractiveElement as _, StatefulInteractiveElement as _, div};
            div().size(px(300.0)).child(
                div()
                    .relative()
                    .w(px(300.0))
                    .h(px(200.0))
                    .child(
                        div()
                            .id("probe")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(div().h(px(1000.0)).w_full()),
                    )
                    .child(scrollbar(
                        Axis::Vertical,
                        self.scroll.clone(),
                        &self.bar,
                        Theme::from_dark(false),
                        0.0,
                        0.0,
                    )),
            )
        }
    }

    #[gpui::test]
    fn dragging_the_thumb_and_clicking_the_track_scroll_the_content(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        let window =
            crate::tests::open_window_in(cx, gpui::WindowOptions::default(), move |_, cx| {
                cx.new(|_| Probe {
                    scroll: ScrollHandle::new(),
                    bar: ScrollbarState::default(),
                })
            });
        let visual = gpui::VisualTestContext::from_window(window.into(), cx).into_mut();
        visual.run_until_parked();
        visual.update(|window, cx| window.draw(cx).clear(cx));
        let scroll = window
            .read_with(visual, |probe, _| probe.scroll.clone())
            .expect("read");
        assert_eq!(f32::from(scroll.max_offset().y), 800.0);
        // The bar is the right 14 px of the 200 px box; the thumb is 40 px long
        // (200 * 200 / 1000), at the top.
        let x = px(300.0 - 5.0);
        visual.simulate_mouse_down(point(x, px(10.0)), MouseButton::Left, Modifiers::none());
        assert!(
            window
                .read_with(visual, |probe, _| probe.bar.dragging())
                .expect("read")
        );
        // 80 px down moves the thumb by half of its room (160 px): half of 800 px of content.
        visual.simulate_mouse_move(point(x, px(90.0)), MouseButton::Left, Modifiers::none());
        visual.simulate_mouse_up(point(x, px(90.0)), MouseButton::Left, Modifiers::none());
        let scrolled = -f32::from(scroll.offset().y);
        assert!((scrolled - 400.0).abs() < 1.0, "scrolled {scrolled}");
        assert!(
            !window
                .read_with(visual, |probe, _| probe.bar.dragging())
                .expect("read")
        );
        // A click on the track below the thumb pages down by one viewport (200 px).
        visual.simulate_click(point(x, px(190.0)), Modifiers::none());
        let scrolled = -f32::from(scroll.offset().y);
        assert!((scrolled - 600.0).abs() < 1.0, "scrolled {scrolled}");
    }
}
