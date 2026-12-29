//! Background operations of the main window: SQLite load/search/insert, HTTP fetches and the
//! update check. Pattern: the blocking work runs on the framework's background executor
//! (`cx.background_spawn`); results come back through an `async_channel` that a foreground
//! task (`cx.spawn_in`) drains and applies with `WeakEntity::update_in`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use gpui::{
    AppContext as _, AsyncWindowContext, BorrowAppContext as _, Context, WeakEntity, Window,
};

use crate::actions::UiState;
use crate::bench::{ms, r2};
use crate::db::{self, QueryMessage};
use crate::format;
use crate::net;
use crate::tray;
use crate::ui::{Banner, MainView, frame_presented};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpKind {
    DbLoad,
    DbSearch,
    DbWrite,
    TableSort,
    HttpLoad,
    HttpMany,
    UpdateCheck,
}

/// Timestamps and counters of one finished operation, sent to the scenario driver.
pub struct OpReport {
    pub kind: OpKind,
    pub started: Instant,
    /// When the first rows were presented (list operations only).
    pub first_visible: Option<Instant>,
    /// When the final state was presented.
    pub done_visible: Instant,
    pub rows: usize,
    /// When the background work finished, taken on the background thread (`*_done_ms`).
    pub done_at: Instant,
    /// Scenario-specific JSON fields, may be empty.
    pub extra: Map<String, Value>,
    pub error: Option<String>,
}

/// Sets a shared flag when dropped. Replacing it cancels the previous operation, and dropping
/// the view (window closed) cancels whatever is still running.
pub struct CancelGuard(Arc<AtomicBool>);

impl CancelGuard {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub fn flag(&self) -> Arc<AtomicBool> {
        self.0.clone()
    }
}

impl Drop for CancelGuard {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct Finished {
    kind: OpKind,
    started: Instant,
    first_visible: Option<Instant>,
    rows: usize,
    done_at: Instant,
    status: String,
    extra: Map<String, Value>,
    error: Option<String>,
}

/// Shows the final status, waits until it has been presented and reports to the driver.
async fn finish(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    finished: Finished,
) -> Option<()> {
    let elapsed = ms(finished.started.elapsed());
    match &finished.error {
        Some(error) => log::error!("{:?} failed after {elapsed:.0} ms: {error}", finished.kind),
        None => log::info!(
            "{:?} done in {elapsed:.0} ms ({} rows)",
            finished.kind,
            finished.rows
        ),
    }
    let presented = this
        .update_in(cx, |this, window, cx| {
            this.status = finished.status.clone().into();
            this.busy = false;
            this.progress = None;
            if finished.error.is_some() {
                this.banner = match finished.kind {
                    OpKind::HttpLoad | OpKind::HttpMany => Some(Banner::Network),
                    OpKind::DbLoad | OpKind::DbSearch | OpKind::DbWrite => Some(Banner::Database),
                    OpKind::TableSort | OpKind::UpdateCheck => None,
                };
            }
            cx.notify();
            frame_presented(window)
        })
        .ok()?;
    let done_visible = presented.recv().await.ok()?;
    let sender = this.update(cx, |this, _| this.report_tx.clone()).ok()?;
    if let Some(sender) = sender {
        let report = OpReport {
            kind: finished.kind,
            started: finished.started,
            first_visible: finished.first_visible,
            done_visible,
            rows: finished.rows,
            done_at: finished.done_at,
            extra: finished.extra,
            error: finished.error,
        };
        sender.send(report).await.ok();
    }
    Some(())
}

impl MainView {
    fn db_path(&mut self, cx: &mut Context<Self>) -> Option<std::path::PathBuf> {
        let path = self.endpoints.db.clone();
        if path.is_none() {
            self.status = "Could not open the database.".into();
            self.banner = Some(Banner::Database);
            cx.notify();
        }
        path
    }

    /// "Load": up to 100,000 rows from `items`.
    pub fn start_load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_load_limit(crate::ui::LOAD_ROWS, window, cx);
    }

    /// Loads the first `limit` rows of `items` (also used for the 10,000 rows at start).
    pub fn start_load_limit(&mut self, limit: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.db_path(cx) else { return };
        self.start_stream(
            OpKind::DbLoad,
            Instant::now(),
            Some(limit),
            move |cancel, sender, _| db::stream_items(&path, None, Some(limit), cancel, sender),
            window,
            cx,
        );
    }

