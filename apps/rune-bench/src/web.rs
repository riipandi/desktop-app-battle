//! The web view (View > Web View, Cmd+Shift+W). Rune has no web view, so this is `wry` (a
//! `WKWebView`) added as a child of the window's content view, laid over an empty area of Rune's
//! layout under a Rune toolbar with Back, Forward, Reload and the address. Rune hands out the
//! window's raw handle (`WindowHandle::with_raw_handle`), which is all wry needs; the app's own
//! `objc2` call only raises the view's layer above Rune's (KI-158). macOS only here.
//!
//! One message each way: the page reports `navigator.userAgent` and the WebGL renderer string to
//! Rust through `window.ipc.postMessage`; Rust shows a banner in the page with `evaluate_script`
//! and the page answers that it did. The messages come from a page we do not control, so they are
//! length-limited and parsed strictly.

use std::cell::Cell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use rune::{Waker, WindowHandle};

/// The page of the `webview` scenario and the default of the window.
pub const START_URL: &str = "https://browserleaks.com/webgl";
/// Messages longer than this from the page are dropped.
const MAX_MESSAGE: usize = 4_096;
pub const BANNER_TEXT: &str = "Message from Rust: Battle Rune is embedding this page";
/// Height of the toolbar above the page, in points.
pub const TOOLBAR_H: f32 = 44.0;

/// Runs in every page: reports what the page sees, and defines the banner the app can show.
const INIT_SCRIPT: &str = r#"
(function () {
  function post(message) {
    try { window.ipc.postMessage(JSON.stringify(message)); } catch (e) {}
  }
  function report() {
    var gl = '';
    try {
      var canvas = document.createElement('canvas');
      var ctx = canvas.getContext('webgl') || canvas.getContext('experimental-webgl');
      if (ctx) {
        var info = ctx.getExtension('WEBGL_debug_renderer_info');
        gl = String(info ? ctx.getParameter(info.UNMASKED_RENDERER_WEBGL) : ctx.getParameter(ctx.RENDERER));
      } else { gl = 'no WebGL context'; }
    } catch (e) { gl = 'error'; }
    post({ type: 'info', userAgent: navigator.userAgent, webgl: gl });
  }
  window.__battleBanner = function (text) {
    var banner = document.createElement('div');
    banner.id = 'battle-banner';
    banner.textContent = String(text);
    banner.style.cssText = 'position:fixed;top:0;left:0;right:0;z-index:2147483647;padding:6px 12px;' +
      'background:#2563eb;color:#fff;font:13px -apple-system,sans-serif;text-align:center';
    document.documentElement.appendChild(banner);
    post({ type: 'banner', shown: true });
  };
  if (document.readyState === 'complete') { report(); }
  else { window.addEventListener('load', report); }
})();
"#;

/// What the page reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Info { user_agent: String, webgl: String },
    Banner,
}

