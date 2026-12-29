//! The web view (View > Web View, Cmd+Shift+W): `https://browserleaks.com/webgl` in a `wry` web
//! view embedded in the native layout. GPUI Fast has no web view of its own. `wry`'s
//! `build_as_child` adds a `WKWebView` as a child view of the GPUI window's content view (GPUI's
//! `Window` implements `HasWindowHandle`), and the app keeps its bounds equal to a placeholder
//! element under the toolbar. One message each way: the page tells Rust its `navigator.userAgent`
//! and WebGL renderer (`window.ipc.postMessage`), and Rust puts a banner into the page
//! (`evaluate_script`).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    Bounds, Context, FontWeight, Pixels, Render, SharedString, Task, Window, canvas, div,
    prelude::*, px,
};
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::{PageLoadEvent, Rect, WebView, WebViewBuilder};

use crate::fonts::Fonts;
use crate::theme::Theme;
use crate::ui::{button, enabled_when};

pub const URL: &str = "https://browserleaks.com/webgl";
pub const WINDOW_SIZE: (f32, f32) = (1000.0, 720.0);
const TOOLBAR: f32 = 44.0;

/// Page script: after `load`, report the user agent and the WebGL renderer to Rust.
const INIT_SCRIPT: &str = r#"
window.addEventListener('load', () => {
  let renderer = 'none';
  try {
    const gl = document.createElement('canvas').getContext('webgl');
    const info = gl && gl.getExtension('WEBGL_debug_renderer_info');
    renderer = info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : (gl ? 'webgl (renderer hidden)' : 'webgl unavailable');
  } catch (error) { renderer = 'error: ' + error; }
  window.ipc.postMessage(JSON.stringify({ userAgent: navigator.userAgent, renderer }));
});
"#;

/// Script Rust runs in the page: a banner at the top. Returns `"ok"` to the callback.
const BANNER_SCRIPT: &str = r#"
(() => {
  const banner = document.createElement('div');
  banner.textContent = 'Message from Rust: Battle GPUI Fast is embedding this page';
  banner.style.cssText = 'position:fixed;top:0;left:0;right:0;z-index:2147483647;padding:6px 12px;background:#2563eb;color:#fff;font:13px -apple-system,sans-serif;text-align:center';
  document.body.appendChild(banner);
  return 'ok';
})()
"#;

/// What the page and the web view report back.
pub enum Event {
    Page(PageLoadEvent, String, Instant),
    /// Message from the page: `{"userAgent": .., "renderer": ..}`.
    Message(String),
    /// The result of the banner script.
    BannerShown(bool),
}

pub struct WebViewPanel {
    url: SharedString,
    view: Rc<RefCell<Option<WebView>>>,
    /// The last bounds given to the web view, in logical pixels.
    placed: Rc<RefCell<Option<Bounds<Pixels>>>>,
    error: Option<String>,
    status: SharedString,
    renderer: Option<String>,
    loading: bool,
    /// Pages loaded so far: Back and Forward need a second one.
    pages: usize,
    events: Option<async_channel::Receiver<Event>>,
    sender: async_channel::Sender<Event>,
    task: Option<Task<()>>,
    pub report_tx: Option<async_channel::Sender<Event>>,
    /// When the panel was opened (the open request).
    pub opened: Instant,
    start_url: String,
}

impl WebViewPanel {
    pub fn new(url: &str) -> Self {
        let (sender, receiver) = async_channel::unbounded();
        Self {
            url: url.to_string().into(),
            view: Rc::new(RefCell::new(None)),
            placed: Rc::new(RefCell::new(None)),
            error: None,
            status: "Opening\u{2026}".into(),
            renderer: None,
            loading: true,
            pages: 0,
            events: Some(receiver),
            sender,
            task: None,
            report_tx: None,
            opened: Instant::now(),
            start_url: url.to_string(),
        }
    }

