//! Window polish that cpui does not offer, done with `objc2` on macOS (no-ops elsewhere).
//!
//! cpui does not expose its winit window or an `NSWindow` handle, so these helpers find the
//! window in `NSApplication.windows` by its title. All of them must run on the main thread
//! (inside `App::ui` or `App::update`, which cpui calls from the event loop).

/// Height of the custom title bar in logical pixels.
pub const TITLE_BAR_HEIGHT: f64 = 40.0;

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::Cell;
    use std::ffi::{CStr, c_char};

    use objc2::encode::{Encode, Encoding};
    use objc2::runtime::{AnyObject, Bool, Imp, Sel};
    use objc2::{class, ffi, msg_send, sel};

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

    thread_local! {
        /// Set while a synthesized key is being delivered, so a responder action that the
        /// key itself triggers cannot recurse.
        static SENDING: Cell<bool> = const { Cell::new(false) };
    }

    /// `NSEventTypeKeyDown`, `NSEventTypeKeyUp`, `NSEventModifierFlagCommand` and
    /// `NSEventModifierFlagShift`.
    const KEY_DOWN: usize = 10;
    const KEY_UP: usize = 11;
    const COMMAND: usize = 1 << 20;
    const SHIFT: usize = 1 << 17;

    /// Delivers Cmd+`character` to the view as a real key press (down and up), so cpui handles
    /// it exactly like the keyboard shortcut: in the focused text input or as an app action.
    fn send_command_key(view: *mut AnyObject, character: &CStr, key_code: u16) {
        send_command_key_with(view, character, key_code, COMMAND);
    }

    fn send_command_key_with(
        view: *mut AnyObject,
        character: &CStr,
        key_code: u16,
        modifiers: usize,
    ) {
        if std::env::var_os("CPUI_BENCH_TRACE").is_some() {
            eprintln!("edit action: Cmd+{character:?}");
        }
        if view.is_null() || SENDING.replace(true) {
            return;
        }
        // SAFETY: `view` is the receiver of the responder action, a live NSView on the main
        // thread. The event and the string are autoreleased; every message matches AppKit's
        // signature (`keyEventWithType:...:keyCode:`, `keyDown:`, `keyUp:`).
        unsafe {
            let window: *mut AnyObject = msg_send![view, window];
            let number: isize = if window.is_null() {
                0
            } else {
                msg_send![window, windowNumber]
            };
            let text: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: character.as_ptr()];
            let null: *mut AnyObject = std::ptr::null_mut();
            for kind in [KEY_DOWN, KEY_UP] {
                let event: *mut AnyObject = msg_send![
                    class!(NSEvent),
                    keyEventWithType: kind,
                    location: Point { x: 0.0, y: 0.0 },
                    modifierFlags: modifiers,
                    timestamp: 0.0f64,
                    windowNumber: number,
                    context: null,
                    characters: text,
                    charactersIgnoringModifiers: text,
                    isARepeat: Bool::NO,
                    keyCode: key_code
                ];
                if event.is_null() {
                    break;
                }
                if kind == KEY_DOWN {
                    let _: () = msg_send![view, keyDown: event];
                } else {
                    let _: () = msg_send![view, keyUp: event];
                }
            }
        }
        SENDING.set(false);
    }

    /// Sends one typed character to the window's content view as a key press (down and up),
    /// through `keyDown:` as the keyboard does: winit turns it into a keyboard event with text and
    /// cpui hands the text to the focused widget. The key code is a stand-in (the text decides).
    pub fn send_key(title: &str, text: &str) -> bool {
        let Ok(text) = std::ffi::CString::new(text) else {
            return false;
        };
        // SAFETY: documented AppKit calls on the main thread, as in `send_command_key`.
        unsafe {
            let Some(window) = window_titled(title) else {
                return false;
            };
            let view: *mut AnyObject = msg_send![window, contentView];
            if view.is_null() {
                return false;
            }
            let number: isize = msg_send![window, windowNumber];
            let characters: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()];
            let null: *mut AnyObject = std::ptr::null_mut();
            for kind in [KEY_DOWN, KEY_UP] {
                let event: *mut AnyObject = msg_send![
                    class!(NSEvent),
                    keyEventWithType: kind,
                    location: Point { x: 0.0, y: 0.0 },
                    modifierFlags: 0usize,
                    timestamp: 0.0f64,
                    windowNumber: number,
                    context: null,
                    characters: characters,
                    charactersIgnoringModifiers: characters,
                    isARepeat: Bool::NO,
                    keyCode: 0u16
                ];
                if event.is_null() {
                    return false;
                }
                if kind == KEY_DOWN {
                    let _: () = msg_send![view, keyDown: event];
                } else {
                    let _: () = msg_send![view, keyUp: event];
                }
            }
            true
        }
    }

    /// A left click at `(x, y)` in the window's content area (logical pixels, origin top left),
    /// delivered to the content view as mouse down and up events.
    pub fn send_click(title: &str, x: f64, y: f64) -> bool {
        const LEFT_DOWN: usize = 1;
        const LEFT_UP: usize = 2;
        // SAFETY: documented AppKit calls on the main thread.
        unsafe {
            let Some(window) = window_titled(title) else {
                return false;
            };
            let view: *mut AnyObject = msg_send![window, contentView];
            if view.is_null() {
                return false;
            }
            let number: isize = msg_send![window, windowNumber];
            let bounds: Rect = msg_send![view, bounds];
            let at = Point {
                x,
                y: bounds.size.h - y,
            };
            let null: *mut AnyObject = std::ptr::null_mut();
            for kind in [LEFT_DOWN, LEFT_UP] {
                let event: *mut AnyObject = msg_send![
                    class!(NSEvent),
                    mouseEventWithType: kind,
                    location: at,
                    modifierFlags: 0usize,
                    timestamp: 0.0f64,
                    windowNumber: number,
                    context: null,
                    eventNumber: 0isize,
                    clickCount: 1isize,
                    pressure: 1.0f32
                ];
                if event.is_null() {
                    return false;
                }
                if kind == LEFT_DOWN {
                    let _: () = msg_send![view, mouseDown: event];
                } else {
                    let _: () = msg_send![view, mouseUp: event];
                }
            }
            true
        }
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreateMouseEvent(
            source: *const std::ffi::c_void,
            kind: u32,
            at: Point,
            button: u32,
        ) -> *mut std::ffi::c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: *const std::ffi::c_void);
    }

    /// A right click at `(x, y)` (as `send_click`) after moving the pointer there: cpui opens a
    /// context menu where the last pointer motion was. `NSEvent.mouseEventWithType:` cannot set the
    /// button number (winit reads it, so the click would arrive as a left click), so the events
    /// come from a `CGEvent`. An event without a window carries screen coordinates, which are
    /// aimed so that the view sees `(x, y)`.
    pub fn send_right_click(title: &str, x: f64, y: f64) -> bool {
        // CGEventType: mouse moved 5, right down 3, right up 4; CGMouseButton: left 0, right 1.
        // SAFETY: documented AppKit and CoreGraphics calls on the main thread; every object is
        // null-checked and the CGEvents are released.
        unsafe {
            let Some(window) = window_titled(title) else {
                return false;
            };
            let view: *mut AnyObject = msg_send![window, contentView];
            if view.is_null() {
                return false;
            }
            let bounds: Rect = msg_send![view, bounds];
            let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
            let primary: *mut AnyObject = msg_send![screens, objectAtIndex: 0usize];
            let screen: Rect = msg_send![primary, frame];
            let at = Point {
                x,
                y: screen.size.h - (bounds.size.h - y),
            };
            for (kind, button) in [(5u32, 0u32), (3, 1), (4, 1)] {
                let cg = CGEventCreateMouseEvent(std::ptr::null(), kind, at, button);
                if cg.is_null() {
                    return false;
                }
                let event: *mut AnyObject = msg_send![class!(NSEvent), eventWithCGEvent: cg];
                CFRelease(cg);
                if event.is_null() {
                    return false;
                }
                match kind {
                    5 => msg_send![view, mouseMoved: event],
                    3 => msg_send![view, rightMouseDown: event],
                    _ => msg_send![view, rightMouseUp: event],
                }
            }
            true
        }
    }

    extern "C-unwind" fn edit_cut(view: *mut AnyObject, _: Sel, _: *mut AnyObject) {
        send_command_key(view, c"x", 7);
    }
    extern "C-unwind" fn edit_copy(view: *mut AnyObject, _: Sel, _: *mut AnyObject) {
        send_command_key(view, c"c", 8);
    }
    extern "C-unwind" fn edit_paste(view: *mut AnyObject, _: Sel, _: *mut AnyObject) {
        send_command_key(view, c"v", 9);
    }
    extern "C-unwind" fn edit_select_all(view: *mut AnyObject, _: Sel, _: *mut AnyObject) {
        send_command_key(view, c"a", 0);
    }
    extern "C-unwind" fn edit_undo(view: *mut AnyObject, _: Sel, _: *mut AnyObject) {
        send_command_key(view, c"z", 6);
    }
    extern "C-unwind" fn edit_redo(view: *mut AnyObject, _: Sel, _: *mut AnyObject) {
        send_command_key_with(view, c"z", 6, COMMAND | SHIFT);
    }

    /// KI-012: makes the window's content view answer `cut:`, `copy:`, `paste:`, `selectAll:`,
    /// `undo:` and `redo:`, the responder actions of the Edit menu (and of the system's Edit
    /// items), by sending the matching Cmd+key press to cpui. cpui's view implements none of
    /// them, so without this the items are greyed out and do nothing. Returns how many
    /// selectors the class now answers.
    pub fn install_edit_actions(title: &str) -> usize {
        type Action = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);
        // SAFETY: documented AppKit and objc runtime calls on the main thread. `class_addMethod`
        // adds a method only where the class has none of its own, and the six functions have the
        // signature `void (id self, SEL _cmd, id sender)` that the type string "v@:@" describes.
        unsafe {
            let Some(window) = window_titled(title) else {
                return 0;
            };
            let content: *mut AnyObject = msg_send![window, contentView];
            let Some(content) = content.as_ref() else {
                return 0;
            };
            let class = content.class();
            let actions: [(Sel, Action); 6] = [
                (sel!(cut:), edit_cut),
                (sel!(copy:), edit_copy),
                (sel!(paste:), edit_paste),
                (sel!(selectAll:), edit_select_all),
                (sel!(undo:), edit_undo),
                (sel!(redo:), edit_redo),
            ];
            let mut answered = 0;
            for (selector, action) in actions {
                let imp = std::mem::transmute::<Action, Imp>(action);
                let _ = ffi::class_addMethod(
                    std::ptr::from_ref(class).cast_mut(),
                    selector,
                    imp,
                    c"v@:@".as_ptr(),
                );
                let responds: Bool = msg_send![content, respondsToSelector: selector];
                answered += usize::from(responds.as_bool());
            }
            answered
        }
    }

    /// The image on the general pasteboard as PNG bytes: `public.png` as is, or `public.tiff`
    /// (what Preview and many apps put there) converted with `NSBitmapImageRep`. cpui reads and
    /// writes clipboard text only.
    pub fn clipboard_png() -> Option<Vec<u8>> {
        // SAFETY: documented AppKit calls (a pasteboard read needs no NSApplication); every
        // object is null-checked and the bytes are copied before the autoreleased data goes.
        unsafe {
            let board: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
            let kind = |name: &CStr| -> *mut AnyObject {
                msg_send![class!(NSString), stringWithUTF8String: name.as_ptr()]
            };
            let mut data: *mut AnyObject = msg_send![board, dataForType: kind(c"public.png")];
            if data.is_null() {
                let tiff: *mut AnyObject = msg_send![board, dataForType: kind(c"public.tiff")];
                if tiff.is_null() {
                    return None;
                }
                let rep: *mut AnyObject =
                    msg_send![class!(NSBitmapImageRep), imageRepWithData: tiff];
                if rep.is_null() {
                    return None;
                }
                let none: *mut AnyObject = msg_send![class!(NSDictionary), dictionary];
                // NSBitmapImageFileTypePNG is 4.
                data = msg_send![rep, representationUsingType: 4usize, properties: none];
            }
            if data.is_null() {
                return None;
            }
            let length: usize = msg_send![data, length];
            let bytes: *const u8 = msg_send![data, bytes];
            (!bytes.is_null() && length > 0)
                .then(|| std::slice::from_raw_parts(bytes, length).to_vec())
        }
    }

    /// Switches the app between a regular app (Dock icon, Cmd+Tab, menu bar: activation policy
    /// 0) and an accessory app (none of those: policy 1). Returns whether AppKit accepted it.
    pub fn set_dock_hidden(hidden: bool) -> bool {
        // SAFETY: documented AppKit calls on the main thread.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let policy: isize = if hidden { 1 } else { 0 };
            let accepted: Bool = msg_send![app, setActivationPolicy: policy];
            accepted.as_bool()
        }
    }

    /// The system accent color in sRGB (`NSColor.controlAccentColor`), 0 to 1 per channel.
    pub fn system_accent() -> Option<(f32, f32, f32)> {
        // SAFETY: class methods and a color conversion; every object is null-checked.
        unsafe {
            let color: *mut AnyObject = msg_send![class!(NSColor), controlAccentColor];
            let space: *mut AnyObject = msg_send![class!(NSColorSpace), sRGBColorSpace];
            if color.is_null() || space.is_null() {
                return None;
            }
            let rgb: *mut AnyObject = msg_send![color, colorUsingColorSpace: space];
            if rgb.is_null() {
                return None;
            }
            let (mut red, mut green, mut blue, mut alpha) = (0f64, 0f64, 0f64, 0f64);
            let _: () = msg_send![rgb, getRed: &mut red as *mut f64,
                green: &mut green as *mut f64, blue: &mut blue as *mut f64,
                alpha: &mut alpha as *mut f64];
            Some((red as f32, green as f32, blue as f32))
        }
    }

    /// Brings the app to the front. An accessory app is not active by itself, so a window that is
    /// opened from the tray or the hotkey needs this to take focus.
    pub fn activate() {
        // SAFETY: documented AppKit call on the main thread.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![app, activateIgnoringOtherApps: Bool::YES];
        }
    }

    /// The system "Reduce motion" setting (`NSWorkspace.accessibilityDisplayShouldReduceMotion`).
    pub fn reduce_motion() -> bool {
        // SAFETY: a class method and a property getter on the shared workspace.
        unsafe {
            let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
            let reduce: Bool = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
            reduce.as_bool()
        }
    }

    /// The system "Increase contrast" setting.
    pub fn increase_contrast() -> bool {
        // SAFETY: a class method and a property getter on the shared workspace.
        unsafe {
            let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
            let increase: Bool = msg_send![workspace, accessibilityDisplayShouldIncreaseContrast];
            increase.as_bool()
        }
    }

    /// Whether the Option key is held right now (`[NSEvent modifierFlags]`).
    pub fn option_key_down() -> bool {
        // SAFETY: a class method that reads the current modifier state.
        unsafe {
            let flags: usize = msg_send![class!(NSEvent), modifierFlags];
            flags & (1 << 19) != 0
        }
    }

    /// Asks the key window to close, as `performClose:` does but also without a close button:
    /// winit's delegate reports the request to cpui and answers no.
    pub fn close_key_window() {
        // SAFETY: documented AppKit calls on the main thread; every object is null-checked and
        // the optional delegate method is called only when it exists.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let window: *mut AnyObject = msg_send![app, keyWindow];
            if window.is_null() {
                return;
            }
            let delegate: *mut AnyObject = msg_send![window, delegate];
            let asks: Bool = if delegate.is_null() {
                Bool::NO
            } else {
                msg_send![delegate, respondsToSelector: objc2::sel!(windowShouldClose:)]
            };
            if asks.as_bool() {
                let close: Bool = msg_send![delegate, windowShouldClose: window];
                if close.as_bool() {
                    let _: () = msg_send![window, close];
                }
            } else {
                let sender: *mut AnyObject = std::ptr::null_mut();
                let _: () = msg_send![window, performClose: sender];
            }
        }
    }

    /// `orderFrontStandardAboutPanel:`, which reads the name, version and copyright from the
    /// bundle's Info.plist, as in the other apps.
    pub fn show_standard_about() {
        // SAFETY: documented AppKit calls on the main thread; a null sender is allowed.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![app, activateIgnoringOtherApps: Bool::YES];
            let sender: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![app, orderFrontStandardAboutPanel: sender];
        }
    }

    /// The window's content `NSView`, as an address, for embedding a web view in it.
    pub fn content_view(title: &str) -> Option<usize> {
        // SAFETY: as above.
        unsafe {
            let window = window_titled(title)?;
            let view: *mut AnyObject = msg_send![window, contentView];
            (!view.is_null()).then_some(view as usize)
        }
    }

    /// `NSScroller.preferredScrollerStyle` is legacy (0): System Settings > "Show scroll bars" is
    /// "Always", or "Automatic" with a mouse connected.
    pub fn scrollers_always_visible() -> bool {
        // SAFETY: a class method returning an integer.
        unsafe {
            let style: isize = msg_send![class!(NSScroller), preferredScrollerStyle];
            style == 0
        }
    }

    /// Top-left position (screen points, y down) for child window `n` (1-based) of size `w` x `h`:
    /// the first is centered over the main window, each next one is 24 pt right and down, and all
    /// stay on its screen. `None` off the main thread or when the main window is not open.
    pub fn cascade(main: &str, n: u32, w: f64, h: f64) -> Option<(f64, f64)> {
        // SAFETY: documented AppKit calls; every object is null-checked, and the thread is checked.
        unsafe {
            let on_main: Bool = msg_send![class!(NSThread), isMainThread];
            if !on_main.as_bool() {
                return None;
            }
            let window = window_titled(main)?;
            let screen: *mut AnyObject = msg_send![window, screen];
            if screen.is_null() {
                return None;
            }
            let frame: Rect = msg_send![window, frame];
            let visible: Rect = msg_send![screen, visibleFrame];
            let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
            let primary: *mut AnyObject = msg_send![screens, objectAtIndex: 0usize];
            let primary_frame: Rect = msg_send![primary, frame];
            let step = 24.0 * f64::from(n.saturating_sub(1));
            let x = (frame.origin.x + (frame.size.w - w) / 2.0 + step)
                .min(visible.origin.x + visible.size.w - w)
                .max(visible.origin.x);
            let top = (frame.origin.y + (frame.size.h + h) / 2.0 - step)
                .min(visible.origin.y + visible.size.h)
                .max(visible.origin.y + h);
            Some((x, primary_frame.size.h - top))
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

/// Makes the window's view answer the Edit menu's cut, copy, paste, select-all, undo and redo
/// actions (see `mac::install_edit_actions`). Returns how many it answers; 0 off macOS or
/// without the window.
pub fn install_edit_actions(title: &str) -> usize {
    #[cfg(target_os = "macos")]
    return mac::install_edit_actions(title);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = title;
        0
    }
}

/// Hides the app from the Dock and the app switcher (`true`) or shows it again (`false`) by
/// changing the macOS activation policy at runtime. Returns whether the system accepted it; off
/// macOS there is nothing to change and it returns `false`.
pub fn set_dock_hidden(hidden: bool) -> bool {
    #[cfg(target_os = "macos")]
    return mac::set_dock_hidden(hidden);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = hidden;
        false
    }
}

