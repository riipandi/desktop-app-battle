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
            .then_some(info.pbi_start_tvsec as f64 + info.pbi_start_tvusec as f64 / 1e6)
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

/// Frame intervals: time between consecutive presented frames of the main window while a
/// recording runs. A frame is the `App::paint` callback of the heartbeat area, which runs once
/// per drawn frame, just before the frame is presented (cpui has no present callback). The app
/// passes the first display tick after the draw, so two draws before one tick are one frame: the
/// screen shows only the later one.
#[derive(Default)]
pub struct FrameRecorder {
    recording: bool,
    ticks: usize,
    last: Option<Instant>,
    intervals_ms: Vec<f64>,
}

/// Two ticks closer than this are the same display tick (120 Hz is 8.3 ms, the callback jitters
/// by well under 1 ms).
const SAME_TICK: std::time::Duration = std::time::Duration::from_millis(4);

impl FrameRecorder {
    pub fn start(&mut self) {
        *self = FrameRecorder {
            recording: true,
            ..FrameRecorder::default()
        };
    }

    /// Ends the window: later frames are not counted, so `stats` can be read at any time.
    pub fn stop(&mut self) {
        self.recording = false;
    }

    pub fn tick(&mut self, now: Instant) {
        if !self.recording
            || self
                .last
                .is_some_and(|last| now.saturating_duration_since(last) < SAME_TICK)
        {
            return;
        }
        self.ticks += 1;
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

    /// Frame fields of docs/scenario-schema.md. A frame is dropped when its interval is longer
    /// than two display refresh intervals. With fewer than two frames there is no interval, so
    /// the percentiles are `null`.
    pub fn stats(&self, refresh_ms: f64) -> Map<String, Value> {
        let intervals = &self.intervals_ms;
        let threshold = 2.0 * refresh_ms;
        let round = |value: f64| (value * 100.0).round() / 100.0;
        let some = |value: f64| (!intervals.is_empty()).then(|| round(value));
        let mean = intervals.iter().sum::<f64>() / intervals.len().max(1) as f64;
        let Value::Object(map) = json!({
            "frames": self.ticks,
            "frame_ms_p50": some(percentile(intervals, 50.0)),
            "frame_ms_p95": some(percentile(intervals, 95.0)),
            "frame_ms_p99": some(percentile(intervals, 99.0)),
            "frame_ms_max": some(intervals.iter().copied().fold(0.0, f64::max)),
            "dropped_frames": intervals.iter().filter(|ms| **ms > threshold).count(),
            "refresh_hz": round(1000.0 / refresh_ms),
            "frame_ms_mean": some(mean),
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

/// The time of the latest display-link tick, written by CoreVideo's thread.
static LAST_TICK: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

/// A free-running display link of the main display that records when each refresh tick fires.
/// GPUI's "next frame" callback is a tick of the same kind, so a frame's presented time is
/// aligned to a tick the same way. Stopped on drop.
pub struct Vsync {
    link: *mut std::ffi::c_void,
}

#[cfg(target_os = "macos")]
impl Vsync {
    pub fn start() -> Option<Vsync> {
        use std::ffi::c_void;

        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGMainDisplayID() -> u32;
        }
        #[link(name = "CoreVideo", kind = "framework")]
        unsafe extern "C" {
            fn CVDisplayLinkCreateWithCGDisplay(display: u32, link: *mut *mut c_void) -> i32;
            fn CVDisplayLinkSetOutputCallback(
                link: *mut c_void,
                callback: extern "C" fn(
                    *mut c_void,
                    *const c_void,
                    *const c_void,
                    u64,
                    *mut u64,
                    *mut c_void,
                ) -> i32,
                context: *mut c_void,
            ) -> i32;
            fn CVDisplayLinkStart(link: *mut c_void) -> i32;
        }
        extern "C" fn tick(
            _: *mut c_void,
            _: *const c_void,
            _: *const c_void,
            _: u64,
            _: *mut u64,
            _: *mut c_void,
        ) -> i32 {
            if let Ok(mut last) = LAST_TICK.lock() {
                *last = Some(Instant::now());
            }
            0
        }
        // SAFETY: plain CoreVideo calls; the callback only locks a mutex and the link is stopped
        // and released in `drop`.
        unsafe {
            let mut link: *mut c_void = std::ptr::null_mut();
            if CVDisplayLinkCreateWithCGDisplay(CGMainDisplayID(), &mut link) != 0
                || link.is_null()
                || CVDisplayLinkSetOutputCallback(link, tick, std::ptr::null_mut()) != 0
                || CVDisplayLinkStart(link) != 0
            {
                return None;
            }
            Some(Vsync { link })
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl Vsync {
    pub fn start() -> Option<Vsync> {
        None
    }
}

#[cfg(target_os = "macos")]
impl Drop for Vsync {
    fn drop(&mut self) {
        #[link(name = "CoreVideo", kind = "framework")]
        unsafe extern "C" {
            fn CVDisplayLinkStop(link: *mut std::ffi::c_void) -> i32;
            fn CVDisplayLinkRelease(link: *mut std::ffi::c_void);
        }
        // SAFETY: `link` came from `CVDisplayLinkCreateWithCGDisplay` and is released once.
        unsafe {
            CVDisplayLinkStop(self.link);
            CVDisplayLinkRelease(self.link);
        }
    }
}

/// The first refresh tick after `t`, from the latest recorded tick and the refresh period (ticks
/// are periodic). `None` before the first tick.
pub fn next_tick_after(t: Instant, period_ms: f64) -> Option<Instant> {
    let last = (*LAST_TICK.lock().ok()?)?;
    Some(tick_after(last, t, period_ms))
}

fn tick_after(last: Instant, t: Instant, period_ms: f64) -> Instant {
    let period = std::time::Duration::from_secs_f64(period_ms / 1000.0);
    if t >= last {
        let n = (t - last).as_secs_f64() / period.as_secs_f64();
        last + period.mul_f64(n.floor() + 1.0)
    } else {
        let k = ((last - t).as_secs_f64() / period.as_secs_f64()).floor();
        last - period.mul_f64(k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_tick_follows_the_time_on_either_side_of_the_last_one() {
        let last = Instant::now();
        let ms = |n: u64| std::time::Duration::from_millis(n);
        let near =
            |a: Instant, b: Instant| a.max(b) - a.min(b) < std::time::Duration::from_micros(5);
        // 10 ms period: ticks at last + 10 n.
        assert!(near(tick_after(last, last + ms(3), 10.0), last + ms(10)));
        assert!(near(tick_after(last, last + ms(25), 10.0), last + ms(30)));
        let later = last + ms(100);
        assert!(near(tick_after(later, later - ms(3), 10.0), later));
        assert!(near(
            tick_after(later, later - ms(35), 10.0),
            later - ms(30)
        ));
    }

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
    fn fewer_than_two_frames_give_null_intervals() {
        let mut recorder = FrameRecorder::default();
        recorder.start();
        recorder.tick(Instant::now());
        let stats = recorder.stats(16.67);
        assert_eq!(stats["frames"], 1);
        assert!(stats["frame_ms_p50"].is_null());
        assert_eq!(stats["dropped_frames"], 0);
    }

    #[test]
    fn two_draws_before_one_display_tick_are_one_frame() {
        let mut recorder = FrameRecorder::default();
        recorder.start();
        let base = Instant::now();
        for at in [0, 0, 17, 17, 33] {
            recorder.tick(base + std::time::Duration::from_millis(at));
        }
        assert_eq!(recorder.stats(16.67)["frames"], 3);
        assert_eq!(recorder.intervals(), [17.0, 16.0]);
    }

    #[test]
    fn stop_freezes_the_window() {
        let mut recorder = FrameRecorder::default();
        recorder.start();
        recorder.tick(Instant::now());
        recorder.stop();
        recorder.tick(Instant::now());
        assert_eq!(recorder.stats(16.67)["frames"], 1);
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
