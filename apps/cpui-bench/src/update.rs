//! "Check for updates" with `cargo-packager-updater`: fetch the manifest, and when a newer
//! version is announced, download the (fixture) artifact and verify its minisign signature.
//! Nothing is installed: install and relaunch are verified at the packaging stage.

use std::sync::mpsc::Sender;
use std::time::Instant;

use cargo_packager_updater::{Config, UpdaterBuilder};
use cpui::Waker;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    UpToDate { remote: String },
    Available { version: String, verified: bool },
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Report {
    pub status: Status,
    pub manifest_ms: f64,
    pub verify_ms: Option<f64>,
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
    };
    let endpoint = match url.parse() {
        Ok(endpoint) => endpoint,
        Err(error) => return failed(format!("bad update url: {error}")),
    };
    let version = match current_version.parse() {
        Ok(version) => version,
        Err(error) => return failed(format!("bad version: {error}")),
    };
    let config = Config {
        endpoints: vec![endpoint],
        pubkey: pubkey.to_string(),
        ..Default::default()
    };
    let updater = match UpdaterBuilder::new(version, config).build() {
        Ok(updater) => updater,
        Err(error) => return failed(error.to_string()),
    };
    let update = match updater.check() {
        Ok(update) => update,
        Err(error) => return failed(error.to_string()),
    };
    let manifest_ms = started.elapsed().as_secs_f64() * 1000.0;
    let Some(update) = update else {
        return Report {
            status: Status::UpToDate {
                remote: current_version.to_string(),
            },
            manifest_ms,
            verify_ms: None,
        };
    };
    // `check` does not verify anything: the signature is checked when the artifact is downloaded.
    let verify_started = Instant::now();
    let status = match update.download() {
        Ok(_) => Status::Available {
            version: update.version.clone(),
            verified: true,
        },
        // A bad signature is a result (`signature_valid: false`), not a failed check.
        Err(
            cargo_packager_updater::Error::Minisign(_)
            | cargo_packager_updater::Error::SignatureUtf8(_),
        ) => Status::Available {
            version: update.version.clone(),
            verified: false,
        },
        Err(error) => Status::Failed(format!("download: {error}")),
    };
    Report {
        status,
        manifest_ms,
        verify_ms: Some(verify_started.elapsed().as_secs_f64() * 1000.0),
    }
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
