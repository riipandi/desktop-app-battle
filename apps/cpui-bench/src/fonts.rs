//! Embedded fonts (Allo for sans, Obel Mono for monospace) and the system font stacks.

use cpui::{FontKind, FontSet, FontSpec, FontStack};

static ALLO_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/allo/Allo-Regular.otf");
static ALLO_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/allo/Allo-Medium.otf");
static ALLO_BOLD: &[u8] = include_bytes!("../../../assets/fonts/allo/Allo-Bold.otf");
static OBEL_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/obel-mono/ObelMono-Regular.ttf");
static OBEL_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/obel-mono/ObelMono-Medium.ttf");
static OBEL_BOLD: &[u8] = include_bytes!("../../../assets/fonts/obel-mono/ObelMono-Bold.ttf");

/// `FontKind` of the Helvetica Neue stack (added first, so it is `Custom(0)`).
pub const HELVETICA_NEUE: FontKind = FontKind::Custom(0);
/// `FontKind` of the Menlo stack (`Custom(1)`).
pub const MENLO: FontKind = FontKind::Custom(1);

/// The sample next to each font: Latin, digits, accents, Han, and an emoji.
pub const SAMPLE: &str = "Hamburgefonstiv 0123 \u{e4}\u{f6}\u{fc} \u{6f22}\u{5b57} \u{1f642}";

/// One line in six scripts (docs/test-app.md, phase 2 item 5): Latin, Japanese and Chinese, Arabic
/// (right to left, inside the line), Devanagari, Thai, and an emoji ZWJ sequence (a family).
pub const MIXED_SCRIPTS: &str = "Hello \u{65e5}\u{672c}\u{8a9e} \u{4e2d}\u{6587} \
\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} \
\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947} \u{e2a}\u{e27}\u{e31}\u{e2a}\u{e14}\u{e35} \
\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";

/// Builds the font set shared by all windows. With `embedded` false, the interface and
/// monospaced fonts are the platform defaults.
pub fn font_set(embedded: bool) -> FontSet {
    let mut fonts = FontSet::default();
    if embedded {
        // The first entry is the Regular face; the others are found as its weights.
        fonts.ui = vec![
            FontSpec::Bytes(ALLO_REGULAR),
            FontSpec::Bytes(ALLO_MEDIUM),
            FontSpec::Bytes(ALLO_BOLD),
        ];
        fonts.mono = vec![
            FontSpec::Bytes(OBEL_REGULAR),
            FontSpec::Bytes(OBEL_MEDIUM),
            FontSpec::Bytes(OBEL_BOLD),
        ];
    }
    let helvetica = fonts.add(FontStack::proportional(vec![FontSpec::Name(
        "Helvetica Neue".into(),
    )]));
    let menlo = fonts.add(FontStack::monospaced(vec![FontSpec::Name("Menlo".into())]));
    debug_assert_eq!((helvetica, menlo), (HELVETICA_NEUE, MENLO));
    fonts
}

/// Total size of the embedded font files in bytes.
#[allow(dead_code)]
pub fn embedded_bytes() -> usize {
    [
        ALLO_REGULAR,
        ALLO_MEDIUM,
        ALLO_BOLD,
        OBEL_REGULAR,
        OBEL_MEDIUM,
        OBEL_BOLD,
    ]
    .iter()
    .map(|font| font.len())
    .sum()
}
