//! Platform code GPUI 0.2.2 does not offer: hiding the native traffic lights of a frameless
//! window and starting a native window drag from a custom titlebar. macOS only; other
//! platforms use `Window::start_window_move` or have nothing to do.

use gpui::Window;

#[cfg(target_os = "macos")]
mod mac {
    use gpui::Window;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{class, msg_send};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    /// The content `NSView` of a GPUI window, from the raw AppKit handle.
    fn ns_view(window: &Window) -> Option<*mut AnyObject> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return None;
        };
        Some(handle.ns_view.as_ptr().cast::<AnyObject>())
    }

    /// The `NSWindow` behind a GPUI window, via the raw AppKit view handle.
    fn ns_window(window: &Window) -> Option<*mut AnyObject> {
        let view = ns_view(window)?;
        // SAFETY: `view` is the live NSView of this window; `-window` returns its NSWindow.
        let ns_window: *mut AnyObject = unsafe { msg_send![view, window] };
        (!ns_window.is_null()).then_some(ns_window)
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn window_number(window: &Window) -> Option<i64> {
        let ns_window = ns_window(window)?;
        // SAFETY: `windowNumber` is a plain getter on a live NSWindow.
        let number: isize = unsafe { msg_send![ns_window, windowNumber] };
        Some(number as i64)
    }

    /// Adds one window to the Window menu, under the title it has now.
    #[cfg_attr(test, allow(dead_code))]
    fn list_window(app: *mut AnyObject, window: *mut AnyObject) {
        // SAFETY: both pointers are live AppKit objects; `title` is a plain getter.
        unsafe {
            let title: *mut AnyObject = msg_send![window, title];
            let length: usize = msg_send![title, length];
            let excluded: bool = msg_send![window, isExcludedFromWindowsMenu];
            // The tray icon's NSStatusBarWindow is titled "Item-0" and cannot become main.
            let can_be_main: bool = msg_send![window, canBecomeMainWindow];
            if length == 0 || excluded || !can_be_main {
                return;
            }
            let _: () = msg_send![
                app,
                addWindowsItem: window,
                title: title,
                filename: objc2::runtime::Bool::NO
            ];
        }
    }

    /// Lists every open window in the Window menu. AppKit does not do it for GPUI Fast windows
    /// (the title is set before the window is shown), and `set_menus` swaps in a new menu that
    /// starts without the list.
    #[cfg_attr(test, allow(dead_code))]
    pub fn refresh_windows_menu() {
        // SAFETY: plain getters on live AppKit objects; the array holds NSWindows.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let windows: *mut AnyObject = msg_send![app, windows];
            let count: usize = msg_send![windows, count];
            for index in 0..count {
                let window: *mut AnyObject = msg_send![windows, objectAtIndex: index];
                let visible: bool = msg_send![window, isVisible];
                let minimized: bool = msg_send![window, isMiniaturized];
                if visible || minimized {
                    list_window(app, window);
                }
            }
        }
    }

    /// `NSScreen.maximumFramesPerSecond` of the screen the window is on.
    #[cfg_attr(test, allow(dead_code))]
    pub fn refresh_hz(window: &Window) -> Option<f64> {
        let ns_window = ns_window(window)?;
        // SAFETY: plain getters on live AppKit objects; the screen is checked for null.
        unsafe {
            let screen: *mut AnyObject = msg_send![ns_window, screen];
            if screen.is_null() {
                return None;
            }
            let hz: isize = msg_send![screen, maximumFramesPerSecond];
            (hz > 0).then_some(hz as f64)
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn hide_traffic_lights(window: &Window) -> bool {
        let Some(ns_window) = ns_window(window) else {
            return false;
        };
        // NSWindowCloseButton = 0, NSWindowMiniaturizeButton = 1, NSWindowZoomButton = 2.
        for kind in 0isize..3 {
            // SAFETY: standard AppKit calls on the main thread with valid receivers.
            unsafe {
                let button: *mut AnyObject = msg_send![ns_window, standardWindowButton: kind];
                if !button.is_null() {
                    let _: () = msg_send![button, setHidden: true];
                }
            }
        }
        true
    }

    /// The current `NSApp.activationPolicy`: 0 Regular, 1 Accessory, 2 Prohibited.
    #[cfg_attr(test, allow(dead_code))]
    pub fn activation_policy() -> Option<isize> {
        let application = AnyClass::get(c"NSApplication")?;
        // SAFETY: plain getter on the shared application, main thread.
        unsafe {
            let shared: *mut AnyObject = msg_send![application, sharedApplication];
            Some(msg_send![shared, activationPolicy])
        }
    }

    /// True while the Option key is held (`NSEvent.modifierFlags`).
    #[cfg_attr(test, allow(dead_code))]
    pub fn option_key_down() -> bool {
        let Some(event) = AnyClass::get(c"NSEvent") else {
            return false;
        };
        // SAFETY: class method with no arguments, callable from any thread.
        let flags: usize = unsafe { msg_send![event, modifierFlags] };
        // NSEventModifierFlagOption = 1 << 19.
        flags & (1 << 19) != 0
    }

    /// A point as AppKit passes it (`NSPoint`).
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NsPoint {
        x: f64,
        y: f64,
    }

    // SAFETY: the layout and the encoding match `CGPoint` (two doubles).
    unsafe impl objc2::Encode for NsPoint {
        const ENCODING: objc2::Encoding =
            objc2::Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }

    /// A size and a rectangle as AppKit passes them (`NSSize`, `NSRect`).
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NsSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NsRect {
        origin: NsPoint,
        size: NsSize,
    }

    // SAFETY: layouts and encodings match `CGSize` and `CGRect`.
    unsafe impl objc2::Encode for NsSize {
        const ENCODING: objc2::Encoding =
            objc2::Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
    }

    unsafe impl objc2::Encode for NsRect {
        const ENCODING: objc2::Encoding =
            objc2::Encoding::Struct("CGRect", &[NsPoint::ENCODING, NsSize::ENCODING]);
    }

    /// `NSDragOperationCopy`: the only operation a dragged file offers.
    extern "C-unwind" fn drag_operation_mask(
        _this: &AnyObject,
        _cmd: objc2::runtime::Sel,
        _session: *mut AnyObject,
        _context: isize,
    ) -> usize {
        1
    }

    /// The object that stands in as `NSDraggingSource` for every drag (one instance, never freed).
    fn drag_source() -> Option<*mut AnyObject> {
        use objc2::rc::Retained;
        use objc2::runtime::ClassBuilder;
        use std::sync::OnceLock;
        static SOURCE: OnceLock<usize> = OnceLock::new();
        let address = SOURCE.get_or_init(|| {
            let Some(mut builder) = AnyClass::get(c"NSObject")
                .and_then(|root| ClassBuilder::new(c"BattleDragSource", root))
            else {
                return 0;
            };
            // SAFETY: the signature matches `draggingSession:sourceOperationMaskForDraggingContext:`
            // (an object, an integer, returning an unsigned integer).
            unsafe {
                builder.add_method(
                    objc2::sel!(draggingSession:sourceOperationMaskForDraggingContext:),
                    drag_operation_mask as extern "C-unwind" fn(_, _, _, _) -> _,
                );
            }
            let class = builder.register();
            // SAFETY: `new` on a registered NSObject subclass.
            let source: Retained<AnyObject> = unsafe { msg_send![class, new] };
            Retained::into_raw(source) as usize
        });
        (*address != 0).then_some(*address as *mut AnyObject)
    }

    /// Starts dragging the file at `path` out of the window (`beginDraggingSessionWithItems:`),
    /// with its Finder icon under the pointer at `(x, y_from_top)`. Call from a mouse event
    /// handler: AppKit needs the current mouse event to start the session.
    #[cfg_attr(test, allow(dead_code))]
    pub fn drag_file(window: &Window, path: &str, x: f64, y_from_top: f64) -> bool {
        use objc2::rc::Retained;
        use std::ffi::CString;
        let Some(view) = ns_view(window) else {
            return false;
        };
        let (Some(application), Some(string), Some(url), Some(item), Some(workspace), Some(array)) = (
            AnyClass::get(c"NSApplication"),
            AnyClass::get(c"NSString"),
            AnyClass::get(c"NSURL"),
            AnyClass::get(c"NSDraggingItem"),
            AnyClass::get(c"NSWorkspace"),
            AnyClass::get(c"NSArray"),
        ) else {
            return false;
        };
        let (Ok(path), Some(source)) = (CString::new(path), drag_source()) else {
            return false;
        };
        // SAFETY: AppKit calls on the main thread from a mouse handler with valid receivers;
        // every returned object is checked for null before it is used.
        unsafe {
            let shared: *mut AnyObject = msg_send![application, sharedApplication];
            let event: *mut AnyObject = msg_send![shared, currentEvent];
            if event.is_null() {
                return false;
            }
            let path: *mut AnyObject = msg_send![string, stringWithUTF8String: path.as_ptr()];
            let url: *mut AnyObject = msg_send![url, fileURLWithPath: path];
            if path.is_null() || url.is_null() {
                return false;
            }
            let item: Retained<AnyObject> =
                msg_send![msg_send![item, alloc], initWithPasteboardWriter: url];
            let workspace: *mut AnyObject = msg_send![workspace, sharedWorkspace];
            let icon: *mut AnyObject = msg_send![workspace, iconForFile: path];
            let flipped: bool = msg_send![view, isFlipped];
            let bounds: NsRect = msg_send![view, bounds];
            let y = if flipped {
                y_from_top
            } else {
                bounds.size.height - y_from_top
            };
            let frame = NsRect {
                origin: NsPoint {
                    x: x - 16.0,
                    y: y - 16.0,
                },
                size: NsSize {
                    width: 32.0,
                    height: 32.0,
                },
            };
            let _: () = msg_send![&*item, setDraggingFrame: frame, contents: icon];
            let items: *mut AnyObject = msg_send![array, arrayWithObject: &*item];
            let session: *mut AnyObject =
                msg_send![view, beginDraggingSessionWithItems: items, event: event, source: source];
            !session.is_null()
        }
    }

    /// Posts a left mouse down and up to the application's event queue, at `(x, y)` in window
    /// coordinates (origin at the top left). AppKit then delivers them to the window like a
    /// real click, so the framework's own event path runs (`input-latency`).
    #[cfg_attr(test, allow(dead_code))]
    pub fn post_click(window: &Window, x: f64, y_from_top: f64, height: f64) -> bool {
        let Some(number) = window_number(window) else {
            return false;
        };
        let (Some(event_class), Some(application), Some(process)) = (
            AnyClass::get(c"NSEvent"),
            AnyClass::get(c"NSApplication"),
            AnyClass::get(c"NSProcessInfo"),
        ) else {
            return false;
        };
        let location = NsPoint {
            x,
            y: height - y_from_top,
        };
        // SAFETY: class methods with matching argument types; the events are autoreleased and
        // retained by the event queue.
        unsafe {
            let info: *mut AnyObject = msg_send![process, processInfo];
            let uptime: f64 = msg_send![info, systemUptime];
            let shared: *mut AnyObject = msg_send![application, sharedApplication];
            // NSEventTypeLeftMouseDown = 1, NSEventTypeLeftMouseUp = 2.
            for (kind, number_of_event) in [(1usize, 0isize), (2usize, 1isize)] {
                let event: *mut AnyObject = msg_send![
                    event_class,
                    mouseEventWithType: kind,
                    location: location,
                    modifierFlags: 0usize,
                    timestamp: uptime,
                    windowNumber: number as isize,
                    context: std::ptr::null_mut::<AnyObject>(),
                    eventNumber: number_of_event,
                    clickCount: 1isize,
                    pressure: 1.0f32
                ];
                if event.is_null() {
                    return false;
                }
                let _: () = msg_send![shared, postEvent: event, atStart: false];
            }
        }
        true
    }

    #[cfg_attr(test, allow(dead_code))]
    /// `NSColor.controlAccentColor` converted to sRGB, as `(red, green, blue)` in 0 to 1.
    pub fn accent() -> Option<(f32, f32, f32)> {
        let color_class = AnyClass::get(c"NSColor")?;
        let space_class = AnyClass::get(c"NSColorSpace")?;
        let (mut red, mut green, mut blue, mut alpha) = (0f64, 0f64, 0f64, 0f64);
        // SAFETY: class getters and conversions on AppKit objects; the converted color is
        // checked for null before it is read.
        unsafe {
            let color: *mut AnyObject = msg_send![color_class, controlAccentColor];
            let srgb: *mut AnyObject = msg_send![space_class, sRGBColorSpace];
            if color.is_null() || srgb.is_null() {
                return None;
            }
            let converted: *mut AnyObject = msg_send![color, colorUsingColorSpace: srgb];
            if converted.is_null() {
                return None;
            }
            let _: () = msg_send![
                converted,
                getRed: &mut red,
                green: &mut green,
                blue: &mut blue,
                alpha: &mut alpha
            ];
        }
        Some((red as f32, green as f32, blue as f32))
    }

    #[cfg_attr(test, allow(dead_code))]
    /// `NSWorkspace.accessibilityDisplayShouldIncreaseContrast`.
    pub fn increase_contrast() -> bool {
        let Some(workspace) = AnyClass::get(c"NSWorkspace") else {
            return false;
        };
        // SAFETY: plain getters on the shared workspace.
        unsafe {
            let shared: *mut AnyObject = msg_send![workspace, sharedWorkspace];
            msg_send![shared, accessibilityDisplayShouldIncreaseContrast]
        }
    }

    /// The system setting "Reduce motion" (macOS Accessibility > Display).
    #[cfg_attr(test, allow(dead_code))]
    pub fn reduce_motion() -> bool {
        let Some(workspace) = AnyClass::get(c"NSWorkspace") else {
            return false;
        };
        // SAFETY: plain getters on the shared workspace.
        unsafe {
            let shared: *mut AnyObject = msg_send![workspace, sharedWorkspace];
            msg_send![shared, accessibilityDisplayShouldReduceMotion]
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    /// `NSScroller.preferredScrollerStyle` is legacy (0): System Settings > "Show scroll bars" is
    /// "Always", or a mouse is connected and it is "Automatic". The style 1 is overlay.
    pub fn scrollers_always_visible() -> bool {
        let Some(class) = AnyClass::get(c"NSScroller") else {
            return false;
        };
        // SAFETY: a class getter with no arguments.
        let style: isize = unsafe { msg_send![class, preferredScrollerStyle] };
        style == 0
    }

    /// The Dock tile badge (`NSApp.dockTile.badgeLabel`); `None` clears it.
    #[cfg_attr(test, allow(dead_code))]
    pub fn set_dock_badge(label: Option<&str>) {
        let (Some(application), Some(string_class)) =
            (AnyClass::get(c"NSApplication"), AnyClass::get(c"NSString"))
        else {
            return;
        };
        let text = std::ffi::CString::new(label.unwrap_or("")).unwrap_or_default();
        // SAFETY: AppKit calls on the main thread (the view's update runs there); the NSString
        // is autoreleased and `setBadgeLabel:` copies it.
        unsafe {
            let shared: *mut AnyObject = msg_send![application, sharedApplication];
            let tile: *mut AnyObject = msg_send![shared, dockTile];
            let value: *mut AnyObject = if label.is_some() {
                msg_send![string_class, stringWithUTF8String: text.as_ptr()]
            } else {
                std::ptr::null_mut()
            };
            let _: () = msg_send![tile, setBadgeLabel: value];
        }
    }

    pub fn show_about_panel() {
        let Some(application) = AnyClass::get(c"NSApplication") else {
            return;
        };
        // SAFETY: AppKit call on the main thread (invoked from an action handler).
        unsafe {
            let shared: *mut AnyObject = msg_send![application, sharedApplication];
            let _: () =
                msg_send![shared, orderFrontStandardAboutPanel: std::ptr::null_mut::<AnyObject>()];
        }
    }

    pub fn bring_all_to_front() {
        let Some(application) = AnyClass::get(c"NSApplication") else {
            return;
        };
        // SAFETY: as above.
        unsafe {
            let shared: *mut AnyObject = msg_send![application, sharedApplication];
            let _: () = msg_send![shared, arrangeInFront: std::ptr::null_mut::<AnyObject>()];
        }
    }

    /// Registers the submenu titled "Help" as NSApp's help menu, which makes AppKit add the
    /// system search field to it. GPUI 0.2.2 only does this kind of registration for "Window".
    pub fn set_help_menu() {
        let Some(application) = AnyClass::get(c"NSApplication") else {
            return;
        };
        // SAFETY: as above; every pointer is checked for null before it is used.
        unsafe {
            let shared: *mut AnyObject = msg_send![application, sharedApplication];
            let main_menu: *mut AnyObject = msg_send![shared, mainMenu];
            if main_menu.is_null() {
                return;
            }
            let Some(string_class) = AnyClass::get(c"NSString") else {
                return;
            };
            let help: *mut AnyObject =
                msg_send![string_class, stringWithUTF8String: c"Help".as_ptr()];
            let count: isize = msg_send![main_menu, numberOfItems];
            for index in 0..count {
                let item: *mut AnyObject = msg_send![main_menu, itemAtIndex: index];
                let title: *mut AnyObject = msg_send![item, title];
                let equals: bool = msg_send![title, isEqualToString: help];
                if equals {
                    let submenu: *mut AnyObject = msg_send![item, submenu];
                    let _: () = msg_send![shared, setHelpMenu: submenu];
                }
            }
        }
    }
}

/// Hides the native close/minimize/zoom buttons (macOS). Returns false where unsupported.
pub fn hide_traffic_lights(window: &Window) -> bool {
    // GPUI's test windows have no native window: asking for the raw handle panics.
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::hide_traffic_lights(window)
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        let _ = window;
        false
    }
}

/// Starts moving the window with the pointer. Call from a mouse-down handler. gpui-fast runs
/// `performWindowDragWithEvent` itself on macOS (`Window::start_window_move`).
pub fn start_window_drag(window: &Window) {
    window.start_window_move();
}

/// Runs as an agent app (no Dock icon, not in Cmd+Tab) when `hide` is true, as a regular app
/// otherwise: gpui-fast's `App::set_activation_policy` (macOS only; ignored elsewhere). Windows,
/// the tray icon and the global hotkey are not affected. Switching to Regular needs an
/// `activate` afterwards (the caller does it).
pub fn set_hide_from_dock(cx: &mut gpui::App, hide: bool) {
    cx.set_activation_policy(if hide {
        gpui::ActivationPolicy::Accessory
    } else {
        gpui::ActivationPolicy::Regular
    });
}

/// True when the app currently runs with the Accessory activation policy.
pub fn is_hidden_from_dock() -> bool {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::activation_policy() == Some(1)
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        false
    }
}

/// Prints `ACTIVATION_POLICY=<accessory|regular>` as AppKit reports it, for scripts.
pub fn announce_activation_policy() {
    println!(
        "ACTIVATION_POLICY={}",
        if is_hidden_from_dock() {
            "accessory"
        } else {
            "regular"
        }
    );
}

/// True while the Option key is held. Always false where unsupported.
pub fn option_key_down() -> bool {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::option_key_down()
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        false
    }
}

