//! System tray through the external `tray-icon` crate (GPUI has no tray API).
//! Must be created on the main thread after the platform event loop started, which is
//! the case inside the `Application::run` closure.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use gpui::{App, Global};

use crate::actions::APP_NAME;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    OpenChild,
    CheckUpdates,
    ToggleHideFromDock,
    ToggleKeepRunning,
    Quit,
    Clicked,
    /// The "Hide/Show Battle GPUI" item and the global hotkey.
    ToggleVisibility,
}

/// Keeps the icon alive (dropping it removes the icon) and the items and images that change.
pub struct Tray {
    icon: TrayIcon,
    /// "Hide Battle GPUI" while the window is shown, "Show Battle GPUI" while hidden.
    toggle_item: MenuItem,
    hide_item: CheckMenuItem,
    keep_item: CheckMenuItem,
    normal: Icon,
    busy: Icon,
    /// The "working" animation, played in order.
    frames: Vec<Icon>,
}

impl Global for Tray {}

impl Tray {
    pub fn set_hidden(&self, hidden: bool) {
        let verb = if hidden { "Show" } else { "Hide" };
        self.toggle_item.set_text(format!("{verb} {APP_NAME}"));
    }

    pub fn set_hide_from_dock(&self, hidden: bool) {
        self.hide_item.set_checked(hidden);
    }

    pub fn set_keep_running(&self, on: bool) {
        self.keep_item.set_checked(on);
    }

    /// Swaps between the normal and the busy image (a DB write or HTTP fetch is running).
    pub fn set_busy(&self, busy: bool) {
        self.show(if busy { &self.busy } else { &self.normal });
    }

    fn set_frame(&self, index: usize) {
        self.show(&self.frames[index % self.frames.len()]);
    }

    /// Sets an image and keeps the macOS template flag (set again by every call).
    fn show(&self, icon: &Icon) {
        #[cfg(target_os = "macos")]
        let result = self.icon.set_icon_templated(Some(icon.clone()));
        #[cfg(not(target_os = "macos"))]
        let result = self.icon.set_icon(Some(icon.clone()));
        if let Err(error) = result {
            log::warn!("tray icon update failed: {error}");
        }
    }

    /// Text next to the icon (macOS only) and the tooltip.
    fn set_text(&self, title: Option<&str>, tooltip: &str) {
        #[cfg(target_os = "macos")]
        self.icon.set_title(title);
        #[cfg(not(target_os = "macos"))]
        let _ = title;
        if let Err(error) = self.icon.set_tooltip(Some(tooltip)) {
            log::warn!("tray tooltip update failed: {error}");
        }
    }

    /// Number of image updates the animation has made (for the `tray-anim` scenario).
    pub fn animation_updates(cx: &App) -> usize {
        cx.try_global::<Animation>().map_or(0, |a| a.updates)
    }
}

