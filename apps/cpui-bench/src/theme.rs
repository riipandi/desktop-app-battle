//! The shared design tokens (`assets/themes/*.json`) applied to cpui's `Theme`: colors, type
//! scale, radii and row height. The built-in themes are embedded at build time; `--theme-file`
//! loads a token file at run time and reloads it when it changes. `"accent": "system"` takes the
//! macOS accent color.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use cpui::{Appearance, Color, Theme, Waker};
use serde_json::Value;

pub const LIGHT: &str = include_str!("../../../assets/themes/light.json");
pub const DARK: &str = include_str!("../../../assets/themes/dark.json");
pub const HIGH_CONTRAST: &str = include_str!("../../../assets/themes/high-contrast.json");

/// The View > Theme radio items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::System => "System",
            ThemeChoice::Light => "Light",
            ThemeChoice::Dark => "Dark",
            ThemeChoice::HighContrast => "High Contrast",
        }
    }

    /// The theme on screen: System shows High Contrast while "Increase contrast" is on.
    pub fn shown(self, increase_contrast: bool) -> ThemeChoice {
        if increase_contrast && self == ThemeChoice::System {
            ThemeChoice::HighContrast
        } else {
            self
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            ThemeChoice::System => "theme_system",
            ThemeChoice::Light => "theme_light",
            ThemeChoice::Dark => "theme_dark",
            ThemeChoice::HighContrast => "theme_contrast",
        }
    }

    pub fn from_id(id: &str) -> Option<ThemeChoice> {
        ThemeChoice::ALL
            .into_iter()
            .find(|choice| choice.id() == id)
    }
}

/// What to hand to cpui: the two themes and which one is in effect.
#[derive(Debug, Clone)]
pub struct Palette {
    pub light: Theme,
    pub dark: Theme,
    pub appearance: Appearance,
}

impl Palette {
    /// The background of the theme that will be drawn, given the system appearance `system_dark`.
    pub fn background(&self, system_dark: bool) -> Color {
        match self.appearance {
            Appearance::Light => self.light.background,
            Appearance::Dark => self.dark.background,
            _ if system_dark => self.dark.background,
            _ => self.light.background,
        }
    }
}

/// The palette for a menu choice, or for a token file (`custom`, which wins over the choice).
pub fn palette(choice: ThemeChoice, custom: Option<&str>, accent: Option<Color>) -> Palette {
    let single = |json: &str| {
        let probe = from_tokens(json, Theme::light(), accent);
        let base = if probe.is_dark() {
            Theme::dark()
        } else {
            Theme::light()
        };
        let theme = from_tokens(json, base, accent);
        let appearance = if theme.is_dark() {
            Appearance::Dark
        } else {
            Appearance::Light
        };
        Palette {
            light: theme,
            dark: theme,
            appearance,
        }
    };
    if let Some(json) = custom {
        return single(json);
    }
    let (light, dark) = themes(accent);
    match choice {
        ThemeChoice::HighContrast => single(HIGH_CONTRAST),
        ThemeChoice::System => Palette {
            light,
            dark,
            appearance: Appearance::System,
        },
        ThemeChoice::Light => Palette {
            light,
            dark,
            appearance: Appearance::Light,
        },
        ThemeChoice::Dark => Palette {
            light,
            dark,
            appearance: Appearance::Dark,
        },
    }
}

/// Watches one token file and sends a unit on every change, waking the app.
pub struct FileWatch {
    _watcher: notify::RecommendedWatcher,
    pub changes: Receiver<()>,
    pub path: PathBuf,
}

