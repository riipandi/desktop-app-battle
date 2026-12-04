//! The shared design tokens (`assets/themes/light.json` and `dark.json`) applied to cpui's
//! `Theme`: colors, type scale, radii and row height. Embedded at build time; reading a theme
//! file at run time and the system accent color belong to the phase 2 theme work.

use cpui::{Color, Theme};
use serde_json::Value;

const LIGHT: &str = include_str!("../../../assets/themes/light.json");
const DARK: &str = include_str!("../../../assets/themes/dark.json");

/// `#RRGGBB` or `#RRGGBBAA`.
fn color(value: &Value) -> Option<Color> {
    let text = value.as_str()?.strip_prefix('#')?;
    let number = u32::from_str_radix(text, 16).ok()?;
    match text.len() {
        6 => Some(Color::hex(number)),
        8 => Some(Color::hex(number >> 8).alpha((number & 0xff) as f32 / 255.0)),
        _ => None,
    }
}

/// `base` with the tokens of `json` laid over it. Missing or malformed tokens keep cpui's value.
pub fn from_tokens(json: &str, base: Theme) -> Theme {
    let Ok(tokens) = serde_json::from_str::<Value>(json) else {
        return base;
    };
    let colors = &tokens["colors"];
    let pick = |name: &str, fallback: Color| color(&colors[name]).unwrap_or(fallback);
    let size = |name: &str, fallback: f32| {
        tokens["font_size"][name]
            .as_f64()
            .map_or(fallback, |value| value as f32)
    };
    let radius = |name: &str, fallback: f32| {
        tokens["radius"][name]
            .as_f64()
            .map_or(fallback, |value| value as f32)
    };
    let accent = color(&colors["accent_fallback"]).unwrap_or(base.accent);
    let theme = Theme {
        background: pick("background", base.background),
        surface: pick("surface", base.surface),
        muted: pick("surface_alt", base.muted),
        border: pick("border", base.border),
        foreground: pick("text", base.foreground),
        muted_foreground: pick("text_muted", base.muted_foreground),
        danger: pick("danger", base.danger),
        success: pick("success", base.success),
        warning: pick("warning", base.warning),
        shadow: pick("shadow", base.shadow),
        selection: pick("selection", base.selection),
        font_size: size("md", base.font_size),
        font_size_sm: size("sm", base.font_size_sm),
        font_size_heading: size("lg", base.font_size_heading),
        font_size_title: size("xl", base.font_size_title),
        radius_sm: radius("sm", base.radius_sm),
        radius: radius("md", base.radius),
        radius_lg: radius("lg", base.radius_lg),
        row_height: tokens["row_height"]
            .as_f64()
            .map_or(base.row_height, |value| value as f32),
        ..base
    };
    // The focus ring is the accent color (docs/design.md); cpui draws it 3 px wide (KI-051).
    Theme {
        ring: accent,
        ..theme.with_accent(accent)
    }
}

/// The light and dark themes, from the shared tokens.
pub fn themes() -> (Theme, Theme) {
    (
        from_tokens(LIGHT, Theme::light()),
        from_tokens(DARK, Theme::dark()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_reach_the_theme() {
        let (light, dark) = themes();
        assert!(!light.is_dark() && dark.is_dark());
        assert_eq!(light.background, Color::hex(0xFFFFFF));
        assert_eq!(light.font_size, 14.0);
        assert_eq!(light.font_size_sm, 12.0);
        assert_eq!(light.radius, 8.0);
        assert_eq!(light.row_height, 28.0);
        assert_eq!(light.accent, Color::hex(0x3D6BFF));
        // The selection token carries alpha (#3D6BFF33).
        assert!((light.selection.a - 0.2).abs() < 0.01);
    }

    #[test]
    fn a_bad_token_file_keeps_cpuis_theme() {
        let base = Theme::light();
        assert_eq!(from_tokens("not json", base).background, base.background);
    }
}
