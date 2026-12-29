//! Micro-animations (docs/design.md "Motion"): durations and easing come from the theme's
//! `motion` tokens. GPUI Fast has `Animation` and `AnimationExt::with_animation` (a progress
//! value from 0 to 1 with an easing function, restarted when the element is created again), but
//! no transform on elements other than `svg` (scale, rotate), no state-change transitions
//! (hover, focus), and its `App::reduce_motion` flag does not follow the system setting, so only
//! fades and slides that start when an element appears are built here; the rest is recorded in
//! docs/research/gpui.md.

use std::time::Duration;

use gpui::{Animation, Rgba};

use crate::theme::Theme;

/// `cubic-bezier(0.2, 0, 0, 1)`: fast at the start, slow at the end. `t` and the result are in
/// 0 to 1.
pub fn ease(t: f32) -> f32 {
    const P1: (f32, f32) = (0.2, 0.0);
    const P2: (f32, f32) = (0.0, 1.0);
    let t = t.clamp(0.0, 1.0);
    let at = |u: f32, a: f32, b: f32| {
        let v = 1.0 - u;
        3.0 * v * v * u * a + 3.0 * v * u * u * b + u * u * u
    };
    // Solve x(u) = t by bisection, then return y(u).
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if at(mid, P1.0, P2.0) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    at((low + high) / 2.0, P1.1, P2.1)
}

/// How long an element's animation lasts. Reduce Motion drops the movement (callers skip it) and
/// keeps a fade of `fast_ms`.
#[derive(Clone, Copy)]
pub struct Motion {
    pub duration: Duration,
    /// Reduce Motion is on: fade only, no movement or scaling.
    pub reduced: bool,
}

impl Motion {
    pub fn fast(theme: &Theme) -> Self {
        Self::new(theme.motion_fast_ms, false)
    }

    pub fn normal(theme: &Theme) -> Self {
        Self::new(theme.motion_normal_ms, crate::platform::reduce_motion())
    }

    fn new(ms: f32, reduced: bool) -> Self {
        Self {
            duration: Duration::from_millis(ms.max(0.0) as u64),
            reduced,
        }
    }

    /// With Reduce Motion the fade is as short as the fast token.
    pub fn for_theme(self, theme: &Theme) -> Duration {
        if self.reduced {
            Duration::from_millis(theme.motion_fast_ms.max(0.0) as u64)
        } else {
            self.duration
        }
    }

    pub fn animation(self, theme: &Theme) -> Animation {
        Animation::new(self.for_theme(theme)).with_easing(ease)
    }
}

/// `from` blended towards `to` by `t`.
pub fn mix(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: lerp(from.r, to.r),
        g: lerp(from.g, to.g),
        b: lerp(from.b, to.b),
        a: lerp(from.a, to.a),
    }
}

/// A translucent `over` color drawn on the opaque `base`.
pub fn over(base: Rgba, over: Rgba) -> Rgba {
    mix(base, Rgba { a: 1.0, ..over }, over.a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_easing_runs_from_zero_to_one_and_starts_fast() {
        assert!(ease(0.0).abs() < 1e-3);
        assert!((ease(1.0) - 1.0).abs() < 1e-3);
        assert!(ease(0.25) > 0.25, "fast start");
        let mut last = 0.0;
        for step in 1..=20 {
            let value = ease(step as f32 / 20.0);
            assert!(value >= last, "monotonic at {step}");
            last = value;
        }
    }

    #[test]
    fn colors_blend_and_translucent_colors_land_on_their_base() {
        let white = Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let black = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        assert_eq!(mix(white, black, 0.5).r, 0.5);
        let half_black = Rgba { a: 0.5, ..black };
        assert_eq!(over(white, half_black).r, 0.5);
        assert_eq!(over(white, Rgba { a: 0.0, ..black }).r, 1.0);
    }

    #[test]
    fn reduce_motion_uses_the_fast_fade() {
        let theme = Theme::from_dark(false);
        let normal = Motion {
            duration: Duration::from_millis(200),
            reduced: false,
        };
        let reduced = Motion {
            reduced: true,
            ..normal
        };
        assert_eq!(normal.for_theme(&theme), Duration::from_millis(200));
        assert_eq!(
            reduced.for_theme(&theme),
            Duration::from_millis(theme.motion_fast_ms as u64)
        );
        assert!(theme.motion_fast_ms > 0.0 && theme.motion_normal_ms > theme.motion_fast_ms);
    }
}
