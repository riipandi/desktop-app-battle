//! Tray icon and menu: Rune's built-in `rune::Tray` (no external crate).
//!
//! macOS uses the template images from `assets/tray/macos/` (18 pt, 1x and 2x bitmaps) marked as
//! template so the system tints them for light, dark and highlighted menu bars. Other platforms
//! use the colored PNGs from `assets/tray/color/`. The busy variants show while a database
//! write or an HTTP fetch runs.

use std::cell::RefCell;

use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

use crate::app::State;

#[cfg(target_os = "macos")]
fn icon(busy: bool) -> Result<TrayIcon, rune::TrayError> {
    let (one, two): (&[u8], &[u8]) = if busy {
        (
            include_bytes!("../../../assets/tray/macos/trayBusyTemplate.png"),
            include_bytes!("../../../assets/tray/macos/trayBusyTemplate@2x.png"),
        )
    } else {
        (
            include_bytes!("../../../assets/tray/macos/trayTemplate.png"),
            include_bytes!("../../../assets/tray/macos/trayTemplate@2x.png"),
        )
    };
    Ok(TrayIcon::from_png(one)?
        .with_representation(TrayIcon::from_png(two)?)
        .point_size(18.0, 18.0)
        .template(true))
}

// Windows ships a `.ico` and Rune decodes only PNG, so Windows and Linux use the 32 px color PNG.
#[cfg(not(target_os = "macos"))]
fn icon(busy: bool) -> Result<TrayIcon, rune::TrayError> {
    let bytes: &[u8] = if busy {
        include_bytes!("../../../assets/tray/color/tray-busy-32.png")
    } else {
        include_bytes!("../../../assets/tray/color/tray-32.png")
    };
    TrayIcon::from_png(bytes)
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

fn menu(hide_dock: bool) -> Vec<TrayItem> {
    let mut items = vec![
        TrayItem::action("show", "Show"),
        TrayItem::action("hide", "Hide"),
        TrayItem::action("child", "Open child"),
        TrayItem::action("update", "Check for updates"),
        TrayItem::Separator,
    ];
    if cfg!(target_os = "macos") {
        items.push(TrayItem::check("hide_dock", "Hide from Dock", hide_dock));
        items.push(TrayItem::Separator);
    }
    items.push(TrayItem::action("quit", "Quit"));
    items
}

/// Re-draws the tray menu with the current "Hide from Dock" checkmark. UI thread only.
pub fn set_hide_dock(hide_dock: bool) {
    TRAY.with(|t| {
        if let Some(tray) = t.borrow().as_ref() {
            tray.set_menu(menu(hide_dock));
        }
    });
}

/// Creates the tray (UI thread, after the first frame). A failure is logged and the app runs on
/// without a tray.
pub fn create(handle: AppHandle<State>, hide_dock: bool) {
    let icon = match icon(false) {
        Ok(icon) => icon,
        Err(e) => return eprintln!("rune-bench: tray icon: {e}"),
    };
    let spec = TraySpec::new("dev.bench.rune", "Rune Bench", icon)
        .tooltip("Rune Bench")
        .menu(menu(hide_dock));
    let result = Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => crate::show_window(&handle),
        TrayEvent::Menu(id) => match id.as_str() {
            "show" => crate::show_window(&handle),
            "hide" => handle.hide(),
            "child" => handle.update(|s, tx| {
                s.open_child(tx);
            }),
            "update" => handle.update(|s, _| s.start_update_check()),
            "hide_dock" => handle.update(|s, _| s.set_hide_dock(!s.hide_dock)),
            "quit" => handle.quit(),
            _ => {}
        },
        _ => {}
    });
    match result {
        Ok(tray) => TRAY.with(|t| *t.borrow_mut() = Some(tray)),
        Err(e) => eprintln!("rune-bench: tray unavailable: {e}"),
    }
}

/// Swaps the icon between idle and busy (dynamic icon update). UI thread only.
pub fn set_busy(busy: bool) {
    TRAY.with(|t| {
        if let Some(tray) = t.borrow().as_ref() {
            match icon(busy) {
                Ok(icon) => {
                    if let Err(e) = tray.set_icon(icon) {
                        eprintln!("rune-bench: tray set_icon: {e}");
                    }
                }
                Err(e) => eprintln!("rune-bench: tray icon: {e}"),
            }
        }
    });
}
