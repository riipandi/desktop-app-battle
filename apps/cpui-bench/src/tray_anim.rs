//! The tray icon while work runs: an 8-frame animation at 10 fps with the progress as title text
//! and tooltip, then the busy badge for 2 s, then the idle icon. `Anim` is the pure state machine
//! (tested without a tray); `Ticker` wakes the event loop every 100 ms while it is not idle,
//! because cpui only runs `App::update` when something wakes it.

use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use cpui::Waker;

/// Frames of `assets/tray/macos/anim`, played at `FPS`.
pub const FRAMES: usize = 8;
pub const FPS: u32 = 10;
/// How long the busy badge stays after the work ends.
pub const BADGE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Image {
    Idle,
    Busy,
    Frame(usize),
}

/// What the tray should show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub image: Image,
    /// Text next to the icon (macOS); `None` clears it.
    pub title: Option<String>,
    /// `None` leaves the tooltip to the window state ("window visible").
    pub tooltip: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Running(Instant),
    Badge(Instant),
}

pub struct Anim {
    phase: Phase,
    shown: Option<(Image, Option<u8>)>,
}

impl Default for Anim {
    fn default() -> Anim {
        Anim {
            phase: Phase::Idle,
            shown: None,
        }
    }
}

impl Anim {
    /// Whether the tray is showing something other than the idle icon (so a ticker must run).
    pub fn active(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Advances to `now`. Returns what to show when it differs from what is shown.
    pub fn step(&mut self, now: Instant, busy: bool, percent: Option<u8>) -> Option<Look> {
        match self.phase {
            Phase::Idle if busy => self.phase = Phase::Running(now),
            Phase::Idle => return None,
            Phase::Running(_) if !busy => self.phase = Phase::Badge(now + BADGE),
            Phase::Badge(_) if busy => self.phase = Phase::Running(now),
            Phase::Badge(until) if now >= until => self.phase = Phase::Idle,
            _ => {}
        }
        let (image, percent, title, tooltip) = match self.phase {
            Phase::Running(since) => {
                let frame = (now.saturating_duration_since(since).as_millis() as u32 * FPS / 1000)
                    as usize
                    % FRAMES;
                let tooltip = match percent {
                    Some(percent) => format!("Battle CPUI: working, {percent}%"),
                    None => "Battle CPUI: working".to_string(),
                };
                (
                    Image::Frame(frame),
                    percent,
                    percent.map(|percent| format!("{percent}%")),
                    Some(tooltip),
                )
            }
            Phase::Badge(_) => (
                Image::Busy,
                None,
                None,
                Some("Battle CPUI: done".to_string()),
            ),
            Phase::Idle => (Image::Idle, None, None, None),
        };
        if self.shown == Some((image, percent)) {
            return None;
        }
        self.shown = Some((image, percent));
        Some(Look {
            image,
            title,
            tooltip,
        })
    }
}

/// A thread that wakes the app every 100 ms while switched on; asleep (blocked) otherwise.
pub struct Ticker {
    commands: Sender<bool>,
    on: bool,
}

impl Ticker {
    pub fn spawn(waker: Waker) -> Ticker {
        let (commands, receiver) = channel::<bool>();
        let _ = std::thread::Builder::new()
            .name("tray-ticker".into())
            .spawn(move || {
                let mut on = false;
                loop {
                    let command = if on {
                        receiver.recv_timeout(Duration::from_millis(1000 / FPS as u64))
                    } else {
                        receiver
                            .recv()
                            .map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected)
                    };
                    match command {
                        Ok(state) => on = state,
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => waker.wake(),
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
            });
        Ticker {
            commands,
            on: false,
        }
    }

    pub fn set(&mut self, on: bool) {
        if self.on != on {
            self.on = on;
            let _ = self.commands.send(on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_frames_then_the_badge_then_idle() {
        let mut anim = Anim::default();
        let t0 = Instant::now();
        assert_eq!(anim.step(t0, false, None), None, "idle shows nothing new");
        assert!(!anim.active());

        let first = anim.step(t0, true, Some(0)).unwrap();
        assert_eq!(first.image, Image::Frame(0));
        assert_eq!(first.title.as_deref(), Some("0%"));
        assert!(anim.active());

        // The same frame and percent: nothing to update.
        assert_eq!(
            anim.step(t0 + Duration::from_millis(50), true, Some(0)),
            None
        );
        // 100 ms later the next frame, with the new percent in title and tooltip.
        let next = anim
            .step(t0 + Duration::from_millis(100), true, Some(42))
            .unwrap();
        assert_eq!(next.image, Image::Frame(1));
        assert_eq!(next.title.as_deref(), Some("42%"));
        assert!(next.tooltip.unwrap().contains("42%"));
        // The animation wraps after eight frames.
        let wrapped = anim
            .step(t0 + Duration::from_millis(800), true, Some(42))
            .unwrap();
        assert_eq!(wrapped.image, Image::Frame(0));

        // Work ends: the busy badge, no title.
        let end = t0 + Duration::from_secs(5);
        let badge = anim.step(end, false, None).unwrap();
        assert_eq!(badge.image, Image::Busy);
        assert_eq!(badge.title, None);
        assert!(anim.active());
        assert_eq!(
            anim.step(end + Duration::from_millis(1900), false, None),
            None
        );
        // After 2 s: idle again.
        let idle = anim.step(end + BADGE, false, None).unwrap();
        assert_eq!(idle.image, Image::Idle);
        assert!(!anim.active());
    }

    #[test]
    fn new_work_during_the_badge_restarts_the_animation() {
        let mut anim = Anim::default();
        let t0 = Instant::now();
        anim.step(t0, true, None);
        anim.step(t0 + Duration::from_secs(1), false, None);
        let again = anim
            .step(t0 + Duration::from_millis(1500), true, Some(5))
            .unwrap();
        assert_eq!(again.image, Image::Frame(0));
        assert_eq!(again.title.as_deref(), Some("5%"));
    }
}
