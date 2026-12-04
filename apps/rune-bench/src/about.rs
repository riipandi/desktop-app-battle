//! The custom About window: icon, version and build, the framework and its pinned revision, links,
//! scrollable credits and licenses, "Copy version info". One window at a time (a second request
//! focuses it), not resizable, closed by Esc (`window_on_key`) and Cmd+W (Close Window).
//! Opt+click on the menu item opens the standard macOS panel instead.

use rune::tok;
use rune::{
    Chrome, Cx, El, Pixels, ScrollSpec, SharedWindowSpec, TextStyle, Tx, WindowOptions, col, el,
    row, text,
};

use crate::app::{State, button, dark_for, label, window_on_key};
use crate::bench;
use crate::platform;

pub const TITLE: &str = "About Battle Rune";
const SIZE: (f32, f32) = (380.0, 560.0);
const RUNE_URL: &str = "https://github.com/anomalyco/rune";
const REPO_URL: &str = "https://github.com/riipandi/desktop-app-battle";
const ICON: &[u8] = include_bytes!("../../../assets/icon/icon-256.png");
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

/// Opens the About window, or focuses it when it is already open.
pub fn open(s: &mut State, tx: &mut Tx) {
    if let Some(window) = &s.about {
        platform::focus(window);
        return;
    }
    s.about_copied = false;
    s.about_icon =
        rune::image::png_rgba_bytes(ICON).map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba));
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
        .on_close(|s: &mut State, _| s.about = None);
    s.about = Some(tx.open_shared_window(spec));
}

fn link(t: &tok::Theme, z: f32, key: &'static str, caption: &str, url: &'static str) -> El {
    button(t, z, key, caption).on_press_tx(move |_: &mut State, tx| {
        let _ = tx.open_url(url);
    })
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = tok::theme(dark_for(s, cx));
    let z = s.zoom;
    let small = TextStyle::new(11.0, 400.0);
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
                .color(t.text_secondary)
                .wrap()
                .w_full()
        });
    }
    let credits = col()
        .key("credits")
        .w_full()
        .focusable(true)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .h(250.0)
        .padding(8.0)
        .radius(6.0)
        .fill(t.control_track)
        .child(lines);
    let copy_caption = if s.about_copied {
        "Copied"
    } else {
        "Copy version info"
    };
    col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .padding(16.0)
        .gap(8.0)
        .items_center()
        .child(icon.key("about-icon").label("Battle Rune icon"))
        .child(
            text("Battle Rune")
                .font(TextStyle::new(20.0, 700.0))
                .color(t.text),
        )
        .child(label(
            &t,
            z,
            format!(
                "Version {} (build {})",
                env!("CARGO_PKG_VERSION"),
                env!("BENCH_GIT_SHA")
            ),
        ))
        .child(label(
            &t,
            z,
            format!(
                "Built with Rune @ {}",
                &env!("BENCH_RUNE_REV")[..8.min(env!("BENCH_RUNE_REV").len())]
            ),
        ))
        .child(
            row()
                .gap(8.0)
                .child(link(&t, z, "about-rune", "Rune on GitHub", RUNE_URL))
                .child(link(&t, z, "about-repo", "Benchmark repository", REPO_URL)),
        )
        .child(credits)
        .child(
            button(&t, z, "about-copy", copy_caption).on_press_tx(|s: &mut State, tx| {
                tx.copy(version_info());
                s.about_copied = true;
            }),
        )
}
