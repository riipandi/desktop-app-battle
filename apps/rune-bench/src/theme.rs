//! Design tokens (docs/design.md) from `assets/themes/{light,dark,high-contrast}.json`, embedded at
//! build time, or from a `--theme-file` that is reloaded when it changes. Tokens are plain data
//! behind an `Arc`, so a view reads whatever the state holds right now. `accent: "system"` follows
//! the macOS accent (`Cx::accent`); any other value is a fixed color.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use crate::motion::{self, Motion};
use rune::{Color, ColorScheme, TextStyle};
use rune_kit::{Kit, ScrollBarStyle};
use serde::Deserialize;

const LIGHT: &str = include_str!("../../../assets/themes/light.json");
const DARK: &str = include_str!("../../../assets/themes/dark.json");
pub const HIGH_CONTRAST: &str = include_str!("../../../assets/themes/high-contrast.json");

#[derive(Deserialize)]
struct Raw {
    colors: HashMap<String, String>,
    font_size: HashMap<String, f32>,
    spacing: HashMap<String, f32>,
    radius: HashMap<String, f32>,
    titlebar_height: f32,
    row_height: f32,
    #[serde(default)]
    motion: Option<RawMotion>,
}

#[derive(Deserialize)]
struct RawMotion {
    fast_ms: f32,
    normal_ms: f32,
    slow_ms: f32,
    easing: String,
    press_scale: f32,
    tooltip_delay_ms: f32,
}

/// One theme's tokens, colors parsed to Rune's linear `Color`. Every token is loaded; views use
/// the ones they need.
#[allow(dead_code)]
#[derive(Debug)]
pub struct Tokens {
    /// Dark appearance: the background is dark (picks the native chrome and Rune-kit's palette).
    pub dark: bool,
    pub background: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub border: Color,
    pub text: Color,
    pub text_muted: Color,
    /// `None` is `"system"`: the macOS accent color, read in a view with `Cx::accent`.
    pub accent: Option<Color>,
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
    pub motion: Motion,
}

pub type Theme = Arc<Tokens>;

impl Tokens {
    /// The accent a view paints with: the theme's own, else the system accent.
    pub fn accent_or(&self, system: Color) -> Color {
        self.accent.unwrap_or(system)
    }
}

/// Parses a theme document. A file the user edits may be half written or wrong, so this reports
/// the problem instead of panicking.
pub fn parse(json: &str) -> Result<Tokens, String> {
    let raw: Raw = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let color = |k: &str| -> Result<Color, String> {
        let value = raw.colors.get(k).ok_or(format!("missing color {k}"))?;
        rune::color::hex(value).ok_or(format!("bad color {k}: {value}"))
    };
    let num = |m: &HashMap<String, f32>, group: &str, k: &str| {
        m.get(k).copied().ok_or(format!("missing {group}.{k}"))
    };
    let background = color("background")?;
    let accent = match raw.colors.get("accent").map(String::as_str) {
        None | Some("system") => None,
        Some(_) => Some(color("accent")?),
    };
    Ok(Tokens {
        dark: luma(background) < 0.2,
        background,
        surface: color("surface")?,
        surface_alt: color("surface_alt")?,
        border: color("border")?,
        text: color("text")?,
        text_muted: color("text_muted")?,
        accent,
        accent_fallback: color("accent_fallback")?,
        selection: color("selection")?,
        danger: color("danger")?,
        success: color("success")?,
        warning: color("warning")?,
        font_sm: num(&raw.font_size, "font_size", "sm")?,
        font_md: num(&raw.font_size, "font_size", "md")?,
        font_lg: num(&raw.font_size, "font_size", "lg")?,
        font_xl: num(&raw.font_size, "font_size", "xl")?,
        space_xs: num(&raw.spacing, "spacing", "xs")?,
        space_sm: num(&raw.spacing, "spacing", "sm")?,
        space_md: num(&raw.spacing, "spacing", "md")?,
        space_lg: num(&raw.spacing, "spacing", "lg")?,
        radius_sm: num(&raw.radius, "radius", "sm")?,
        radius_md: num(&raw.radius, "radius", "md")?,
        radius_lg: num(&raw.radius, "radius", "lg")?,
        titlebar_height: raw.titlebar_height,
        row_height: raw.row_height,
        motion: match raw.motion {
            // A theme file without `motion` keeps the spec's values.
            None => Motion::default(),
            Some(m) => Motion {
                fast_ms: m.fast_ms,
                normal_ms: m.normal_ms,
                slow_ms: m.slow_ms,
                easing: motion::parse_bezier(&m.easing)
                    .ok_or(format!("bad motion.easing: {}", m.easing))?,
                press_scale: m.press_scale,
                tooltip_delay_ms: m.tooltip_delay_ms,
            },
        },
    })
}

/// Relative luminance of the (linear) color, 0 to 1.
fn luma(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// The View > Theme choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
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

    pub fn title(self) -> &'static str {
        match self {
            ThemeChoice::System => "System",
            ThemeChoice::Light => "Light",
            ThemeChoice::Dark => "Dark",
            ThemeChoice::HighContrast => "High Contrast",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            ThemeChoice::System => "theme-system",
            ThemeChoice::Light => "theme-light",
            ThemeChoice::Dark => "theme-dark",
            ThemeChoice::HighContrast => "theme-high-contrast",
        }
    }

    /// The native window chrome (title bars, menus) follows light or dark; High Contrast is dark.
    pub fn scheme(self) -> ColorScheme {
        match self {
            ThemeChoice::System => ColorScheme::System,
            ThemeChoice::Light => ColorScheme::Light,
            ThemeChoice::Dark | ThemeChoice::HighContrast => ColorScheme::Dark,
        }
    }
}

