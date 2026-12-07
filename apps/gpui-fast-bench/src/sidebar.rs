//! The collapsible routing sidebar (docs/design.md "Layout"): a toggle button in the titlebar,
//! View > Hide Sidebar / Show Sidebar (Ctrl+Cmd+S), a divider that resizes it and collapses it
//! below 120 px, a 200 ms width animation (instant with Reduce Motion), `--sidebar=collapsed`.
//! The open or closed state is `UiState::sidebar_collapsed`, so it survives route changes and
//! child windows and the menu label can follow it.

use std::time::Instant;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, FontWeight, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, Render, SharedString, Window, accesskit::Role, div, prelude::*,
    px,
};

use crate::actions::{self, UiState};
use crate::router::Route;
use crate::theme::Theme;
use crate::ui::MainView;

/// Width of an open sidebar until the user drags the divider.
pub const DEFAULT_WIDTH: f32 = 200.0;
/// Dragging the divider below this width collapses the sidebar.
pub const MIN_WIDTH: f32 = 120.0;
pub const MAX_WIDTH: f32 = 320.0;
pub const ANIMATION_MS: f64 = 200.0;
/// Width of the grab area on the sidebar's right edge.
const HANDLE: f32 = 6.0;

#[derive(Clone, Copy)]
struct Animation {
    from: f32,
    to: f32,
    started: Instant,
    duration_ms: f64,
}

pub struct Sidebar {
    /// Width when open (the user can change it between `MIN_WIDTH` and `MAX_WIDTH`).
    pub width: f32,
    /// Width on screen now: `width` when open, 0 when collapsed, in between while animating.
    shown: f32,
    animation: Option<Animation>,
    /// `(pointer x, width)` when the divider was pressed.
    drag: Option<(f32, f32)>,
}

impl Sidebar {
    pub fn new(collapsed: bool) -> Self {
        Self {
            width: DEFAULT_WIDTH,
            shown: if collapsed { 0.0 } else { DEFAULT_WIDTH },
            animation: None,
            drag: None,
        }
    }

    pub fn animating(&self) -> bool {
        self.animation.is_some()
    }

    /// The width to draw at `now`; ends a finished animation.
    pub fn current(&mut self, now: Instant) -> f32 {
        if let Some(animation) = self.animation {
            let elapsed = now.duration_since(animation.started).as_secs_f64() * 1000.0;
            let t = (elapsed / animation.duration_ms).clamp(0.0, 1.0) as f32;
            // Ease out (cubic): fast start, soft landing.
            let eased = 1.0 - (1.0 - t).powi(3);
            self.shown = animation.from + (animation.to - animation.from) * eased;
            if t >= 1.0 {
                self.shown = animation.to;
                self.animation = None;
            }
        }
        self.shown
    }

    /// Moves to `target` over `duration_ms` (0 jumps there).
    pub fn go_to(&mut self, target: f32, duration_ms: f64, now: Instant) {
        if duration_ms <= 0.0 {
            self.shown = target;
            self.animation = None;
        } else {
            self.animation = Some(Animation {
                from: self.shown,
                to: target,
                started: now,
                duration_ms,
            });
        }
    }
}

/// A one-line tooltip (GPUI 0.2.2 has no ready tooltip view).
struct TooltipText(SharedString);

impl Render for TooltipText {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        div()
            .px(px(theme.spacing_sm))
            .py(px(theme.spacing_xs))
            .rounded(px(theme.radius_md))
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_color(theme.text)
            .text_size(px(theme.font_sm))
            .shadow_md()
            .child(self.0.clone())
    }
}

fn tooltip(text: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| cx.new(|_| TooltipText(text.into())).into()
}

