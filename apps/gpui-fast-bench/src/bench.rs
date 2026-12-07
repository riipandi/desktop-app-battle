//! Measurement helpers. The definitions are documented in
//! docs/research/gpui.md ("Bench app implementation") and must match the other apps.

use std::process::Command;
use std::time::Instant;

/// Used when the platform does not report the display refresh interval (60 Hz).
pub const FALLBACK_REFRESH_MS: f64 = 1000.0 / 60.0;

/// Nearest-rank percentile over an unsorted slice. Returns 0.0 for an empty slice.
pub fn percentile(values: &[f64], percent: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((percent / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Frame statistics of one measured window (docs/scenario-schema.md, common fields).
pub struct FrameStats {
    pub frames: usize,
    /// `None` when fewer than two frames were presented (no interval to measure).
    pub p50: Option<f64>,
    pub p95: Option<f64>,
    pub p99: Option<f64>,
    pub max: Option<f64>,
    pub dropped: usize,
}

/// Frame intervals of the main window while a measured window is open. GPUI Fast 0.1.22 has no
/// present callback (its `profiler` feature only times the CPU side of a present), so a frame is
/// a draw request of the main window: either every vsync (`redraw` mode: the view invalidates
/// itself, so every request draws and presents) or every call of `MainView::render` (`passive`
/// mode, used by `idle`, which must not force redraws).
/// A frame is dropped when its interval is longer than 2x the display refresh interval.
#[derive(Default)]
pub struct FrameRecorder {
    last: Option<Instant>,
    frames: usize,
    intervals_ms: Vec<f64>,
    refresh_ms: f64,
    passive: bool,
}

impl FrameRecorder {
    pub fn start(&mut self, refresh_ms: f64, passive: bool) {
        *self = FrameRecorder {
            refresh_ms,
            passive,
            ..Default::default()
        };
    }

    pub fn tick(&mut self, now: Instant) {
        if let Some(last) = self.last {
            self.intervals_ms
                .push(now.duration_since(last).as_secs_f64() * 1000.0);
        }
        self.frames += 1;
        self.last = Some(now);
    }

    /// Called from `render`: counts a frame only in passive mode.
    pub fn tick_render(&mut self, now: Instant) {
        if self.passive {
            self.tick(now);
        }
    }

    pub fn stats(&self) -> FrameStats {
        let intervals = &self.intervals_ms;
        let some = |value: f64| (!intervals.is_empty()).then_some(value);
        FrameStats {
            frames: self.frames,
            p50: some(percentile(intervals, 50.0)),
            p95: some(percentile(intervals, 95.0)),
            p99: some(percentile(intervals, 99.0)),
            max: some(intervals.iter().copied().fold(0.0, f64::max)),
            // Passive mode only sees frames the app chose to draw; a long gap there is
            // idleness, not a dropped frame.
            dropped: intervals
                .iter()
                .filter(|_| !self.passive)
                .filter(|interval| **interval > self.refresh_ms * 2.0)
                .count(),
        }
    }
}

/// Resident set size of this process right now, from `ps -o rss=` (KiB * 1024).
pub fn rss_bytes() -> Option<u64> {
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    let kib: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    Some(kib * 1024)
}

/// User + system CPU seconds used by this process so far (`getrusage(RUSAGE_SELF)`).
pub fn cpu_seconds() -> f64 {
    // SAFETY: getrusage only writes into the zeroed struct we pass.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut usage) != 0 {
            return 0.0;
        }
        usage
    };
    let seconds = |time: libc::timeval| time.tv_sec as f64 + time.tv_usec as f64 / 1_000_000.0;
    seconds(usage.ru_utime) + seconds(usage.ru_stime)
}

/// Two decimals, as the schema asks for times and percentages.
pub fn r2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub fn ms(duration: std::time::Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Milliseconds from the creation of this process to now. On macOS the start time comes
/// from `proc_pidinfo(PROC_PIDTBSDINFO)` (`pbi_start_tvsec/usec`, microsecond resolution, set
/// at fork). Returns `None` elsewhere or on failure; the caller then falls back to the
/// `main()` entry time.
#[cfg(target_os = "macos")]
pub fn since_process_start_ms() -> Option<f64> {
    use std::time::{SystemTime, UNIX_EPOCH};
    // SAFETY: proc_pidinfo fills a zeroed proc_bsdinfo of exactly the size we pass.
    let info = unsafe {
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let written = libc::proc_pidinfo(
            std::process::id() as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        );
        if written != size {
            return None;
        }
        info
    };
    let started_ms = info.pbi_start_tvsec as f64 * 1000.0 + info.pbi_start_tvusec as f64 / 1000.0;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs_f64()
        * 1000.0;
    Some(now_ms - started_ms)
}

#[cfg(not(target_os = "macos"))]
pub fn since_process_start_ms() -> Option<f64> {
    None
}