/// The clipboard's image as PNG bytes (macOS); `None` when it holds none or elsewhere.
pub fn clipboard_png() -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    return mac::clipboard_png();
    #[cfg(not(target_os = "macos"))]
    None
}

/// The system "Reduce motion" setting (macOS; false elsewhere).
pub fn reduce_motion() -> bool {
    #[cfg(target_os = "macos")]
    return mac::reduce_motion();
    #[cfg(not(target_os = "macos"))]
    false
}

/// The system "Increase contrast" setting (macOS; false elsewhere).
pub fn increase_contrast() -> bool {
    #[cfg(target_os = "macos")]
    return mac::increase_contrast();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Whether the Option key is held (macOS; false elsewhere).
pub fn option_key_down() -> bool {
    #[cfg(target_os = "macos")]
    return mac::option_key_down();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Closes the window with the keyboard focus (macOS, where the menu owns Cmd+W).
pub fn close_key_window() {
    #[cfg(target_os = "macos")]
    mac::close_key_window();
}

/// Opens the standard macOS About panel; a no-op elsewhere.
pub fn show_standard_about() {
    #[cfg(target_os = "macos")]
    mac::show_standard_about();
}

/// The system accent color (macOS `controlAccentColor`); `None` elsewhere.
pub fn system_accent() -> Option<cpui::Color> {
    #[cfg(target_os = "macos")]
    return mac::system_accent().map(|(r, g, b)| {
        let byte = |v: f32| (v * 255.0).round() as u32;
        cpui::Color::hex(byte(r) << 16 | byte(g) << 8 | byte(b))
    });
    #[cfg(not(target_os = "macos"))]
    None
}

/// Types `text` into the window titled `title` as a key press, through the view's `keyDown:`.
pub fn send_key(title: &str, text: &str) -> bool {
    #[cfg(target_os = "macos")]
    return mac::send_key(title, text);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (title, text);
        false
    }
}

/// Clicks at `(x, y)` (logical pixels from the top left of the content) in the window.
pub fn send_click(title: &str, x: f64, y: f64) -> bool {
    #[cfg(target_os = "macos")]
    return mac::send_click(title, x, y);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (title, x, y);
        false
    }
}