impl FileWatch {
    /// Watches the directory (an editor's save may replace the file) and reports events for it.
    pub fn start(path: &Path, waker: Waker) -> notify::Result<FileWatch> {
        use notify::Watcher;
        let (tx, changes) = channel();
        let name = path.file_name().map(std::ffi::OsStr::to_owned);
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Ok(event) = event
                    && !event.kind.is_access()
                    && event.paths.iter().any(|p| p.file_name() == name.as_deref())
                {
                    let _ = tx.send(());
                    waker.wake();
                }
            })?;
        let dir = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        watcher.watch(dir, notify::RecursiveMode::NonRecursive)?;
        Ok(FileWatch {
            _watcher: watcher,
            changes,
            path: path.to_path_buf(),
        })
    }
}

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
pub fn from_tokens(json: &str, base: Theme, system_accent: Option<Color>) -> Theme {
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
    let fallback = color(&colors["accent_fallback"]).unwrap_or(base.accent);
    let follows_system = colors["accent"].as_str() == Some("system");
    let accent = match (follows_system, system_accent) {
        (true, Some(system)) => system,
        (true, None) => fallback,
        (false, _) => color(&colors["accent"]).unwrap_or(fallback),
    };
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
        selection: match (follows_system, system_accent) {
            (true, Some(system)) => system.alpha(0.2),
            _ => pick("selection", base.selection),
        },
        font_size: size("md", base.font_size),
        font_size_sm: size("sm", base.font_size_sm),
        font_size_heading: size("lg", base.font_size_heading),
        font_size_title: size("xl", base.font_size_title),
        radius_sm: radius("sm", base.radius_sm),
        radius: radius("md", base.radius),
        radius_lg: radius("lg", base.radius_lg),
        // cpui animates its widgets over one duration: the `fast` motion token.
        motion: tokens["motion"]["fast_ms"]
            .as_f64()
            .map_or(base.motion, |ms| ms as f32 / 1000.0),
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
pub fn themes(accent: Option<Color>) -> (Theme, Theme) {
    (
        from_tokens(LIGHT, Theme::light(), accent),
        from_tokens(DARK, Theme::dark(), accent),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_reach_the_theme() {
        let (light, dark) = themes(None);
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
        assert_eq!(
            from_tokens("not json", base, None).background,
            base.background
        );
    }

    #[test]
    fn the_system_accent_replaces_the_fallback_only_when_the_token_says_system() {
        let green = Color::hex(0x00AA00);
        let (light, _) = themes(Some(green));
        assert_eq!(light.accent, green);
        assert!((light.selection.a - 0.2).abs() < 0.01);
        // High contrast sets its own accent.
        let hc = from_tokens(HIGH_CONTRAST, Theme::dark(), Some(green));
        assert_eq!(hc.accent, Color::hex(0xFFD60A));
    }

    #[test]
    fn palettes_follow_the_choice_and_a_token_file_wins() {
        let system = palette(ThemeChoice::System, None, None);
        assert_eq!(system.appearance, Appearance::System);
        let hc = palette(ThemeChoice::HighContrast, None, None);
        assert_eq!(hc.appearance, Appearance::Dark);
        assert_eq!(hc.dark.background, Color::hex(0x000000));
        assert_eq!(ThemeChoice::System.shown(true), ThemeChoice::HighContrast);
        assert_eq!(ThemeChoice::System.shown(false), ThemeChoice::System);
        assert_eq!(ThemeChoice::Light.shown(true), ThemeChoice::Light);
        let file = palette(ThemeChoice::Dark, Some(LIGHT), None);
        assert_eq!(file.appearance, Appearance::Light);
        assert_eq!(file.background(true), Color::hex(0xFFFFFF));
        assert_eq!(
            ThemeChoice::from_id("theme_contrast"),
            Some(ThemeChoice::HighContrast)
        );
    }

    #[test]
    fn a_token_file_change_is_reported() {
        let dir = std::env::temp_dir().join(format!("cpui-theme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.json");
        std::fs::write(&path, LIGHT).unwrap();
        let watch = FileWatch::start(&path, Waker::new(|| {})).unwrap();
        std::fs::write(&path, DARK).unwrap();
        assert!(
            watch
                .changes
                .recv_timeout(std::time::Duration::from_secs(5))
                .is_ok()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
