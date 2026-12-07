//! Blocking HTTP and update-check work. Runs on background threads (`ureq` is synchronous).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cargo_packager_updater::{Config, Update, UpdaterBuilder};
use futures::io::AsyncReadExt;
use gpui::http_client::{AsyncBody, HttpClient};
use serde::Deserialize;
use serde_json::json;

use crate::db::{QueryMessage, Row, format_row};

/// Fixed pool size for "Fetch 100" (same in every app).
pub const HTTP_THREADS: usize = 8;
pub const CONCURRENT_REQUESTS: usize = 100;
/// Delay the fixture server applies for the slow-fetch scenario.
pub const SLOW_DELAY_MS: u32 = 2_000;

/// Public key of the test keypair generated for the fixture manifest (see
/// docs/research/gpui.md). `check()` does not use it; it is needed to download and install.
pub const UPDATE_PUBKEY: &str = include_str!("update-test.pub");

#[derive(Deserialize)]
struct Item {
    id: i64,
    name: String,
    category: String,
    price: f64,
    created_at: String,
}

impl Item {
    fn into_row(self) -> Row {
        format_row(
            self.id,
            &self.name,
            &self.category,
            self.price,
            &self.created_at,
        )
    }
}

/// HTTP client used by the fetches: `ureq` (the shared baseline) or the client that GPUI
/// exposes through `App::http_client()`.
#[derive(Clone)]
pub enum Fetcher {
    Ureq(ureq::Agent),
    Native(Arc<dyn HttpClient>),
}

impl Fetcher {
    pub fn ureq() -> Self {
        Fetcher::Ureq(
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(30)))
                .build()
                .into(),
        )
    }

    pub fn name(&self) -> &'static str {
        match self {
            Fetcher::Ureq(_) => "ureq",
            Fetcher::Native(_) => "native",
        }
    }

    /// Blocking GET, called on a background thread. With `progress`, the `ureq` path reports
    /// the percentage of the body read when the server sends a length (the native client
    /// reads the whole body at once).
    fn get_text(&self, url: &str, progress: Option<&AtomicU8>) -> Result<String, String> {
        match self {
            Fetcher::Ureq(agent) => {
                let mut response = agent.get(url).call().map_err(|error| error.to_string())?;
                let Some(progress) = progress else {
                    return response
                        .body_mut()
                        .read_to_string()
                        .map_err(|error| error.to_string());
                };
                let total = response.body().content_length();
                let mut reader = response.body_mut().as_reader();
                let mut bytes = Vec::new();
                let mut chunk = [0u8; 64 * 1024];
                loop {
                    let read = std::io::Read::read(&mut reader, &mut chunk)
                        .map_err(|error| error.to_string())?;
                    if read == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&chunk[..read]);
                    if let Some(total) = total.filter(|total| *total > 0) {
                        let percent = (bytes.len() as u64 * 100 / total).min(100);
                        progress.store(percent as u8, Ordering::Relaxed);
                    }
                }
                String::from_utf8(bytes).map_err(|error| error.to_string())
            }
            Fetcher::Native(client) => futures::executor::block_on(async {
                let mut response = client
                    .get(url, AsyncBody::default(), true)
                    .await
                    .map_err(|error| format!("{error:#}"))?;
                let mut body = String::new();
                response
                    .body_mut()
                    .read_to_string(&mut body)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(body)
            }),
        }
    }
}

/// GET `items.json`, parse it and stream the rows to the UI (first chunk, then the rest).
pub fn fetch_items(
    fetcher: &Fetcher,
    base: &str,
    delay_ms: Option<u32>,
    cancel: &AtomicBool,
    sender: &async_channel::Sender<QueryMessage>,
    progress: &AtomicU8,
) {
    let started = Instant::now();
    let url = match delay_ms {
        Some(delay) => format!("{base}/items.json?delay_ms={delay}"),
        None => format!("{base}/items.json"),
    };
    let result = (|| -> Result<usize, String> {
        let body = fetcher.get_text(&url, Some(progress))?;
        if cancel.load(Ordering::Relaxed) {
            return Ok(0);
        }
        let items: Vec<Item> = serde_json::from_str(&body).map_err(|error| error.to_string())?;
        let total = items.len();
        let mut rows: Vec<Row> = items.into_iter().map(Item::into_row).collect();
        let rest = rows.split_off(rows.len().min(200));
        sender.send_blocking(QueryMessage::Rows(rows)).ok();
        if !rest.is_empty() {
            sender.send_blocking(QueryMessage::Rows(rest)).ok();
        }
        Ok(total)
    })();
    let done_at = Instant::now();
    let work_ms = done_at.duration_since(started).as_secs_f64() * 1000.0;
    let message = match result {
        Ok(total) => QueryMessage::Done {
            total,
            work_ms,
            done_at,
        },
        Err(error) => QueryMessage::Failed(error),
    };
    sender.send_blocking(message).ok();
}

