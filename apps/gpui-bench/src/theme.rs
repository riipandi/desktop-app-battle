//! Design tokens. The colors, sizes, spacing and radii come from the shared theme files
//! (`assets/themes/light.json` and `dark.json`, embedded at build time), so all three bench
//! apps draw from the same numbers (docs/design.md).

use std::sync::OnceLock;

use gpui::{App, Rgba, WindowAppearance, rgba};
use serde_json::Value;

use crate::actions::UiState;

const LIGHT_JSON: &str = include_str!("../../../assets/themes/light.json");
const DARK_JSON: &str = include_str!("../../../assets/themes/dark.json");

/// Colors and metrics of the UI. Chosen on every render from the effective appearance, so a
/// change of the system light/dark setting is picked up live (`observe_window_appearance`
/// notifies the views).
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub background: Rgba,
    pub surface: Rgba,
    pub surface_alt: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub selection: Rgba,
    pub danger: Rgba,
    /// Background of the frameless child windows (the vibrancy shows through).
    pub translucent_background: Rgba,
    pub font_sm: f32,
    pub font_md: f32,
    pub font_lg: f32,
    pub spacing_xs: f32,
    pub spacing_sm: f32,
    pub spacing_md: f32,
    pub spacing_lg: f32,
    pub radius_md: f32,
    pub radius_window: f32,
}

fn hex(text: &str) -> Rgba {
    let digits = text.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or(0);
    match digits.len() {
        8 => rgba(value),
        _ => rgba(value << 8 | 0xff),
    }
}

fn load(json: &str) -> Theme {
    let tokens: Value = serde_json::from_str(json).expect("embedded theme is valid JSON");
    let color = |name: &str| hex(tokens["colors"][name].as_str().unwrap_or("#FF00FF"));
    let number = |group: &str, name: &str| tokens[group][name].as_f64().unwrap_or(0.0) as f32;
    // `accent: "system"` means the macOS accent color; reading it is part of the theme work
    // of phase 2, so the fallback color is used for now.
    let accent = color("accent_fallback");
    let background = color("background");
    Theme {
        background,
        surface: color("surface"),
        surface_alt: color("surface_alt"),
        border: color("border"),
        text: color("text"),
        text_muted: color("text_muted"),
        accent,
        accent_hover: Rgba {
            r: accent.r + (1.0 - accent.r) * 0.2,
            g: accent.g + (1.0 - accent.g) * 0.2,
            b: accent.b + (1.0 - accent.b) * 0.2,
            a: 1.0,
        },
        selection: color("selection"),
        danger: color("danger"),
        translucent_background: Rgba {
            a: 0.6,
            ..background
        },
        font_sm: number("font_size", "sm"),
        font_md: number("font_size", "md"),
        font_lg: number("font_size", "lg"),
        spacing_xs: number("spacing", "xs"),
        spacing_sm: number("spacing", "sm"),
        spacing_md: number("spacing", "md"),
        spacing_lg: number("spacing", "lg"),
        radius_md: number("radius", "md"),
        radius_window: number("radius", "window"),
    }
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
        static LIGHT: OnceLock<Theme> = OnceLock::new();
        static DARK: OnceLock<Theme> = OnceLock::new();
        if dark {
            *DARK.get_or_init(|| load(DARK_JSON))
        } else {
            *LIGHT.get_or_init(|| load(LIGHT_JSON))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_load_from_the_shared_theme_files() {
        let light = Theme::from_dark(false);
        let dark = Theme::from_dark(true);
        assert_eq!(
            (light.font_md, light.spacing_lg, light.radius_md),
            (14.0, 16.0, 8.0)
        );
        assert_eq!(light.background, hex("#FFFFFF"));
        assert_eq!(dark.background, hex("#111216"));
        assert!(light.selection.a < 0.5, "selection is translucent");
    }
}
