//! "Check for updates" with `cargo-packager-updater`: fetch the manifest, and when a newer
//! version is announced, download the artifact and verify its minisign signature. "Install and
//! Relaunch" then replaces the running `.app` with the downloaded bytes (`Update::install`) and
//! starts the new one. `--scenario=update-install` runs the whole flow without a window
//! (docs/scenario-schema.md, "update-install contract").

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Instant;

use cargo_packager_updater::{Config, Update, UpdaterBuilder};
use cpui::Waker;
use serde_json::{Map, json};

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    UpToDate { remote: String },
    Available { version: String, verified: bool },
    Failed(String),
}

/// A verified download that "Install and Relaunch" can put in place.
#[derive(Debug, Clone)]
pub struct Pending {
    update: Update,
    bytes: Arc<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub status: Status,
    pub manifest_ms: f64,
    pub verify_ms: Option<f64>,
    pub pending: Option<Pending>,
}

impl Status {
    /// The message the status bar shows (docs/design.md).
    pub fn message(&self) -> String {
        match self {
            Status::UpToDate { .. } => "You\u{2019}re up to date.".to_string(),
            Status::Available {
                version,
                verified: true,
            } => format!("Version {version} is available."),
            Status::Available { .. } => "The update signature is not valid.".to_string(),
            Status::Failed(_) => "Could not check for updates.".to_string(),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Status::UpToDate { remote } => format!("up to date (latest {remote})"),
            Status::Available { version, verified } => format!(
                "update available: {version} ({})",
                if *verified {
                    "signature verified"
                } else {
                    "signature not verified"
                }
            ),
            Status::Failed(error) => format!("update check failed: {error}"),
        }
    }
}

/// Runs the check on the calling thread (blocking: call it from a worker).
pub fn check(url: &str, pubkey: &str, current_version: &str) -> Report {
    let started = Instant::now();
    let failed = |error: String| Report {
        status: Status::Failed(error),
        manifest_ms: started.elapsed().as_secs_f64() * 1000.0,
        verify_ms: None,
        pending: None,
    };
    let update = match find_update(url, pubkey, current_version) {
        Ok(update) => update,
        Err(error) => return failed(error),
    };
    let manifest_ms = started.elapsed().as_secs_f64() * 1000.0;
    let Some(update) = update else {
        return Report {
            status: Status::UpToDate {
                remote: current_version.to_string(),
            },
            manifest_ms,
            verify_ms: None,
            pending: None,
        };
    };
    // `check` does not verify anything: the signature is checked when the artifact is downloaded.
    let verify_started = Instant::now();
    let mut pending = None;
    let status = match update.download() {
        Ok(bytes) => {
            let version = update.version.clone();
            pending = Some(Pending {
                update,
                bytes: Arc::new(bytes),
            });
            Status::Available {
                version,
                verified: true,
            }
        }
        // A bad signature is a result (`signature_valid: false`), not a failed check.
        Err(error) if is_signature_error(&error) => Status::Available {
            version: update.version.clone(),
            verified: false,
        },
        Err(error) => Status::Failed(format!("download: {error}")),
    };
    Report {
        status,
        manifest_ms,
        verify_ms: Some(verify_started.elapsed().as_secs_f64() * 1000.0),
        pending,
    }
}

fn is_signature_error(error: &cargo_packager_updater::Error) -> bool {
    use cargo_packager_updater::Error;
    matches!(
        error,
        Error::Minisign(_) | Error::SignatureUtf8(_) | Error::Base64(_)
    )
}

/// The manifest check: `Ok(None)` when the manifest is not newer than `current_version`.
fn find_update(url: &str, pubkey: &str, current_version: &str) -> Result<Option<Update>, String> {
    let endpoint = url
        .parse()
        .map_err(|error| format!("bad update url: {error}"))?;
    let version = current_version
        .parse()
        .map_err(|error| format!("bad version: {error}"))?;
    let config = Config {
        endpoints: vec![endpoint],
        pubkey: pubkey.to_string(),
        ..Default::default()
    };
    UpdaterBuilder::new(version, config)
        .build()
        .and_then(|updater| updater.check())
        .map_err(|error| error.to_string())
}

/// Runs [`check`] on a new thread and wakes the app with the result.
pub fn spawn_check(
    url: String,
    pubkey: String,
    results: Sender<Report>,
    waker: Waker,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("update-check".into())
        .spawn(move || {
            let report = check(&url, &pubkey, env!("CARGO_PKG_VERSION"));
            let _ = results.send(report);
            waker.wake();
        })
        .map(drop)
}

/// Replaces the running `.app` with the verified download, then arranges for the new one to
/// start once this process has exited. Blocking: call it from a worker.
pub fn install_and_relaunch(pending: &Pending) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    pending
        .update
        .install(pending.bytes.as_ref().clone())
        .map_err(|error| error.to_string())?;
    relaunch_after_exit(&exe).map_err(|error| error.to_string())
}