impl MainView {
    /// Hides or shows the sidebar (button, View menu, Ctrl+Cmd+S).
    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let collapsed = !cx.global::<UiState>().sidebar_collapsed;
        self.set_sidebar_collapsed(collapsed, cx);
    }

    pub(crate) fn set_sidebar_collapsed(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        cx.update_global::<UiState, _>(|state, _| state.sidebar_collapsed = collapsed);
        let duration = if crate::platform::reduce_motion() {
            0.0
        } else {
            ANIMATION_MS
        };
        let target = if collapsed { 0.0 } else { self.sidebar.width };
        self.sidebar.go_to(target, duration, Instant::now());
        actions::apply_menus(cx);
        cx.notify();
    }

    /// The titlebar button: a sidebar glyph drawn with two boxes.
    pub(crate) fn render_sidebar_toggle(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = cx.global::<UiState>().sidebar_collapsed;
        div()
            .id("sidebar-toggle")
            .role(Role::Button)
            .aria_label(if collapsed {
                "Show Sidebar"
            } else {
                "Hide Sidebar"
            })
            .tab_index(0)
            .border_2()
            .border_color(theme.background)
            .focus(move |style| style.border_color(theme.accent))
            .w(px(30.0))
            .h(px(26.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme.radius_md))
            .cursor_pointer()
            .hover(move |style| style.bg(theme.surface_alt))
            .tooltip(tooltip(if collapsed {
                "Show Sidebar"
            } else {
                "Hide Sidebar"
            }))
            .child(
                div()
                    .flex()
                    .w(px(16.0))
                    .h(px(12.0))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(theme.text_muted)
                    .child(
                        div()
                            .w(px(5.0))
                            .h_full()
                            .border_r_1()
                            .border_color(theme.text_muted)
                            .when(!collapsed, |pane| pane.bg(theme.border)),
                    ),
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
            .into_any_element()
    }

    /// The sidebar at its current animated width, or nothing once collapsed.
    pub(crate) fn render_sidebar(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let width = self.sidebar.current(Instant::now());
        if self.sidebar.animating() {
            window.request_animation_frame();
        }
        if width < 0.5 {
            return None;
        }
        let current = self.router.current().section();
        let full = self.sidebar.width;
        Some(
            div()
                .id("sidebar")
                .relative()
                .flex_none()
                .w(px(width))
                .h_full()
                .overflow_hidden()
                .bg(theme.surface)
                .border_r_1()
                .border_color(theme.border)
                .child(
                    // The entries keep their full width while the outer box animates, so they
                    // are clipped instead of reflowing.
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .w(px(full))
                        .h_full()
                        .p(px(theme.spacing_sm))
                        .gap(px(2.0))
                        .children(Route::SIDEBAR.into_iter().enumerate().map(|(ix, route)| {
                            let selected = route == current;
                            div()
                                .id(("nav", ix))
                                .role(Role::Link)
                                .aria_label(route.title())
                                .tab_index(30 + ix as isize)
                                .border_2()
                                .border_color(theme.surface)
                                .focus(move |style| style.border_color(theme.accent))
                                .h(px(30.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .px(px(theme.spacing_sm))
                                .rounded(px(theme.radius_md))
                                .cursor_pointer()
                                .when(selected, |item| {
                                    item.bg(theme.selection).font_weight(FontWeight::MEDIUM)
                                })
                                .when(!selected, |item| {
                                    item.hover(move |style| style.bg(theme.surface_alt))
                                })
                                .child(route.title())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.navigate(route, window, cx);
                                }))
                        })),
                )
                .child(
                    div()
                        .id("sidebar-divider")
                        .absolute()
                        .top_0()
                        .right_0()
                        .h_full()
                        .w(px(HANDLE))
                        .cursor_col_resize()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, _, _| {
                                this.sidebar.drag =
                                    Some((f32::from(event.position.x), this.sidebar.width));
                            }),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Pointer moves while the divider is held: resizes, and collapses below `MIN_WIDTH`.
    pub(crate) fn drag_sidebar(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((start_x, start_width)) = self.sidebar.drag else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.sidebar.drag = None;
            return;
        }
        let wanted = start_width + (f32::from(event.position.x) - start_x);
        if wanted < MIN_WIDTH {
            self.sidebar.drag = None;
            self.sidebar.width = start_width;
            self.set_sidebar_collapsed(true, cx);
        } else {
            self.sidebar.width = wanted.min(MAX_WIDTH);
            self.sidebar.go_to(self.sidebar.width, 0.0, Instant::now());
            cx.notify();
        }
    }

    pub(crate) fn end_sidebar_drag(&mut self) {
        self.sidebar.drag = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_width_eases_from_open_to_closed_in_200_ms() {
        let start = Instant::now();
        let mut sidebar = Sidebar::new(false);
        sidebar.go_to(0.0, ANIMATION_MS, start);
        assert_eq!(sidebar.current(start), 200.0);
        let halfway = sidebar.current(start + Duration::from_millis(100));
        assert!(halfway > 0.0 && halfway < 100.0, "ease out: {halfway}");
        assert!(sidebar.animating());
        assert_eq!(sidebar.current(start + Duration::from_millis(200)), 0.0);
        assert!(!sidebar.animating());
    }

    #[test]
    fn no_animation_with_a_zero_duration() {
        let mut sidebar = Sidebar::new(true);
        assert_eq!(sidebar.current(Instant::now()), 0.0);
        sidebar.go_to(200.0, 0.0, Instant::now());
        assert_eq!(sidebar.current(Instant::now()), 200.0);
        assert!(!sidebar.animating());
    }
}