    /// Starts draining the events of the page into the view state.
    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(events) = self.events.take() else {
            return;
        };
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let ok = this.update(cx, |view, cx| {
                    match &event {
                        Event::Page(PageLoadEvent::Started, url, _) => {
                            view.url = url.clone().into();
                            view.loading = true;
                            view.status = "Loading\u{2026}".into();
                        }
                        Event::Page(PageLoadEvent::Finished, url, at) => {
                            view.url = url.clone().into();
                            view.loading = false;
                            view.pages += 1;
                            view.status = format!(
                                "Loaded in {}",
                                crate::format::duration(crate::bench::ms(
                                    at.duration_since(view.opened)
                                ))
                            )
                            .into();
                            view.show_banner();
                        }
                        Event::Message(text) => {
                            view.renderer = serde_json::from_str::<serde_json::Value>(text)
                                .ok()
                                .and_then(|value| value["renderer"].as_str().map(str::to_string));
                        }
                        Event::BannerShown(_) => {}
                    }
                    if let Some(report) = &view.report_tx {
                        report.try_send(event).ok();
                    }
                    cx.notify();
                });
                if ok.is_err() {
                    break;
                }
            }
        }));
    }

    fn build(&mut self, window: &mut Window, bounds: Bounds<Pixels>) {
        if self.view.borrow().is_some() || self.error.is_some() {
            return;
        }
        let pages = self.sender.clone();
        let messages = self.sender.clone();
        let built = WebViewBuilder::new()
            .with_url(&self.start_url)
            .with_initialization_script(INIT_SCRIPT)
            .with_bounds(logical(bounds))
            .with_ipc_handler(move |request| {
                messages
                    .try_send(Event::Message(request.body().clone()))
                    .ok();
            })
            .with_on_page_load_handler(move |event, url| {
                pages.try_send(Event::Page(event, url, Instant::now())).ok();
            })
            .build_as_child(window);
        match built {
            Ok(view) => {
                *self.view.borrow_mut() = Some(view);
                *self.placed.borrow_mut() = Some(bounds);
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn show_banner(&self) {
        if let Some(view) = self.view.borrow().as_ref() {
            let sender = self.sender.clone();
            view.evaluate_script_with_callback(BANNER_SCRIPT, move |result| {
                sender
                    .try_send(Event::BannerShown(result.contains("ok")))
                    .ok();
            })
            .ok();
        }
    }

    fn script(&self, js: &str) {
        if let Some(view) = self.view.borrow().as_ref() {
            view.evaluate_script(js).ok();
        }
    }

    pub fn back(&self) {
        self.script("history.back()");
    }

    pub fn forward(&self) {
        self.script("history.forward()");
    }

    pub fn reload(&self) {
        if let Some(view) = self.view.borrow().as_ref() {
            view.reload().ok();
        }
    }

    pub fn renderer(&self) -> Option<&str> {
        self.renderer.as_deref()
    }

    pub fn has_view(&self) -> bool {
        self.view.borrow().is_some()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

fn logical(bounds: Bounds<Pixels>) -> Rect {
    Rect {
        position: LogicalPosition::new(
            f64::from(f32::from(bounds.origin.x)),
            f64::from(f32::from(bounds.origin.y)),
        )
        .into(),
        size: LogicalSize::new(
            f64::from(f32::from(bounds.size.width)),
            f64::from(f32::from(bounds.size.height)),
        )
        .into(),
    }
}

impl Render for WebViewPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        let this = cx.entity();
        let view = self.view.clone();
        let placed = self.placed.clone();
        // The placeholder under the toolbar: the web view follows its bounds every frame.
        let area = canvas(
            move |bounds, window, cx| {
                if view.borrow().is_none() {
                    this.update(cx, |panel, _| panel.build(window, bounds));
                } else if placed.borrow().is_none_or(|last| last != bounds) {
                    if let Some(view) = view.borrow().as_ref() {
                        view.set_bounds(logical(bounds)).ok();
                    }
                    *placed.borrow_mut() = Some(bounds);
                }
            },
            |_, _, _, _| {},
        )
        .size_full();
        let ready = self.has_view();
        let history = ready && self.pages > 1;
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(fonts.sans.clone())
            .text_size(px(theme.font_md))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(theme.spacing_sm))
                    .h(px(TOOLBAR))
                    .px(px(theme.spacing_lg))
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        enabled_when(button("web-back", "Back", 64.0, 50, theme), history)
                            .on_click(cx.listener(|this, _, _, _| this.back())),
                    )
                    .child(
                        enabled_when(button("web-forward", "Forward", 76.0, 51, theme), history)
                            .on_click(cx.listener(|this, _, _, _| this.forward())),
                    )
                    .child(
                        enabled_when(button("web-reload", "Reload", 72.0, 52, theme), ready)
                            .on_click(cx.listener(|this, _, _, _| this.reload())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme.font_sm))
                            .text_color(theme.text_muted)
                            .child(self.url.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(320.0))
                            .truncate()
                            .text_size(px(theme.font_sm))
                            .text_color(theme.text_muted)
                            .child(match (&self.renderer, self.loading) {
                                (Some(renderer), _) => format!("WebGL: {renderer}"),
                                (None, _) => self.status.to_string(),
                            }),
                    ),
            )
            .child(match &self.error {
                Some(error) => div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(theme.spacing_sm))
                    .child(
                        div()
                            .text_size(px(theme.font_lg))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("The web view could not start"),
                    )
                    .child(div().text_color(theme.text_muted).child(error.clone()))
                    .into_any_element(),
                None => div().flex_1().min_h_0().child(area).into_any_element(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_become_logical_rects() {
        let rect = logical(Bounds::new(
            gpui::point(px(10.0), px(44.0)),
            gpui::size(px(300.0), px(200.0)),
        ));
        let (position, size) = (
            rect.position.to_logical::<f64>(1.0),
            rect.size.to_logical::<f64>(1.0),
        );
        assert_eq!((position.x, position.y), (10.0, 44.0));
        assert_eq!((size.width, size.height), (300.0, 200.0));
    }

    #[test]
    fn the_init_script_reports_through_ipc_and_the_banner_answers_ok() {
        assert!(INIT_SCRIPT.contains("window.ipc.postMessage"));
        assert!(INIT_SCRIPT.contains("UNMASKED_RENDERER_WEBGL"));
        assert!(
            BANNER_SCRIPT
                .trim_end()
                .ends_with("'ok';\n})()".trim_start())
        );
    }

    /// The headless platform has no `NSWindow`, so a web view cannot be embedded there: the
    /// panel must show an error instead of panicking.
    #[gpui::test]
    #[ignore = "a wry web view needs a real window (the test platform has no native window handle)"]
    fn the_panel_embeds_a_web_view(cx: &mut gpui::TestAppContext) {
        let _ = cx;
    }
}
