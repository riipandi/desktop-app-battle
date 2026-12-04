//! macOS-style vertical scrollbar for the views cpui does not scroll itself (docs/design.md
//! "Scrollbars"): the terminal and the code editor. cpui's own scroll areas, lists and tables
//! draw an overlay thumb (proportional, 24 px minimum, fades after scrolling, draggable); they
//! have no track to click, no "always visible" style and no thumb that widens under the pointer.
//! This bar has all of them:
//!
//! - overlay mode (the default): no track; the thumb shows while the content scrolls, is dragged
//!   or the pointer is over the bar, then fades out;
//! - legacy mode (System Settings > Appearance > "Show scroll bars" is "Always", or a mouse is
//!   connected and the setting is "Automatic"): the track and the thumb stay;
//! - the thumb widens under the pointer; a click on the track pages, Option-click jumps there.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cpui::{Motion, Place, Rect, Theme, Ui};

/// Width of the grab area (and of the legacy track).
pub const BAR: f32 = 14.0;
const THUMB: f32 = 7.0;
const THUMB_HOVER: f32 = 11.0;
const MIN_THUMB: f32 = 24.0;
/// How long the thumb stays after the last scroll, and how long it takes to fade.
const LINGER: Duration = Duration::from_millis(900);
const FADE: f32 = 0.4;

/// Legacy (always visible) scrollers, as System Settings has them; the app refreshes it.
static LEGACY: AtomicBool = AtomicBool::new(false);

pub fn set_legacy(on: bool) {
    LEGACY.store(on, Ordering::Relaxed);
}

#[derive(Default)]
pub struct BarState {
    /// Where in the thumb the pointer took hold (px from its top).
    grab: Option<f32>,
    /// The offset of the previous pass and when it last changed.
    last: f32,
    active_at: Option<Instant>,
}

/// Thumb length and top, in track pixels. `None` when everything fits.
pub fn thumb(track: f32, viewport: f32, extent: f32, offset: f32) -> Option<(f32, f32)> {
    if extent <= viewport + 0.5 || viewport <= 0.0 || track <= 0.0 {
        return None;
    }
    let len = (track * viewport / extent).clamp(MIN_THUMB.min(track), track);
    let top = (track - len) * (offset / (extent - viewport)).clamp(0.0, 1.0);
    Some((len, top))
}

/// The offset a thumb top of `top` stands for.
pub fn offset_for(track: f32, len: f32, viewport: f32, extent: f32, top: f32) -> f32 {
    if track <= len {
        return 0.0;
    }
    (top / (track - len)).clamp(0.0, 1.0) * (extent - viewport)
}

/// Draws the bar at the right edge of `track` (window coordinates) and handles the pointer.
/// `offset`, `extent` and `viewport` are in pixels along the scroll axis. Returns the offset the
/// user dragged or clicked to, if any.
pub fn vertical(
    ui: &mut Ui<'_>,
    key: &str,
    state: &mut BarState,
    track: Rect,
    (offset, extent, viewport): (f32, f32, f32),
    theme: &Theme,
) -> Option<f32> {
    let Some((len, top)) = thumb(track.h, viewport, extent, offset) else {
        state.grab = None;
        return None;
    };
    let legacy = LEGACY.load(Ordering::Relaxed);
    let bar = Rect::new(track.x + track.w - BAR, track.y, BAR, track.h);
    let (pointer, pressed, down) = {
        let input = ui.input();
        (input.pointer, input.pressed, input.down)
    };
    let inside = |rect: Rect| pointer.is_some_and(|(x, y)| rect.contains(x, y));
    let thumb_rect = Rect::new(bar.x, track.y + top, BAR, len);
    let hovered = inside(bar);
    let mut moved = None;
    if pressed && inside(thumb_rect) {
        state.grab = pointer.map(|(_, y)| y - (track.y + top));
    } else if pressed && hovered {
        // The track: a page toward the pointer, or the spot itself with Option held.
        if let Some((_, y)) = pointer {
            let target = if crate::platform::option_key_down() {
                offset_for(track.h, len, viewport, extent, y - track.y - len / 2.0)
            } else if y < thumb_rect.y {
                (offset - viewport * 0.9).max(0.0)
            } else {
                (offset + viewport * 0.9).min(extent - viewport)
            };
            moved = Some(target);
        }
    } else if down && let (Some(grab), Some((_, y))) = (state.grab, pointer) {
        moved = Some(offset_for(
            track.h,
            len,
            viewport,
            extent,
            y - grab - track.y,
        ));
    }
    if !down {
        state.grab = None;
    }
    let dragging = state.grab.is_some();
    let now = Instant::now();
    if (state.last - offset).abs() > 0.5 || moved.is_some() {
        state.last = offset;
        state.active_at = Some(now);
    }
    let lingering = state
        .active_at
        .is_some_and(|at| now.duration_since(at) < LINGER);
    let shown = legacy || hovered || dragging || lingering;
    let alpha = if legacy {
        1.0
    } else {
        ui.animate_with(
            ("scrollbar", key),
            f32::from(u8::from(shown)),
            Motion::new(FADE),
        )
    };
    if lingering || (alpha > 0.0 && alpha < 1.0) {
        ui.request_repaint();
    }
    if alpha <= 0.0 {
        return moved;
    }
    if legacy {
        ui.overlay(Place::At(bar.x, bar.y))
            .w(BAR)
            .h(bar.h)
            .bg(theme.surface.alpha(0.85))
            .border(1, theme.border.alpha(0.6))
            .children(|_| {});
    }
    let thickness = if hovered || dragging || legacy {
        THUMB_HOVER
    } else {
        THUMB
    };
    let strength = if dragging || hovered { 0.7 } else { 0.5 };
    ui.overlay(Place::At(bar.x + BAR - thickness - 1.5, track.y + top))
        .w(thickness)
        .h(len)
        .bg(theme.muted_foreground.alpha(strength * alpha))
        .rounded(thickness / 2.0)
        .children(|_| {});
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_is_proportional_with_a_minimum_and_none_when_everything_fits() {
        assert_eq!(thumb(400.0, 400.0, 400.0, 0.0), None);
        let (len, top) = thumb(400.0, 400.0, 800.0, 0.0).unwrap();
        assert_eq!((len, top), (200.0, 0.0));
        let (_, top) = thumb(400.0, 400.0, 800.0, 400.0).unwrap();
        assert_eq!(top, 200.0, "at the end the thumb touches the bottom");
        // A very long document: the thumb stops shrinking at 24 px.
        let (len, _) = thumb(400.0, 400.0, 4_000_000.0, 0.0).unwrap();
        assert_eq!(len, MIN_THUMB);
        // A track shorter than the minimum: the thumb is the track.
        assert_eq!(thumb(10.0, 10.0, 100.0, 0.0).unwrap().0, 10.0);
    }

    #[test]
    fn a_thumb_position_maps_back_to_an_offset() {
        let (track, viewport, extent) = (400.0, 400.0, 1_200.0);
        let (len, _) = thumb(track, viewport, extent, 0.0).unwrap();
        for offset in [0.0, 100.0, 400.0, 800.0] {
            let (_, top) = thumb(track, viewport, extent, offset).unwrap();
            let back = offset_for(track, len, viewport, extent, top);
            assert!((back - offset).abs() < 0.01, "{offset} -> {back}");
        }
        assert_eq!(offset_for(track, len, viewport, extent, -50.0), 0.0);
        assert_eq!(offset_for(track, len, viewport, extent, 1e6), 800.0);
    }
}
