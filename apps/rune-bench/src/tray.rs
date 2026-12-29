//! Tray icon and menu: Rune's built-in `rune::Tray` (no external crate).
//!
//! macOS uses the template images from `assets/tray/macos/` (18 pt, 1x and 2x bitmaps) marked as
//! template so the system tints them for light, dark and highlighted menu bars. Other platforms
//! use the colored PNGs from `assets/tray/color/`.
//!
//! Dynamic icon: while a database write or an HTTP fetch runs, the 8 animation frames play at
//! 10 fps (template flag kept on macOS), the progress shows as tray title text (macOS) and in the
//! tooltip; then the busy badge stays for 2 s, then the idle icon returns. The state machine
//! (`step_mode`) is pure and unit tested; `tick` applies its effects to the tray from `poll`.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx};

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

pub const FRAMES: usize = 8;
pub const FRAME_EVERY: Duration = Duration::from_millis(100);
pub const BADGE_HOLD: Duration = Duration::from_secs(2);

/// Animation frame `i` (`assets/tray/macos/anim/` or `color/anim/`).
fn anim_icon(i: usize) -> Result<TrayIcon, rune::TrayError> {
    macro_rules! frames {
        ($($n:literal),*) => {
            #[cfg(target_os = "macos")]
            const ONE: [&[u8]; FRAMES] = [$(include_bytes!(concat!("../../../assets/tray/macos/anim/trayAnim", $n, "Template.png"))),*];
            #[cfg(target_os = "macos")]
            const TWO: [&[u8]; FRAMES] = [$(include_bytes!(concat!("../../../assets/tray/macos/anim/trayAnim", $n, "Template@2x.png"))),*];
            #[cfg(not(target_os = "macos"))]
            const COLOR: [&[u8]; FRAMES] = [$(include_bytes!(concat!("../../../assets/tray/color/anim/tray-anim", $n, "-32.png"))),*];
        };
    }
    frames!("0", "1", "2", "3", "4", "5", "6", "7");
    #[cfg(target_os = "macos")]
    {
        Ok(TrayIcon::from_png(ONE[i])?
            .with_representation(TrayIcon::from_png(TWO[i])?)
            .point_size(18.0, 18.0)
            .template(true))
    }
    #[cfg(not(target_os = "macos"))]
    {
        TrayIcon::from_png(COLOR[i])
    }
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
    /// The decoded animation frames, built on the first animation.
    static ANIM: RefCell<Vec<TrayIcon>> = const { RefCell::new(Vec::new()) };
    static MODE: RefCell<Mode> = const { RefCell::new(Mode::Idle) };
}

/// Icon swaps done so far (the `tray_updates` field of `--scenario=tray-anim`).
pub static UPDATES: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Idle,
    /// Playing; `frame` shows at `next`.
    Animating {
        frame: usize,
        next: Instant,
    },
    /// Work finished: the busy badge stays until `until`.
    Badge {
        until: Instant,
    },
}

/// What the tray must change now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    Frame(usize),
    Badge,
    Idle,
}

/// Pure state machine of the dynamic icon: the next mode and the tray change due at `now`.
pub fn step_mode(mode: Mode, busy: bool, now: Instant) -> (Mode, Option<Effect>) {
    match (mode, busy) {
        (Mode::Idle, false) => (mode, None),
        (Mode::Idle | Mode::Badge { .. }, true) => (
            Mode::Animating {
                frame: 1,
                next: now + FRAME_EVERY,
            },
            Some(Effect::Frame(0)),
        ),
        (Mode::Animating { frame, next }, true) => {
            if now < next {
                return (mode, None);
            }
            // A late tick does not replay the missed frames: the next one is a full step away.
            let due = if now > next + FRAME_EVERY {
                now + FRAME_EVERY
            } else {
                next + FRAME_EVERY
            };
            (
                Mode::Animating {
                    frame: (frame + 1) % FRAMES,
                    next: due,
                },
                Some(Effect::Frame(frame)),
            )
        }
        (Mode::Animating { .. }, false) => (
            Mode::Badge {
                until: now + BADGE_HOLD,
            },
            Some(Effect::Badge),
        ),
        (Mode::Badge { until }, false) => {
            if now >= until {
                (Mode::Idle, Some(Effect::Idle))
            } else {
                (mode, None)
            }
        }
    }
}