/// Shows the standard About panel (macOS); elsewhere GPUI has nothing to call.
pub fn show_about_panel() {
    #[cfg(target_os = "macos")]
    mac::show_about_panel();
}

/// Brings every window of the app to the front (macOS `arrangeInFront:`).
pub fn bring_all_to_front() {
    #[cfg(target_os = "macos")]
    mac::bring_all_to_front();
}

/// Lets AppKit treat the "Help" menu as the help menu (search field). macOS only.
pub fn set_help_menu() {
    #[cfg(target_os = "macos")]
    mac::set_help_menu();
}

/// `NSWindow.windowNumber` (the CGWindowID `screencapture -l` takes). None elsewhere.
pub fn window_number(window: &Window) -> Option<i64> {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::window_number(window)
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        let _ = window;
        None
    }
}

/// Refresh rate of the display the window is on, from the system. None where unavailable.
pub fn display_refresh_hz(window: &Window) -> Option<f64> {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::refresh_hz(window)
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        let _ = window;
        None
    }
}

/// Fills the Window menu with the open windows (macOS). Call after `set_menus`.
pub fn refresh_windows_menu() {
    #[cfg(all(target_os = "macos", not(test)))]
    mac::refresh_windows_menu();
}

/// Prints `WINDOW_ID=<id> NAME=<name>` so scripts can capture the window.
pub fn announce_window(window: &Window, cx: &mut gpui::App, name: &str) {
    // Tray-only mode: an open window needs the menu bar, so the app turns Regular.
    crate::actions::sync_activation_policy(cx, 1, &format!("window opened: {name}"));
    // The window is not visible yet: fill the Window menu once it is.
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(200))
            .await;
        cx.update(|_| refresh_windows_menu());
    })
    .detach();
    if let Some(id) = window_number(window) {
        println!("WINDOW_ID={id} NAME={name}");
        log::info!("window opened: {name} (id {id})");
    } else {
        log::info!("window opened: {name}");
    }
}

