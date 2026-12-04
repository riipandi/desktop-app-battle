//! System tray through the external `tray-icon` crate (cpui has no tray API). Menu and icon
//! events are forwarded over an `mpsc` channel and wake the cpui event loop with `Waker::wake()`.

use std::sync::mpsc::Sender;

use cpui::Waker;

use crate::cmd::Cmd;
use tray_icon::menu::{CheckMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct Tray {
    icon: TrayIcon,
    show: MenuItem,
    hide: MenuItem,
    open_child: MenuItem,
    hide_dock: CheckMenuItem,
    busy: std::cell::Cell<bool>,
}

// macOS: template images (alpha only), 36 px drawn at 18 pt, tinted by the system. Elsewhere the
// colour PNGs; `tray.ico` is not used because `tray-icon` takes decoded RGBA here.
#[cfg(target_os = "macos")]
static IDLE_PNG: &[u8] = include_bytes!("../../../assets/tray/macos/trayTemplate@2x.png");
#[cfg(target_os = "macos")]
static BUSY_PNG: &[u8] = include_bytes!("../../../assets/tray/macos/trayBusyTemplate@2x.png");
#[cfg(not(target_os = "macos"))]
static IDLE_PNG: &[u8] = include_bytes!("../../../assets/tray/color/tray-32.png");
#[cfg(not(target_os = "macos"))]
static BUSY_PNG: &[u8] = include_bytes!("../../../assets/tray/color/tray-busy-32.png");

/// Pixels per point of the embedded image: the macOS file is drawn at half its size.
const SCALE: f64 = if cfg!(target_os = "macos") { 2.0 } else { 1.0 };

fn icon(busy: bool) -> Result<Icon, String> {
    let decoder = png::Decoder::new(std::io::Cursor::new(if busy { BUSY_PNG } else { IDLE_PNG }));
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("icon too large")?];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| error.to_string())?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err("the tray icon must be 8-bit RGBA".into());
    }
    buffer.truncate(info.buffer_size());
    Icon::from_rgba_with_scale(buffer, info.width, info.height, SCALE)
        .map_err(|error| error.to_string())
}

impl Tray {
    /// Creates the icon and menu. Must run on the main thread once the event loop is running
    /// (on macOS), which is the case inside the first `App::update`.
    pub fn create(waker: Waker, commands: Sender<Cmd>) -> Result<Tray, String> {
        let show = MenuItem::with_id(MenuId::new("show"), "Show", false, None);
        let hide = MenuItem::with_id(MenuId::new("hide"), "Hide", true, None);
        let open_child = MenuItem::with_id(MenuId::new("child"), "Open child", true, None);
        let hide_dock = CheckMenuItem::with_id(
            MenuId::new("hide_dock"),
            "Hide from Dock",
            true,
            false,
            None,
        );
        let update = MenuItem::with_id(MenuId::new("update"), "Check for updates", true, None);
        let quit = MenuItem::with_id(MenuId::new("quit"), "Quit", true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &show,
            &hide,
            &open_child,
            &PredefinedMenuItem::separator(),
            &hide_dock,
            &update,
            &PredefinedMenuItem::separator(),
            &quit,
        ])
        .map_err(|error| error.to_string())?;

        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = commands.send(Cmd::IconClicked);
                waker.wake();
            }
        }));

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("cpui-bench: window visible")
            .with_icon_templated(icon(false)?)
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Tray {
            icon: tray_icon,
            show,
            hide,
            open_child,
            hide_dock,
            busy: std::cell::Cell::new(false),
        })
    }

    /// Dynamic update: menu items, tooltip and icon follow the window state.
    pub fn set_window_state(&self, visible: bool, children_left: bool) {
        self.show.set_enabled(!visible);
        self.hide.set_enabled(visible);
        self.open_child.set_enabled(children_left);
        let _ = self.icon.set_tooltip(Some(if visible {
            "cpui-bench: window visible"
        } else {
            "cpui-bench: window hidden"
        }));
    }

    /// The "Hide from Dock" checkmark follows the app state.
    pub fn set_dock_hidden(&self, hidden: bool) {
        if self.hide_dock.is_checked() != hidden {
            self.hide_dock.set_checked(hidden);
        }
    }

    /// Dynamic icon update: the busy variant (status badge) while a write or fetch runs.
    pub fn set_busy(&self, busy: bool) {
        if self.busy.replace(busy) == busy {
            return;
        }
        if let Ok(icon) = icon(busy) {
            let _ = self.icon.set_icon_templated(Some(icon));
        }
    }

    /// Screen rectangle of the status item, as `(x, y, width, height)` (evidence it exists).
    pub fn screen_rect(&self) -> Option<(f64, f64, f64, f64)> {
        self.icon.rect().map(|rect| {
            (
                rect.position.x,
                rect.position.y,
                rect.size.width as f64,
                rect.size.height as f64,
            )
        })
    }
}
