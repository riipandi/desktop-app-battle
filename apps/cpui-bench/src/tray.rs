//! System tray through the external `tray-icon` crate (cpui has no tray API). Menu and icon
//! events are forwarded over an `mpsc` channel and wake the cpui event loop with `Waker::wake()`.

use std::sync::mpsc::Sender;

use cpui::Waker;

use crate::cmd::Cmd;
use crate::tray_anim::{Image, Look};
use tray_icon::menu::{CheckMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct Tray {
    icon: TrayIcon,
    toggle: MenuItem,
    open_child: MenuItem,
    hide_dock: CheckMenuItem,
    keep_running: CheckMenuItem,
    /// The eight animation frames, decoded on first use.
    frames: std::cell::OnceCell<Vec<Icon>>,
}

// macOS: template images (alpha only), 36 px drawn at 18 pt, tinted by the system. Elsewhere the
// colour PNGs; `tray.ico` is not used because `tray-icon` takes decoded RGBA here. The eight
// animation frames come from `assets/tray/*/anim`.
#[cfg(target_os = "macos")]
static IDLE_PNG: &[u8] = include_bytes!("../../../assets/tray/macos/trayTemplate@2x.png");
#[cfg(target_os = "macos")]
static BUSY_PNG: &[u8] = include_bytes!("../../../assets/tray/macos/trayBusyTemplate@2x.png");
#[cfg(not(target_os = "macos"))]
static IDLE_PNG: &[u8] = include_bytes!("../../../assets/tray/color/tray-32.png");
#[cfg(not(target_os = "macos"))]
static BUSY_PNG: &[u8] = include_bytes!("../../../assets/tray/color/tray-busy-32.png");

#[cfg(target_os = "macos")]
static ANIM_PNG: [&[u8]; 8] = [
    include_bytes!("../../../assets/tray/macos/anim/trayAnim0Template@2x.png"),
    include_bytes!("../../../assets/tray/macos/anim/trayAnim1Template@2x.png"),
    include_bytes!("../../../assets/tray/macos/anim/trayAnim2Template@2x.png"),
    include_bytes!("../../../assets/tray/macos/anim/trayAnim3Template@2x.png"),
    include_bytes!("../../../assets/tray/macos/anim/trayAnim4Template@2x.png"),
    include_bytes!("../../../assets/tray/macos/anim/trayAnim5Template@2x.png"),
    include_bytes!("../../../assets/tray/macos/anim/trayAnim6Template@2x.png"),
    include_bytes!("../../../assets/tray/macos/anim/trayAnim7Template@2x.png"),
];
#[cfg(not(target_os = "macos"))]
static ANIM_PNG: [&[u8]; 8] = [
    include_bytes!("../../../assets/tray/color/anim/tray-anim0-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim1-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim2-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim3-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim4-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim5-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim6-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim7-32.png"),
];

/// Pixels per point of the embedded image: the macOS file is drawn at half its size.
const SCALE: f64 = if cfg!(target_os = "macos") { 2.0 } else { 1.0 };

fn icon(image: Image) -> Result<Icon, String> {
    let bytes = match image {
        Image::Idle => IDLE_PNG,
        Image::Busy => BUSY_PNG,
        Image::Frame(frame) => ANIM_PNG[frame % ANIM_PNG.len()],
    };
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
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
        let name = crate::about::APP_NAME;
        let toggle = MenuItem::with_id(MenuId::new("toggle"), format!("Hide {name}"), true, None);
        let open_child = MenuItem::with_id(MenuId::new("child"), "Open Window", true, None);
        let hide_dock = CheckMenuItem::with_id(
            MenuId::new("hide_dock"),
            "Hide from Dock",
            true,
            false,
            None,
        );
        let keep_running = CheckMenuItem::with_id(
            MenuId::new("keep_running"),
            "Keep Running When Closed",
            true,
            false,
            None,
        );
        let update = MenuItem::with_id(MenuId::new("update"), "Check for Updates…", true, None);
        let quit = MenuItem::with_id(MenuId::new("quit"), format!("Quit {name}"), true, None);
        let options = Submenu::with_items("Options", true, &[&hide_dock, &keep_running])
            .map_err(|error| error.to_string())?;
        let menu = Menu::new();
        menu.append_items(&[
            &toggle,
            &open_child,
            &update,
            &PredefinedMenuItem::separator(),
            &options,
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
            .with_tooltip(crate::about::APP_NAME)
            .with_icon_templated(icon(Image::Idle)?)
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Tray {
            icon: tray_icon,
            toggle,
            open_child,
            hide_dock,
            keep_running,
            frames: std::cell::OnceCell::new(),
        })
    }

    /// Dynamic update: menu items, tooltip and icon follow the window state.
    /// `tooltip` is false while the work animation owns the tooltip.
    pub fn set_window_state(&self, visible: bool, children_left: bool, tooltip: bool) {
        let name = crate::about::APP_NAME;
        self.toggle.set_text(if visible {
            format!("Hide {name}")
        } else {
            format!("Show {name}")
        });
        self.open_child.set_enabled(children_left);
        if tooltip {
            let _ = self.icon.set_tooltip(Some(name));
        }
    }

    /// The "Hide from Dock" checkmark follows the app state.
    pub fn set_dock_hidden(&self, hidden: bool) {
        if self.hide_dock.is_checked() != hidden {
            self.hide_dock.set_checked(hidden);
        }
    }

    /// The "Keep Running When Closed" checkmark follows the app state.
    pub fn set_keep_running(&self, on: bool) {
        if self.keep_running.is_checked() != on {
            self.keep_running.set_checked(on);
        }
    }

    /// Dynamic update: icon image (always passed as a template on macOS, so the system keeps
    /// tinting it), title text next to the icon (macOS) and tooltip. Returns whether the image
    /// was replaced.
    pub fn show(&self, look: &Look) -> bool {
        let icon = match look.image {
            Image::Frame(frame) => {
                let frames = self
                    .frames
                    .get_or_init(|| (0..8).filter_map(|n| icon(Image::Frame(n)).ok()).collect());
                frames.get(frame).cloned()
            }
            other => icon(other).ok(),
        };
        let replaced = icon.is_some();
        if let Some(icon) = icon {
            let _ = self.icon.set_icon_templated(Some(icon));
        }
        #[cfg(target_os = "macos")]
        self.icon.set_title(look.title.as_deref());
        if let Some(tooltip) = &look.tooltip {
            let _ = self.icon.set_tooltip(Some(tooltip));
        }
        replaced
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
