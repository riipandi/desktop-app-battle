//! Embedded fonts (Allo for UI text, Obel Mono for monospace) and the font family names
//! the views use. `--no-embedded-fonts` selects system fonts only.

use std::borrow::Cow;

use gpui::{App, Global, SharedString};

const ALLO_STATIC: [&[u8]; 3] = [
    include_bytes!("../../../assets/fonts/allo/Allo-Regular.otf"),
    include_bytes!("../../../assets/fonts/allo/Allo-Medium.otf"),
    include_bytes!("../../../assets/fonts/allo/Allo-Bold.otf"),
];
const OBEL_MONO: [&[u8]; 3] = [
    include_bytes!("../../../assets/fonts/obel-mono/ObelMono-Regular.ttf"),
    include_bytes!("../../../assets/fonts/obel-mono/ObelMono-Medium.ttf"),
    include_bytes!("../../../assets/fonts/obel-mono/ObelMono-Bold.ttf"),
];

/// One line in six scripts (docs/test-app.md, phase 2 item 5): Latin, Japanese and Chinese, Arabic
/// (right to left, inside the line), Devanagari, Thai, and an emoji ZWJ sequence (a family).
/// The same string is in every bench app.
pub const MIXED_SCRIPTS: &str = "Hello \u{65e5}\u{672c}\u{8a9e} \u{4e2d}\u{6587} \
\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} \
\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947} \u{e2a}\u{e27}\u{e31}\u{e2a}\u{e14}\u{e35} \
\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";

/// Font families used by the UI, stored as a global.
#[derive(Clone)]
pub struct Fonts {
    pub sans: SharedString,
    pub mono: SharedString,
}

impl Global for Fonts {}

impl Fonts {
    pub fn system() -> Self {
        Self {
            sans: ".SystemUIFont".into(),
            mono: "Menlo".into(),
        }
    }

    pub fn embedded() -> Self {
        Self {
            sans: "Allo".into(),
            mono: "Obel Mono".into(),
        }
    }
}

/// Registers the embedded fonts with the text system. The static CFF `.otf` files of Allo
/// load fine in GPUI 0.2.2 on macOS (CoreText), so `AlloVariable.ttf` is not embedded.
pub fn load_embedded(cx: &App) -> anyhow::Result<()> {
    let text_system = cx.text_system();
    text_system.add_fonts(OBEL_MONO.iter().map(|data| Cow::Borrowed(*data)).collect())?;
    text_system.add_fonts(
        ALLO_STATIC
            .iter()
            .map(|data| Cow::Borrowed(*data))
            .collect(),
    )
}
