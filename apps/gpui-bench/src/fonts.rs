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
