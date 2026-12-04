//! The system side of deep links: an Apple event handler for `kInternetEventClass` /
//! `kAEGetURL`, which macOS sends when a `battle://` link is opened and the app's bundle declares
//! the scheme. Written with `objc2` (cpui has no URL events; winit does not forward them). The
//! handler only queues the URL (`instance::push`); the UI thread handles it.

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{AnyThread, class, define_class, msg_send, sel};
    use std::ffi::{CStr, c_char};

    /// `'GURL'` and the direct-object keyword `'----'`.
    const GURL: u32 = u32::from_be_bytes(*b"GURL");
    const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "BattleUrlHandler"]
        struct UrlHandler;

        impl UrlHandler {
            #[unsafe(method(handleUrlEvent:withReplyEvent:))]
            fn handle_url_event(&self, event: &AnyObject, _reply: &AnyObject) {
                // SAFETY: `event` is the NSAppleEventDescriptor AppKit passes to the handler.
                let url = unsafe {
                    let descriptor: *mut AnyObject =
                        msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT];
                    if descriptor.is_null() {
                        return;
                    }
                    let text: *mut AnyObject = msg_send![descriptor, stringValue];
                    if text.is_null() {
                        return;
                    }
                    let utf8: *const c_char = msg_send![text, UTF8String];
                    if utf8.is_null() {
                        return;
                    }
                    CStr::from_ptr(utf8).to_string_lossy().into_owned()
                };
                if crate::instance::parse_link(&url).is_some() {
                    crate::instance::push(format!("open {url}"));
                }
            }
        }
    );

    /// Registers the handler. Main thread, before the event loop starts, so a link that launched
    /// the app is not missed. The handler object is kept alive for the life of the process.
    pub fn install() {
        let handler: Retained<UrlHandler> = unsafe { msg_send![UrlHandler::alloc(), init] };
        // SAFETY: `sharedAppleEventManager` and `setEventHandler:andSelector:forEventClass:
        // andEventID:` are documented AppKit calls; the selector exists on the handler class.
        unsafe {
            let manager: *mut AnyObject =
                msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
            let _: () = msg_send![
                manager,
                setEventHandler: &*handler,
                andSelector: sel!(handleUrlEvent:withReplyEvent:),
                forEventClass: GURL,
                andEventID: GURL
            ];
        }
        std::mem::forget(handler);
    }
}

/// Registers the URL event handler (macOS; nothing elsewhere).
pub fn install() {
    #[cfg(target_os = "macos")]
    mac::install();
}
