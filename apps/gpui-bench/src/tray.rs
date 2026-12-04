//! System tray through the external `tray-icon` crate (GPUI has no tray API).
//! Must be created on the main thread after the platform event loop started, which is
//! the case inside the `Application::run` closure.

use gpui::Global;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    Show,
    Hide,
    OpenChild,
    CheckUpdates,
    ToggleHideFromDock,
    Quit,
    Clicked,
    ToggleVisibility,
}

/// Keeps the icon alive (dropping it removes the icon) and the items and images that change.
pub struct Tray {
    icon: TrayIcon,
    open_child_item: MenuItem,
    hide_item: CheckMenuItem,
    normal: Icon,
    busy: Icon,
}

impl Global for Tray {}

impl Tray {
    pub fn set_open_child_label(&self, label: &str) {
        self.open_child_item.set_text(label);
    }

    pub fn set_hide_from_dock(&self, hidden: bool) {
        self.hide_item.set_checked(hidden);
    }

    /// Swaps between the normal and the busy image (a DB write or HTTP fetch is running).
    pub fn set_busy(&self, busy: bool) {
        let icon = if busy { &self.busy } else { &self.normal };
        #[cfg(target_os = "macos")]
        let result = self.icon.set_icon_templated(Some(icon.clone()));
        #[cfg(not(target_os = "macos"))]
        let result = self.icon.set_icon(Some(icon.clone()));
        if let Err(error) = result {
            eprintln!("tray icon update failed: {error}");
        }
    }
}

// macOS uses template images (the system tints them for light, dark and highlighted menu
// bars); other platforms use the color PNGs.
#[cfg(target_os = "macos")]
const NORMAL_PNG: &[u8] = include_bytes!("../../../assets/tray/macos/trayTemplate@2x.png");
#[cfg(target_os = "macos")]
const BUSY_PNG: &[u8] = include_bytes!("../../../assets/tray/macos/trayBusyTemplate@2x.png");
#[cfg(not(target_os = "macos"))]
const NORMAL_PNG: &[u8] = include_bytes!("../../../assets/tray/color/tray-32.png");
#[cfg(not(target_os = "macos"))]
const BUSY_PNG: &[u8] = include_bytes!("../../../assets/tray/color/tray-busy-32.png");

/// Decodes an embedded PNG. The macOS `@2x` file is 36 px drawn at 18 pt (scale factor 2).
fn icon_from_png(bytes: &[u8]) -> Result<Icon, String> {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("image too large")?];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| error.to_string())?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!(
            "tray PNG must be 8-bit RGBA, got {:?} {:?}",
            info.color_type, info.bit_depth
        ));
    }
    buffer.truncate(info.buffer_size());
    let scale = if cfg!(target_os = "macos") { 2.0 } else { 1.0 };
    Icon::from_rgba_with_scale(buffer, info.width, info.height, scale)
        .map_err(|error| error.to_string())
}

/// Builds the tray icon and menu. Events are forwarded to `sender`; the caller awaits the
/// receiver on the GPUI foreground executor.
pub fn create(
    sender: async_channel::Sender<TrayCommand>,
    hide_from_dock: bool,
) -> Result<Tray, String> {
    let show = MenuItem::with_id("show", "Show", true, None);
    let hide = MenuItem::with_id("hide", "Hide", true, None);
    let open_child = MenuItem::with_id("open-child", "Open child", true, None);
    let updates = MenuItem::with_id("check-updates", "Check for updates", true, None);
    let hide_item = CheckMenuItem::with_id(
        "hide-from-dock",
        "Hide from Dock",
        true,
        hide_from_dock,
        None,
    );
    let quit = MenuItem::with_id("quit", "Quit", true, None);
    let menu = Menu::new();
    menu.append_items(&[
        &show,
        &hide,
        &open_child,
        &updates,
        &hide_item,
        &PredefinedMenuItem::separator(),
        &quit,
    ])
    .map_err(|error| error.to_string())?;

    let menu_sender = sender.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        let command = match event.id.0.as_str() {
            "show" => TrayCommand::Show,
            "hide" => TrayCommand::Hide,
            "open-child" => TrayCommand::OpenChild,
            "check-updates" => TrayCommand::CheckUpdates,
            "hide-from-dock" => TrayCommand::ToggleHideFromDock,
            "quit" => TrayCommand::Quit,
            _ => return,
        };
        menu_sender.try_send(command).ok();
    })));
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            sender.try_send(TrayCommand::Clicked).ok();
        }
    }));

    let normal = icon_from_png(NORMAL_PNG)?;
    let busy = icon_from_png(BUSY_PNG)?;
    let builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("GPUI Bench");
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(normal.clone());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(normal.clone());
    let icon = builder.build().map_err(|error| error.to_string())?;
    Ok(Tray {
        icon,
        open_child_item: open_child,
        hide_item,
        normal,
        busy,
    })
}