/// The embedded tokens: light, dark, high contrast.
pub fn builtin(choice: ThemeChoice, system_dark: bool) -> Theme {
    static THEMES: OnceLock<[Theme; 3]> = OnceLock::new();
    let themes = THEMES.get_or_init(|| {
        [LIGHT, DARK, HIGH_CONTRAST].map(|json| Arc::new(parse(json).expect("embedded theme")))
    });
    let index = match choice {
        ThemeChoice::Light => 0,
        ThemeChoice::Dark => 1,
        ThemeChoice::HighContrast => 2,
        ThemeChoice::System => usize::from(system_dark),
    };
    themes[index].clone()
}

/// The scroll bar of every scrollable area (docs/design.md "Scrollbars"): Rune-kit's bar, which
/// follows the system "Show scroll bars" setting (overlay that fades after scrolling, always
/// visible under Always or with a mouse), pages on a track click, jumps on Option-click, drags by
/// the thumb and widens under the pointer. The theme picks the colors (`text_muted` at 50%, 80%
/// under the pointer) and the thumb is never shorter than 24 px.
pub fn scrollbar(t: &Tokens, kit: &Kit) -> ScrollBarStyle {
    ScrollBarStyle::from_kit(kit)
        .thumb(t.text_muted.alpha(0.5))
        .thumb_hover(t.text_muted.alpha(0.8))
        .min_thumb(24.0)
}

#[cfg(test)]
impl ThemeChoice {
    /// The embedded tokens of an explicit choice (System follows the light tokens in tests).
    pub fn tokens(self) -> Theme {
        builtin(self, false)
    }
}

/// Rune-kit's palette for the widgets that read a `Kit` (the sidebar, the data grid): the
/// neutral kit with the theme's colors and type scale put in, so they follow the tokens.
pub fn kit(t: &Tokens, accent: Color) -> Kit {
    let mut k = Kit::neutral(t.dark);
    let hover = t.text.alpha(0.07);
    let c = &mut k.c;
    c.page = t.background;
    c.bg_base = t.surface;
    c.bg_deep = t.background;
    c.layer_01 = t.background;
    c.layer_02 = t.surface;
    c.layer_03 = t.surface_alt;
    c.layer_04 = t.border;
    c.bg_accent = accent;
    c.text_base = t.text;
    c.text_muted = t.text_muted;
    c.text_faint = t.text_muted;
    c.text_accent = accent;
    c.icon_base = t.text;
    c.icon_muted = t.text_muted;
    c.icon_faint = t.text_muted;
    c.icon_accent = accent;
    c.border_muted = t.border;
    c.border_base = t.border;
    c.border_strong = t.border;
    c.border_focus = accent;
    c.hover = hover;
    // The selected sidebar row paints with `pressed`.
    c.pressed = t.selection;
    c.danger.fg = t.danger;
    c.danger.icon = t.danger;
    c.warning.icon = t.warning;
    c.success.icon = t.success;
    k.ty.ui = TextStyle::new(t.font_md, 400.0).lh(20.0);
    k.radius.md = t.radius_md;
    // Rune-kit's own controls (the switch, the data grid, overlays) move on the theme's tokens.
    let m = &t.motion;
    k.motion = rune_kit::Motion {
        control: rune::Spring::new(m.fast_ms / 1000.0, 0.0),
        overlay: rune::Spring::new(m.fast_ms / 1000.0, 0.0),
        disclosure: rune::Spring::new(m.normal_ms / 1000.0, 0.0),
        hover: Some((m.fast().into(), m.fast().into())),
        press: Some((m.fast().into(), m.fast().into())),
    };
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_themes_parse_with_the_spec_metrics() {
        for choice in ThemeChoice::ALL {
            for system_dark in [false, true] {
                let t = builtin(choice, system_dark);
                assert_eq!(
                    (t.font_md, t.row_height, t.titlebar_height),
                    (14.0, 28.0, 40.0)
                );
                assert_eq!(t.background.a, 1.0);
                assert_eq!(
                    t.motion,
                    Motion::default(),
                    "the files carry the spec's tokens"
                );
            }
        }
    }

    #[test]
    fn dark_follows_the_background_and_the_choice() {
        assert!(!builtin(ThemeChoice::Light, true).dark);
        assert!(builtin(ThemeChoice::Dark, false).dark);
        assert!(builtin(ThemeChoice::HighContrast, false).dark);
        assert!(builtin(ThemeChoice::System, true).dark);
        assert!(!builtin(ThemeChoice::System, false).dark);
    }

    #[test]
    fn accent_is_system_unless_the_file_sets_one() {
        assert!(builtin(ThemeChoice::Light, false).accent.is_none());
        let hc = builtin(ThemeChoice::HighContrast, false);
        assert_eq!(hc.accent, rune::color::hex("#FFD60A"));
        assert_eq!(hc.accent_or(Color::BLACK), hc.accent.expect("fixed accent"));
    }

    #[test]
    fn a_bad_file_is_an_error_not_a_panic() {
        assert!(parse("{ not json").is_err());
        assert!(parse(&HIGH_CONTRAST.replace("#FFFFFF", "nope")).is_err());
        let missing = HIGH_CONTRAST.replace("\"row_height\": 28", "\"rows\": 28");
        assert!(parse(&missing).is_err());
    }
}
