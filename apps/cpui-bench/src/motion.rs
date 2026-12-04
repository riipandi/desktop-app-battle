//! Micro-animations (docs/design.md "Motion"): the tokens of the shared themes, the easing curve,
//! and the fade used by the animations that cpui's widgets do not do themselves.
//!
//! cpui animates its own widgets (button hover, checkbox, switch, tabs, table rows, sidebar
//! selection, focus ring, toast) with one number, `Theme::motion` in seconds; the tokens set it
//! (`fast_ms`) and Reduce Motion sets it to 0. What is drawn here: the child window fade and
//! slide, the banner slide, the rows fading in, the progress easing and the loading button.

use std::time::Instant;

use serde_json::Value;

/// `motion` of a token file, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    pub fast: f32,
    pub normal: f32,
    pub slow: f32,
    pub press_scale: f32,
    pub tooltip_delay: f32,
}

impl Default for Tokens {
    fn default() -> Tokens {
        Tokens {
            fast: 0.12,
            normal: 0.2,
            slow: 0.3,
            press_scale: 0.97,
            tooltip_delay: 0.5,
        }
    }
}

impl Tokens {
    /// The `motion` object of `json`; missing values keep the defaults.
    pub fn from_json(json: &str) -> Tokens {
        let defaults = Tokens::default();
        let Ok(tokens) = serde_json::from_str::<Value>(json) else {
            return defaults;
        };
        let motion = &tokens["motion"];
        let ms = |name: &str, fallback: f32| {
            motion[name]
                .as_f64()
                .map_or(fallback, |value| value as f32 / 1000.0)
        };
        Tokens {
            fast: ms("fast_ms", defaults.fast),
            normal: ms("normal_ms", defaults.normal),
            slow: ms("slow_ms", defaults.slow),
            press_scale: motion["press_scale"]
                .as_f64()
                .map_or(defaults.press_scale, |value| value as f32),
            tooltip_delay: ms("tooltip_delay_ms", defaults.tooltip_delay),
        }
    }
}

/// The tokens' easing for cpui's `animate_with`.
pub const TOKEN_CURVE: cpui::Easing = cpui::Easing::CubicBezier(0.2, 0.0, 0.0, 1.0);

/// `cubic-bezier(0.2, 0, 0, 1)`: the progress `y` of a transition that is `x` (0 to 1) of the way
/// through its time.
pub fn ease(x: f32) -> f32 {
    const P1: (f32, f32) = (0.2, 0.0);
    const P2: (f32, f32) = (0.0, 1.0);
    let x = x.clamp(0.0, 1.0);
    let coord = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    // Solve x(t) = x by bisection: the curve is monotonic in x.
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if coord(mid, P1.0, P2.0) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    coord((low + high) / 2.0, P1.1, P2.1)
}

/// How far (0 to 1, eased) an animation of `seconds` that began at `started` has come. A zero
/// duration, or Reduce Motion, is done at once.
pub fn progress(started: Instant, seconds: f32, reduce: bool) -> f32 {
    if reduce || seconds <= 0.0 {
        return 1.0;
    }
    ease(started.elapsed().as_secs_f32() / seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tokens_come_from_the_theme_file() {
        let tokens = Tokens::from_json(crate::theme::LIGHT);
        assert_eq!(tokens.fast, 0.12);
        assert_eq!(tokens.normal, 0.2);
        assert_eq!(tokens.slow, 0.3);
        assert_eq!(tokens.press_scale, 0.97);
        assert_eq!(tokens.tooltip_delay, 0.5);
        assert_eq!(Tokens::from_json("nope"), Tokens::default());
        let custom = Tokens::from_json(r#"{"motion":{"fast_ms":60}}"#);
        assert_eq!((custom.fast, custom.normal), (0.06, 0.2));
    }

    #[test]
    fn the_curve_is_monotonic_starts_at_zero_and_ends_at_one() {
        assert!(ease(0.0).abs() < 1e-3 && (ease(1.0) - 1.0).abs() < 1e-3);
        let mut last = 0.0;
        for step in 1..=20 {
            let y = ease(step as f32 / 20.0);
            assert!(y >= last, "{y} < {last}");
            last = y;
        }
        // Ease out: most of the distance is covered in the first half.
        assert!(ease(0.5) > 0.8);
    }

    #[test]
    fn reduce_motion_finishes_at_once() {
        let now = Instant::now();
        assert_eq!(progress(now, 0.2, true), 1.0);
        assert_eq!(progress(now, 0.0, false), 1.0);
        assert!(progress(now, 10.0, false) < 0.1);
    }
}
