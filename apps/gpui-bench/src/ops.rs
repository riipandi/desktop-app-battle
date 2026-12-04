//! Background operations of the main window: SQLite load/search/insert, HTTP fetches and the
//! update check. Pattern: the blocking work runs on the framework's background executor
//! (`cx.background_spawn`); results come back through an `async_channel` that a foreground
//! task (`cx.spawn_in`) drains and applies with `WeakEntity::update_in`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{
    AppContext as _, AsyncWindowContext, BorrowAppContext as _, Context, WeakEntity, Window,
};

use crate::actions::UiState;
use crate::bench::ms;
use crate::db::{self, QueryMessage};
use crate::net;
use crate::ui::{MainView, frame_presented};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpKind {
    DbLoad,
    DbSearch,
    DbWrite,
    HttpLoad,
    HttpMany,
    UpdateCheck,
}

impl OpKind {
    fn label(self) -> &'static str {
        match self {
            OpKind::DbLoad => "Load",
            OpKind::DbSearch => "Search",
            OpKind::DbWrite => "Insert 10k",
            OpKind::HttpLoad => "Fetch",
            OpKind::HttpMany => "Fetch 100",
            OpKind::UpdateCheck => "Update check",
        }
    }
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
    /// Time spent in the background work itself.
    pub work_ms: f64,
    /// Extra JSON fields (without braces), may be empty.
    pub extra: String,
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
    work_ms: f64,
    status: String,
    extra: String,
    error: Option<String>,
}

/// Shows the final status, waits until it has been presented and reports to the driver.
async fn finish(
    this: &WeakEntity<MainView>,
    cx: &mut AsyncWindowContext,
    finished: Finished,
) -> Option<()> {
    let presented = this
        .update_in(cx, |this, window, cx| {
            this.status = finished.status.clone().into();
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
            work_ms: finished.work_ms,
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
            self.status = "no database: pass --db=<path>".into();
            cx.notify();
        }
        path
    }

    pub fn start_load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.db_path(cx) else { return };
        self.start_stream(
            OpKind::DbLoad,
            Instant::now(),
            true,
            move |cancel, sender| db::stream_items(&path, None, cancel, sender),
            window,
            cx,
        );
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
            true,
            move |cancel, sender| db::stream_items(&path, like.as_deref(), cancel, sender),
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
            true,
            move |cancel, sender| net::fetch_items(&fetcher, &base, delay_ms, cancel, sender),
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
            false,
            move |cancel, sender| net::fetch_many(&fetcher, &base, cancel, sender),
            window,
            cx,
        );
    }

    /// Runs `producer` on a background thread and applies its messages to the list.
    /// `replace_rows`: the first chunk replaces the list and an empty result clears it.
    fn start_stream(
        &mut self,
        kind: OpKind,
        origin: Instant,
        replace_rows: bool,
        producer: impl FnOnce(&AtomicBool, &async_channel::Sender<QueryMessage>) + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel = CancelGuard::new();
        let cancel = self.cancel.flag();
        let (sender, receiver) = async_channel::unbounded();
        cx.background_spawn(async move { producer(&cancel, &sender) })
            .detach();
        self.status = format!("{}: running", kind.label()).into();
        set_tray_busy(cx, matches!(kind, OpKind::HttpLoad | OpKind::HttpMany));
        cx.notify();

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
                                this.rows = rows;
                            } else {
                                this.rows.extend(rows);
                            }
                            this.status = format!("{}: {} rows", kind.label(), received).into();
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
                            this.status =
                                format!("{}: {done}/{}", kind.label(), net::CONCURRENT_REQUESTS)
                                    .into();
                            cx.notify();
                        });
                        if updated.is_err() {
                            return;
                        }
                    }
                    QueryMessage::Done { total, work_ms } => break Ok((total, work_ms)),
                    QueryMessage::Failed(error) => break Err(error),
                }
            };

            this.update(cx, |_, cx| set_tray_busy(cx, false)).ok();
            if let (Ok((0, _)), true) = (&outcome, replace_rows)
                && this.update(cx, |this, _| this.rows.clear()).is_err()
            {
                return;
            }
            let first_visible = match first_visible {
                Some(presented) => presented.recv().await.ok(),
                None => None,
            };
            let finished = match outcome {
                Ok((total, work_ms)) => Finished {
                    kind,
                    started: origin,
                    first_visible,
                    rows: total,
                    work_ms,
                    status: format!("{}: {total} rows in {work_ms:.0} ms", kind.label()),
                    extra: String::new(),
                    error: None,
                },
                Err(error) => Finished {
                    kind,
                    started: origin,
                    first_visible,
                    rows: received,
                    work_ms: 0.0,
                    status: format!("{} failed: {error}", kind.label()),
                    extra: String::new(),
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
        self.status = "Insert 10k: running".into();
        set_writing(cx, true);
        cx.notify();
        let work = cx.background_spawn(async move { db::insert_items(&path) });
        self.op_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            this.update(cx, |_, cx| set_writing(cx, false)).ok();
            let finished = match result {
                Ok(report) => Finished {
                    kind: OpKind::DbWrite,
                    started,
                    first_visible: None,
                    rows: report.inserted,
                    work_ms: report.insert_ms,
                    status: format!(
                        "Insert 10k: {} rows in {:.0} ms (table now has {})",
                        report.inserted, report.insert_ms, report.total_rows
                    ),
                    extra: format!("\"total_rows\":{}", report.total_rows),
                    error: None,
                },
                Err(error) => Finished {
                    kind: OpKind::DbWrite,
                    started,
                    first_visible: None,
                    rows: 0,
                    work_ms: 0.0,
                    status: format!("Insert 10k failed: {error}"),
                    extra: String::new(),
                    error: Some(error),
                },
            };
            finish(&this, cx, finished).await;
        }));
    }

    pub fn start_update_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.endpoints.update_url.clone();
        let pubkey = self.endpoints.update_pubkey.clone();
        let started = Instant::now();
        self.cancel = CancelGuard::new();
        self.status = "Update check: running".into();
        cx.notify();
        let work = cx.background_spawn(async move { net::check_update(&url, &pubkey) });
        self.op_task = Some(cx.spawn_in(window, async move |this, cx| {
            let finished = match work.await {
                Ok(check) => {
                    let (status, extra) = match &check.available {
                        Some(version) => (
                            format!("update available: {version}"),
                            format!("\"update_available\":true,\"remote_version\":\"{version}\""),
                        ),
                        None => (
                            "up to date".to_string(),
                            "\"update_available\":false".to_string(),
                        ),
                    };
                    Finished {
                        kind: OpKind::UpdateCheck,
                        started,
                        first_visible: None,
                        rows: 0,
                        work_ms: check.check_ms,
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
                    work_ms: 0.0,
                    status: format!("Update check failed: {error}"),
                    extra: String::new(),
                    error: Some(error),
                },
            };
            finish(&this, cx, finished).await;
        }));
    }
}

/// Marks a write as running or finished and refreshes the menus and windows (the menu entry
/// and the button are disabled while it runs).
fn set_writing(cx: &mut gpui::App, writing: bool) {
    cx.update_global::<UiState, _>(|state, _| state.writing = writing);
    set_tray_busy(cx, writing);
    cx.refresh_windows();
}

/// Shows the busy tray image while a DB write or HTTP fetch runs.
fn set_tray_busy(cx: &mut gpui::App, busy: bool) {
    if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
        tray.set_busy(busy);
    }
}

pub fn elapsed_ms(from: Instant, to: Instant) -> f64 {
    ms(to.duration_since(from))
}
