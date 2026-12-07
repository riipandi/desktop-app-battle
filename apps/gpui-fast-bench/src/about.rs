//! The custom About window: icon, version and build, framework name and pinned version,
//! links, a scrollable credits and licenses list, and "Copy version info".
//! Opt+click on the menu item opens the standard macOS About panel instead (`platform`).

use std::sync::Arc;

use gpui::{
    App, ClipboardItem, Context, FocusHandle, FontWeight, Image, ImageFormat, Render, SharedString,
    Window, div, img, prelude::*, px,
};

use crate::actions::{self, APP_NAME, CHILD_CONTEXT, DOCUMENTATION_URL};
use crate::fonts::Fonts;
use crate::ui::{Theme, button};

pub const WINDOW_WIDTH: f32 = 460.0;
pub const WINDOW_HEIGHT: f32 = 580.0;
const REPOSITORY_URL: &str = "https://github.com/riipandi/desktop-app-battle";
/// Pinned `gpui` version; `tests::about_framework_version_matches_cargo_toml` keeps it honest.
pub const FRAMEWORK_VERSION: &str = "0.1.22";

const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon/icon-256.png");
const ALLO_OFL: &str = include_str!("../../../assets/fonts/allo/OFL.txt");
const OBEL_MONO_OFL: &str = include_str!("../../../assets/fonts/obel-mono/OFL.txt");

/// `(name, version, license)` of the framework, the main libraries and the embedded fonts.
const CREDITS: [(&str, &str, &str); 12] = [
    ("GPUI Fast", FRAMEWORK_VERSION, "Apache-2.0"),
    ("rusqlite (bundled SQLite)", "0.43.0", "MIT"),
    ("ureq", "3.5.2", "MIT or Apache-2.0"),
    ("tray-icon", "0.28.0", "MIT or Apache-2.0"),
    ("global-hotkey", "0.11.0", "MIT or Apache-2.0"),
    ("cargo-packager-updater", "0.2.3", "MIT or Apache-2.0"),
    ("objc2", "0.6.5", "MIT"),
    ("png", "0.18.1", "MIT or Apache-2.0"),
    ("serde and serde_json", "1.0", "MIT or Apache-2.0"),
    ("async-channel, futures, anyhow", "", "MIT or Apache-2.0"),
    ("Allo (UI font)", "1.2.3", "SIL OFL 1.1"),
    ("Obel Mono (monospace font)", "1.004", "SIL OFL 1.1"),
];

pub fn build_id() -> String {
    format!(
        "build {}, {}",
        env!("BUILD_GIT_HASH"),
        env!("BUILD_PROFILE")
    )
}

/// The text "Copy version info" puts on the clipboard.
pub fn version_info() -> String {
    format!(
        "{APP_NAME} {} ({})\nFramework: GPUI Fast {FRAMEWORK_VERSION}\nRust: {}\nPlatform: {} {}",
        env!("CARGO_PKG_VERSION"),
        build_id(),
        env!("BUILD_RUSTC"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

pub struct AboutView {
    focus: FocusHandle,
    icon: Arc<Image>,
    copied: bool,
    credits_scroll: gpui::ScrollHandle,
    credits_bar: crate::scrollbar::ScrollbarState,
    /// Shown inside the main window (About route): no focus grab, Esc and Cmd+W do not close it.
    embedded: bool,
    _appearance: gpui::Subscription,
}

impl AboutView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, embedded: bool) -> Self {
        let focus = cx.focus_handle();
        if !embedded {
            window.focus(&focus, cx);
        }
        Self {
            focus,
            icon: Arc::new(Image::from_bytes(ImageFormat::Png, ICON_PNG.to_vec())),
            copied: false,
            credits_scroll: gpui::ScrollHandle::new(),
            credits_bar: Default::default(),
            embedded,
            _appearance: cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        }
    }
}

fn link(
    id: &'static str,
    label: &'static str,
    url: &'static str,
    theme: Theme,
) -> impl IntoElement {
    div()
        .id(id)
        .text_color(theme.accent)
        .underline()
        .cursor_pointer()
        .hover(move |style| style.text_color(theme.accent_hover))
        .on_click(move |_, _, cx: &mut App| cx.open_url(url))
        .child(label)
}

impl Render for AboutView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        let copy_label: SharedString = if self.copied {
            "Copied".into()
        } else {
            "Copy Version Info".into()
        };
        let muted = gpui::Rgba {
            a: 0.7,
            ..theme.text
        };
        let embedded = self.embedded;
        div()
            .id("about-root")
            .track_focus(&self.focus)
            // Escape closes the window through the same action as the child windows.
            .when(!embedded, |root| {
                root.key_context(CHILD_CONTEXT)
                    .on_action(
                        cx.listener(|_, _: &actions::CloseChild, window, _| window.remove_window()),
                    )
                    // Cmd+W: handled here so it closes this window whichever window GPUI thinks
                    // is active.
                    .on_action(
                        cx.listener(|_, _: &actions::CloseWindow, window, _| {
                            window.remove_window()
                        }),
                    )
            })
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            .p_5()
            .gap_2()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(fonts.sans.clone())
            .child(img(self.icon.clone()).size(px(72.0)))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .child(APP_NAME),
            )
            .child(div().child(format!(
                "Version {} ({})",
                env!("CARGO_PKG_VERSION"),
                env!("BUILD_GIT_HASH")
            )))
            .child(
                div()
                    .text_color(muted)
                    .child(format!("GPUI Fast {FRAMEWORK_VERSION}")),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(link("doc-link", "Documentation", DOCUMENTATION_URL, theme))
                    .child(link("repo-link", "Source", REPOSITORY_URL, theme)),
            )
            .child(
                button("copy-version", copy_label, 160.0, 1, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(version_info()));
                        this.copied = true;
                        cx.notify();
                    },
                )),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .mt_2()
                    .child(
                        div()
                            .id("credits")
                            .size_full()
                            .p_3()
                            .overflow_y_scroll()
                            .track_scroll(&self.credits_scroll)
                            .border_1()
                            .border_color(theme.border)
                            .rounded_md()
                            .bg(theme.surface)
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Credits and licenses"),
                            )
                            .children(CREDITS.iter().map(|(name, version, license)| {
                                div()
                                    .flex()
                                    .justify_between()
                                    .child(format!("{name} {version}").trim().to_string())
                                    .child(div().text_color(muted).child(*license))
                            }))
                            .child(
                                div()
                                    .mt_2()
                                    .font_weight(FontWeight::BOLD)
                                    .child("SIL Open Font License 1.1"),
                            )
                            .children([("Allo", ALLO_OFL), ("Obel Mono", OBEL_MONO_OFL)].map(
                                |(name, text)| {
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .mt_1()
                                        .child(div().font_weight(FontWeight::MEDIUM).child(name))
                                        .child(
                                            div()
                                                .font_family(fonts.mono.clone())
                                                .text_size(px(10.0))
                                                .text_color(muted)
                                                .child(text.trim().to_string()),
                                        )
                                },
                            )),
                    )
                    .child(crate::scrollbar::scrollbar(
                        crate::scrollbar::Axis::Vertical,
                        self.credits_scroll.clone(),
                        &self.credits_bar,
                        theme,
                        0.0,
                        0.0,
                    )),
            )
    }
}
