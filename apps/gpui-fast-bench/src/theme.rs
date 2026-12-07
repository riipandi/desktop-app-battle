//! Design tokens. The colors, sizes, spacing and radii come from the shared theme files
//! (`assets/themes/light.json` and `dark.json`, embedded at build time), so all three bench
//! apps draw from the same numbers (docs/design.md).

use std::sync::OnceLock;

use gpui::{App, Rgba, WindowAppearance, rgba};
use serde_json::Value;

use crate::actions::UiState;

const LIGHT_JSON: &str = include_str!("../../../assets/themes/light.json");
const DARK_JSON: &str = include_str!("../../../assets/themes/dark.json");
pub const HIGH_CONTRAST_JSON: &str = include_str!("../../../assets/themes/high-contrast.json");

/// What View > Theme selects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
    HighContrast,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 4] = [
        ThemeChoice::System,
        ThemeChoice::Light,
        ThemeChoice::Dark,
        ThemeChoice::HighContrast,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::System => "System",
            ThemeChoice::Light => "Light",
            ThemeChoice::Dark => "Dark",
            ThemeChoice::HighContrast => "High Contrast",
        }
    }

    /// Value of `--theme=`.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "system" => ThemeChoice::System,
            "light" => ThemeChoice::Light,
            "dark" => ThemeChoice::Dark,
            "high-contrast" => ThemeChoice::HighContrast,
            _ => return None,
        })
    }
}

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
    /// The file says `"accent": "system"`: the macOS accent color replaces `accent`.
    pub accent_is_system: bool,
    pub selection: Rgba,
    pub danger: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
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
    /// `motion` tokens: durations in ms (docs/design.md "Motion").
    pub motion_fast_ms: f32,
    pub motion_normal_ms: f32,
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
    parse(json).expect("embedded theme is valid")
}

fn accent_hover(accent: Rgba) -> Rgba {
    Rgba {
        r: accent.r + (1.0 - accent.r) * 0.2,
        g: accent.g + (1.0 - accent.g) * 0.2,
        b: accent.b + (1.0 - accent.b) * 0.2,
        a: 1.0,
    }
}

/// Design tokens from the JSON of `assets/themes/*.json` (also `--theme-file`).
pub fn parse(json: &str) -> Result<Theme, String> {
    let tokens: Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
    for group in ["colors", "font_size", "spacing", "radius"] {
        if !tokens[group].is_object() {
            return Err(format!("missing \"{group}\""));
        }
    }
    let color = |name: &str| hex(tokens["colors"][name].as_str().unwrap_or("#FF00FF"));
    let number = |group: &str, name: &str| tokens[group][name].as_f64().unwrap_or(0.0) as f32;
    // `accent: "system"` means the macOS accent color (`UiState::accent`); the fallback color
    // is used until it is known and on platforms without one.
    let accent_is_system = tokens["colors"]["accent"].as_str() == Some("system");
    let accent = if accent_is_system {
        color("accent_fallback")
    } else {
        color("accent")
    };
    let background = color("background");
    Ok(Theme {
        background,
        surface: color("surface"),
        surface_alt: color("surface_alt"),
        border: color("border"),
        text: color("text"),
        text_muted: color("text_muted"),
        accent,
        accent_hover: accent_hover(accent),
        accent_is_system,
        selection: color("selection"),
        danger: color("danger"),
        success: color("success"),
        warning: color("warning"),
        translucent_background: Rgba {
            a: 0.995,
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
        // A theme file without a `motion` group keeps the design spec's durations.
        motion_fast_ms: Some(number("motion", "fast_ms"))
            .filter(|ms| *ms > 0.0)
            .unwrap_or(120.0),
        motion_normal_ms: Some(number("motion", "normal_ms"))
            .filter(|ms| *ms > 0.0)
            .unwrap_or(200.0),
    })
}

impl Theme {
    /// Effective theme of the app (every window reads it on every render).
    pub fn current(cx: &App) -> Self {
        Self::resolve(cx.global::<UiState>())
    }

    /// A theme file (`--theme-file`) wins; otherwise the View > Theme choice. "System" follows
    /// the appearance and "Increase contrast" (high contrast tokens). The macOS accent color
    /// replaces the accent of the themes that ask for it.
    pub fn resolve(state: &UiState) -> Self {
        let theme = state.file_theme.unwrap_or_else(|| match state.theme {
            ThemeChoice::HighContrast => Self::high_contrast(),
            ThemeChoice::System if state.increase_contrast => Self::high_contrast(),
            _ => Self::from_dark(state.is_dark()),
        });
        match state.accent {
            Some(accent) if theme.accent_is_system => Self {
                accent,
                accent_hover: accent_hover(accent),
                ..theme
            },
            _ => theme,
        }
    }

    pub fn high_contrast() -> Self {
        static HIGH_CONTRAST: OnceLock<Theme> = OnceLock::new();
        *HIGH_CONTRAST.get_or_init(|| load(HIGH_CONTRAST_JSON))
    }

    /// True when the background is darker than the text.
    pub fn is_dark_theme(&self) -> bool {
        let luma = |c: Rgba| 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
        luma(self.background) < luma(self.text)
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

    #[test]
    fn choices_resolve_to_their_themes_and_the_accent_follows_the_system() {
        let mut state = UiState::default();
        assert_eq!(Theme::resolve(&state).background, hex("#FFFFFF"));
        state.system_dark = true;
        assert_eq!(Theme::resolve(&state).background, hex("#111216"));
        state.theme = ThemeChoice::Light;
        assert_eq!(Theme::resolve(&state).background, hex("#FFFFFF"));
        state.theme = ThemeChoice::HighContrast;
        assert_eq!(Theme::resolve(&state).background, hex("#000000"));
        state.theme = ThemeChoice::System;
        state.increase_contrast = true;
        assert_eq!(Theme::resolve(&state).border, hex("#FFFFFF"));
        // The system accent replaces "system" accents, not a fixed high-contrast one.
        let pink = hex("#FF2D92");
        state.accent = Some(pink);
        assert_eq!(Theme::resolve(&state).accent, hex("#FFD60A"));
        state.increase_contrast = false;
        state.theme = ThemeChoice::Dark;
        assert_eq!(Theme::resolve(&state).accent, pink);
        assert!(Theme::resolve(&state).is_dark_theme());
    }

    #[test]
    fn a_theme_file_overrides_the_choice_and_bad_files_are_rejected() {
        let custom = parse(&LIGHT_JSON.replace("#FFFFFF", "#102030")).expect("valid");
        let state = UiState {
            file_theme: Some(custom),
            theme: ThemeChoice::Dark,
            ..Default::default()
        };
        assert_eq!(Theme::resolve(&state).background, hex("#102030"));
        assert!(parse("{").is_err());
        assert!(parse("{\"colors\": {}}").is_err(), "groups are required");
    }
}
