//! The web view (View > Web View, Cmd+Shift+W): a `wry` `WKWebView` added as a child view of the
//! window, laid over an empty area of the native layout, with a toolbar of cpui widgets above
//! it. cpui has no web view and exposes no window handle, so the window's content `NSView` is
//! found by the window title (`platform::content_view`) and handed to wry through a small
//! `HasWindowHandle` wrapper. macOS only here.
//!
//! One message each way: the page reports `navigator.userAgent` and the WebGL renderer string to
//! Rust through `window.ipc.postMessage`; Rust shows a banner in the page with `evaluate_script`,
//! and the page answers that it did. The messages come from a page we do not control, so they
//! are length-limited and parsed strictly.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use cpui::{Rect, Waker};

/// The page of the `webview` scenario and the default of the window.
pub const START_URL: &str = "https://browserleaks.com/webgl";
/// Messages longer than this from the page are dropped.
const MAX_MESSAGE: usize = 4_096;
pub const BANNER_TEXT: &str = "Message from Rust: Battle CPUI is embedding this page";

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
    /// Title of the native window the view is added to.
    pub window_title: String,
    #[cfg(target_os = "macos")]
    view: Option<wry::WebView>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    waker: Option<Waker>,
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
    /// Pages finished loading (the Back button needs a page before this one).
    pub pages: usize,
    banner_sent: bool,
    /// The area the view covers, at its latest paint, and the bounds last given to the view.
    pub area: Option<Rect>,
    applied: Option<Rect>,
    /// The web view replaces the page of the main window (the `webview` scenario).
    pub in_main: bool,
}

impl WebState {
    pub fn new() -> WebState {
        let (tx, rx) = channel();
        WebState {
            window_title: "Web View".into(),
            #[cfg(target_os = "macos")]
            view: None,
            tx,
            rx,
            waker: None,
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
            area: None,
            applied: None,
            in_main: false,
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker.get_or_insert(waker);
    }

    pub fn has_view(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.view.is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// Creates the view over `area` once the area is known. Main thread only (it is: `ui`).
    pub fn ensure_view(&mut self) {
        #[cfg(target_os = "macos")]
        {
            if self.view.is_some() || self.error.is_some() {
                return;
            }
            let (Some(area), Some(waker)) = (self.area, self.waker.clone()) else {
                return;
            };
            self.requested.get_or_insert_with(Instant::now);
            match mac::build(&self.window_title, area, &self.url, &self.tx, &waker) {
                Ok(view) => {
                    self.view = Some(view);
                    self.applied = Some(area);
                    self.loading = true;
                }
                Err(error) => self.error = Some(error),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.error = Some("The web view is only wired up on macOS.".into());
        }
    }

    /// Takes what the view's handlers reported, follows the layout, and sends the banner once the
    /// page has loaded.
    pub fn poll(&mut self) {
        let events: Vec<Event> = self.rx.try_iter().collect();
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
            if let Some(area) = self.area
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
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use std::sync::mpsc::Sender;

    use cpui::{Rect, Waker};
    use raw_window_handle::{
        AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
    };
    use wry::dpi::{LogicalPosition, LogicalSize, Position, Size};
    use wry::{PageLoadEvent, WebView, WebViewBuilder};

    use super::{Event, INIT_SCRIPT, allowed_url};

    /// The content `NSView` of a window, as a window handle for wry.
    struct ContentView(NonNull<c_void>);

    impl HasWindowHandle for ContentView {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let raw = RawWindowHandle::AppKit(AppKitWindowHandle::new(self.0));
            // SAFETY: the pointer is the window's live content view, found on the main thread
            // just before this call, and the handle is used only while building the web view.
            Ok(unsafe { WindowHandle::borrow_raw(raw) })
        }
    }

    fn bounds(area: Rect) -> wry::Rect {
        wry::Rect {
            position: Position::Logical(LogicalPosition::new(f64::from(area.x), f64::from(area.y))),
            size: Size::Logical(LogicalSize::new(
                f64::from(area.w.max(1.0)),
                f64::from(area.h.max(1.0)),
            )),
        }
    }

    pub fn set_bounds(view: &WebView, area: Rect) {
        let _ = view.set_bounds(bounds(area));
    }

    pub fn build(
        title: &str,
        area: Rect,
        url: &str,
        tx: &Sender<Event>,
        waker: &Waker,
    ) -> Result<WebView, String> {
        let address = crate::platform::content_view(title)
            .ok_or("The window to embed the page in was not found.")?;
        let view = NonNull::new(address as *mut c_void).ok_or("The window has no content view.")?;
        let handle = ContentView(view);
        let (ipc_tx, page_tx, nav_tx) = (tx.clone(), tx.clone(), tx.clone());
        let (ipc_waker, page_waker, nav_waker) = (waker.clone(), waker.clone(), waker.clone());
        WebViewBuilder::new()
            .with_bounds(bounds(area))
            .with_url(url)
            .with_initialization_script(INIT_SCRIPT)
            .with_ipc_handler(move |request| {
                let _ = ipc_tx.send(Event::Ipc(request.body().to_string()));
                ipc_waker.wake();
            })
            .with_on_page_load_handler(move |event, url| {
                let _ = page_tx.send(Event::Page {
                    finished: matches!(event, PageLoadEvent::Finished),
                    url,
                });
                page_waker.wake();
            })
            .with_navigation_handler(move |url| {
                let allowed = allowed_url(&url);
                if allowed {
                    let _ = nav_tx.send(Event::Navigated(url));
                    nav_waker.wake();
                }
                allowed
            })
            .build_as_child(&handle)
            .map_err(|error| error.to_string())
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
        // Wrong types, missing fields, unknown kinds, junk and oversize messages are dropped.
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
        // Long strings are cut and control characters removed.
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
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "battle-cpui://row/1",
            "data:text/html,x",
        ] {
            assert!(!allowed_url(bad), "{bad}");
        }
    }

    #[test]
    fn page_events_and_messages_update_the_state() {
        let mut state = WebState::new();
        state
            .tx
            .send(Event::Page {
                finished: false,
                url: "https://a.test/".into(),
            })
            .unwrap();
        state.poll();
        assert!(state.loading && state.url == "https://a.test/");
        state
            .tx
            .send(Event::Ipc(
                r#"{"type":"info","userAgent":"UA","webgl":"GPU"}"#.into(),
            ))
            .unwrap();
        state
            .tx
            .send(Event::Ipc(r#"{"type":"banner","shown":true}"#.into()))
            .unwrap();
        state
            .tx
            .send(Event::Page {
                finished: true,
                url: "https://a.test/".into(),
            })
            .unwrap();
        state.poll();
        assert!(!state.loading && state.pages == 1 && state.loaded_at.is_some());
        assert!(state.js_to_rust_ok && state.rust_to_js_ok);
        assert_eq!(
            (state.user_agent.as_deref(), state.webgl.as_deref()),
            (Some("UA"), Some("GPU"))
        );
    }
}
