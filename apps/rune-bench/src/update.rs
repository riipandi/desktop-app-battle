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
