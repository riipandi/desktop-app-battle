//! The collapsible sidebar (docs/design.md "Layout"): a toggle button in the titlebar, View >
//! Hide Sidebar / Show Sidebar (Ctrl+Cmd+S), and a divider that collapses it when dragged below
//! 120 px. Rune-kit has a `SplitView` with exactly this behavior, but it brings its own 48 px
//! title band and a rounded card around the main pane, which does not fit the 40 px titlebar of
//! the spec, so the pane is hand-built from Rune's layout: the width is `w(...)`, Rune animates
//! the layout change on the curve the handler names (`Tx::motion_curve`), and a clipped wrapper
//! with a fixed-width inner column makes the rows slide instead of squash.

use rune::{Color, Cursor, Curve, Drag, El, Phase, Tx, col, el};

use crate::app::State;
use crate::theme::Tokens;

pub const DEFAULT_WIDTH: f32 = 200.0;
/// Below this width a drag collapses the pane; open it is never narrower.
pub const MIN_WIDTH: f32 = 120.0;
pub const MAX_WIDTH: f32 = 360.0;
/// The animation of a toggle (docs/design.md "Motion": `normal_ms`), easing `cubic-bezier(0.2, 0,
/// 0, 1)`.
pub const ANIMATION_MS: u64 = 200;

/// Whether the pane is open and how wide it is when open (the width is kept while collapsed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub open: bool,
    pub width: f32,
}

impl Pane {
    pub fn new(open: bool) -> Pane {
        Pane {
            open,
            width: DEFAULT_WIDTH,
        }
    }

    /// The width the layout gets: the open width, or 0.
    pub fn shown(&self) -> f32 {
        if self.open { self.width } else { 0.0 }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// The divider dragged to `width` points: below [`MIN_WIDTH`] the pane collapses (keeping its
    /// width for the next open), otherwise it opens at that width, at most [`MAX_WIDTH`].
    pub fn drag_to(&mut self, width: f32) {
        if width < MIN_WIDTH {
            self.open = false;
        } else {
            self.open = true;
            self.width = width.min(MAX_WIDTH);
        }
    }

    /// The label of the toggle button, the tooltip and the View menu item.
    pub fn toggle_label(&self) -> &'static str {
        if self.open {
            "Hide Sidebar"
        } else {
            "Show Sidebar"
        }
    }
}

/// The curve of a toggle: 200 ms, `cubic-bezier(0.2, 0, 0, 1)`.
fn curve() -> Curve {
    crate::motion::Motion::default().normal()
}

impl State {
    /// The button, View menu item and Ctrl+Cmd+S: slide the sidebar shut or open (no animation
    /// under Reduce Motion).
    pub fn toggle_sidebar(&mut self, tx: &mut Tx) {
        self.sidebar.toggle();
        if self.reduced_motion.get() {
            tx.instant();
        } else {
            tx.motion_curve(curve());
        }
    }

    /// The divider's drag: the width follows the pointer (no animation), and a drag below
    /// [`MIN_WIDTH`] collapses the pane.
    pub fn drag_sidebar(&mut self, d: &mut Drag, tx: &mut Tx) {
        match d.phase {
            Phase::Down => d.data = self.sidebar.width,
            Phase::Move | Phase::Up if !d.cancelled() => {
                self.sidebar.drag_to(d.data + d.dx);
                tx.instant();
            }
            _ => {}
        }
    }
}

/// The titlebar button: a small window glyph with the left pane filled, labeled and with a tooltip
/// that says what a press does.
pub fn toggle_button(s: &State, t: &Tokens, accent: Color) -> El {
    let label = s.sidebar.toggle_label();
    let ink = t.text_muted;
    // 16 x 12 outline with a 5 px bar down its left side.
    let glyph = el().size(16.0, 12.0).radius(3.0).border(1.5, ink).child(
        el().pin(Some(0.0), Some(0.0), None, Some(0.0))
            .w(5.0)
            .fill(ink),
    );
    el().key("sidebar-toggle")
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(28.0, 28.0)
        .radius(t.radius_md)
        .center()
        .hover_fill(t.surface_alt)
        .hover_motion(t.motion.fast(), t.motion.fast())
        .press_scale(t.motion.press_scale)
        .press_motion(t.motion.fast(), t.motion.fast())
        // The tooltip waits `tooltip_delay_ms`, then fades in on the overlay spring (`fast_ms`).
        .help_delay(f64::from(t.motion.tooltip_delay_ms) / 1000.0)
        .focus_ring(2.0, 1.0, accent)
        .child(glyph)
        .on_press(|s: &mut State, tx: &mut rune::Tx| s.toggle_sidebar(tx))
}

/// The pane: a clipped wrapper whose width animates, around a fixed-width column.
pub fn pane(s: &State, t: &Tokens, content: El) -> El {
    let shown = s.sidebar.shown();
    col()
        .key("sidebar-pane")
        .w(shown)
        .h_full()
        .shrink()
        .clip_rounded(0.0)
        .fill(t.surface)
        .on_layout(|_: &mut State, [_, _, w, _]| crate::bench_editor::view_sidebar_width(w))
        .child(col().w(s.sidebar.width).h_full().shrink().child(content))
}

/// The 1 px divider with a 9 px grip over it.
pub fn divider(s: &State, t: &Tokens) -> El {
    let line = el()
        .w(if s.sidebar.open { 1.0 } else { 0.0 })
        .h_full()
        .fill(t.border);
    let grip = el()
        .key("sidebar-grip")
        .role("separator")
        .label("Resize Sidebar")
        .pin(Some(-4.0), Some(0.0), None, Some(0.0))
        .w(9.0)
        .cursor(Cursor::ResizeColumn)
        .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| s.drag_sidebar(d, tx));
    // Collapsed, the grip stays at the window's edge so the pane can be dragged open again.
    col()
        .w(if s.sidebar.open { 1.0 } else { 0.0 })
        .h_full()
        .child(line)
        .child(grip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_flips_and_keeps_the_width() {
        let mut p = Pane::new(true);
        assert_eq!((p.shown(), p.toggle_label()), (200.0, "Hide Sidebar"));
        p.toggle();
        assert_eq!((p.shown(), p.toggle_label()), (0.0, "Show Sidebar"));
        p.toggle();
        assert_eq!(p.shown(), 200.0);
    }

    #[test]
    fn dragging_below_the_minimum_collapses_and_above_it_resizes() {
        let mut p = Pane::new(true);
        p.drag_to(300.0);
        assert_eq!((p.open, p.width), (true, 300.0));
        p.drag_to(119.0);
        assert!(!p.open, "below 120 px collapses");
        assert_eq!(p.width, 300.0, "the width is kept for the next open");
        p.drag_to(120.0);
        assert_eq!((p.open, p.width), (true, 120.0));
        p.drag_to(900.0);
        assert_eq!(p.width, MAX_WIDTH);
    }
}
