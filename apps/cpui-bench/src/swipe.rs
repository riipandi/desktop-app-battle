//! Back and forward by a two-finger trackpad swipe, from the scroll events it arrives as: macOS
//! sends a swipe event only for three fingers or a mouse button. Every app feeds its scroll
//! deltas to one [`Swipe`], so the gesture works the same everywhere (KI-177).

use std::time::{Duration, Instant};

/// Points the fingers must move sideways.
const DISTANCE: f32 = 80.0;
/// Without an event for this long, the next one starts a new swipe. Until then the system may
/// still send momentum of the last one.
const QUIET: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Back,
    Forward,
}

#[derive(Debug, Default)]
pub struct Swipe {
    moved: (f32, f32),
    last: Option<Instant>,
    done: bool,
}

impl Swipe {
    /// Adds one scroll delta: `dx` is positive when the fingers move right. Returns a step once
    /// per swipe, when it went far enough and clearly sideways.
    pub fn add(&mut self, dx: f32, dy: f32, now: Instant) -> Option<Step> {
        if dx == 0.0 && dy == 0.0 {
            return None;
        }
        if self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) > QUIET)
        {
            *self = Swipe::default();
        }
        self.last = Some(now);
        self.moved.0 += dx;
        self.moved.1 += dy;
        let (x, y) = self.moved;
        if self.done || x.abs() < DISTANCE || x.abs() < 2.0 * y.abs() {
            return None;
        }
        self.done = true;
        Some(if x > 0.0 { Step::Back } else { Step::Forward })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds one delta every 10 ms from `start` on and returns the steps.
    fn feed(swipe: &mut Swipe, start: Instant, deltas: &[(f32, f32)]) -> Vec<Step> {
        let at = |n: usize| start + Duration::from_millis(10 * n as u64);
        deltas
            .iter()
            .enumerate()
            .filter_map(|(n, (dx, dy))| swipe.add(*dx, *dy, at(n)))
            .collect()
    }

    #[test]
    fn a_swipe_is_one_step_however_long_it_is() {
        let mut swipe = Swipe::default();
        let now = Instant::now();
        assert_eq!(feed(&mut swipe, now, &[(20.0, 2.0); 30]), [Step::Back]);
        // The next one, after a pause, goes the other way.
        let later = now + Duration::from_secs(1);
        assert_eq!(
            feed(&mut swipe, later, &[(-20.0, 0.0); 30]),
            [Step::Forward]
        );
    }

    #[test]
    fn short_and_diagonal_scrolls_are_no_swipe() {
        let now = Instant::now();
        assert!(feed(&mut Swipe::default(), now, &[(10.0, 0.0); 7]).is_empty());
        assert!(feed(&mut Swipe::default(), now, &[(10.0, 8.0); 40]).is_empty());
    }
}
