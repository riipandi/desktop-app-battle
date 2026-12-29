//! Content of the About window and the standard macOS About panel: name, version, build, the
//! framework and its pinned crates.io version, links, and the credits and licenses text.

use cpui::Bitmap;

pub const APP_NAME: &str = "Battle CPUI";
pub const WINDOW_TITLE: &str = "About Battle CPUI";
pub const COPYRIGHT: &str = "desktop-app-battle";
pub const FRAMEWORK: &str = "CPUI";
pub const DOCS_URL: &str = "https://cpui.io";
pub const PROJECT_URL: &str = "https://github.com/riipandi/desktop-app-battle";

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The git commit the binary was built from and the profile, e.g. `abc123def (release)`.
pub fn build() -> String {
    format!("{} ({})", env!("BENCH_GIT"), env!("BENCH_PROFILE"))
}

/// Pinned `cpui` crates.io version; `tests::about_content_names_the_pinned_framework_and_the_fonts`
/// keeps it honest.
pub const FRAMEWORK_VERSION: &str = "0.4.3";

/// `CPUI 0.4.3`: the framework and the pinned crates.io version, as the title bar shows it.
pub fn framework_label() -> String {
    format!("{FRAMEWORK} {FRAMEWORK_VERSION}")
}

/// What "Copy version info" puts on the clipboard.
pub fn version_text() -> String {
    format!(
        "{APP_NAME} {}\nBuild: {}\nFramework: {FRAMEWORK} {FRAMEWORK_VERSION}\nPlatform: {} {}\n",
        version(),
        build(),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

/// What the app is built with: name and version, and the license each project declares.
pub const CREDITS: &[(&str, &str)] = &[
    ("CPUI 0.4.3", "Apache-2.0"),
    ("rusqlite (bundled SQLite) 0.44.0", "MIT"),
    ("ureq 3.6.1", "MIT or Apache-2.0"),
    ("cargo-packager-updater 0.2.3", "MIT or Apache-2.0"),
    ("tray-icon 0.29.0", "MIT or Apache-2.0"),
    ("global-hotkey 0.11.0", "MIT or Apache-2.0"),
    ("wry 0.58.2", "MIT or Apache-2.0"),
    ("rio-vt 0.6.0", "MIT"),
    ("objc2 0.6.5", "MIT"),
    ("png 0.18.1", "MIT or Apache-2.0"),
    ("csv 1.4.0", "MIT or Unlicense"),
    ("notify 9.0.1", "CC0-1.0"),
    ("syntect 5.3.0", "MIT"),
    ("serde and serde_json 1.0", "MIT or Apache-2.0"),
    ("Allo (UI font) 1.2.3", "SIL OFL 1.1"),
    ("Obel Mono (monospace font) 1.004", "SIL OFL 1.1"),
];

/// The license texts of the two embedded fonts.
pub const FONT_LICENSES: [(&str, &str); 2] = [
    ("Allo", include_str!("../../../assets/fonts/allo/OFL.txt")),
    (
        "Obel Mono",
        include_str!("../../../assets/fonts/obel-mono/OFL.txt"),
    ),
];

/// The app icon (256 px master of `assets/icon`) for the About window.
pub fn icon() -> Option<Bitmap> {
    const PNG: &[u8] = include_bytes!("../../../assets/icon/icon-256.png");
    let mut reader = png::Decoder::new(std::io::Cursor::new(PNG))
        .read_info()
        .ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buffer.truncate(info.buffer_size());
    Bitmap::from_rgba(info.width, info.height, buffer)
}