/// The `.app` that contains `exe`, when there is one.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .map(Path::to_path_buf)
}

/// Waits for this process to end (the single-instance socket is free then), then opens the
/// bundle through Launch Services, or runs the binary when it is not in a bundle.
fn relaunch_after_exit(exe: &Path) -> std::io::Result<()> {
    let target = bundle_of(exe).unwrap_or_else(|| exe.to_path_buf());
    Command::new("/bin/sh")
        .args([
            "-c",
            "while kill -0 \"$0\" 2>/dev/null; do sleep 0.1; done; \
             if [ -d \"$1\" ]; then exec open -n \"$1\"; else exec \"$1\"; fi",
        ])
        .arg(std::process::id().to_string())
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

/// What a finished install tells the UI.
pub type InstallResult = Result<(), String>;

/// Runs [`install_and_relaunch`] on a new thread and wakes the app with the result.
pub fn spawn_install(
    pending: Pending,
    results: Sender<InstallResult>,
    waker: Waker,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("update-install".into())
        .spawn(move || {
            let _ = results.send(install_and_relaunch(&pending));
            waker.wake();
        })
        .map(drop)
}

/// `--scenario=update-install`: check, download and verify, install over this bundle, print one
/// JSON line, relaunch with `--exit-after-first-frame`. Returns the exit status. No window is
/// opened, so the frame fields are null.
pub fn run_install_scenario(url: &str, pubkey: &str) -> i32 {
    let exe = std::env::current_exe().ok();
    let mut extra = Map::new();
    let mut notes =
        vec!["no window: the scenario does not open one, so the frame fields are null".to_string()];
    let mut installed = false;
    let mut failed = false;
    let mut download_ms = None;
    let mut install_ms = None;
    let mut signature_valid = None;
    match find_update(url, pubkey, env!("CARGO_PKG_VERSION")) {
        Err(error) => {
            failed = true;
            notes.push(format!("check failed: {error}"));
        }
        Ok(None) => notes.push("the manifest is not newer than this app".into()),
        Ok(Some(update)) => {
            let started = Instant::now();
            let downloaded = update.download();
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            match downloaded {
                Ok(bytes) => {
                    download_ms = Some(elapsed);
                    signature_valid = Some(true);
                    let started = Instant::now();
                    match update.install(bytes) {
                        Ok(()) => {
                            install_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
                            installed = true;
                        }
                        Err(error) => {
                            failed = true;
                            notes.push(format!("install failed: {error}"));
                        }
                    }
                }
                Err(error) if is_signature_error(&error) => {
                    signature_valid = Some(false);
                    notes.push(format!("signature rejected: {error}"));
                }
                Err(error) => {
                    failed = true;
                    notes.push(format!("download failed: {error}"));
                }
            }
        }
    }
    let round = |ms: f64| (ms * 100.0).round() / 100.0;
    extra.insert("download_ms".into(), json!(download_ms.map(round)));
    extra.insert("install_ms".into(), json!(install_ms.map(round)));
    extra.insert("signature_valid".into(), json!(signature_valid));
    extra.insert("installed".into(), json!(installed));
    let report = crate::scenario::build_report(
        crate::scenario::Common {
            scenario: "update-install",
            first_frame_ms: None,
            start_basis: crate::metrics::start_basis(),
            rss_bytes: crate::metrics::rss_bytes(),
            window_ms: 0.0,
            cpu_percent: 0.0,
            frames: crate::metrics::FrameRecorder::default()
                .stats(crate::metrics::refresh_interval_ms()),
            notes,
        },
        extra,
    );
    println!("{report}");
    crate::flush_stdout();
    if installed
        && let Some(exe) = exe
        && let Err(error) = relaunch_scenario(&exe)
    {
        eprintln!("cpui-bench: relaunch failed: {error}");
        return 1;
    }
    i32::from(failed)
}

/// Starts the installed app again (`<exe> --exit-after-first-frame`), with its stdout appended to
/// `BATTLE_RELAUNCH_LOG` or discarded. The child is not waited for.
fn relaunch_scenario(exe: &Path) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    let stdout = match std::env::var_os("BATTLE_RELAUNCH_LOG") {
        Some(path) => Stdio::from(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?,
        ),
        None => Stdio::null(),
    };
    Command::new(exe)
        .arg("--exit-after-first-frame")
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundle_is_the_app_folder_above_the_binary() {
        let exe = Path::new("/tmp/x/Battle CPUI.app/Contents/MacOS/cpui-bench");
        assert_eq!(
            bundle_of(exe),
            Some(PathBuf::from("/tmp/x/Battle CPUI.app"))
        );
        assert_eq!(bundle_of(Path::new("/tmp/target/release/cpui-bench")), None);
    }

    #[test]
    fn a_missing_manifest_is_a_failure_not_a_result() {
        assert!(find_update("not a url", "", "0.1.0").is_err());
        assert!(find_update("http://127.0.0.1:1/latest.json", "", "x").is_err());
    }
}