// macOS uses template images (the system tints them for light, dark and highlighted menu
// bars); other platforms use the color PNGs.
#[cfg(target_os = "macos")]
const NORMAL_PNG: &[u8] = include_bytes!("../../../assets/tray/macos/trayTemplate@2x.png");
#[cfg(target_os = "macos")]
const BUSY_PNG: &[u8] = include_bytes!("../../../assets/tray/macos/trayBusyTemplate@2x.png");
#[cfg(target_os = "macos")]
const ANIM_PNG: [&[u8]; 8] = [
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
const ANIM_PNG: [&[u8]; 8] = [
    include_bytes!("../../../assets/tray/color/anim/tray-anim0-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim1-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim2-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim3-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim4-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim5-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim6-32.png"),
    include_bytes!("../../../assets/tray/color/anim/tray-anim7-32.png"),
];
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
    keep_running: bool,
) -> Result<Tray, String> {
    let toggle = MenuItem::with_id("toggle", format!("Hide {APP_NAME}"), true, None);
    let open_child = MenuItem::with_id("open-child", "Open Window", true, None);
    let updates = MenuItem::with_id("check-updates", "Check for Updates\u{2026}", true, None);
    let hide_item = CheckMenuItem::with_id(
        "hide-from-dock",
        "Hide from Dock",
        true,
        hide_from_dock,
        None,
    );
    let keep_item = CheckMenuItem::with_id(
        "keep-running",
        "Keep Running When Closed",
        true,
        keep_running,
        None,
    );
    let quit = MenuItem::with_id("quit", format!("Quit {APP_NAME}"), true, None);
    let menu = Menu::new();
    // The two checkmarks live in an "Options" submenu (docs/design.md "Tray menu").
    let options = Submenu::with_items("Options", true, &[&hide_item, &keep_item])
        .map_err(|error| error.to_string())?;
    menu.append_items(&[
        &toggle,
        &open_child,
        &updates,
        &PredefinedMenuItem::separator(),
        &options,
        &PredefinedMenuItem::separator(),
        &quit,
    ])
    .map_err(|error| error.to_string())?;

    let menu_sender = sender.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        let command = match event.id.0.as_str() {
            "toggle" => TrayCommand::ToggleVisibility,
            "open-child" => TrayCommand::OpenChild,
            "check-updates" => TrayCommand::CheckUpdates,
            "hide-from-dock" => TrayCommand::ToggleHideFromDock,
            "keep-running" => TrayCommand::ToggleKeepRunning,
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
    let frames = ANIM_PNG
        .iter()
        .map(|bytes| icon_from_png(bytes))
        .collect::<Result<Vec<_>, _>>()?;
    let builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(APP_NAME);
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(normal.clone());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(normal.clone());
    let icon = builder.build().map_err(|error| error.to_string())?;
    Ok(Tray {
        icon,
        toggle_item: toggle,
        hide_item,
        keep_item,
        normal,
        busy,
        frames,
    })
}

/// Progress value meaning "not known" (the title shows an ellipsis).
pub const UNKNOWN: u8 = 255;
const FRAME_INTERVAL: Duration = Duration::from_millis(100);
const BADGE_HOLD: Duration = Duration::from_secs(2);
const TOOLTIP: &str = APP_NAME;

/// Tray feedback for long work (DB write, HTTP fetch, file load). While work runs the icon plays
/// the animation at 10 fps and shows the progress as title text and in the tooltip. When the
/// work ends the busy badge stays for 2 s, then the idle icon returns.
#[derive(Default)]
pub struct Animation {
    running: usize,
    /// Written by the work threads (0 to 100, or `UNKNOWN`); read at every tick.
    progress: Arc<AtomicU8>,
    frame: usize,
    updates: usize,
    badge_until: Option<Instant>,
    ticker_running: bool,
}

impl Global for Animation {}

fn animation(cx: &mut App) -> Option<&mut Animation> {
    cx.has_global::<Animation>()
        .then(|| cx.global_mut::<Animation>())
}

/// Starts the animation and returns the cell the work reports its progress in (percent).
pub fn begin_work(cx: &mut App) -> Arc<AtomicU8> {
    if cx.try_global::<Tray>().is_none() {
        return Arc::new(AtomicU8::new(UNKNOWN));
    }
    let state = cx.default_global::<Animation>();
    if state.running == 0 {
        state.progress.store(UNKNOWN, Ordering::Relaxed);
    }
    state.running += 1;
    state.badge_until = None;
    let progress = state.progress.clone();
    if !state.ticker_running {
        state.ticker_running = true;
        cx.spawn(async move |cx| {
            let mut next = Instant::now() + FRAME_INTERVAL;
            loop {
                cx.background_executor()
                    .timer(next.saturating_duration_since(Instant::now()))
                    .await;
                next += FRAME_INTERVAL;
                if !cx.update(tick).unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }
    progress
}

/// Marks one piece of work as finished; the badge and then the idle icon follow.
pub fn end_work(cx: &mut App) {
    let Some(state) = animation(cx) else {
        return;
    };
    state.running = state.running.saturating_sub(1);
    if state.running > 0 {
        return;
    }
    state.badge_until = Some(Instant::now() + BADGE_HOLD);
    if let Some(tray) = cx.try_global::<Tray>() {
        tray.set_busy(true);
        tray.set_text(None, &format!("{APP_NAME}: done"));
    }
}

/// One animation step; false stops the ticker (idle again).
fn tick(cx: &mut App) -> bool {
    let Some(state) = animation(cx) else {
        return false;
    };
    if state.running > 0 {
        state.frame = (state.frame + 1) % ANIM_PNG.len();
        state.updates += 1;
        let (frame, progress) = (state.frame, state.progress.load(Ordering::Relaxed));
        if let Some(tray) = cx.try_global::<Tray>() {
            let title = match progress {
                UNKNOWN => "\u{2026}".to_string(),
                percent => format!("{percent}%"),
            };
            tray.set_frame(frame);
            tray.set_text(Some(&title), &format!("{TOOLTIP}: working {title}"));
        }
        return true;
    }
    if state
        .badge_until
        .is_some_and(|until| Instant::now() < until)
    {
        return true;
    }
    state.badge_until = None;
    state.ticker_running = false;
    if let Some(tray) = cx.try_global::<Tray>() {
        tray.set_busy(false);
        tray.set_text(None, TOOLTIP);
    }
    false
}
