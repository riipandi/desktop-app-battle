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

/// Frame intervals: time between the starts of two consecutive frame requests of the
/// main window while a recorded phase is running. Every request in a recorded phase
/// draws and presents, so this is the interval between consecutive presented frames.
/// A frame is dropped when its interval is longer than 2x the display refresh interval.
#[derive(Default)]
pub struct FrameRecorder {
    last: Option<Instant>,
    intervals_ms: Vec<f64>,
    started: Option<Instant>,
    refresh_ms: f64,
}

impl FrameRecorder {
    pub fn start(&mut self, refresh_ms: f64) {
        *self = FrameRecorder {
            last: None,
            intervals_ms: Vec::new(),
            started: Some(Instant::now()),
            refresh_ms,
        };
    }

    pub fn tick(&mut self, now: Instant) {
        if let Some(last) = self.last {
            self.intervals_ms
                .push(now.duration_since(last).as_secs_f64() * 1000.0);
        }
        self.last = Some(now);
    }

    /// JSON object fragment (without braces) with the frame statistics.
    pub fn json_fields(&self) -> String {
        let intervals = &self.intervals_ms;
        let mean = if intervals.is_empty() {
            0.0
        } else {
            intervals.iter().sum::<f64>() / intervals.len() as f64
        };
        let dropped = intervals
            .iter()
            .filter(|interval| **interval > self.refresh_ms * 2.0)
            .count();
        let window_ms = self
            .started
            .map(|started| started.elapsed().as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        format!(
            "\"frames\":{},\"frame_window_ms\":{:.1},\"frame_ms_mean\":{:.2},\"frame_ms_p50\":{:.2},\
             \"frame_ms_p95\":{:.2},\"frame_ms_p99\":{:.2},\"frame_ms_max\":{:.2},\
             \"dropped_frames\":{},\"refresh_interval_ms\":{:.2},\"dropped_threshold_ms\":{:.2}",
            intervals.len() + 1,
            window_ms,
            mean,
            percentile(intervals, 50.0),
            percentile(intervals, 95.0),
            percentile(intervals, 99.0),
            intervals.iter().copied().fold(0.0, f64::max),
            dropped,
            self.refresh_ms,
            self.refresh_ms * 2.0,
        )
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

pub fn ms(duration: std::time::Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

pub fn json_opt(value: Option<u64>) -> String {
    value.map_or_else(|| "null".to_string(), |value| value.to_string())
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