/// Drives the dynamic icon from `poll`: `busy` while work runs, `progress` in 0..=1. Schedules
/// its own next wake-up, so an idle app draws and wakes nothing.
pub fn tick(busy: bool, progress: f32, tx: &mut Tx) {
    let now = Instant::now();
    let (mode, effect) = MODE.with(|m| {
        let (mode, effect) = step_mode(*m.borrow(), busy, now);
        *m.borrow_mut() = mode;
        (mode, effect)
    });
    if let Some(effect) = effect {
        apply(effect, progress);
    }
    match mode {
        Mode::Animating { next, .. } => tx.wake_after(next.saturating_duration_since(now)),
        Mode::Badge { until } => tx.wake_after(until.saturating_duration_since(now)),
        Mode::Idle => {}
    }
}

fn apply(effect: Effect, progress: f32) {
    TRAY.with(|t| {
        let tray = t.borrow();
        let Some(tray) = tray.as_ref() else { return };
        let percent = (progress.clamp(0.0, 1.0) * 100.0).round() as u32;
        let icon = match effect {
            Effect::Frame(i) => ANIM.with(|a| {
                let mut frames = a.borrow_mut();
                if frames.is_empty() {
                    frames.extend((0..FRAMES).filter_map(|n| anim_icon(n).ok()));
                }
                frames.get(i).cloned()
            }),
            Effect::Badge => icon(true).ok(),
            Effect::Idle => icon(false).ok(),
        };
        if let Some(icon) = icon
            && tray.set_icon(icon).is_ok()
        {
            UPDATES.fetch_add(1, Ordering::Relaxed);
        }
        // The title is macOS-only (text next to the icon); the tooltip works everywhere.
        let (title, tooltip) = match effect {
            Effect::Frame(_) => (format!("{percent}%"), format!("Battle Rune: {percent}%")),
            Effect::Badge => (String::new(), "Battle Rune: done".to_string()),
            Effect::Idle => (String::new(), "Battle Rune".to_string()),
        };
        if cfg!(target_os = "macos") {
            tray.set_title(title);
        }
        tray.set_tooltip(tooltip);
    });
}

/// The tray menu (design.md "Tray menu"): one Show/Hide item whose label follows the window.
fn menu(hide_dock: bool, keep_running: bool, shown: bool) -> Vec<TrayItem> {
    let toggle = if shown {
        "Hide Battle Rune"
    } else {
        "Show Battle Rune"
    };
    let mut items = vec![
        TrayItem::action("toggle", toggle),
        TrayItem::action("child", "Open Window"),
        TrayItem::action("update", "Check for Updates…"),
    ];
    items.push(TrayItem::Separator);
    let mut options = Vec::new();
    if cfg!(target_os = "macos") {
        options.push(TrayItem::check("hide_dock", "Hide from Dock", hide_dock));
    }
    options.push(TrayItem::check(
        "keep_running",
        "Keep Running When Closed",
        keep_running,
    ));
    items.push(TrayItem::Submenu {
        label: "Options".into(),
        enabled: true,
        items: options,
    });
    items.push(TrayItem::Separator);
    items.push(TrayItem::action("quit", "Quit Battle Rune"));
    items
}

thread_local! {
    /// What the tray menu was last drawn with: (Hide from Dock, Keep Running, window shown).
    static DRAWN: std::cell::Cell<(bool, bool, bool)> = const { std::cell::Cell::new((false, false, true)) };
}

/// Re-draws the tray menu when the checkmark or the Show/Hide label changed. UI thread only.
pub fn set_menu_state(hide_dock: bool, keep_running: bool, shown: bool) {
    if DRAWN.with(|d| d.replace((hide_dock, keep_running, shown)))
        == (hide_dock, keep_running, shown)
    {
        return;
    }
    TRAY.with(|t| {
        if let Some(tray) = t.borrow().as_ref() {
            tray.set_menu(menu(hide_dock, keep_running, shown));
        }
    });
}

