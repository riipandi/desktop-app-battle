//! The web view's window or page: a toolbar of cpui widgets (Back, Forward, Reload, the address,
//! what the page reported), and under it the area the native `WKWebView` is laid over.

use cpui::{Rect, Sizing, Ui};

use crate::webview::WebState;
use cpui::IconName;

/// Tag of the custom area the native view covers.
pub const TAG_WEB: u32 = 600;

pub fn show(ui: &mut Ui<'_>, web: &mut WebState) {
    web.set_waker(ui.waker());
    web.ensure_view();
    web.poll();
    let theme = ui.theme();
    let can_back = web.pages > 1;
    let (mut back, mut forward, mut reload) = (false, false, false);
    let summary = match (&web.webgl, web.loading) {
        (Some(webgl), _) => format!(
            "WebGL: {webgl} \u{b7} JS to Rust {} \u{b7} Rust to JS {}",
            tick(web.js_to_rust_ok),
            tick(web.rust_to_js_ok)
        ),
        (None, true) => "Loading\u{2026}".to_string(),
        (None, false) => String::new(),
    };
    let url = web.url.clone();
    let user_agent = web.user_agent.clone();
    let error = web.error.clone();
    if web.loading {
        ui.request_repaint();
    }
    ui.column().fill().children(|ui| {
        ui.row()
            .w_fill()
            .h(44)
            .px(16)
            .gap(8)
            .items_center()
            .bg(theme.surface)
            .children(|ui| {
                back |= ui
                    .button("Back")
                    .icon(IconName::ArrowLeft)
                    .icon_only()
                    .small()
                    .disabled(!can_back)
                    .tooltip("Back")
                    .clicked();
                forward |= ui
                    .button("Forward")
                    .icon(IconName::ArrowRight)
                    .icon_only()
                    .small()
                    .tooltip("Forward")
                    .clicked();
                reload |= ui
                    .button("Reload")
                    .icon(IconName::Refresh)
                    .icon_only()
                    .small()
                    .tooltip("Reload")
                    .clicked();
                ui.text(url.as_str()).muted().text_sm().truncate();
                ui.spacer();
                let label = ui.text(summary.as_str()).muted().text_sm();
                if let Some(agent) = &user_agent {
                    label.tooltip(agent.as_str());
                }
            });
        ui.separator();
        if let Some(error) = &error {
            ui.empty("The web view could not open")
                .icon(IconName::Alert)
                .description(error.as_str());
            return;
        }
        ui.custom_area(TAG_WEB, Sizing::FILL, Sizing::FILL)
            .revision(0);
    });
    if back {
        web.back();
    }
    if forward {
        web.forward();
    }
    if reload {
        web.reload();
    }
}

fn tick(ok: bool) -> &'static str {
    if ok { "\u{2713}" } else { "\u{2013}" }
}

/// The paint of the area: only its rectangle matters, the page is drawn by the native view.
pub fn paint(web: &mut WebState, rect: Rect) {
    web.area = Some(rect);
}
