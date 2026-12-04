//! Small platform calls Rune does not expose.

/// macOS: bring the app to the front. In tray-only mode (accessory activation policy) Rune's
/// `AppHandle::open` shows the window but leaves the app inactive, so keys and the menu bar stay
/// with the previous app. UI thread only.
#[cfg(target_os = "macos")]
pub fn activate() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        // macOS 14 made `activateIgnoringOtherApps` a no-op and added `activate`.
        // SAFETY: `respondsToSelector:` takes a selector and returns a BOOL.
        let has_activate: bool =
            unsafe { objc2::msg_send![&*app, respondsToSelector: objc2::sel!(activate)] };
        if has_activate {
            app.activate();
        } else {
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn activate() {}
