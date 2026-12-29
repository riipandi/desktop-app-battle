//! The Web View window and the main-window page of the `webview` scenario: a Rune toolbar (Back,
//! Forward, Reload, the address, the page's report) above an empty area that the `wry` view
//! covers (`web.rs`).

use rune::{Color, Cx, El, SharedWindowSpec, Tx, col, el, row};

use crate::app::{State, TITLEBAR_H, window_on_key};
use crate::bench;
use crate::theme::Tokens;
use crate::ui::{action, muted, theme_for};
use crate::web::TOOLBAR_H;

impl State {
    /// View > Web View (Cmd+Shift+W).
    pub fn open_web(&mut self, tx: &mut Tx) {
        if self.web.window_open {
            return;
        }
        self.web.window_open = true;
        let spec = SharedWindowSpec::new("webview", "Web View", (1000.0, 720.0), web_view)
            .min_size((640.0, 420.0))
            .chrome(rune::Chrome {
                full_size_content: false,
                ..rune::Chrome::DEFAULT
            })
            .on_key(window_on_key)
            .on_ready(bench::announce_window)
            .on_close(|s: &mut State, _| {
                s.web.window_open = false;
                s.web.close();
                s.sync_policy();
            });
        self.web.host = Some(tx.open_shared_window(spec));
    }
}

pub fn web_view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    let accent = t.accent_or(cx.accent());
    let (w, h) = cx.window_size();
    s.web
        .area
        .set(Some([0.0, TOOLBAR_H, w, (h - TOOLBAR_H).max(1.0)]));
    col()
        .w_full()
        .h_full()
        .fill(t.background)
        .child(content(s, t, accent))
}

/// The page of the main window while the scenario runs: next to the sidebar, under the titlebar.
pub fn scene_content(s: &State, t: &Tokens, accent: Color) -> El {
    let (w, h) = s.win_size.get();
    let x = s.sidebar.shown() + 1.0;
    let y = TITLEBAR_H;
    s.web.area.set(Some([
        x,
        y + TOOLBAR_H,
        (w - x).max(1.0),
        (h - y - TOOLBAR_H).max(1.0),
    ]));
    content(s, t, accent)
}

fn content(s: &State, t: &Tokens, accent: Color) -> El {
    let web = &s.web;
    let ready = web.has_view();
    let report = match (&web.webgl, &web.user_agent) {
        (Some(gl), Some(_)) => format!("WebGL: {gl}"),
        _ => String::new(),
    };
    let status = if let Some(e) = &web.error {
        e.clone()
    } else if web.loading || !ready {
        "Loading…".to_string()
    } else {
        String::new()
    };
    let bar = row()
        .key("web-toolbar")
        .w_full()
        .h(TOOLBAR_H)
        .items_center()
        .gap(t.space_sm)
        .px(t.space_lg)
        .child(action(
            t,
            accent,
            1.0,
            "web-back",
            "Back",
            ready && web.pages > 1,
            |s, _| s.web.back(),
        ))
        .child(action(
            t,
            accent,
            1.0,
            "web-forward",
            "Forward",
            ready && web.pages > 1,
            |s, _| s.web.forward(),
        ))
        .child(action(
            t,
            accent,
            1.0,
            "web-reload",
            "Reload",
            ready,
            |s, _| s.web.reload(),
        ))
        .child(
            el().key("web-url")
                .role("text")
                .label(web.url.clone())
                .grow(1.0)
                .min_w(0.0)
                .child(muted(t, 1.0, web.url.clone()).truncate()),
        )
        .child(muted(
            t,
            1.0,
            if status.is_empty() { report } else { status },
        ));
    col()
        .key("web")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(bar)
        .child(el().key("web-area").grow(1.0).min_h(0.0))
}
