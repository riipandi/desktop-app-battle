//! The custom About window: icon, version and build, the framework and its pinned revision, links,
//! scrollable credits and licenses, "Copy version info". One window at a time (a second request
//! focuses it), not resizable, closed by Esc (`window_on_key`) and Cmd+W (Close Window).
//! Opt+click on the menu item opens the standard macOS panel instead.

use rune::{
    Chrome, Cx, El, Pixels, ScrollSpec, SharedWindowSpec, TextStyle, Tx, WindowOptions, col, el,
    row, text,
};

use crate::app::{State, window_on_key};
use crate::bench;
use crate::platform;
use crate::theme::Tokens;
use crate::ui::{button, label, muted, theme_for, title};
use rune_kit::ScrollBar;

pub const TITLE: &str = "About Battle Rune";
const SIZE: (f32, f32) = (460.0, 580.0);
const RUNE_URL: &str = "https://github.com/anomalyco/rune";
const REPO_URL: &str = "https://github.com/riipandi/desktop-app-battle";
pub const ICON: &[u8] = include_bytes!("../../../assets/icon/icon-256.png");
const OFL_ALLO: &str = include_str!("../../../assets/fonts/allo/OFL.txt");
const OFL_OBEL: &str = include_str!("../../../assets/fonts/obel-mono/OFL.txt");

/// What "Copy version info" puts on the clipboard.
pub fn version_info() -> String {
    format!(
        "Battle Rune {}\nBuild: {} ({})\nFramework: Rune @ {}\nToolchain: {}\nPlatform: {} {}",
        env!("CARGO_PKG_VERSION"),
        env!("BENCH_GIT_SHA"),
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        env!("BENCH_RUNE_REV"),
        env!("BENCH_RUSTC"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

/// `(name and version, license)` of the framework, the main libraries and the embedded fonts.
const CREDITS: [(&str, &str); 12] = [
    (concat!("Rune ", env!("BENCH_RUNE_SHORT")), "MIT"),
    ("rusqlite (bundled SQLite) 0.44.0", "MIT"),
    ("ureq 3.6.1", "MIT or Apache-2.0"),
    ("cargo-packager-updater 0.2.3", "MIT or Apache-2.0"),
    ("wry 0.58.2", "MIT or Apache-2.0"),
    ("rio-vt 0.6.0", "MIT"),
    ("objc2 0.6.5", "MIT"),
    ("csv 1.4.0", "MIT or Unlicense"),
    ("notify 9.0.1", "CC0-1.0"),
    ("serde and serde_json 1.0", "MIT or Apache-2.0"),
    ("Allo (UI font) 1.2.3", "SIL OFL 1.1"),
    ("Obel Mono (monospace font) 1.004", "SIL OFL 1.1"),
];

/// The menu action: Opt+click opens the standard panel, a plain click the custom window.
pub fn action(s: &mut State, tx: &mut Tx) {
    if platform::option_held() {
        platform::standard_about_panel();
    } else {
        open(s, tx);
    }
}

/// Decodes the app icon for the About window and the About route.
pub fn load_icon(s: &mut State) {
    s.about_icon =
        rune::image::png_rgba_bytes(ICON).map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba));
}

/// Opens the About window, or focuses it when it is already open.
pub fn open(s: &mut State, tx: &mut Tx) {
    if let Some(window) = &s.about {
        platform::focus(window);
        return;
    }
    s.about_copied = false;
    load_icon(s);
    let spec = SharedWindowSpec::new("about", TITLE, SIZE, view)
        .options(
            WindowOptions::default()
                .resizable(false)
                .min_size(SIZE)
                .max_size(SIZE),
        )
        .chrome(Chrome {
            full_size_content: false,
            ..Chrome::DEFAULT
        })
        .on_key(window_on_key)
        .on_ready(bench::announce_window)
        .on_close(|s: &mut State, _| {
            s.about = None;
            s.sync_policy();
        });
    s.about = Some(tx.open_shared_window(spec));
}

fn link(
    t: &Tokens,
    accent: rune::Color,
    z: f32,
    key: &'static str,
    caption: &'static str,
    url: &'static str,
) -> El {
    label(t, z, caption)
        .color(accent)
        .key(key)
        .role("link")
        .label(caption)
        .focusable(true)
        .focus_ring(2.0, 1.0, accent)
        .on_press(move |_: &mut State, tx: &mut Tx| {
            let _ = tx.open_url(url);
        })
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    body(s, t, t.accent_or(cx.accent()), s.zoom)
        .w_full()
        .h_full()
        .fill(t.background)
        .padding(t.space_lg)
}

/// The About page of the main window (no window chrome, Esc and Cmd+W do not apply).
pub fn view_embedded(s: &State, t: &Tokens, accent: rune::Color, z: f32) -> El {
    body(s, t, accent, z)
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .padding(t.space_lg)
}

fn body(s: &State, t: &Tokens, accent: rune::Color, z: f32) -> El {
    let small = TextStyle::new(t.font_sm, 400.0);
    let mut icon = el().size(72.0, 72.0);
    if let Some(pixels) = &s.about_icon {
        icon = icon.pixels(pixels);
    }
    let heading = |name: &'static str| {
        label(t, z, name)
            .font(TextStyle::new(t.font_md * z, 600.0))
            .role("heading")
    };
    let mut lines = col()
        .w_full()
        .gap(t.space_xs)
        .child(heading("Credits and licenses"))
        .children(CREDITS.map(|(name, license)| {
            row()
                .w_full()
                .justify_between()
                .child(label(t, z, name))
                .child(label(t, z, license).color(t.text_muted))
        }))
        .child(el().h(t.space_sm))
        .child(heading("SIL Open Font License 1.1"));
    for (name, license) in [("Allo", OFL_ALLO), ("Obel Mono", OFL_OBEL)] {
        lines = lines.child(label(t, z, name));
        for line in license.lines() {
            lines = lines.child(if line.is_empty() {
                el().h(6.0)
            } else {
                text(line.to_string())
                    .font(small)
                    .color(t.text_muted)
                    .wrap()
                    .w_full()
            });
        }
    }
    let credits = col()
        .key("credits")
        .w_full()
        .focusable(true)
        .label("Credits and licenses")
        .focus_ring(2.0, 1.0, accent)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .grow(1.0)
        .min_h(0.0)
        .padding(t.space_md)
        .radius(t.radius_md)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(lines);
    let credits =
        credits.scroll_bar_styled(crate::theme::scrollbar(t, &crate::theme::kit(t, accent)));
    let copy_caption = if s.about_copied {
        "Copied"
    } else {
        "Copy Version Info"
    };
    col()
        .gap(t.space_sm)
        .items_center()
        .child(icon.key("about-icon").label("Battle Rune icon"))
        .child(title(t, z, "Battle Rune"))
        .child(label(
            t,
            z,
            format!(
                "Version {} ({})",
                env!("CARGO_PKG_VERSION"),
                env!("BENCH_GIT_SHA")
            ),
        ))
        .child(muted(t, z, concat!("Rune ", env!("BENCH_RUNE_SHORT"))))
        .child(
            row()
                .gap(t.space_sm)
                .child(link(t, accent, z, "about-rune", "Documentation", RUNE_URL))
                .child(link(t, accent, z, "about-repo", "Source", REPO_URL)),
        )
        .child(
            button(t, accent, z, "about-copy", copy_caption, true).on_press(
                |s: &mut State, tx: &mut Tx| {
                    tx.copy(version_info());
                    s.about_copied = true;
                },
            ),
        )
        .child(credits)
}