/// Parses a message from the page; anything else is ignored.
pub fn parse_message(body: &str) -> Option<Message> {
    if body.len() > MAX_MESSAGE {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let text = |key: &str| {
        value.get(key)?.as_str().map(|s| {
            s.chars()
                .filter(|c| !c.is_control())
                .take(300)
                .collect::<String>()
        })
    };
    match value.get("type")?.as_str()? {
        "info" => Some(Message::Info {
            user_agent: text("userAgent")?,
            webgl: text("webgl")?,
        }),
        "banner" if value.get("shown")?.as_bool()? => Some(Message::Banner),
        _ => None,
    }
}

/// Only web pages are opened in the view: no `file:` or custom schemes.
pub fn allowed_url(url: &str) -> bool {
    url == "about:blank" || url.starts_with("https://") || url.starts_with("http://")
}

enum Event {
    Page { finished: bool, url: String },
    Navigated(String),
    Ipc(String),
}

pub struct WebState {
    #[cfg(target_os = "macos")]
    view: Option<wry::WebView>,
    /// The window the view is a child of: the Web View window, or the main window (the scenario).
    pub host: Option<WindowHandle>,
    pub main: Option<WindowHandle>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    pub waker: Option<Waker>,
    pub window_open: bool,
    /// The web view replaces the page of the main window (the `webview` scenario).
    pub scene: bool,
    pub url: String,
    pub error: Option<String>,
    pub user_agent: Option<String>,
    pub webgl: Option<String>,
    pub rust_to_js_ok: bool,
    pub js_to_rust_ok: bool,
    /// When the view was asked for, and when the page's `load` event arrived.
    pub requested: Option<Instant>,
    pub loaded_at: Option<Instant>,
    pub loading: bool,
    /// Pages finished loading (Back needs one before this).
    pub pages: usize,
    banner_sent: bool,
    /// `[x, y, width, height]` the view covers in its window, written by the views.
    pub area: Cell<Option<[f32; 4]>>,
    applied: Option<[f32; 4]>,
}

impl WebState {
    pub fn new() -> WebState {
        let (tx, rx) = channel();
        WebState {
            #[cfg(target_os = "macos")]
            view: None,
            host: None,
            main: None,
            tx,
            rx,
            waker: None,
            window_open: false,
            scene: false,
            url: START_URL.into(),
            error: None,
            user_agent: None,
            webgl: None,
            rust_to_js_ok: false,
            js_to_rust_ok: false,
            requested: None,
            loaded_at: None,
            loading: false,
            pages: 0,
            banner_sent: false,
            area: Cell::new(None),
            applied: None,
        }
    }

    pub fn has_view(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.view.is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// Drops the view and what the page reported (the window closed).
    pub fn close(&mut self) {
        #[cfg(target_os = "macos")]
        {
            self.view = None;
        }
        self.host = None;
        self.applied = None;
        self.loading = false;
        self.pages = 0;
        self.loaded_at = None;
        self.requested = None;
        self.banner_sent = false;
        self.user_agent = None;
        self.webgl = None;
        self.rust_to_js_ok = false;
        self.js_to_rust_ok = false;
        self.error = None;
        self.url = START_URL.into();
    }

    fn running(&self) -> bool {
        self.window_open || self.scene
    }

    /// Takes what the view's handlers reported, creates the view over its area, follows the
    /// layout, and sends the banner once the page has loaded. True when the toolbar changed.
    pub fn poll(&mut self) -> bool {
        if !self.running() {
            return false;
        }
        let mut changed = false;
        #[cfg(target_os = "macos")]
        if self.view.is_none() && self.error.is_none() {
            let host = if self.scene {
                self.main.clone()
            } else {
                self.host.clone()
            };
            if let (Some(host), Some(area), Some(waker)) =
                (host, self.area.get(), self.waker.clone())
            {
                self.requested.get_or_insert_with(Instant::now);
                match mac::build(&host, area, &self.url, &self.tx, &waker) {
                    Ok(view) => {
                        self.view = Some(view);
                        self.applied = Some(area);
                        self.loading = true;
                        changed = true;
                    }
                    // The native window is not there yet: try again on the next frame.
                    Err(mac::Failed::NotReady) => {}
                    Err(mac::Failed::Wry(error)) => {
                        self.error = Some(error);
                        changed = true;
                    }
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        if self.error.is_none() {
            self.error = Some("The web view is only wired up on macOS.".into());
            changed = true;
        }
        let events: Vec<Event> = self.rx.try_iter().collect();
        changed |= !events.is_empty();
        for event in events {
            match event {
                Event::Page {
                    finished: false,
                    url,
                } => {
                    self.loading = true;
                    self.url = url;
                }
                Event::Page {
                    finished: true,
                    url,
                } => {
                    self.loading = false;
                    self.url = url;
                    self.pages += 1;
                    self.banner_sent = false;
                    self.loaded_at.get_or_insert_with(Instant::now);
                }
                Event::Navigated(url) => self.url = url,
                Event::Ipc(body) => match parse_message(&body) {
                    Some(Message::Info { user_agent, webgl }) => {
                        self.js_to_rust_ok = true;
                        self.user_agent = Some(user_agent);
                        self.webgl = Some(webgl);
                    }
                    Some(Message::Banner) => self.rust_to_js_ok = true,
                    None => {}
                },
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(view) = &self.view {
            if let Some(area) = self.area.get()
                && self.applied != Some(area)
            {
                mac::set_bounds(view, area);
                self.applied = Some(area);
            }
            if self.loaded_at.is_some() && !self.loading && !self.banner_sent {
                self.banner_sent = true;
                let script = format!(
                    "window.__battleBanner && window.__battleBanner({})",
                    serde_json::Value::String(BANNER_TEXT.into())
                );
                let _ = view.evaluate_script(&script);
            }
        }
        changed
    }

    pub fn back(&self) {
        self.script("history.back()");
    }

    pub fn forward(&self) {
        self.script("history.forward()");
    }

    pub fn reload(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(view) = &self.view {
            self.loading = true;
            let _ = view.reload();
        }
    }

    fn script(&self, js: &str) {
        #[cfg(target_os = "macos")]
        if let Some(view) = &self.view {
            let _ = view.evaluate_script(js);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = js;
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::mpsc::Sender;

    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use rune::{Waker, WindowHandle};
    use wry::dpi::{LogicalPosition, LogicalSize, Position, Size};
    use wry::{PageLoadEvent, WebView, WebViewBuilder, WebViewExtMacOS};

    use super::{Event, INIT_SCRIPT, allowed_url};

    fn bounds(area: [f32; 4]) -> wry::Rect {
        wry::Rect {
            position: Position::Logical(LogicalPosition::new(
                f64::from(area[0]),
                f64::from(area[1]),
            )),
            size: Size::Logical(LogicalSize::new(
                f64::from(area[2].max(1.0)),
                f64::from(area[3].max(1.0)),
            )),
        }
    }

    pub fn set_bounds(view: &WebView, area: [f32; 4]) {
        let _ = view.set_bounds(bounds(area));
    }

    pub enum Failed {
        /// Rune has no native window for the handle yet (or any more).
        NotReady,
        Wry(String),
    }

    pub fn build(
        host: &WindowHandle,
        area: [f32; 4],
        url: &str,
        tx: &Sender<Event>,
        waker: &Waker,
    ) -> Result<WebView, Failed> {
        let (ipc_tx, page_tx, nav_tx) = (tx.clone(), tx.clone(), tx.clone());
        let (ipc_waker, page_waker, nav_waker) = (waker.clone(), waker.clone(), waker.clone());
        let builder = WebViewBuilder::new()
            .with_bounds(bounds(area))
            .with_url(url)
            .with_initialization_script(INIT_SCRIPT)
            .with_ipc_handler(move |request| {
                let _ = ipc_tx.send(Event::Ipc(request.body().to_string()));
                ipc_waker();
            })
            .with_on_page_load_handler(move |event, url| {
                let _ = page_tx.send(Event::Page {
                    finished: matches!(event, PageLoadEvent::Finished),
                    url,
                });
                page_waker();
            })
            .with_navigation_handler(move |url| {
                let allowed = allowed_url(&url);
                if allowed {
                    let _ = nav_tx.send(Event::Navigated(url));
                    nav_waker();
                }
                allowed
            });
        // Rune lends the window's raw handle for the length of the call; wry takes the content
        // view from it and keeps its own reference.
        let view = host
            .with_raw_handle(|handle| {
                builder
                    .build_as_child(&handle)
                    .map_err(|e| Failed::Wry(e.to_string()))
            })
            .map_err(|_| Failed::NotReady)??;
        raise_layer(&view);
        Ok(view)
    }

    /// Rune's content layer has `zPosition` 1, so a plain subview (0) is drawn below it and stays
    /// invisible. 2 is the value Rune gives the native views it hosts itself.
    fn raise_layer(view: &WebView) {
        let view = view.webview();
        // SAFETY: a live `NSView` on the UI thread; `layer` may be nil, and a message to nil is
        // skipped by the check.
        unsafe {
            let (): () = msg_send![&*view, setWantsLayer: true];
            let layer: *mut AnyObject = msg_send![&*view, layer];
            if let Some(layer) = layer.as_ref() {
                let (): () = msg_send![layer, setZPosition: 2.0_f64];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_messages_are_parsed_strictly() {
        let info = r#"{"type":"info","userAgent":"Mozilla/5.0 (Mac)","webgl":"Apple M3"}"#;
        assert_eq!(
            parse_message(info),
            Some(Message::Info {
                user_agent: "Mozilla/5.0 (Mac)".into(),
                webgl: "Apple M3".into()
            })
        );
        assert_eq!(
            parse_message(r#"{"type":"banner","shown":true}"#),
            Some(Message::Banner)
        );
        for bad in [
            r#"{"type":"banner","shown":false}"#,
            r#"{"type":"banner"}"#,
            r#"{"type":"info","userAgent":1,"webgl":"x"}"#,
            r#"{"type":"info","userAgent":"x"}"#,
            r#"{"type":"other"}"#,
            "not json",
            "[]",
        ] {
            assert_eq!(parse_message(bad), None, "{bad}");
        }
        let big = format!(
            r#"{{"type":"info","userAgent":"{}","webgl":"x"}}"#,
            "a".repeat(5_000)
        );
        assert_eq!(parse_message(&big), None);
        let long = format!(
            r#"{{"type":"info","userAgent":"{}\u0007x","webgl":"y"}}"#,
            "b".repeat(400)
        );
        let Some(Message::Info { user_agent, .. }) = parse_message(&long) else {
            panic!("parsed");
        };
        assert_eq!(user_agent.len(), 300);
    }

    #[test]
    fn only_web_pages_are_allowed() {
        assert!(allowed_url("https://browserleaks.com/webgl"));
        assert!(allowed_url("http://127.0.0.1:8787/x"));
        assert!(allowed_url("about:blank"));
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "ftp://x", ""] {
            assert!(!allowed_url(bad), "{bad}");
        }
    }
}
