//! The system side of deep links and files: Apple event handlers for `kInternetEventClass` /
//! `kAEGetURL`, which macOS sends when a `battle-cpui://` link is opened and the app's bundle declares
//! the scheme, and for `kCoreEventClass` / `kAEOpenDocuments`, sent for a file opened with the app
//! (Finder, `open -a`, a drop on the Dock icon). Written with `objc2` (cpui has no such events;
//! winit does not forward them). The handlers only queue the request (`instance::push`); the UI
//! thread handles it.

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{AnyThread, class, define_class, msg_send, sel};
    use std::ffi::{CStr, c_char};

    /// `'GURL'` and the direct-object keyword `'----'`.
    const GURL: u32 = u32::from_be_bytes(*b"GURL");
    const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
    /// `'aevt'` and `'odoc'`.
    const CORE_EVENTS: u32 = u32::from_be_bytes(*b"aevt");
    const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");

    /// The UTF-8 text of an `NSString` (null-safe).
    ///
    /// SAFETY: `text` is null or an `NSString`.
    unsafe fn utf8(text: *mut AnyObject) -> Option<String> {
        if text.is_null() {
            return None;
        }
        let utf8: *const c_char = unsafe { msg_send![text, UTF8String] };
        (!utf8.is_null()).then(|| {
            unsafe { CStr::from_ptr(utf8) }
                .to_string_lossy()
                .into_owned()
        })
    }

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

            /// `NSApplicationWillFinishLaunchingNotification`: the point where AppKit has its own
            /// `odoc` handler in place and has not yet delivered the launch's events.
            #[unsafe(method(applicationWillFinishLaunching:))]
            fn will_finish_launching(&self, _notification: &AnyObject) {
                register_open_documents(self);
            }

            #[unsafe(method(handleOpenEvent:withReplyEvent:))]
            fn handle_open_event(&self, event: &AnyObject, _reply: &AnyObject) {
                // SAFETY: `event` is the NSAppleEventDescriptor AppKit passes to the handler; a
                // list of file URLs (or one URL) is the direct object of `odoc`.
                let paths: Vec<String> = unsafe {
                    let list: *mut AnyObject =
                        msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT];
                    if list.is_null() {
                        return;
                    }
                    let count: isize = msg_send![list, numberOfItems];
                    let items: Vec<*mut AnyObject> = if count == 0 {
                        vec![list]
                    } else {
                        (1..=count)
                            .map(|index| msg_send![list, descriptorAtIndex: index])
                            .collect()
                    };
                    items
                        .into_iter()
                        .filter(|item| !item.is_null())
                        .filter_map(|item| {
                            let url: *mut AnyObject = msg_send![item, fileURLValue];
                            if url.is_null() {
                                return None;
                            }
                            utf8(msg_send![url, path])
                        })
                        .collect()
                };
                for path in paths {
                    crate::instance::push(format!("file {path}"));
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
            // `odoc` is registered when the application is about to finish launching.
            let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
            let name: *mut AnyObject = msg_send![
                class!(NSString),
                stringWithUTF8String: c"NSApplicationWillFinishLaunchingNotification".as_ptr()
            ];
            let nil: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![
                center,
                addObserver: &*handler,
                selector: sel!(applicationWillFinishLaunching:),
                name: name,
                object: nil
            ];
        }
        std::mem::forget(handler);
    }

    /// Registers `handler` for `odoc`.
    fn register_open_documents(handler: &UrlHandler) {
        // SAFETY: as in `install`.
        unsafe {
            let manager: *mut AnyObject =
                msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
            let _: () = msg_send![
                manager,
                setEventHandler: handler,
                andSelector: sel!(handleOpenEvent:withReplyEvent:),
                forEventClass: CORE_EVENTS,
                andEventID: OPEN_DOCUMENTS
            ];
        }
    }
}

/// Registers the URL event handler (macOS; nothing elsewhere).
pub fn install() {
    #[cfg(target_os = "macos")]
    mac::install();
}
