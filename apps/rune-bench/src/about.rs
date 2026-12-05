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
const SIZE: (f32, f32) = (380.0, 560.0);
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

/// The credits shown in the scrollable list: component, license, then the OFL texts.
fn credits() -> String {
    format!(
        "Rune: MIT, Copyright (c) 2026 Anomaly ({RUNE_URL})\n\
         rusqlite and SQLite: MIT; SQLite is in the public domain\n\
         ureq: MIT or Apache-2.0\n\
         cargo-packager-updater: MIT or Apache-2.0\n\
         serde, serde_json, semver, libc, objc2: MIT or Apache-2.0\n\
         \n\
         Fonts, SIL Open Font License 1.1:\n\
         \n\
         Allo\n{OFL_ALLO}\n\
         Obel Mono\n{OFL_OBEL}"
    )
}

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
        .options(WindowOptions {
            resizable: false,
            min_size: Some(SIZE),
            max_size: Some(SIZE),
            ..WindowOptions::default()
        })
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
    caption: &str,
    url: &'static str,
) -> El {
    button(t, accent, z, key, caption, true).on_press_tx(move |_: &mut State, tx| {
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
    let rev = env!("BENCH_RUNE_REV");
    let mut icon = el().size(96.0, 96.0).radius(20.0);
    if let Some(pixels) = &s.about_icon {
        icon = icon.pixels(pixels);
    }
    let mut lines = col().w_full().gap(2.0);
    for line in credits().lines() {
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
    let credits = col()
        .key("credits")
        .w_full()
        .focusable(true)
        .label("Credits and licenses")
        .focus_ring(2.0, 1.0, accent)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .h(250.0)
        .padding(t.space_sm)
        .radius(t.radius_md)
        .fill(t.surface)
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
        .child(muted(t, z, format!("Rune {}", &rev[..7.min(rev.len())])))
        .child(
            row()
                .gap(t.space_sm)
                .child(link(t, accent, z, "about-rune", "Rune on GitHub", RUNE_URL))
                .child(link(
                    t,
                    accent,
                    z,
                    "about-repo",
                    "Benchmark Repository",
                    REPO_URL,
                )),
        )
        .child(credits)
        .child(
            button(t, accent, z, "about-copy", copy_caption, true).on_press_tx(
                |s: &mut State, tx| {
                    tx.copy(version_info());
                    s.about_copied = true;
                },
            ),
        )
}