/// The macOS accent color (System Settings > Appearance), when it can be read.
pub fn system_accent() -> Option<gpui::Rgba> {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::accent().map(|(r, g, b)| gpui::Rgba { r, g, b, a: 1.0 })
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        None
    }
}

/// The system setting "Increase contrast" (macOS Accessibility > Display).
pub fn increase_contrast() -> bool {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::increase_contrast()
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        false
    }
}

/// The system setting "Reduce motion": animations should be instant.
pub fn reduce_motion() -> bool {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::reduce_motion()
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        false
    }
}

/// Whether scroll bars stay visible (System Settings "Show scroll bars" is "Always", or a mouse
/// is connected and it is "Automatic"). Read again at most once a second, so changing the
/// setting while the app runs is picked up without a notification (GPUI 0.2.2 has none).
///
/// `BATTLE_SCROLLBARS=always` or `overlay` overrides the system (screenshots and tests need a
/// fixed look).
pub fn scrollers_always_visible() -> bool {
    match std::env::var("BATTLE_SCROLLBARS").as_deref() {
        Ok("always") => return true,
        Ok("overlay") => return false,
        _ => {}
    }
    #[cfg(all(target_os = "macos", not(test)))]
    {
        use std::sync::Mutex;
        use std::time::{Duration, Instant};
        static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
        let mut cache = CACHE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match *cache {
            Some((at, value)) if at.elapsed() < Duration::from_secs(1) => value,
            _ => {
                let value = mac::scrollers_always_visible();
                *cache = Some((Instant::now(), value));
                value
            }
        }
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        false
    }
}

