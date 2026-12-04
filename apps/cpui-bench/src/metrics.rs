//! Measurement helpers. The definitions are documented in docs/research/cpui.md
//! ("Bench app implementation") and must match the other apps.

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

static MAIN_ENTRY: OnceLock<Instant> = OnceLock::new();

/// Call first thing in `main`; the fallback clock when the process start time is unavailable.
pub fn mark_main_entry() {
    let _ = MAIN_ENTRY.set(Instant::now());
}

/// Process start as seconds since the Unix epoch, from the kernel (macOS `proc_pidinfo`).
#[cfg(target_os = "macos")]
fn process_start_epoch() -> Option<f64> {
    // SAFETY: `info` is a plain-old-data struct that proc_pidinfo fills in.
    unsafe {
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let written = libc::proc_pidinfo(
            std::process::id() as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        );
        (written == size && info.pbi_start_tvsec > 0)
            .then(|| info.pbi_start_tvsec as f64 + info.pbi_start_tvusec as f64 / 1e6)
    }
}

#[cfg(not(target_os = "macos"))]
fn process_start_epoch() -> Option<f64> {
    None
}

/// Where the elapsed time of `FIRST_FRAME_MS` starts.
pub fn start_basis() -> &'static str {
    if process_start_epoch().is_some() {
        "process_start"
    } else {
        "main_entry"
    }
}

/// Milliseconds from process start (kernel start time, microsecond resolution) to now; from
/// `main()` entry when the kernel time is not available.
pub fn since_process_start_ms() -> f64 {
    if let Some(start) = process_start_epoch()
        && let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH)
    {
        return ((now.as_secs_f64() - start) * 1000.0).max(0.0);
    }
    MAIN_ENTRY
        .get()
        .map_or(0.0, |entry| entry.elapsed().as_secs_f64() * 1000.0)
}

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

/// Frame intervals: time between consecutive painted (presented) frames of the main window while
/// a recording is running. A frame is the `App::paint` callback of the heartbeat area, which
/// runs once per drawn frame, just before the frame is presented.
#[derive(Default)]
pub struct FrameRecorder {
    recording: bool,
    last: Option<Instant>,
    intervals_ms: Vec<f64>,
    started: Option<Instant>,
}

impl FrameRecorder {
    pub fn start(&mut self) {
        *self = FrameRecorder {
            recording: true,
            last: None,
            intervals_ms: Vec::new(),
            started: Some(Instant::now()),
        };
    }

    pub fn is_started(&self) -> bool {
        self.started.is_some()
    }

    pub fn tick(&mut self, now: Instant) {
        if !self.recording {
            return;
        }
        if let Some(last) = self.last {
            self.intervals_ms
                .push(now.duration_since(last).as_secs_f64() * 1000.0);
        }
        self.last = Some(now);
    }

    #[cfg(test)]
    pub fn intervals(&self) -> &[f64] {
        &self.intervals_ms
    }

    /// Frame statistics as JSON fields. A frame is dropped when its interval is longer than
    /// two display refresh intervals.
    pub fn stats(&self, refresh_ms: f64) -> Map<String, Value> {
        let intervals = &self.intervals_ms;
        let threshold = 2.0 * refresh_ms;
        let mean = if intervals.is_empty() {
            0.0
        } else {
            intervals.iter().sum::<f64>() / intervals.len() as f64
        };
        let dropped = intervals.iter().filter(|ms| **ms > threshold).count();
        let window_ms = self
            .started
            .map_or(0.0, |started| started.elapsed().as_secs_f64() * 1000.0);
        let round = |value: f64| (value * 100.0).round() / 100.0;
        let Value::Object(map) = json!({
            "frames": if intervals.is_empty() { 0 } else { intervals.len() + 1 },
            "frame_window_ms": round(window_ms),
            "frame_ms_mean": round(mean),
            "frame_ms_p50": round(percentile(intervals, 50.0)),
            "frame_ms_p95": round(percentile(intervals, 95.0)),
            "frame_ms_p99": round(percentile(intervals, 99.0)),
            "frame_ms_max": round(intervals.iter().copied().fold(0.0, f64::max)),
            "dropped_frames": dropped,
            "refresh_hz": round(1000.0 / refresh_ms),
            "dropped_threshold_ms": round(threshold),
        }) else {
            unreachable!()
        };
        map
    }
}

