//! What macOS asked this launch to open, read without starting the UI framework.
//!
//! With two copies of the app on the machine, Launch Services may start the copy that is not
//! running for a link or a file. That process finds the running one and exits, but the link comes
//! as an Apple event, not as an argument, so it has to be read first (KI-164). The caller then
//! passes it on in its own way. Only for a process that is about to exit: it runs AppKit's event
//! loop for a moment and replaces the Apple event handlers.

/// A link or a file the system asked this process to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// The link, or the `file://` URL of the file.
    pub url: String,
    /// The path, for a file.
    pub path: Option<String>,
}

/// Waits for the event that says why the app was launched and returns what it should open; empty
/// for a plain launch, outside a bundle and on other systems. Main thread only.
pub fn take() -> Vec<Opened> {
    #[cfg(target_os = "macos")]
    if std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/")) {
        return mac::take();
    }
    Vec::new()
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, c_char};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{AnyThread, class, define_class, msg_send, sel};

    use super::Opened;

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    /// The launch event comes within some 100 ms. A process that Launch Services did not start
    /// gets none and waits this long.
    const TIMEOUT: Duration = Duration::from_millis(600);

    const fn code(text: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*text)
    }

    /// `None` until the launch event came.
    static OPENED: Mutex<Option<Vec<Opened>>> = Mutex::new(None);

    /// SAFETY: `text` is null or an `NSString`.
    unsafe fn utf8(text: *mut AnyObject) -> Option<String> {
        if text.is_null() {
            return None;
        }
        let bytes: *const c_char = unsafe { msg_send![text, UTF8String] };
        (!bytes.is_null()).then(|| {
            unsafe { CStr::from_ptr(bytes) }
                .to_string_lossy()
                .into_owned()
        })
    }

    /// One item of an event's direct object: a file, or the text of a link.
    ///
    /// SAFETY: `item` is an `NSAppleEventDescriptor`.
    unsafe fn opened(item: *mut AnyObject, files: bool) -> Option<Opened> {
        unsafe {
            if !files {
                let url = utf8(msg_send![item, stringValue])?;
                return Some(Opened { url, path: None });
            }
            let file: *mut AnyObject = msg_send![item, fileURLValue];
            if file.is_null() {
                return None;
            }
            Some(Opened {
                url: utf8(msg_send![file, absoluteString])?,
                path: Some(utf8(msg_send![file, path])?),
            })
        }
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "BattleLaunchEvents"]
        struct Handler;

        impl Handler {
            #[unsafe(method(handleEvent:withReplyEvent:))]
            fn handle(&self, event: &AnyObject, _reply: &AnyObject) {
                // SAFETY: `event` is the NSAppleEventDescriptor AppKit passes to the handler. The
                // direct object is a text, a file URL, or a list of them; `oapp` has none.
                let items: Vec<Opened> = unsafe {
                    let id: u32 = msg_send![event, eventID];
                    let object: *mut AnyObject =
                        msg_send![event, paramDescriptorForKeyword: code(b"----")];
                    let files = id == code(b"odoc");
                    if object.is_null() || id == code(b"oapp") {
                        Vec::new()
                    } else {
                        let count: isize = msg_send![object, numberOfItems];
                        if count == 0 {
                            opened(object, files).into_iter().collect()
                        } else {
                            (1..=count)
                                .map(|n| msg_send![object, descriptorAtIndex: n])
                                .filter(|item: &*mut AnyObject| !item.is_null())
                                .filter_map(|item| opened(item, files))
                                .collect()
                        }
                    }
                };
                if let Ok(mut slot) = OPENED.lock() {
                    slot.get_or_insert_with(Vec::new).extend(items);
                }
            }
        }
    );

    fn register(handler: &Handler) {
        let events = [(b"GURL", b"GURL"), (b"aevt", b"odoc"), (b"aevt", b"oapp")];
        for (class, id) in events {
            // SAFETY: documented AppKit calls; the selector exists on `Handler`.
            unsafe {
                let manager: *mut AnyObject =
                    msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
                let _: () = msg_send![
                    manager,
                    setEventHandler: handler,
                    andSelector: sel!(handleEvent:withReplyEvent:),
                    forEventClass: code(class),
                    andEventID: code(id)
                ];
            }
        }
    }

    pub fn take() -> Vec<Opened> {
        // SAFETY: documented AppKit calls, on the main thread. `finishLaunching` installs AppKit's
        // own handlers, so ours are registered before it (an event it delivers) and after it.
        unsafe {
            let handler: Retained<Handler> = msg_send![Handler::alloc(), init];
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            register(&handler);
            let _: () = msg_send![app, finishLaunching];
            register(&handler);
            let mode: *mut AnyObject = msg_send![
                class!(NSString),
                stringWithUTF8String: c"kCFRunLoopDefaultMode".as_ptr()
            ];
            let end = Instant::now() + TIMEOUT;
            while Instant::now() < end && OPENED.lock().is_ok_and(|slot| slot.is_none()) {
                let until: *mut AnyObject =
                    msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.05f64];
                let event: *mut AnyObject = msg_send![
                    app,
                    nextEventMatchingMask: u64::MAX,
                    untilDate: until,
                    inMode: mode,
                    dequeue: true
                ];
                if !event.is_null() {
                    let _: () = msg_send![app, sendEvent: event];
                }
            }
            // AppKit does not retain the handler; the process exits soon.
            std::mem::forget(handler);
        }
        OPENED
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .unwrap_or_default()
    }
}
