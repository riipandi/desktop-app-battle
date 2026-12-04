//! "Check for updates" with `cargo-packager-updater` (Rune has no updater of its own).

#[cfg(feature = "updater")]
use std::time::Instant;

#[cfg(feature = "updater")]
use cargo_packager_updater::{Config, check_update};

/// A found update (the updater crate's `Update`; a unit type without the `updater` feature).
#[cfg(feature = "updater")]
pub type Update = cargo_packager_updater::Update;
#[cfg(not(feature = "updater"))]
#[derive(Clone, Debug)]
pub struct Update;

/// Test public key (minisign, base64 of the key file) matching `scripts/update-fixtures.sh`.
/// Override with `--update-pubkey=<base64>`.
pub const DEFAULT_PUBKEY: &str = "";

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub available: bool,
    pub version: Option<String>,
    pub check_ms: f64,
    /// Download + minisign verification of the payload (bench scenario only).
    pub verify_ms: Option<f64>,
    pub verify_ok: Option<bool>,
    pub error: Option<String>,
    pub update: Option<Update>,
}

impl Outcome {
    pub fn summary(&self) -> String {
        match (&self.error, self.available, &self.version) {
            (Some(_), _, _) => "Could not check for updates.".to_string(),
            (None, true, _) if self.verify_ok == Some(false) => {
                "The update signature is not valid.".to_string()
            }
            (None, true, Some(v)) => format!("Version {v} is available."),
            _ => "You\u{2019}re up to date.".to_string(),
        }
    }
}

/// Fetches and parses the manifest at `url`. The payload signature is verified when the update
/// is downloaded (`Update::download`), not here.
#[cfg(feature = "updater")]
pub fn check(url: &str, pubkey: &str, verify_payload: bool) -> Outcome {
    let started = Instant::now();
    let finish = |mut o: Outcome| {
        o.check_ms = started.elapsed().as_secs_f64() * 1000.0;
        o
    };
    let endpoint = match url.parse() {
        Ok(u) => u,
        Err(e) => {
            return finish(Outcome {
                error: Some(format!("bad --update-url: {e}")),
                ..Outcome::default()
            });
        }
    };
    let config = Config {
        endpoints: vec![endpoint],
        pubkey: pubkey.to_string(),
        ..Config::default()
    };
    let current: semver::Version = env!("CARGO_PKG_VERSION").parse().expect("package version");
    match check_update(current, config) {
        Ok(Some(update)) => {
            let mut outcome = finish(Outcome {
                available: true,
                version: Some(update.version.clone()),
                ..Outcome::default()
            });
            if verify_payload {
                let result = download_verify_install(&update, false);
                outcome.verify_ok = Some(result.is_ok());
                outcome.verify_ms = result.ok();
            }
            outcome.update = Some(update);
            outcome
        }
        Ok(None) => finish(Outcome::default()),
        Err(e) => finish(Outcome {
            error: Some(e.to_string()),
            ..Outcome::default()
        }),
    }
}

#[cfg(feature = "updater")]
/// Downloads the payload, verifies its minisign signature and installs it (replaces the `.app`
/// on macOS). Returns the milliseconds the download and verification took.
pub fn download_verify_install(update: &Update, install: bool) -> Result<f64, String> {
    let started = Instant::now();
    let bytes = update.download().map_err(|e| e.to_string())?;
    let verified_ms = started.elapsed().as_secs_f64() * 1000.0;
    if install {
        update.install(bytes).map_err(|e| e.to_string())?;
    }
    Ok(verified_ms)
}

/// `--scenario=update-install` (docs/scenario-schema.md): check, download + verify, install over
/// the running bundle, print one JSON line, relaunch with `--exit-after-first-frame`. Needs no
/// window. Returns the process exit status.
#[cfg(feature = "updater")]
pub fn install_scenario(url: &str, pubkey: &str) -> i32 {
    use cargo_packager_updater::Error;
    use serde_json::{Value, json};
    let relaunch_exe = std::env::current_exe();
    let mut f = serde_json::Map::new();
    let (mut download_ms, mut install_ms): (Option<f64>, Option<f64>) = (None, None);
    let (mut signature_valid, mut installed): (Option<bool>, bool) = (None, false);
    let mut note = "no window: the scenario opens none, frame fields are null".to_string();
    let mut failed = false;
    let outcome = check(url, pubkey, false);
    match (outcome.error, outcome.update) {
        (Some(e), _) => {
            failed = true;
            note = format!("{note}; check failed: {e}");
        }
        (None, None) => note = format!("{note}; nothing newer than the running version"),
        (None, Some(update)) => {
            let started = Instant::now();
            match update.download() {
                Ok(bytes) => {
                    download_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
                    signature_valid = Some(true);
                    let started = Instant::now();
                    match update.install(bytes) {
                        Ok(()) => {
                            install_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
                            installed = true;
                        }
                        Err(e) => {
                            failed = true;
                            note = format!("{note}; install failed: {e}");
                        }
                    }
                }
                Err(e @ (Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_))) => {
                    signature_valid = Some(false);
                    note = format!("{note}; signature rejected: {e}");
                }
                Err(e) => {
                    failed = true;
                    note = format!("{note}; download failed: {e}");
                }
            }
        }
    }
    for name in [
        "first_frame_ms",
        "cpu_percent",
        "window_ms",
        "frames",
        "frame_ms_p50",
        "frame_ms_p95",
        "frame_ms_p99",
        "frame_ms_max",
        "dropped_frames",
        "refresh_hz",
    ] {
        f.insert(name.into(), Value::Null);
    }
    let round = |v: Option<f64>| v.map(|v| (v * 100.0).round() / 100.0);
    f.insert("key".into(), json!("rune"));
    f.insert("scenario".into(), json!("update-install"));
    f.insert("schema".into(), json!(crate::bench::SCHEMA));
    f.insert("rss_bytes".into(), json!(crate::bench::rss_bytes()));
    f.insert("download_ms".into(), json!(round(download_ms)));
    f.insert("install_ms".into(), json!(round(install_ms)));
    f.insert("signature_valid".into(), json!(signature_valid));
    f.insert("installed".into(), json!(installed));
    f.insert("notes".into(), json!(note));
    {
        use std::io::Write;
        println!("{}", Value::Object(f));
        let _ = std::io::stdout().flush();
    }
    if installed {
        // Same path as before the install; the child is not waited for (no `open`: stdout stays capturable).
        let log = std::env::var_os("BATTLE_RELAUNCH_LOG").and_then(|p| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .ok()
        });
        let spawned = relaunch_exe.and_then(|exe| {
            std::process::Command::new(exe)
                .arg("--exit-after-first-frame")
                .stdin(std::process::Stdio::null())
                .stdout(log.map_or_else(std::process::Stdio::null, Into::into))
                .spawn()
        });
        if let Err(e) = spawned {
            eprintln!("rune-bench: relaunch failed: {e}");
            return 1;
        }
    }
    i32::from(failed)
}

#[cfg(not(feature = "updater"))]
pub fn install_scenario(_url: &str, _pubkey: &str) -> i32 {
    eprintln!("rune-bench: built without the `updater` feature");
    1
}

#[cfg(not(feature = "updater"))]
pub fn check(_url: &str, _pubkey: &str, _verify_payload: bool) -> Outcome {
    Outcome {
        error: Some("built without the `updater` feature".into()),
        ..Outcome::default()
    }
}

#[cfg(not(feature = "updater"))]
pub fn download_verify_install(_update: &Update, _install: bool) -> Result<f64, String> {
    Err("built without the `updater` feature".into())
}
