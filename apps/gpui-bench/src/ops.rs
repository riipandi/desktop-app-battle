//! Background operations of the main window: SQLite load/search/insert, HTTP fetches and the
//! update check. Pattern: the blocking work runs on the framework's background executor
//! (`cx.background_spawn`); results come back through an `async_channel` that a foreground
//! task (`cx.spawn_in`) drains and applies with `WeakEntity::update_in`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Instant;

use serde_json::{Map, Value, json};

use gpui::{
    AppContext as _, AsyncWindowContext, BorrowAppContext as _, Context, WeakEntity, Window,
};

use crate::actions::UiState;
use crate::bench::{ms, r2};
use crate::db::{self, QueryMessage};
use crate::net;
use crate::tray;
use crate::ui::{MainView, frame_presented};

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

impl OpKind {
    fn label(self) -> &'static str {
        match self {
            OpKind::DbLoad => "Load",
            OpKind::DbSearch => "Search",
            OpKind::DbWrite => "Insert 10k",
            OpKind::TableSort => "Sort",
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
            self.status = "no database: pass --db=<path>".into();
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
            true,
            move |cancel, sender, _| db::stream_items(&path, None, Some(limit), cancel, sender),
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
            true,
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
            false,
            move |cancel, sender, progress| {
                net::fetch_many(&fetcher, &base, cancel, sender, progress)
            },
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
        cx.background_spawn(async move { producer(&cancel, &sender, &progress) })
            .detach();
        self.status = format!("{}: running", kind.label()).into();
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
                                this.replace_rows(rows);
                            } else {
                                this.append_rows(rows);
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
                    status: format!("{}: {total} rows in {work_ms:.0} ms", kind.label()),
                    extra: Map::new(),
                    error: None,
                },
                Err(error) => Finished {
                    kind,
                    started: origin,
                    first_visible,
                    rows: received,
                    done_at: Instant::now(),
                    status: format!("{} failed: {error}", kind.label()),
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
        self.status = "Insert 10k: running".into();
        set_writing(cx, true);
        let progress = tray::begin_work(cx);
        cx.notify();
        let work = cx.background_spawn(async move { db::insert_items(&path, &progress) });
        self.op_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            this.update(cx, |_, cx| {
                set_writing(cx, false);
                tray::end_work(cx);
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
                        "Insert 10k: {} rows in {:.0} ms (table now has {})",
                        report.inserted, report.insert_ms, report.total_rows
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
                    status: format!("Insert 10k failed: {error}"),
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
        self.status = format!("Sort by {}: running", column.title()).into();
        cx.notify();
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
                format!("Sort by {} {direction}: {rows} rows", column.title())
            } else {
                "Sort dropped: the rows changed while sorting".to_string()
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
        self.status = "Update check: running".into();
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
                            format!("update available: {version} (signature valid)")
                        }
                        (Some(version), _) => {
                            format!("update available: {version} (signature NOT valid)")
                        }
                        (None, _) => "up to date".to_string(),
                    };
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
                    status: format!("Update check failed: {error}"),
                    extra: Map::new(),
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
