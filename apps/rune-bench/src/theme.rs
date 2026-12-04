//! Design tokens from `assets/themes/{light,dark}.json` (docs/design.md), embedded at build time.
//! `accent: "system"` resolves to the macOS accent through `Cx::accent` where a view has one;
//! `accent_fallback` is used elsewhere.

use std::collections::HashMap;
use std::sync::OnceLock;

use rune::Color;
use serde::Deserialize;

const LIGHT: &str = include_str!("../../../assets/themes/light.json");
const DARK: &str = include_str!("../../../assets/themes/dark.json");

#[derive(Deserialize)]
struct Raw {
    colors: HashMap<String, String>,
    font_size: HashMap<String, f32>,
    spacing: HashMap<String, f32>,
    radius: HashMap<String, f32>,
    titlebar_height: f32,
    row_height: f32,
}

/// One theme's tokens, colors parsed to Rune's linear `Color`. Every token is loaded; views use
/// the ones they need.
#[allow(dead_code)]
pub struct Tokens {
    pub background: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub border: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent_fallback: Color,
    pub selection: Color,
    pub danger: Color,
    pub success: Color,
    pub warning: Color,
    pub font_sm: f32,
    pub font_md: f32,
    pub font_lg: f32,
    pub font_xl: f32,
    pub space_xs: f32,
    pub space_sm: f32,
    pub space_md: f32,
    pub space_lg: f32,
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub titlebar_height: f32,
    pub row_height: f32,
}

fn parse(json: &str) -> Tokens {
    let raw: Raw = serde_json::from_str(json).expect("theme json");
    let color = |k: &str| {
        raw.colors
            .get(k)
            .and_then(|v| rune::color::hex(v))
            .unwrap_or_else(|| panic!("theme color {k}"))
    };
    let num = |m: &HashMap<String, f32>, k: &str| *m.get(k).unwrap_or_else(|| panic!("theme {k}"));
    Tokens {
        background: color("background"),
        surface: color("surface"),
        surface_alt: color("surface_alt"),
        border: color("border"),
        text: color("text"),
        text_muted: color("text_muted"),
        accent_fallback: color("accent_fallback"),
        selection: color("selection"),
        danger: color("danger"),
        success: color("success"),
        warning: color("warning"),
        font_sm: num(&raw.font_size, "sm"),
        font_md: num(&raw.font_size, "md"),
        font_lg: num(&raw.font_size, "lg"),
        font_xl: num(&raw.font_size, "xl"),
        space_xs: num(&raw.spacing, "xs"),
        space_sm: num(&raw.spacing, "sm"),
        space_md: num(&raw.spacing, "md"),
        space_lg: num(&raw.spacing, "lg"),
        radius_sm: num(&raw.radius, "sm"),
        radius_md: num(&raw.radius, "md"),
        radius_lg: num(&raw.radius, "lg"),
        titlebar_height: raw.titlebar_height,
        row_height: raw.row_height,
    }
}

pub fn tokens(dark: bool) -> &'static Tokens {
    static THEMES: OnceLock<[Tokens; 2]> = OnceLock::new();
    let themes = THEMES.get_or_init(|| [parse(LIGHT), parse(DARK)]);
    &themes[usize::from(dark)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_themes_parse_with_the_spec_metrics() {
        for dark in [false, true] {
            let t = tokens(dark);
            assert_eq!(
                (t.font_md, t.row_height, t.titlebar_height),
                (14.0, 28.0, 40.0)
            );
            assert_eq!(t.background.a, 1.0);
        }
    }
}
