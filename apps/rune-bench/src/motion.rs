//! The `motion` tokens of the theme files (docs/design.md "Motion"): durations, the easing curve,
//! the press scale and the tooltip delay. `ease` is the same cubic Bezier Rune's own tweens use
//! (`Easing::cubic`), evaluated by the app for animations it draws itself (bars, the focus ring).

use rune::{Curve, Easing};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub fast_ms: f32,
    pub normal_ms: f32,
    pub slow_ms: f32,
    /// `cubic-bezier(x1, y1, x2, y2)`.
    pub easing: [f32; 4],
    pub press_scale: f32,
    pub tooltip_delay_ms: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            fast_ms: 120.0,
            normal_ms: 200.0,
            slow_ms: 300.0,
            easing: [0.2, 0.0, 0.0, 1.0],
            press_scale: 0.97,
            tooltip_delay_ms: 500.0,
        }
    }
}

/// `cubic-bezier(0.2, 0, 0, 1)` or any four numbers in that form.
pub fn parse_bezier(text: &str) -> Option<[f32; 4]> {
    let inner = text
        .trim()
        .strip_prefix("cubic-bezier(")?
        .strip_suffix(')')?;
    let mut numbers = inner.split(',').map(|n| n.trim().parse::<f32>());
    let v = [
        numbers.next()?.ok()?,
        numbers.next()?.ok()?,
        numbers.next()?.ok()?,
        numbers.next()?.ok()?,
    ];
    numbers.next().is_none().then_some(v)
}

impl Motion {
    /// Eased progress for linear progress `t` in 0..=1.
    pub fn ease(&self, t: f32) -> f32 {
        let [x1, y1, x2, y2] = self.easing;
        let t = t.clamp(0.0, 1.0);
        let bez = |a: f32, b: f32, u: f32| {
            3.0 * a * (1.0 - u).powi(2) * u + 3.0 * b * (1.0 - u) * u * u + u.powi(3)
        };
        // Solve x(u) = t by bisection (x is monotonic for the allowed control points).
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            if bez(x1, x2, mid) < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        bez(y1, y2, 0.5 * (lo + hi))
    }

    /// The `fast_ms`, `normal_ms` and `slow_ms` tweens on the token's easing.
    pub fn fast(&self) -> Curve {
        self.curve(self.fast_ms)
    }

    pub fn normal(&self) -> Curve {
        self.curve(self.normal_ms)
    }

    pub fn slow(&self) -> Curve {
        self.curve(self.slow_ms)
    }

    /// A Rune tween of `ms` on this easing, for `Tx::motion_curve`.
    pub fn curve(&self, ms: f32) -> Curve {
        let [a, b, c, d] = self.easing;
        Curve::tween(ms / 1000.0, Easing::cubic(a, b, c, d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_string_parses_and_bad_ones_do_not() {
        assert_eq!(
            parse_bezier("cubic-bezier(0.2, 0, 0, 1)"),
            Some([0.2, 0.0, 0.0, 1.0])
        );
        assert_eq!(parse_bezier("ease"), None);
        assert_eq!(parse_bezier("cubic-bezier(1, 2, 3)"), None);
    }

    #[test]
    fn easing_starts_at_zero_ends_at_one_and_rises() {
        let m = Motion::default();
        assert!(m.ease(0.0).abs() < 1e-3);
        assert!((m.ease(1.0) - 1.0).abs() < 1e-3);
        assert!(m.ease(0.25) > 0.25, "ease-out: ahead of linear early on");
        assert!(m.ease(0.3) < m.ease(0.6));
    }
}
