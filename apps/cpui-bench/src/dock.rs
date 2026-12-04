//! Dock integration (macOS): the badge with the number of open child windows, and the Dock menu
//! with "Open Window". cpui and winit offer neither: the badge is `NSApp.dockTile`, and the menu is
//! made by adding `applicationDockMenu:` to the application delegate's class at run time (winit
//! owns the delegate, so there is no place to implement it). "Launch at login" is in `login.rs`.

use std::sync::mpsc::Sender;

use cpui::Waker;

use crate::cmd::Cmd;

/// Title of the Dock menu's item.
pub const MENU_ITEM: &str = "Open Window";

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, CString, c_char};
    use std::sync::Mutex;
    use std::sync::mpsc::Sender;

    use cpui::Waker;
    use objc2::ffi::class_addMethod;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool, NSObject, Sel};
    use objc2::{AnyThread, class, define_class, msg_send, sel};

    use crate::cmd::Cmd;

    /// Where the menu item's action sends its command.
    static TARGET: Mutex<Option<(Sender<Cmd>, Waker)>> = Mutex::new(None);

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "BattleDockTarget"]
        struct DockTarget;

        impl DockTarget {
            #[unsafe(method(openChild:))]
            fn open_child(&self, _sender: &AnyObject) {
                if let Ok(target) = TARGET.lock()
                    && let Some((commands, waker)) = target.as_ref()
                {
                    let _ = commands.send(Cmd::OpenChild);
                    waker.wake();
                }
            }
        }
    );

    fn string(text: &str) -> *mut AnyObject {
        let c = CString::new(text).unwrap_or_default();
        // SAFETY: `stringWithUTF8String:` copies the bytes into an autoreleased NSString.
        unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
    }

    /// The method the Dock calls on the delegate when the user opens the Dock menu: a menu with
    /// one item, "Open Window".
    extern "C" fn dock_menu(
        _this: *mut AnyObject,
        _cmd: Sel,
        _app: *mut AnyObject,
    ) -> *mut AnyObject {
        // SAFETY: plain AppKit object creation on the main thread (the Dock menu is requested
        // there); the target is a leaked instance of our class, so the item's weak target stays
        // valid; the menu is returned autoreleased as the method's contract says.
        unsafe {
            let menu: Retained<AnyObject> = msg_send![class!(NSMenu), new];
            let item: *mut AnyObject = msg_send![
                &*menu,
                addItemWithTitle: string(super::MENU_ITEM),
                action: sel!(openChild:),
                keyEquivalent: string("")
            ];
            let target: Retained<DockTarget> = msg_send![DockTarget::alloc(), init];
            let _: () = msg_send![item, setTarget: &*target];
            std::mem::forget(target);
            Retained::autorelease_return(menu)
        }
    }

    /// Adds `applicationDockMenu:` to the application delegate's class. Returns whether it is
    /// there afterwards. Main thread, after the event loop created the delegate.
    pub fn install_menu(commands: Sender<Cmd>, waker: Waker) -> bool {
        if let Ok(mut target) = TARGET.lock() {
            *target = Some((commands, waker));
        }
        // SAFETY: documented runtime calls: the delegate's class is looked up from the live
        // delegate, and the method is added with the type encoding `@@:@` (returns an object,
        // takes self, the selector and the application). `class_addMethod` does nothing and
        // returns NO when the class already has the method, which is what we want twice.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let delegate: *mut AnyObject = msg_send![app, delegate];
            if delegate.is_null() {
                return false;
            }
            let class: *mut AnyObject = msg_send![delegate, class];
            let types = c"@@:@";
            let imp: unsafe extern "C-unwind" fn() = std::mem::transmute(
                dock_menu as extern "C" fn(*mut AnyObject, Sel, *mut AnyObject) -> *mut AnyObject,
            );
            let _ = class_addMethod(
                class.cast(),
                sel!(applicationDockMenu:),
                imp,
                types.as_ptr(),
            );
            let responds: Bool =
                msg_send![delegate, respondsToSelector: sel!(applicationDockMenu:)];
            responds.as_bool()
        }
    }

    /// Titles of the items the delegate's Dock menu would show (what the Dock asks for).
    pub fn menu_titles() -> Vec<String> {
        // SAFETY: calls the method added by `install_menu` on the live delegate, then reads
        // titles from the returned menu; every object is null-checked.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let delegate: *mut AnyObject = msg_send![app, delegate];
            if delegate.is_null() {
                return Vec::new();
            }
            let responds: Bool =
                msg_send![delegate, respondsToSelector: sel!(applicationDockMenu:)];
            if !responds.as_bool() {
                return Vec::new();
            }
            let menu: *mut AnyObject = msg_send![delegate, applicationDockMenu: app];
            if menu.is_null() {
                return Vec::new();
            }
            let count: usize = msg_send![menu, numberOfItems];
            (0..count)
                .filter_map(|index| {
                    let item: *mut AnyObject = msg_send![menu, itemAtIndex: index as isize];
                    let title: *mut AnyObject = msg_send![item, title];
                    let utf8: *const c_char = msg_send![title, UTF8String];
                    (!utf8.is_null()).then(|| CStr::from_ptr(utf8).to_string_lossy().into_owned())
                })
                .collect()
        }
    }

    /// Sets the badge on the Dock icon; `None` or an empty string removes it.
    pub fn set_badge(label: Option<&str>) {
        // SAFETY: `dockTile` and `setBadgeLabel:` are documented; `nil` clears the badge.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let tile: *mut AnyObject = msg_send![app, dockTile];
            if tile.is_null() {
                return;
            }
            let text: *mut AnyObject = match label {
                Some(label) if !label.is_empty() => string(label),
                _ => std::ptr::null_mut(),
            };
            let _: () = msg_send![tile, setBadgeLabel: text];
        }
    }

    /// The badge as the Dock tile holds it.
    pub fn badge() -> Option<String> {
        // SAFETY: as above, read only.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let tile: *mut AnyObject = msg_send![app, dockTile];
            if tile.is_null() {
                return None;
            }
            let label: *mut AnyObject = msg_send![tile, badgeLabel];
            if label.is_null() {
                return None;
            }
            let utf8: *const c_char = msg_send![label, UTF8String];
            (!utf8.is_null()).then(|| CStr::from_ptr(utf8).to_string_lossy().into_owned())
        }
    }
}

/// Adds the Dock menu (macOS). Returns whether the delegate answers `applicationDockMenu:`.
pub fn install_menu(commands: Sender<Cmd>, waker: Waker) -> bool {
    #[cfg(target_os = "macos")]
    return mac::install_menu(commands, waker);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (commands, waker);
        false
    }
}

/// Titles of the Dock menu's items, as the delegate returns them (empty without the menu).
pub fn menu_titles() -> Vec<String> {
    #[cfg(target_os = "macos")]
    return mac::menu_titles();
    #[cfg(not(target_os = "macos"))]
    Vec::new()
}

/// Puts `count` on the Dock icon, or removes the badge for 0.
pub fn set_badge(count: usize) {
    #[cfg(target_os = "macos")]
    mac::set_badge((count > 0).then(|| count.to_string()).as_deref());
    #[cfg(not(target_os = "macos"))]
    let _ = count;
}

/// The Dock badge as it is now.
pub fn badge() -> Option<String> {
    #[cfg(target_os = "macos")]
    return mac::badge();
    #[cfg(not(target_os = "macos"))]
    None
}