/// 100 small GETs (`items/<n>.json`) on a fixed pool of `HTTP_THREADS` threads. Sends a
/// progress message after every completed request.
pub fn fetch_many(
    fetcher: &Fetcher,
    base: &str,
    cancel: &AtomicBool,
    sender: &async_channel::Sender<QueryMessage>,
    progress: &AtomicU8,
) {
    let started = Instant::now();
    let next = AtomicUsize::new(1);
    let completed = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..HTTP_THREADS {
            scope.spawn(|| {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    if number > CONCURRENT_REQUESTS || cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let outcome = fetcher
                        .get_text(&format!("{base}/items/{number}.json"), None)
                        .and_then(|body| {
                            serde_json::from_str::<Item>(&body).map_err(|error| error.to_string())
                        });
                    if outcome.is_err() {
                        failed.fetch_add(1, Ordering::Relaxed);
                    }
                    let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                    progress.store((done * 100 / CONCURRENT_REQUESTS) as u8, Ordering::Relaxed);
                    sender.send_blocking(QueryMessage::Progress(done)).ok();
                }
            });
        }
    });
    let done_at = Instant::now();
    let work_ms = done_at.duration_since(started).as_secs_f64() * 1000.0;
    let message = match failed.load(Ordering::Relaxed) {
        0 => QueryMessage::Done {
            total: completed.load(Ordering::Relaxed),
            work_ms,
            done_at,
        },
        count => QueryMessage::Failed(format!("{count} of {CONCURRENT_REQUESTS} requests failed")),
    };
    sender.send_blocking(message).ok();
}

pub struct UpdateCheck {
    pub available: Option<String>,
    /// The verified update, kept so "Install and Relaunch" can install it.
    pub pending: Option<Update>,
    /// Fetch and parse the manifest (`Updater::check`, which verifies nothing).
    pub check_ms: f64,
    /// Download the artifact named by the manifest and verify its minisign signature
    /// (`Update::download`, the only place the updater verifies). `None` when up to date:
    /// there is nothing to verify.
    pub verify: Option<Verification>,
    pub done_at: Instant,
}

pub struct Verification {
    pub ms: f64,
    pub signature_valid: bool,
}

/// Bad key or signature: a result, not a failure of the update.
fn is_signature_error(error: &cargo_packager_updater::Error) -> bool {
    matches!(
        error,
        cargo_packager_updater::Error::Minisign(_)
            | cargo_packager_updater::Error::Base64(_)
            | cargo_packager_updater::Error::SignatureUtf8(_)
    )
}

/// Reads the manifest at `url`; `Some` when it names a newer version than this binary.
fn fetch_manifest(url: &str, pubkey: &str) -> Result<Option<Update>, String> {
    let current = env!("CARGO_PKG_VERSION")
        .parse()
        .map_err(|error: cargo_packager_updater::semver::Error| error.to_string())?;
    let config = Config {
        endpoints: vec![
            url.parse()
                .map_err(|error| format!("invalid update url: {error}"))?,
        ],
        pubkey: pubkey.trim().to_string(),
        windows: None,
    };
    UpdaterBuilder::new(current, config)
        .build()
        .map_err(|error| error.to_string())?
        .check()
        .map_err(|error| error.to_string())
}

/// Fetches the update manifest and, when an update is offered, downloads and verifies it,
/// all with `cargo-packager-updater`.
pub fn check_update(url: &str, pubkey: &str) -> Result<UpdateCheck, String> {
    let started = Instant::now();
    let update = fetch_manifest(url, pubkey)?;
    let checked = Instant::now();
    let verify = match &update {
        None => None,
        Some(update) => {
            let signature_valid = match update.download() {
                Ok(_) => true,
                Err(error) if is_signature_error(&error) => false,
                Err(error) => return Err(format!("download failed: {error}")),
            };
            Some(Verification {
                ms: Instant::now().duration_since(checked).as_secs_f64() * 1000.0,
                signature_valid,
            })
        }
    };
    let done_at = Instant::now();
    let valid = verify.as_ref().is_some_and(|verify| verify.signature_valid);
    Ok(UpdateCheck {
        available: update.as_ref().map(|update| update.version.clone()),
        pending: update.filter(|_| valid),
        check_ms: checked.duration_since(started).as_secs_f64() * 1000.0,
        verify,
        done_at,
    })
}

