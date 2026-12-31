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
        // Deprecated in macOS 14, but `activate` only asks: it leaves the app that is in front there
        // when the request comes from the tray menu.
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn activate() {}

/// macOS: gives the app its Dock icon and menu bar now. UI thread only.
#[cfg(target_os = "macos")]
pub fn become_regular() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm)
            .setActivationPolicy(NSApplicationActivationPolicy::Regular);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn become_regular() {}

/// macOS: whether Option is held right now (menu clicks do not pass their event to the action).
#[cfg(target_os = "macos")]
pub fn option_held() -> bool {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags};
    NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Option)
}

#[cfg(not(target_os = "macos"))]
pub fn option_held() -> bool {
    false
}

/// macOS: asks the key window to close, as its close button does (the window delegate queues the
/// request). A menu action runs in the main window's turn, so `Tx::close_window` would close main.
/// Returns whether a window was asked. UI thread only.
#[cfg(target_os = "macos")]
pub fn close_key_window() -> bool {
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{MainThreadMarker, msg_send, sel};
    use objc2_app_kit::NSApplication;
    let Some(window) =
        MainThreadMarker::new().and_then(|mtm| NSApplication::sharedApplication(mtm).keyWindow())
    else {
        return false;
    };
    // SAFETY: documented AppKit calls on the main thread with a live window; the optional delegate
    // method is called only when it exists. Rune's delegate always answers no.
    unsafe {
        let delegate: *mut AnyObject = msg_send![&*window, delegate];
        if delegate.is_null() {
            return false;
        }
        let asks: Bool = msg_send![delegate, respondsToSelector: sel!(windowShouldClose:)];
        if asks.as_bool() {
            let _: Bool = msg_send![delegate, windowShouldClose: &*window];
        }
        asks.as_bool()
    }
}

#[cfg(not(target_os = "macos"))]
pub fn close_key_window() -> bool {
    false
}

/// macOS: the standard About panel (`orderFrontStandardAboutPanel:`), filled from the bundle's
/// `Info.plist` (outside a bundle it shows only the process name). UI thread only.
#[cfg(target_os = "macos")]
pub fn standard_about_panel() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).orderFrontStandardAboutPanel(None);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn standard_about_panel() {}

/// Brings an open window to the front and gives it keyboard focus. UI thread only.
#[cfg(target_os = "macos")]
pub fn focus(window: &rune::WindowHandle) {
    use rune::raw_window_handle::RawWindowHandle;
    let _ = window.with_raw_handle(|handle| {
        if let RawWindowHandle::AppKit(h) = handle.as_raw() {
            // SAFETY: the view pointer comes from a live window handle, used on the UI thread.
            let view = unsafe { h.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
            if let Some(w) = view.window() {
                w.makeKeyAndOrderFront(None);
            }
        }
    });
}

#[cfg(not(target_os = "macos"))]
pub fn focus(window: &rune::WindowHandle) {
    window.raise();
}

/// macOS: `open -n` starts a second process of a bundled app, which Launch Services does not
/// prevent and `rune::single_instance` leaves alone for bundles. If another process with the
/// same bundle id runs, bring it to the front, with the links and files this launch was for,
/// and say so (the caller then exits). Only for a process started from a bundle.
#[cfg(target_os = "macos")]
pub fn activate_other_instance(bundle_id: &str) -> bool {
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;
    let bundled =
        std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"));
    if !bundled {
        return false;
    }
    let me = std::process::id() as i32;
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
        bundle_id,
    ));
    let Some(other) = apps.iter().find(|a| a.processIdentifier() != me) else {
        return false;
    };
    // macOS ignores `activateWithOptions` from this process, which is not active yet, and `open`
    // would find this process instead of the other one. So `open` runs once this process is gone;
    // it brings the other one forward and sends it a reopen event.
    if let Some(path) = other.bundleURL().and_then(|url| url.path()) {
        let script = "while kill -0 \"$0\" 2>/dev/null; do sleep 0.05; done; exec open -a \"$@\"";
        let spawned = std::process::Command::new("/bin/sh")
            .args(["-c", script, &me.to_string(), &path.to_string()])
            .args(
                crate::launch_events::take()
                    .into_iter()
                    .map(|item| item.url),
            )
            .spawn();
        if let Err(error) = spawned {
            log::warn!("cannot bring the running app forward: {error}");
        }
    }
    true
}

#[cfg(not(target_os = "macos"))]
pub fn activate_other_instance(_bundle_id: &str) -> bool {
    false
}