/// Right-clicks at `(x, y)` (as `send_click`), which opens a context menu there.
pub fn send_right_click(title: &str, x: f64, y: f64) -> bool {
    #[cfg(target_os = "macos")]
    return mac::send_right_click(title, x, y);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (title, x, y);
        false
    }
}

/// Brings the app to the front (macOS).
pub fn activate() {
    #[cfg(target_os = "macos")]
    mac::activate();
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

/// The system's "Show scroll bars" setting says scrollbars stay visible (macOS; false elsewhere).
pub fn scrollers_always_visible() -> bool {
    #[cfg(target_os = "macos")]
    return mac::scrollers_always_visible();
    #[cfg(not(target_os = "macos"))]
    false
}

/// The address of the content `NSView` of the window with this title (macOS, main thread).
pub fn content_view(title: &str) -> Option<usize> {
    #[cfg(target_os = "macos")]
    return mac::content_view(title);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = title;
        None
    }
}

/// Where child window `n` opens: cascaded from the main window, `None` for the system default.
pub fn cascade(main: &str, n: u32, w: f64, h: f64) -> Option<(f64, f64)> {
    #[cfg(target_os = "macos")]
    return mac::cascade(main, n, w, h);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (main, n, w, h);
        None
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

/// Opens a web or mail link from a document in the default application. Other schemes
/// (`file:`, custom ones) are ignored: a Markdown file must not start arbitrary programs.
pub fn open_url(url: &str) {
    if !["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
    {
        return;
    }
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(url).spawn();
}