/// What `install_update` did (`update-install` fields).
#[derive(Default)]
pub struct Install {
    pub download_ms: Option<f64>,
    pub install_ms: Option<f64>,
    /// `None` when verification did not run.
    pub signature_valid: Option<bool>,
    pub installed: bool,
}

/// Downloads and verifies the update, then replaces the `.app` that contains the running
/// executable (`Update::install`). A bad signature is an `Ok` result with `installed` false.
pub fn install_update(update: &Update) -> Result<Install, String> {
    let ms = |from: Instant| from.elapsed().as_secs_f64() * 1000.0;
    let started = Instant::now();
    let bytes = match update.download() {
        Ok(bytes) => bytes,
        Err(error) if is_signature_error(&error) => {
            return Ok(Install {
                download_ms: Some(ms(started)),
                signature_valid: Some(false),
                ..Default::default()
            });
        }
        Err(error) => return Err(format!("download failed: {error}")),
    };
    let download_ms = ms(started);
    let installing = Instant::now();
    update
        .install(bytes)
        .map_err(|error| format!("install failed: {error}"))?;
    Ok(Install {
        download_ms: Some(download_ms),
        install_ms: Some(ms(installing)),
        signature_valid: Some(true),
        installed: true,
    })
}

/// Starts `exe` with `args` and does not wait for it. Its stdout is appended to `log` when
/// given (the `update-install` contract), and discarded otherwise.
pub fn relaunch(exe: &std::path::Path, args: &[&str], log: Option<&str>) -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    let stdout = match log {
        Some(path) => Stdio::from(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?,
        ),
        None => Stdio::null(),
    };
    Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

/// `--scenario=update-install` (docs/scenario-schema.md "update-install contract"): check,
/// download, verify, install over this bundle, print the JSON line, relaunch. Needs no
/// window. Returns the exit status.
pub fn run_update_install(url: &str, pubkey: &str) -> i32 {
    // The path before the install: the bundle is replaced under the running process.
    let exe = std::env::current_exe();
    let outcome = fetch_manifest(url, pubkey).and_then(|update| match update {
        Some(update) => install_update(&update),
        None => Ok(Install::default()),
    });
    let (install, error) = match outcome {
        Ok(install) => (install, None),
        Err(error) => (Install::default(), Some(error)),
    };
    let mut notes = vec!["no window: the update flow needs no frames".to_string()];
    if let Some(error) = &error {
        notes.push(error.clone());
    } else if install.signature_valid.is_none() {
        notes.push("the manifest is not newer than this app".into());
    } else if install.signature_valid == Some(false) {
        notes.push("the signature did not verify, nothing installed".into());
    }
    let json = json!({
        "key": "gpui-fast",
        "scenario": "update-install",
        "schema": 1,
        "first_frame_ms": null,
        "rss_bytes": null,
        "cpu_percent": null,
        "window_ms": null,
        "frames": null,
        "frame_ms_p50": null,
        "frame_ms_p95": null,
        "frame_ms_p99": null,
        "frame_ms_max": null,
        "dropped_frames": null,
        "refresh_hz": null,
        "notes": notes.join("; "),
        "download_ms": install.download_ms.map(crate::bench::r2),
        "install_ms": install.install_ms.map(crate::bench::r2),
        "signature_valid": install.signature_valid,
        "installed": install.installed,
    })
    .to_string();
    println!("{json}");
    std::io::Write::flush(&mut std::io::stdout()).ok();
    if install.installed {
        let log = std::env::var("BATTLE_RELAUNCH_LOG").ok();
        let launched =
            exe.and_then(|exe| relaunch(&exe, &["--exit-after-first-frame"], log.as_deref()));
        if let Err(error) = launched {
            log::error!("relaunch failed: {error}");
        }
    }
    i32::from(error.is_some())
}

#[cfg(test)]
mod tests {
    use super::relaunch;

    #[test]
    fn relaunch_appends_the_child_stdout_to_the_log() {
        let log =
            std::env::temp_dir().join(format!("gpui-fast-bench-relaunch-{}", std::process::id()));
        std::fs::write(&log, "first\n").expect("seed log");
        relaunch(
            std::path::Path::new("/bin/echo"),
            &["FIRST_FRAME_MS=1"],
            log.to_str(),
        )
        .expect("spawn");
        let text = (0..50)
            .find_map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                let text = std::fs::read_to_string(&log).ok()?;
                text.contains("FIRST_FRAME_MS").then_some(text)
            })
            .expect("the child wrote to the log");
        assert_eq!(text, "first\nFIRST_FRAME_MS=1\n");
        std::fs::remove_file(&log).ok();
    }
}