/// The Dock badge shows `count` (the open child windows); zero clears it. macOS only.
pub fn set_dock_badge(count: usize) {
    #[cfg(all(target_os = "macos", not(test)))]
    mac::set_dock_badge((count > 0).then(|| count.to_string()).as_deref());
    #[cfg(any(not(target_os = "macos"), test))]
    let _ = count;
}

/// Drags the file at `path` out of the window (macOS only; false elsewhere or when AppKit
/// refused). `position` is the pointer in window coordinates.
pub fn drag_file(
    window: &Window,
    path: &std::path::Path,
    position: gpui::Point<gpui::Pixels>,
) -> bool {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::drag_file(
            window,
            &path.to_string_lossy(),
            f64::from(f32::from(position.x)),
            f64::from(f32::from(position.y)),
        )
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        let _ = (window, path, position);
        false
    }
}

/// Posts a left click at a window position through AppKit's event queue (macOS only; false
/// elsewhere).
pub fn post_click(window: &Window, position: gpui::Point<gpui::Pixels>) -> bool {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        mac::post_click(
            window,
            f64::from(f32::from(position.x)),
            f64::from(f32::from(position.y)),
            f64::from(f32::from(window.viewport_size().height)),
        )
    }
    #[cfg(any(not(target_os = "macos"), test))]
    {
        let _ = (window, position);
        false
    }
}
