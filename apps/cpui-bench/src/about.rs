//! Content of the About window and the standard macOS About panel: name, version, build, the
//! framework and its pinned crates.io version, links, and the credits and licenses text.

use cpui::Bitmap;

pub const APP_NAME: &str = "Battle CPUI";
pub const WINDOW_TITLE: &str = "About Battle CPUI";
pub const COPYRIGHT: &str = "desktop-app-battle";
pub const FRAMEWORK: &str = "CPUI";
pub const FRAMEWORK_URL: &str = "https://github.com/DEEIX-AI/cpui";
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

/// Libraries and their licenses, as declared by each crate.
const CRATES: &[(&str, &str)] = &[
    ("cpui (UI framework)", "Apache-2.0"),
    (
        "rusqlite and bundled SQLite",
        "MIT, SQLite is public domain",
    ),
    ("ureq and rustls", "MIT or Apache-2.0, ISC and others"),
    ("cargo-packager-updater", "MIT or Apache-2.0"),
    ("tray-icon, muda, global-hotkey", "MIT or Apache-2.0"),
    ("objc2", "MIT"),
    ("png", "MIT or Apache-2.0"),
    ("serde, serde_json", "MIT or Apache-2.0"),
    ("libc", "MIT or Apache-2.0"),
];

/// The scrollable credits: the framework, the libraries, and the two embedded fonts with their
/// full OFL 1.1 texts.
pub fn credits() -> String {
    let mut text = format!(
        "Built with {FRAMEWORK}, an immediate-mode, CPU-rendered Rust GUI framework \
         (Apache-2.0), pinned at {FRAMEWORK_VERSION}.\n\nLibraries\n"
    );
    for (name, license) in CRATES {
        text.push_str(&format!("  {name}: {license}\n"));
    }
    text.push_str("\nFonts, both under the SIL Open Font License 1.1\n\nAllo (interface text)\n\n");
    text.push_str(include_str!("../../../assets/fonts/allo/OFL.txt"));
    text.push_str("\n\nObel Mono (monospace text)\n\n");
    text.push_str(include_str!("../../../assets/fonts/obel-mono/OFL.txt"));
    text
}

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