/// Creates the tray (UI thread, after the first frame). A failure is logged and the app runs on
/// without a tray.
pub fn create(handle: AppHandle<State>, hide_dock: bool, keep_running: bool) {
    let icon = match icon(false) {
        Ok(icon) => icon,
        Err(e) => return log::error!("tray icon: {e}"),
    };
    DRAWN.with(|d| d.set((hide_dock, keep_running, true)));
    let spec = TraySpec::new("dev.battle.rune", "Battle Rune", icon)
        .tooltip("Battle Rune")
        .menu(menu(hide_dock, keep_running, true));
    let result = Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => {
            crate::show_window(&handle);
            handle.update(|s, _| s.set_main_shown(true));
        }
        TrayEvent::Menu(id) => match id.as_str() {
            "toggle" => {
                let h = handle.clone();
                handle.update(move |s, _| {
                    if s.main_shown {
                        h.hide();
                    } else {
                        crate::show_window(&h);
                    }
                    s.set_main_shown(!s.main_shown);
                });
            }
            "child" => handle.update(|s, tx| {
                s.open_child(tx);
            }),
            "update" => handle.update(|s, _| s.start_update_check()),
            "hide_dock" => handle.update(|s, _| s.set_hide_dock(!s.hide_dock)),
            "keep_running" => handle.update(|s, _| s.set_keep_running(!s.keep_running)),
            "quit" => handle.quit(),
            _ => {}
        },
        _ => {}
    });
    match result {
        Ok(tray) => TRAY.with(|t| *t.borrow_mut() = Some(tray)),
        Err(e) => log::error!("tray unavailable: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animates_while_busy_then_badge_for_two_seconds_then_idle() {
        let t0 = Instant::now();
        let (mode, effect) = step_mode(Mode::Idle, false, t0);
        assert_eq!((mode, effect), (Mode::Idle, None));
        let (mode, effect) = step_mode(mode, true, t0);
        assert_eq!(effect, Some(Effect::Frame(0)));
        // Not due yet.
        let (mode, effect) = step_mode(mode, true, t0 + Duration::from_millis(50));
        assert_eq!(effect, None);
        // One frame per 100 ms, wrapping after 8.
        let mut mode = mode;
        let mut now = t0;
        for expected in 1..=FRAMES {
            now += FRAME_EVERY;
            let (m, effect) = step_mode(mode, true, now);
            assert_eq!(effect, Some(Effect::Frame(expected % FRAMES)));
            mode = m;
        }
        let (mode, effect) = step_mode(mode, false, now);
        assert_eq!(effect, Some(Effect::Badge));
        let (mode, effect) = step_mode(mode, false, now + Duration::from_millis(1900));
        assert_eq!(effect, None);
        let (mode, effect) = step_mode(mode, false, now + BADGE_HOLD);
        assert_eq!((mode, effect), (Mode::Idle, Some(Effect::Idle)));
    }

    #[test]
    fn the_two_options_sit_in_an_options_submenu_before_quit() {
        let items = menu(false, false, true);
        let ids: Vec<&str> = items
            .iter()
            .map(|i| match i {
                TrayItem::Action { id, .. } | TrayItem::Check { id, .. } => id.as_str(),
                TrayItem::Submenu { label, .. } => label.as_str(),
                TrayItem::Separator => "-",
                _ => "?",
            })
            .collect();
        assert_eq!(
            ids,
            ["toggle", "child", "update", "-", "Options", "-", "quit"]
        );
        let TrayItem::Submenu { items: options, .. } = &items[4] else {
            panic!("Options submenu");
        };
        let option_ids: Vec<&str> = options
            .iter()
            .map(|i| match i {
                TrayItem::Check { id, .. } => id.as_str(),
                _ => "?",
            })
            .collect();
        let want: &[&str] = if cfg!(target_os = "macos") {
            &["hide_dock", "keep_running"]
        } else {
            &["keep_running"]
        };
        assert_eq!(option_ids, want);
    }

    #[test]
    fn new_work_during_the_badge_restarts_the_animation() {
        let t0 = Instant::now();
        let (_, effect) = step_mode(
            Mode::Badge {
                until: t0 + BADGE_HOLD,
            },
            true,
            t0,
        );
        assert_eq!(effect, Some(Effect::Frame(0)));
    }
}
