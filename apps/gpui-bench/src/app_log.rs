//! App data and log folders, and a file logger for the `log` crate. Framework-independent: copied
//! unchanged into each app's `src/` (`make check-shared` verifies the copies match).
//!
//! Folders, first match wins:
//!
//! | Folder | Override       | Framework value   | Fallback (macOS)                          |
//! | ------ | -------------- | ----------------- | ----------------------------------------- |
//! | data   | `APP_DATA_DIR` | `builtin`, if any | `~/Library/Application Support/<id>`      |
//! | logs   | `APP_LOG_DIR`  | `builtin`, if any | `~/Library/Logs/<id>` (shown in Console)  |
//!
//! The log file is `<logs>/<stem>.log`, one line per record:
//! `2026-12-06T10:15:02.123Z INFO  target: message`. A file over 5 MB at startup moves to
//! `<stem>.1.log` (one old file kept). `RUST_LOG` sets the level for the app's own records (a
//! level name: `error`, `warn`, `info`, `debug`, `trace`; default `info`); records from other
//! crates are kept from `warn` up.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Data and log folders of one app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub data: PathBuf,
    pub logs: PathBuf,
}

/// Resolves the folders from the process environment. `builtin` is what the framework reports,
/// for frameworks that have such an API.
pub fn resolve(id: &str, builtin: Option<AppPaths>) -> AppPaths {
    resolve_with(id, builtin, |name| std::env::var_os(name))
}

/// [`resolve`] with an injected environment lookup.
pub fn resolve_with(
    id: &str,
    builtin: Option<AppPaths>,
    var: impl Fn(&str) -> Option<OsString>,
) -> AppPaths {
    let set = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = set("HOME").unwrap_or_else(std::env::temp_dir);
    let library = home.join("Library");
    let fallback = builtin.unwrap_or_else(|| AppPaths {
        data: library.join("Application Support").join(id),
        logs: library.join("Logs").join(id),
    });
    AppPaths {
        data: set("APP_DATA_DIR").unwrap_or(fallback.data),
        logs: set("APP_LOG_DIR").unwrap_or(fallback.logs),
    }
}

const MAX_BYTES: u64 = 5_000_000;

struct FileLogger {
    file: Mutex<File>,
    app_target: String,
    level: log::LevelFilter,
}

impl FileLogger {
    fn allows(&self, metadata: &log::Metadata<'_>) -> bool {
        let own = metadata.target().starts_with(&self.app_target);
        let max = if own {
            self.level
        } else {
            log::LevelFilter::Warn
        };
        metadata.level() <= max
    }
}

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        self.allows(metadata)
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.allows(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} {}: {}\n",
            timestamp(SystemTime::now()),
            record.level(),
            record.target(),
            record.args()
        );
        if let Ok(mut file) = self.file.lock() {
            // A failed log write must not take the app down.
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {
        if let Ok(mut file) = self.file.lock() {
            let _ = file.flush();
        }
    }
}

/// Creates both folders, rotates and opens `<logs>/<stem>.log`, installs the logger for records
/// whose target starts with `app_target` (the crate name, e.g. `gpui_bench`), and logs panics.
/// Call it after the app installs its own panic hook: this one chains to it. Returns the log path.
pub fn init(paths: &AppPaths, stem: &str, app_target: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(&paths.data)?;
    fs::create_dir_all(&paths.logs)?;
    let path = paths.logs.join(format!("{stem}.log"));
    rotate(&path, &paths.logs.join(format!("{stem}.1.log")), MAX_BYTES)?;
    let file = OpenOptions::new().create(true).append(true).open(&path)?;
    let level = std::env::var("RUST_LOG")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(log::LevelFilter::Info);
    let logger = FileLogger {
        file: Mutex::new(file),
        app_target: app_target.to_owned(),
        level,
    };
    log::set_logger(Box::leak(Box::new(logger))).map_err(|e| io::Error::other(e.to_string()))?;
    log::set_max_level(level.max(log::LevelFilter::Warn));
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        log::error!(target: "panic", "thread '{}' {info}", thread.name().unwrap_or("<unnamed>"));
        previous(info);
    }));
    Ok(path)
}

/// Moves `path` to `old` (replacing it) when `path` is larger than `max` bytes.
fn rotate(path: &Path, old: &Path, max: u64) -> io::Result<()> {
    match fs::metadata(path) {
        Ok(meta) if meta.len() > max => fs::rename(path, old),
        _ => Ok(()),
    }
}

/// UTC time as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
fn timestamp(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since.as_secs();
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60,
        since.subsec_millis()
    )
}

#[cfg(test)]
mod app_log_tests {
    use super::*;
    use std::time::Duration;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn folders_follow_override_then_builtin_then_library() {
        let fallback = resolve_with("dev.battle.x", None, env(&[("HOME", "/h")]));
        assert_eq!(
            fallback.data,
            PathBuf::from("/h/Library/Application Support/dev.battle.x")
        );
        assert_eq!(fallback.logs, PathBuf::from("/h/Library/Logs/dev.battle.x"));
        let builtin = AppPaths {
            data: "/b/data".into(),
            logs: "/b/logs".into(),
        };
        let from_framework = resolve_with("x", Some(builtin), env(&[("APP_LOG_DIR", "/o/logs")]));
        assert_eq!(from_framework.data, PathBuf::from("/b/data"));
        assert_eq!(from_framework.logs, PathBuf::from("/o/logs"));
        let empty = resolve_with("x", None, env(&[("HOME", "/h"), ("APP_DATA_DIR", "")]));
        assert_eq!(
            empty.data,
            PathBuf::from("/h/Library/Application Support/x")
        );
    }

    #[test]
    fn timestamp_is_utc_iso8601() {
        let t = UNIX_EPOCH + Duration::from_millis(1_796_559_302_123);
        assert_eq!(timestamp(t), "2026-12-06T12:15:02.123Z");
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
        let leap = UNIX_EPOCH + Duration::from_secs(951_782_400);
        assert_eq!(timestamp(leap), "2000-02-29T00:00:00.000Z");
    }

    #[test]
    fn rotation_keeps_one_old_file() {
        let dir = std::env::temp_dir().join(format!("app-log-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (path, old) = (dir.join("a.log"), dir.join("a.1.log"));
        fs::write(&path, b"0123456789").unwrap();
        rotate(&path, &old, 100).unwrap();
        assert!(path.exists() && !old.exists());
        rotate(&path, &old, 5).unwrap();
        assert!(!path.exists() && fs::read(&old).unwrap() == b"0123456789");
        fs::remove_dir_all(&dir).unwrap();
    }
}