    /// Enters the busy state: status text, progress bar, no error banner. `progress` is a cell
    /// the work thread fills (percent) and that is polled every 100 ms for the bar.
    fn begin_busy(
        &mut self,
        status: String,
        progress: Option<Arc<AtomicU8>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.status = status.into();
        self.busy = true;
        self.progress = None;
        self.banner = None;
        self.pending_update = None;
        cx.notify();
        let Some(cell) = progress else {
            self.progress_task = None;
            return;
        };
        self.progress_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let keep = this.update(cx, |this, cx| {
                    if !this.busy {
                        return false;
                    }
                    let percent = cell.load(Ordering::Relaxed);
                    if percent != tray::UNKNOWN {
                        this.progress = Some(f32::from(percent) / 100.0);
                    }
                    cx.notify();
                    true
                });
                if !keep.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    /// Called for every change of the search box (keyboard, IME or programmatic).
    pub fn on_search_changed(
        &mut self,
        pattern: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.db_path(cx) else { return };
        let origin = self.next_origin.take().unwrap_or_else(Instant::now);
        let like = (!pattern.is_empty()).then(|| format!("%{pattern}%"));
        self.start_stream(
            OpKind::DbSearch,
            origin,
            None,
            move |cancel, sender, _| db::stream_items(&path, like.as_deref(), None, cancel, sender),
            window,
            cx,
        );
    }

    pub fn start_http_fetch(
        &mut self,
        delay_ms: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = self.endpoints.http_base.clone();
        let fetcher = self.endpoints.fetcher.clone();
        self.start_stream(
            OpKind::HttpLoad,
            Instant::now(),
            None,
            move |cancel, sender, progress| {
                net::fetch_items(&fetcher, &base, delay_ms, cancel, sender, progress)
            },
            window,
            cx,
        );
    }

    pub fn start_http_many(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let base = self.endpoints.http_base.clone();
        let fetcher = self.endpoints.fetcher.clone();
        self.start_stream(
            OpKind::HttpMany,
            Instant::now(),
            None,
            move |cancel, sender, progress| {
                net::fetch_many(&fetcher, &base, cancel, sender, progress)
            },
            window,
            cx,
        );
    }

    /// Runs `producer` on a background thread and applies its messages to the list.
    /// List operations replace the rows with their first chunk and clear them on an empty
    /// result; "Fetch 100" leaves the rows alone. `expected_rows` drives the progress bar.
    fn start_stream(
        &mut self,
        kind: OpKind,
        origin: Instant,
        expected_rows: Option<usize>,
        producer: impl FnOnce(&AtomicBool, &async_channel::Sender<QueryMessage>, &AtomicU8)
        + Send
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel = CancelGuard::new();
        let cancel = self.cancel.flag();
        let (sender, receiver) = async_channel::unbounded();
        // HTTP fetches animate the tray; the cell carries their progress to the tray title.
        let tray_work = matches!(kind, OpKind::HttpLoad | OpKind::HttpMany);
        let progress = if tray_work {
            tray::begin_work(cx)
        } else {
            Arc::new(AtomicU8::new(tray::UNKNOWN))
        };
        let watched = progress.clone();
        let replace_rows = kind != OpKind::HttpMany;
        cx.background_spawn(async move { producer(&cancel, &sender, &progress) })
            .detach();
        // A search is quick and happens while typing: it does not take over the status bar.
        if kind != OpKind::DbSearch {
            let status = match kind {
                OpKind::DbLoad => {
                    format!(
                        "Loading {} rows\u{2026}",
                        format::count(expected_rows.unwrap_or(0))
                    )
                }
                OpKind::HttpMany => "Fetching 100 requests\u{2026}".to_string(),
                _ => "Fetching items\u{2026}".to_string(),
            };
            self.begin_busy(status, tray_work.then_some(watched), window, cx);
        }

        self.op_task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut first_visible = None;
            let mut received = 0usize;
            let outcome = loop {
                let Ok(message) = receiver.recv().await else {
                    return;
                };
                match message {
                    QueryMessage::Rows(rows) => {
                        let first = first_visible.is_none();
                        received += rows.len();
                        let presented = this.update_in(cx, |this, window, cx| {
                            if first && replace_rows {
                                this.replace_rows(rows);
                            } else {
                                this.append_rows(rows);
                            }
                            if let Some(expected) = expected_rows {
                                this.progress = Some(received as f32 / expected.max(1) as f32);
                            }
                            cx.notify();
                            first.then(|| frame_presented(window))
                        });
                        match presented {
                            Ok(Some(presented)) => first_visible = Some(presented),
                            Ok(None) => {}
                            Err(_) => return,
                        }
                    }
                    QueryMessage::Progress(done) => {
                        let updated = this.update(cx, |this, cx| {
                            this.status = format!(
                                "Fetching 100 requests\u{2026} {done} of {}",
                                net::CONCURRENT_REQUESTS
                            )
                            .into();
                            cx.notify();
                        });
                        if updated.is_err() {
                            return;
                        }
                    }
                    QueryMessage::Done {
                        total,
                        work_ms,
                        done_at,
                    } => break Ok((total, work_ms, done_at)),
                    QueryMessage::Failed(error) => break Err(error),
                }
            };

            if tray_work {
                this.update(cx, |_, cx| tray::end_work(cx)).ok();
            }
            if let (Ok((0, ..)), true) = (&outcome, replace_rows)
                && this
                    .update(cx, |this, _| this.replace_rows(Vec::new()))
                    .is_err()
            {
                return;
            }
            let first_visible = match first_visible {
                Some(presented) => presented.recv().await.ok(),
                None => None,
            };
            let finished = match outcome {
                Ok((total, work_ms, done_at)) => Finished {
                    kind,
                    started: origin,
                    first_visible,
                    rows: total,
                    done_at,
                    status: match kind {
                        OpKind::DbLoad => format!(
                            "{} rows \u{b7} Loaded from SQLite in {}",
                            format::count(total),
                            format::duration(work_ms)
                        ),
                        OpKind::HttpLoad => format!(
                            "{} rows \u{b7} Loaded from the server in {}",
                            format::count(total),
                            format::duration(work_ms)
                        ),
                        OpKind::HttpMany => format!(
                            "{} requests finished in {}",
                            format::count(total),
                            format::duration(work_ms)
                        ),
                        _ => format!(
                            "{} rows \u{b7} Found in {}",
                            format::count(total),
                            format::duration(work_ms)
                        ),
                    },
                    extra: Map::new(),
                    error: None,
                },
                Err(error) => Finished {
                    kind,
                    started: origin,
                    first_visible,
                    rows: received,
                    done_at: Instant::now(),
                    status: match kind {
                        OpKind::HttpLoad | OpKind::HttpMany => {
                            "Could not reach the server.".to_string()
                        }
                        _ => "Could not open the database.".to_string(),
                    },
                    extra: Map::new(),
                    error: Some(error),
                },
            };
            finish(&this, cx, finished).await;
        }));
    }

    /// "Insert 10k": one transaction on a background thread.
    pub fn start_insert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.db_path(cx) else { return };
        let started = Instant::now();
        self.cancel = CancelGuard::new();
        set_writing(cx, true);
        let progress = tray::begin_work(cx);
        self.begin_busy(
            format!("Inserting {} rows\u{2026}", format::count(db::INSERT_ROWS)),
            Some(progress.clone()),
            window,
            cx,
        );
        let work = cx.background_spawn(async move { db::insert_items(&path, &progress) });
        self.op_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let inserted = result
                .as_ref()
                .ok()
                .map(|report| (report.inserted, report.insert_ms, report.total_rows));
            this.update(cx, |_, cx| {
                set_writing(cx, false);
                tray::end_work(cx);
                if let Some((rows, ms, total)) = inserted {
                    crate::notify::inserted(cx, rows, ms, total);
                }
            })
            .ok();
            let finished = match result {
                Ok(report) => Finished {
                    kind: OpKind::DbWrite,
                    started,
                    first_visible: None,
                    rows: report.inserted,
                    done_at: report.done_at,
                    status: format!(
                        "{} rows inserted in {} \u{b7} The table now has {} rows",
                        format::count(report.inserted),
                        format::duration(report.insert_ms),
                        format::count(report.total_rows.max(0) as usize)
                    ),
                    extra: json_map(json!({ "total_rows": report.total_rows })),
                    error: None,
                },
                Err(error) => Finished {
                    kind: OpKind::DbWrite,
                    started,
                    first_visible: None,
                    rows: 0,
                    done_at: Instant::now(),
                    status: "Could not open the database.".to_string(),
                    extra: Map::new(),
                    error: Some(error),
                },
            };
            finish(&this, cx, finished).await;
        }));
    }

    /// Sorts the loaded rows by `column`. The keys are copied out on the UI thread, the sort runs
    /// on the background executor, and the UI swaps in the finished order.
    pub fn start_sort(
        &mut self,
        column: crate::grid::Column,
        ascending: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let started = Instant::now();
        let version = self.data_version;
        let keys = crate::grid::extract_keys(&self.rows, column);
        self.begin_busy(
            format!("Sorting {} rows\u{2026}", format::count(self.rows.len())),
            None,
            window,
            cx,
        );
        let work = cx.background_spawn(async move {
            let order = crate::grid::sort_order(&keys, ascending);
            (order, Instant::now())
        });
        self.sort_task = Some(cx.spawn_in(window, async move |this, cx| {
            let (order, done_at) = work.await;
            let rows = order.len();
            let applied = this
                .update(cx, |this, cx| {
                    if this.data_version != version {
                        return false;
                    }
                    // Keep the selected row selected: find where it went.
                    let selected = this.selected.and_then(|ix| this.underlying(ix));
                    this.selected =
                        selected.and_then(|row| order.iter().position(|ix| *ix as usize == row));
                    this.order = order;
                    this.sort = Some((column, ascending));
                    this.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            let direction = if ascending { "ascending" } else { "descending" };
            let status = if applied {
                format!(
                    "{} rows \u{b7} Sorted by {} ({direction}) in {}",
                    format::count(rows),
                    column.title(),
                    format::duration(crate::bench::ms(done_at.duration_since(started)))
                )
            } else {
                "Sorting was cancelled because the rows changed.".to_string()
            };
            finish(
                &this,
                cx,
                Finished {
                    kind: OpKind::TableSort,
                    started,
                    first_visible: None,
                    rows,
                    done_at,
                    status,
                    extra: Map::new(),
                    error: None,
                },
            )
            .await;
        }));
    }

    pub fn start_update_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.endpoints.update_url.clone();
        let pubkey = self.endpoints.update_pubkey.clone();
        let started = Instant::now();
        self.cancel = CancelGuard::new();
        self.begin_busy("Checking for updates\u{2026}".to_string(), None, window, cx);
        cx.notify();
        let work = cx.background_spawn(async move { net::check_update(&url, &pubkey) });
        self.op_task = Some(cx.spawn_in(window, async move |this, cx| {
            let finished = match work.await {
                Ok(check) => {
                    let result = if check.available.is_some() {
                        "update_available"
                    } else {
                        "up_to_date"
                    };
                    let status = match (&check.available, &check.verify) {
                        (Some(version), Some(verify)) if verify.signature_valid => {
                            format!("Version {version} is available.")
                        }
                        (Some(_), _) => "The update signature is not valid.".to_string(),
                        (None, _) => "You\u{2019}re up to date.".to_string(),
                    };
                    let pending = check.pending.clone();
                    this.update(cx, |this, _| this.pending_update = pending)
                        .ok();
                    let extra = json_map(json!({
                        "check_ms": r2(check.check_ms),
                        "verify_ms": check.verify.as_ref().map(|verify| r2(verify.ms)),
                        "result": result,
                        "signature_valid": check.verify.as_ref().map(|verify| verify.signature_valid),
                    }));
                    Finished {
                        kind: OpKind::UpdateCheck,
                        started,
                        first_visible: None,
                        rows: 0,
                        done_at: check.done_at,
                        status,
                        extra,
                        error: None,
                    }
                }
                Err(error) => Finished {
                    kind: OpKind::UpdateCheck,
                    started,
                    first_visible: None,
                    rows: 0,
                    done_at: Instant::now(),
                    status: "Could not check for updates.".to_string(),
                    extra: Map::new(),
                    error: Some(error),
                },
            };
            finish(&this, cx, finished).await;
        }));
    }

    /// "Install and Relaunch": downloads and verifies the update again, replaces this bundle,
    /// starts the new one and quits.
    pub fn start_install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(update) = self.pending_update.take() else {
            return;
        };
        let started = Instant::now();
        self.cancel = CancelGuard::new();
        self.begin_busy(
            "Installing the update\u{2026}".to_string(),
            None,
            window,
            cx,
        );
        // The path before the install: the bundle is replaced under this process.
        let exe = std::env::current_exe();
        let work = cx.background_spawn(async move { net::install_update(&update) });
        self.op_task = Some(cx.spawn_in(window, async move |this, cx| {
            let failure = |status: &str, error: Option<String>| Finished {
                kind: OpKind::UpdateCheck,
                started,
                first_visible: None,
                rows: 0,
                done_at: Instant::now(),
                status: status.to_string(),
                extra: Map::new(),
                error,
            };
            let finished = match work.await {
                Ok(install) if install.installed => {
                    // Free the single-instance socket so the new instance becomes the first.
                    std::fs::remove_file(crate::integration::socket_path()).ok();
                    match exe.and_then(|exe| net::relaunch(&exe, &[], None)) {
                        Ok(()) => {
                            cx.update(|_, cx| cx.quit()).ok();
                            return;
                        }
                        Err(error) => failure(
                            "Installed. Open the app again to use the new version.",
                            Some(error.to_string()),
                        ),
                    }
                }
                Ok(_) => failure("The update signature is not valid.", None),
                Err(error) => failure("Could not install the update.", Some(error)),
            };
            finish(&this, cx, finished).await;
        }));
    }
}

/// Marks a write as running or finished and refreshes the menus and windows (the menu entry
/// and the button are disabled while it runs).
fn set_writing(cx: &mut gpui::App, writing: bool) {
    cx.update_global::<UiState, _>(|state, _| state.writing = writing);
    crate::actions::apply_menus(cx);
    cx.refresh_windows();
}

pub fn elapsed_ms(from: Instant, to: Instant) -> f64 {
    ms(to.duration_since(from))
}

/// The object inside a `json!({...})` literal.
pub fn json_map(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}
