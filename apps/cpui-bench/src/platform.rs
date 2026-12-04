//! Window polish that cpui does not offer, done with `objc2` on macOS (no-ops elsewhere).
//!
//! cpui does not expose its winit window or an `NSWindow` handle, so these helpers find the
//! window in `NSApplication.windows` by its title. All of them must run on the main thread
//! (inside `App::ui` or `App::update`, which cpui calls from the event loop).

/// Height of the custom title bar in logical pixels.
pub const TITLE_BAR_HEIGHT: f64 = 40.0;

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, c_char};

    use objc2::encode::{Encode, Encoding};
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size {
        w: f64,
        h: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        origin: Point,
        size: Size,
    }

    // SAFETY: the encodings match the layout of `CGPoint`, `CGSize` and `CGRect`.
    unsafe impl Encode for Point {
        const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }
    unsafe impl Encode for Size {
        const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
    }
    unsafe impl Encode for Rect {
        const ENCODING: Encoding = Encoding::Struct("CGRect", &[Point::ENCODING, Size::ENCODING]);
    }

    /// The `NSWindow` whose title is `title`.
    ///
    /// # Safety
    ///
    /// Main thread only.
    unsafe fn window_titled(title: &str) -> Option<*mut AnyObject> {
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let windows: *mut AnyObject = msg_send![app, windows];
            let count: usize = msg_send![windows, count];
            for index in 0..count {
                let window: *mut AnyObject = msg_send![windows, objectAtIndex: index];
                let name: *mut AnyObject = msg_send![window, title];
                if name.is_null() {
                    continue;
                }
                let utf8: *const c_char = msg_send![name, UTF8String];
                if !utf8.is_null() && CStr::from_ptr(utf8).to_str() == Ok(title) {
                    return Some(window);
                }
            }
            None
        }
    }

    pub fn fit_traffic_lights(title: &str, bar_height: f64) -> bool {
        // SAFETY: documented AppKit calls on the main thread; every object is null-checked.
        unsafe {
            let Some(window) = window_titled(title) else {
                return false;
            };
            let close: *mut AnyObject = msg_send![window, standardWindowButton: 0usize];
            if close.is_null() {
                return false;
            }
            let titlebar_view: *mut AnyObject = msg_send![close, superview];
            let container: *mut AnyObject = if titlebar_view.is_null() {
                std::ptr::null_mut()
            } else {
                msg_send![titlebar_view, superview]
            };
            if container.is_null() {
                return false;
            }
            let window_frame: Rect = msg_send![window, frame];
            let mut frame: Rect = msg_send![container, frame];
            let wanted_y = window_frame.size.h - bar_height;
            if (frame.size.h - bar_height).abs() > 0.5 || (frame.origin.y - wanted_y).abs() > 0.5 {
                frame.size.h = bar_height;
                frame.origin.y = wanted_y;
                let _: () = msg_send![container, setFrame: frame];
            }
            for kind in 0..3usize {
                let button: *mut AnyObject = msg_send![window, standardWindowButton: kind];
                if button.is_null() {
                    continue;
                }
                let mut rect: Rect = msg_send![button, frame];
                let y = ((bar_height - rect.size.h) / 2.0).round();
                if (rect.origin.y - y).abs() > 0.5 {
                    rect.origin.y = y;
                    let _: () = msg_send![button, setFrameOrigin: rect.origin];
                }
            }
            true
        }
    }

    pub fn window_number(title: &str) -> Option<i64> {
        // SAFETY: as above.
        unsafe {
            let window = window_titled(title)?;
            let number: isize = msg_send![window, windowNumber];
            Some(number as i64)
        }
    }

    pub fn minimize(title: &str) {
        // SAFETY: as above.
        unsafe {
            if let Some(window) = window_titled(title) {
                let null: *mut AnyObject = std::ptr::null_mut();
                let _: () = msg_send![window, miniaturize: null];
            }
        }
    }

    /// Puts an `NSVisualEffectView` behind the content view of a transparent window and rounds
    /// it, so the window shows blurred content from behind it.
    pub fn add_vibrancy(title: &str, radius: f64) -> bool {
        // SAFETY: as above. The new view is retained by its superview; our +1 from `alloc` is
        // balanced by the `release` below.
        unsafe {
            let Some(window) = window_titled(title) else {
                return false;
            };
            let content: *mut AnyObject = msg_send![window, contentView];
            if content.is_null() {
                return false;
            }
            let frame_view: *mut AnyObject = msg_send![content, superview];
            if frame_view.is_null() {
                return false;
            }
            let bounds: Rect = msg_send![content, bounds];
            let effect: *mut AnyObject = msg_send![class!(NSVisualEffectView), alloc];
            let effect: *mut AnyObject = msg_send![effect, initWithFrame: bounds];
            // NSVisualEffectMaterialHUDWindow = 13, NSVisualEffectBlendingModeBehindWindow = 0,
            // NSVisualEffectStateActive = 1.
            let _: () = msg_send![effect, setMaterial: 13isize];
            let _: () = msg_send![effect, setBlendingMode: 0isize];
            let _: () = msg_send![effect, setState: 1isize];
            // NSViewWidthSizable | NSViewHeightSizable
            let _: () = msg_send![effect, setAutoresizingMask: 18usize];
            let _: () = msg_send![effect, setWantsLayer: Bool::YES];
            let layer: *mut AnyObject = msg_send![effect, layer];
            if !layer.is_null() {
                let _: () = msg_send![layer, setCornerRadius: radius];
                let _: () = msg_send![layer, setMasksToBounds: Bool::YES];
            }
            let null: *mut AnyObject = std::ptr::null_mut();
            // NSWindowBelow = -1: behind the content view, so cpui's pixels draw over the blur.
            let _: () =
                msg_send![frame_view, addSubview: effect, positioned: -1isize, relativeTo: content];
            let _: () = msg_send![effect, release];
            let _ = null;
            true
        }
    }
}

/// Moves the traffic lights so they are centred in a bar `bar_height` high. Safe to call every
/// frame: it changes nothing once the buttons are in place. Returns whether the window was found.
pub fn fit_traffic_lights(title: &str, bar_height: f64) -> bool {
    #[cfg(target_os = "macos")]
    return mac::fit_traffic_lights(title, bar_height);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (title, bar_height);
        false
    }
}

/// Minimizes the window with this title (cpui has no minimize call).
pub fn minimize(title: &str) {
    #[cfg(target_os = "macos")]
    mac::minimize(title);
    #[cfg(not(target_os = "macos"))]
    let _ = title;
}

/// Adds a blurred (vibrancy) backdrop behind a transparent window. Returns whether it was added.
pub fn add_vibrancy(title: &str, radius: f64) -> bool {
    #[cfg(target_os = "macos")]
    return mac::add_vibrancy(title, radius);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (title, radius);
        false
    }
}

/// The `CGWindowID` (`NSWindow.windowNumber`) of the window with this title, for screen capture.
pub fn window_number(title: &str) -> Option<i64> {
    #[cfg(target_os = "macos")]
    return mac::window_number(title);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = title;
        None
    }
}