/// Resident set size of this process now, in bytes (`task_info(MACH_TASK_BASIC_INFO)`).
#[cfg(target_os = "macos")]
#[allow(deprecated)]
pub fn rss_bytes() -> Option<u64> {
    // SAFETY: the buffer and count match the flavor requested.
    unsafe {
        let mut info: libc::mach_task_basic_info = std::mem::zeroed();
        let mut count = libc::MACH_TASK_BASIC_INFO_COUNT;
        let result = libc::task_info(
            libc::mach_task_self(),
            libc::MACH_TASK_BASIC_INFO,
            (&mut info as *mut libc::mach_task_basic_info).cast(),
            &mut count,
        );
        (result == 0).then_some(info.resident_size)
    }
}

#[cfg(not(target_os = "macos"))]
pub fn rss_bytes() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4096)
}

/// User plus system CPU seconds used by this process so far.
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
    (duration.as_secs_f64() * 100_000.0).round() / 100.0
}

/// Nominal refresh interval of the main display in milliseconds (60 Hz when unknown).
#[cfg(target_os = "macos")]
pub fn refresh_interval_ms() -> f64 {
    use std::ffi::c_void;

    #[repr(C)]
    struct CvTime {
        time_value: i64,
        time_scale: i32,
        flags: i32,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGMainDisplayID() -> u32;
    }
    #[link(name = "CoreVideo", kind = "framework")]
    unsafe extern "C" {
        fn CVDisplayLinkCreateWithCGDisplay(display: u32, link: *mut *mut c_void) -> i32;
        fn CVDisplayLinkGetNominalOutputVideoRefreshPeriod(link: *mut c_void) -> CvTime;
        fn CVDisplayLinkRelease(link: *mut c_void);
    }
    // SAFETY: plain CoreVideo calls; the link is released before returning.
    unsafe {
        let mut link: *mut c_void = std::ptr::null_mut();
        if CVDisplayLinkCreateWithCGDisplay(CGMainDisplayID(), &mut link) != 0 || link.is_null() {
            return 1000.0 / 60.0;
        }
        let period = CVDisplayLinkGetNominalOutputVideoRefreshPeriod(link);
        CVDisplayLinkRelease(link);
        let indefinite = period.flags & 1 != 0;
        if indefinite || period.time_value <= 0 || period.time_scale <= 0 {
            return 1000.0 / 60.0;
        }
        let interval = period.time_value as f64 / period.time_scale as f64 * 1000.0;
        if (1.0..=100.0).contains(&interval) {
            interval
        } else {
            1000.0 / 60.0
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn refresh_interval_ms() -> f64 {
    1000.0 / 60.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_use_nearest_rank() {
        let values = [5.0, 1.0, 3.0, 2.0, 4.0];
        assert_eq!(percentile(&values, 50.0), 3.0);
        assert_eq!(percentile(&values, 95.0), 5.0);
        assert_eq!(percentile(&[], 50.0), 0.0);
    }

    #[test]
    fn dropped_frames_use_twice_the_refresh_interval() {
        let mut recorder = FrameRecorder::default();
        recorder.start();
        let base = Instant::now();
        let mut at = base;
        recorder.tick(at);
        for gap in [16.0, 17.0, 40.0, 16.0] {
            at += std::time::Duration::from_secs_f64(gap / 1000.0);
            recorder.tick(at);
        }
        let stats = recorder.stats(16.67);
        assert_eq!(stats["frames"], 5);
        assert_eq!(stats["dropped_frames"], 1);
    }

    #[test]
    fn ignores_ticks_before_start() {
        let mut recorder = FrameRecorder::default();
        recorder.tick(Instant::now());
        recorder.tick(Instant::now());
        assert!(recorder.intervals().is_empty());
    }

    #[test]
    fn refresh_interval_is_sane() {
        assert!((1.0..=100.0).contains(&refresh_interval_ms()));
    }
}
