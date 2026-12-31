//! Tests with GPUI's own harness (`#[gpui::test]`, `TestAppContext`, `VisualTestContext`).
//! The test platform is headless: no window server or display is needed.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

use gpui::{
    AppContext as _, BorrowAppContext as _, Modifiers, ScrollDelta, ScrollEvent, TestAppContext,
    TouchPhase, VisualTestContext, WindowHandle, point, px,
};

use crate::actions::{self, UiState};
use crate::db::{self, QueryMessage};
use crate::fonts::Fonts;
use crate::net::Fetcher;
use crate::ui::{Endpoints, MainView, Shared, layout, open_main_window};

/// Opens a window and returns its handle once the request has run. gpui-fast's
/// `App::open_window` returns a `Task` (see `ui::open_window_then`); the test executor finishes
/// it in `run_until_parked`.
pub(crate) fn open_window_in<V: gpui::Render + 'static>(
    cx: &mut TestAppContext,
    options: gpui::WindowOptions,
    build: impl FnOnce(&mut gpui::Window, &mut gpui::App) -> gpui::Entity<V> + 'static,
) -> WindowHandle<V> {
    let slot = Rc::new(RefCell::new(None));
    let done = slot.clone();
    cx.update(|cx| {
        crate::ui::open_window_then(cx, options, build, move |result, _| {
            *done.borrow_mut() = Some(result);
        })
    });
    cx.run_until_parked();
    slot.take()
        .expect("the open request finished")
        .expect("open window")
}

/// Creates a small copy of the benchmark schema with `rows` rows named `<word>-<n>`.
fn make_db(name: &str, rows: usize) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "gpui-fast-bench-test-{}-{name}.db",
        std::process::id()
    ));
    std::fs::remove_file(&path).ok();
    let mut connection = rusqlite::Connection::open(&path).expect("create db");
    connection
        .execute_batch(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, category TEXT, price REAL, created_at TEXT);",
        )
        .expect("schema");
    let transaction = connection.transaction().expect("transaction");
    {
        let words = ["alpha", "bravo", "charlie", "delta", "echo"];
        let mut insert = transaction
            .prepare("INSERT INTO items (id, name, category, price, created_at) VALUES (?1, ?2, 'tools', 1.5, '2024-01-01 00:00:00')")
            .expect("prepare");
        for id in 1..=rows {
            insert
                .execute(rusqlite::params![
                    id as i64,
                    format!("{}-{id:06}", words[id % words.len()])
                ])
                .expect("insert");
        }
    }
    transaction.commit().expect("commit");
    path
}

fn collect(path: &std::path::Path, pattern: Option<&str>) -> (usize, usize) {
    let (sender, receiver) = async_channel::unbounded();
    let cancel = AtomicBool::new(false);
    db::stream_items(path, pattern, None, &cancel, &sender);
    let mut rows = 0;
    let mut total = 0;
    while let Ok(message) = receiver.try_recv() {
        match message {
            QueryMessage::Rows(chunk) => rows += chunk.len(),
            QueryMessage::Done { total: done, .. } => total = done,
            QueryMessage::Failed(error) => panic!("query failed: {error}"),
            QueryMessage::Progress(_) => {}
        }
    }
    (rows, total)
}

#[test]
fn state_filter_returns_only_matching_rows() {
    let path = make_db("filter", 1000);
    // names cycle through 5 words, so each word matches 200 rows
    assert_eq!(collect(&path, Some("%delta%")), (200, 200));
    assert_eq!(collect(&path, Some("%delta-000003%")), (1, 1));
    assert_eq!(collect(&path, Some("%zzz%")), (0, 0));
    assert_eq!(collect(&path, None), (1000, 1000));
}

#[test]
fn state_insert_updates_the_count() {
    let path = make_db("insert", 1000);
    let report = db::insert_items(&path, &std::sync::atomic::AtomicU8::new(0)).expect("insert");
    assert_eq!(report.inserted, db::INSERT_ROWS);
    assert_eq!(report.total_rows, 1000 + db::INSERT_ROWS as i64);
    assert_eq!(collect(&path, None).1, 1000 + db::INSERT_ROWS);
}

fn open_main(
    cx: &mut TestAppContext,
    db: Option<PathBuf>,
) -> (WindowHandle<MainView>, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.set_global(Fonts::system());
        cx.set_global(UiState::default());
        actions::bind_keys(cx, &Default::default());
    });
    let endpoints = Endpoints {
        db,
        http_base: "http://127.0.0.1:1".into(),
        fetcher: Fetcher::ureq(),
        update_url: "http://127.0.0.1:1/update/latest.json".into(),
        update_pubkey: String::new(),
        native_titlebar: false,
        start_route: crate::router::Route::Home,
    };
    let slot = Rc::new(RefCell::new(None));
    let done = slot.clone();
    cx.update(|cx| {
        let shared = cx.new(|_| Shared::default());
        open_main_window(cx, shared, endpoints, move |result, _| {
            *done.borrow_mut() = Some(result);
        });
    });
    cx.run_until_parked();
    let main = slot
        .take()
        .expect("the open request finished")
        .expect("open main window");
    let visual = VisualTestContext::from_window(main.into(), cx).into_mut();
    visual.run_until_parked();
    (main, visual)
}

/// A main window over a database of `rows` rows, with the initial load finished.
fn open_main_with_rows<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
    rows: usize,
) -> (WindowHandle<MainView>, &'a mut VisualTestContext) {
    open_main(cx, Some(make_db(name, rows)))
}

#[gpui::test]
fn ui_click_open_child_opens_a_window(cx: &mut TestAppContext) {
    let (_main, visual) = open_main(cx, None);
    assert_eq!(visual.windows().len(), 1);
    visual.simulate_click(layout::open_child(), Modifiers::none());
    visual.run_until_parked();
    assert_eq!(visual.windows().len(), 2);
    for _ in 0..6 {
        visual.simulate_click(layout::open_child(), Modifiers::none());
        visual.run_until_parked();
    }
    assert_eq!(
        visual.windows().len(),
        6,
        "main window plus at most 5 children"
    );
}

#[gpui::test]
fn ui_children_requested_in_one_turn_get_distinct_numbers_and_stop_at_five(
    cx: &mut TestAppContext,
) {
    let (main, visual) = open_main(cx, None);
    // `--state=children` and the Open Window button do this: several requests before the
    // first window exists.
    for _ in 0..7 {
        main.update(visual, |view, _, cx| {
            view.open_child(cx);
        })
        .expect("update");
    }
    visual.run_until_parked();
    let shared = main
        .read_with(visual, |view, _| view.shared.clone())
        .expect("read");
    let (numbers, pending) = visual.read_entity(&shared, |shared, _| {
        (
            shared.child_numbers.clone(),
            shared.pending_children.clone(),
        )
    });
    assert_eq!(
        numbers.iter().map(|(_, n)| *n).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5]
    );
    assert!(pending.is_empty(), "every request ended in a window");
    assert_eq!(visual.windows().len(), 6);
}

#[gpui::test]
fn ui_children_get_free_numbers_and_cascade_and_share_state(cx: &mut TestAppContext) {
    let (main, visual) = open_main(cx, None);
    for _ in 0..3 {
        visual.simulate_click(layout::open_child(), Modifiers::none());
        visual.run_until_parked();
    }
    let shared = main
        .read_with(visual, |view, _| view.shared.clone())
        .expect("read");
    let (numbers, origin) = visual.read_entity(&shared, |shared, _| {
        (shared.child_numbers.clone(), shared.child_origin)
    });
    assert_eq!(
        numbers.iter().map(|(_, n)| *n).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(origin.is_some());
    // Close window 2: the next child takes its number back.
    let second = numbers[1].0;
    let handle = visual
        .windows()
        .into_iter()
        .find(|window| window.window_id() == second)
        .expect("child 2");
    handle
        .update(visual, |_, window, _| window.remove_window())
        .expect("close");
    visual.run_until_parked();
    visual.simulate_click(layout::open_child(), Modifiers::none());
    visual.run_until_parked();
    let numbers = visual.read_entity(&shared, |shared, _| shared.child_numbers.clone());
    assert_eq!(
        numbers.iter().map(|(_, n)| *n).collect::<Vec<_>>(),
        [1, 3, 2]
    );
    // State passes between windows: a child sees what another window wrote.
    let child = visual
        .windows()
        .into_iter()
        .find(|window| window.window_id() == numbers[0].0)
        .and_then(|window| window.downcast::<crate::ui::ChildView>())
        .expect("child 1");
    shared.update(visual, |shared, _| shared.counter += 2);
    let seen = child
        .read_with(visual, |view, cx| view.shared.read(cx).counter)
        .expect("read child");
    assert_eq!(seen, 2);
}

#[test]
fn close_effect_follows_the_closing_table() {
    use crate::ui::CloseEffect::{Quit, StayRunning};
    use crate::ui::{Closing::MainWindow, Closing::QuitAction, close_effect};
    // Regular, keep running off.
    assert_eq!(close_effect(MainWindow, false, false), Quit);
    assert_eq!(close_effect(QuitAction, false, false), Quit);
    // Regular, keep running on: only closing the main window keeps the app.
    assert_eq!(close_effect(MainWindow, false, true), StayRunning);
    assert_eq!(close_effect(QuitAction, false, true), Quit);
    // Tray-only keeps running whatever the checkbox says.
    for keep in [false, true] {
        assert_eq!(close_effect(MainWindow, true, keep), StayRunning);
        assert_eq!(close_effect(QuitAction, true, keep), StayRunning);
    }
}

#[gpui::test]
fn ui_tray_only_close_main_keeps_running_and_reopens(cx: &mut TestAppContext) {
    let (main, visual) = open_main(cx, None);
    visual.update(|_, cx| cx.update_global::<UiState, _>(|state, _| state.hide_from_dock = true));
    visual.simulate_click(layout::open_child(), Modifiers::none());
    visual.run_until_parked();
    assert_eq!(visual.windows().len(), 2);
    main.update(visual, |_, window, _| window.remove_window())
        .expect("close main");
    visual.run_until_parked();
    assert!(visual.windows().is_empty(), "children close with main");
    // The tray Show item and the hotkey open a fresh main window.
    // (`visual.update` needs its window, which is gone: go through the app context.)
    let slot = Rc::new(RefCell::new(None));
    let done = slot.clone();
    visual.cx.update(|cx| {
        crate::ui::ensure_main(cx, move |handle, _| *done.borrow_mut() = Some(handle))
    });
    visual.run_until_parked();
    let reopened = slot.take().expect("reopen main");
    assert_ne!(reopened.window_id(), main.window_id());
    assert_eq!(visual.windows().len(), 1);
    assert_eq!(
        visual
            .cx
            .update(|cx| crate::ui::main_handle(cx).window_id()),
        reopened.window_id()
    );
}

/// Cmd+W and Cmd+Q reach the global handlers from inside the active window's update.
#[gpui::test]
fn ui_close_and_quit_actions_close_the_active_window(cx: &mut TestAppContext) {
    let (_main, visual) = open_main(cx, None);
    visual.update(|window, cx| {
        actions::register_global_handlers(cx);
        cx.update_global::<UiState, _>(|state, _| state.hide_from_dock = true);
        window.activate_window();
    });
    visual.run_until_parked();
    visual.dispatch_action(actions::CloseWindow);
    visual.run_until_parked();
    assert!(visual.windows().is_empty(), "Cmd+W");
    visual.cx.update(|cx| crate::ui::ensure_main(cx, |_, _| {}));
    visual.run_until_parked();
    let window = visual.windows()[0];
    let visual = &mut VisualTestContext::from_window(window, &visual.cx);
    visual.update(|window, _| window.activate_window());
    visual.dispatch_action(actions::Quit);
    visual.run_until_parked();
    assert!(visual.windows().is_empty(), "Cmd+Q in tray-only mode");
}

#[gpui::test]
fn ui_keep_running_survives_main_close_and_is_saved(cx: &mut TestAppContext) {
    let (main, visual) = open_main(cx, None);
    let dir = std::env::temp_dir().join("gpui-fast-bench-keep-running-test");
    std::fs::remove_dir_all(&dir).ok();
    visual.update(|_, cx| {
        cx.set_global(actions::AppFolders(crate::app_log::AppPaths {
            data: dir.clone(),
            logs: dir.clone(),
        }));
        actions::set_keep_running(cx, true);
    });
    assert!(crate::settings::read_keep_running(&crate::settings::path(
        &dir
    )));
    visual.simulate_click(layout::open_child(), Modifiers::none());
    visual.run_until_parked();
    main.update(visual, |_, window, _| window.remove_window())
        .expect("close main");
    visual.run_until_parked();
    assert!(visual.windows().is_empty(), "windows close; no quit needed");
    visual.cx.update(|cx| crate::ui::ensure_main(cx, |_, _| {}));
    visual.run_until_parked();
    assert_eq!(visual.windows().len(), 1);
    visual.cx.update(actions::toggle_keep_running);
    assert!(!crate::settings::read_keep_running(&crate::settings::path(
        &dir
    )));
}

#[test]
fn accessory_only_when_hidden_from_dock_with_no_window() {
    use crate::actions::wants_accessory;
    assert!(wants_accessory(true, 0));
    // A window needs the menu bar: Regular while any window is open.
    assert!(!wants_accessory(true, 1));
    assert!(!wants_accessory(true, 6));
    // Hide from Dock off: always Regular.
    assert!(!wants_accessory(false, 0));
    assert!(!wants_accessory(false, 2));
}

#[gpui::test]
fn ui_closing_main_closes_children(cx: &mut TestAppContext) {
    let (main, visual) = open_main(cx, None);
    for _ in 0..3 {
        visual.simulate_click(layout::open_child(), Modifiers::none());
        visual.run_until_parked();
    }
    assert_eq!(visual.windows().len(), 4);
    main.update(visual, |_, window, _| window.remove_window())
        .expect("close main");
    visual.run_until_parked();
    assert!(
        visual.windows().is_empty(),
        "children must close with the main window"
    );
}

#[gpui::test]
fn ui_typing_in_search_filters_the_list(cx: &mut TestAppContext) {
    let path = make_db("search", 1000);
    let (main, visual) = open_main(cx, Some(path));
    visual.simulate_click(layout::search(), Modifiers::none());
    visual.simulate_input("delta");
    // the query runs on the background executor; wait for it and the foreground update
    visual.run_until_parked();
    let rows = main
        .read_with(visual, |view, _| view.rows.len())
        .expect("read");
    assert_eq!(rows, 200);
}

#[gpui::test]
fn ui_scrolling_to_the_last_row_renders_it(cx: &mut TestAppContext) {
    let (main, visual) = open_main_with_rows(cx, "scroll", 10_000);
    assert!(
        main.read_with(visual, |view, _| view.last_visible.end < 100)
            .expect("read")
    );
    visual.simulate_event(ScrollEvent {
        position: layout::list(),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-400_000.0))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    });
    visual.run_until_parked();
    let (end, rows) = main
        .read_with(visual, |view, _| (view.last_visible.end, view.rows.len()))
        .expect("read");
    assert_eq!(rows, 10_000);
    assert!(
        end >= 10_000,
        "last visible range ended at {end}, row 9,999 not rendered"
    );
}

#[gpui::test]
fn ui_arrow_keys_move_the_list_selection(cx: &mut TestAppContext) {
    let (main, visual) = open_main_with_rows(cx, "arrows", 100);
    visual.simulate_click(layout::list(), Modifiers::none());
    let start = main
        .read_with(visual, |view, _| view.selected)
        .expect("read")
        .expect("click selects a row");
    visual.simulate_keystrokes("down down up");
    let now = main
        .read_with(visual, |view, _| view.selected)
        .expect("read");
    assert_eq!(now, Some(start + 1));
}

#[gpui::test]
fn keymap_override_rebinds_an_action(cx: &mut TestAppContext) {
    let (main, visual) = open_main_with_rows(cx, "keymap", 100);
    visual.update(|_, cx| {
        let overrides = [("select_next".to_string(), "j".to_string())]
            .into_iter()
            .collect();
        actions::bind_keys(cx, &overrides);
    });
    visual.simulate_click(layout::list(), Modifiers::none());
    let start = main
        .read_with(visual, |view, _| view.selected)
        .expect("read")
        .expect("row");
    visual.simulate_keystrokes("j");
    let after_j = main
        .read_with(visual, |view, _| view.selected)
        .expect("read");
    visual.simulate_keystrokes("down");
    let after_down = main
        .read_with(visual, |view, _| view.selected)
        .expect("read");
    assert_eq!(after_j, Some(start + 1));
    assert_eq!(after_down, after_j, "the default Down binding was replaced");
}

/// Common fields of docs/scenario-schema.md.
const COMMON_FIELDS: [&str; 15] = [
    "key",
    "scenario",
    "schema",
    "first_frame_ms",
    "rss_bytes",
    "cpu_percent",
    "window_ms",
    "frames",
    "frame_ms_p50",
    "frame_ms_p95",
    "frame_ms_p99",
    "frame_ms_max",
    "dropped_frames",
    "refresh_hz",
    "notes",
];

fn sample_json(frames: Option<f64>) -> serde_json::Value {
    use crate::bench::FrameStats;
    use crate::ops::json_map;
    use crate::scenario::{FirstFrame, Measured, report_json};
    let measured = Measured {
        window_ms: 1234.567,
        cpu_percent: 12.3456,
        frames: FrameStats {
            frames: 60,
            p50: frames,
            p95: frames,
            p99: frames,
            max: frames,
            dropped: 1,
        },
        rss: Some(100_000_000),
    };
    let first_frame = FirstFrame {
        ms: 220.5,
        origin: "process_start",
    };
    let extra = json_map(serde_json::json!({
        "rows": 100_000,
        "query_done_ms": 40.2,
        "rows_visible_ms": 55.0,
    }));
    let line = report_json("db-load", &first_frame, 60.0, &measured, extra, Vec::new());
    serde_json::from_str(&line).expect("one valid JSON object")
}

#[test]
fn scenario_json_has_all_common_fields() {
    let json = sample_json(Some(16.67));
    for field in COMMON_FIELDS {
        assert!(json.get(field).is_some(), "missing common field {field}");
    }
    for field in ["rows", "query_done_ms", "rows_visible_ms"] {
        assert!(json.get(field).is_some(), "missing scenario field {field}");
    }
    assert_eq!(json["key"], "gpui-fast");
    assert_eq!(json["scenario"], "db-load");
    assert_eq!(json["schema"], 1);
    assert_eq!(json["window_ms"], 1234.57, "times have two decimals");
    assert!(json["notes"].is_null(), "no deviation, so no notes");
}

#[test]
fn scenario_json_explains_null_frame_intervals() {
    let json = sample_json(None);
    assert!(json["frame_ms_p50"].is_null());
    assert!(
        json["notes"]
            .as_str()
            .is_some_and(|notes| !notes.is_empty())
    );
}

#[gpui::test]
fn ui_about_window_opens_once_and_closes_on_escape(cx: &mut TestAppContext) {
    use crate::about::AboutView;
    use gpui::Action as _;
    let (main, visual) = open_main(cx, None);
    for _ in 0..3 {
        main.update(visual, |view, _, cx| view.open_about(cx))
            .expect("open about");
        visual.run_until_parked();
    }
    assert_eq!(
        visual.windows().len(),
        2,
        "a second request must not open another window"
    );
    let about = visual
        .windows()
        .into_iter()
        .find_map(|window| window.downcast::<AboutView>())
        .expect("about window");
    // The view maps CloseChild (bound to Escape in the Child key context) to closing.
    about
        .update(visual, |_, window, cx| {
            window.dispatch_action(actions::CloseChild.boxed_clone(), cx)
        })
        .expect("dispatch");
    visual.run_until_parked();
    assert_eq!(visual.windows().len(), 1);
    main.update(visual, |view, _, cx| view.open_about(cx))
        .expect("reopen");
    visual.run_until_parked();
    assert_eq!(
        visual.windows().len(),
        2,
        "it can be opened again after closing"
    );
}

#[test]
fn about_framework_version_matches_cargo_toml() {
    let manifest = include_str!("../Cargo.toml");
    assert!(
        manifest.contains(&format!(
            "package = \"gpui-fast\", version = \"={}\"",
            crate::about::FRAMEWORK_VERSION
        )),
        "update about::FRAMEWORK_VERSION to the pinned gpui-fast version"
    );
    assert!(crate::about::version_info().contains("GPUI Fast 0.1.25"));
}

fn price_column(main: WindowHandle<MainView>, visual: &mut VisualTestContext) -> Vec<f64> {
    main.read_with(visual, |view, _| {
        (0..view.rows.len())
            .filter_map(|ix| view.row_at(ix).map(|row| row.price))
            .collect()
    })
    .expect("read")
}

#[gpui::test]
fn ui_header_click_sorts_ascending_then_descending(cx: &mut TestAppContext) {
    use crate::grid::Column;
    let (main, visual) = open_main_with_rows(cx, "sort", 500);
    assert_eq!(price_column(main, visual).len(), 500);
    for (clicks, ascending) in [(1, true), (1, false)] {
        for _ in 0..clicks {
            main.update(visual, |view, window, cx| {
                view.on_header_click(Column::Price, window, cx)
            })
            .expect("click");
            visual.run_until_parked();
        }
        let prices = price_column(main, visual);
        assert!(
            prices.windows(2).all(|pair| if ascending {
                pair[0] <= pair[1]
            } else {
                pair[0] >= pair[1]
            }),
            "prices must be sorted (ascending: {ascending})"
        );
    }
}

#[gpui::test]
fn ui_sort_keeps_the_selected_row_selected(cx: &mut TestAppContext) {
    use crate::grid::Column;
    let (main, visual) = open_main_with_rows(cx, "sortsel", 200);
    main.update(visual, |view, _, cx| view.select(7, cx))
        .expect("select");
    let id = main
        .read_with(visual, |view, _| view.selected_id())
        .expect("read");
    main.update(visual, |view, window, cx| {
        view.on_header_click(Column::Name, window, cx)
    })
    .expect("sort");
    visual.run_until_parked();
    let after = main
        .read_with(visual, |view, _| view.selected_id())
        .expect("read");
    assert_eq!(id, after, "the same row stays selected after sorting");
}

#[gpui::test]
fn ui_dragging_a_header_border_resizes_the_column(cx: &mut TestAppContext) {
    use crate::grid::Column;
    let (main, visual) = open_main_with_rows(cx, "resize", 100);
    let before = main
        .read_with(visual, |view, _| view.column_width(Column::Name))
        .expect("read");
    // The right border of the first column, in the header row.
    let border = point(
        px(layout::PAD_GRID + crate::grid::DEFAULT_WIDTHS[0] - 2.0),
        px(layout::header_y()),
    );
    visual.simulate_mouse_down(border, gpui::MouseButton::Left, Modifiers::none());
    visual.simulate_mouse_move(
        border + point(px(30.0), px(0.0)),
        gpui::MouseButton::Left,
        Modifiers::none(),
    );
    visual.simulate_mouse_up(
        border + point(px(30.0), px(0.0)),
        gpui::MouseButton::Left,
        Modifiers::none(),
    );
    let after = main
        .read_with(visual, |view, _| {
            (
                view.column_width(Column::Id),
                view.column_width(Column::Name),
            )
        })
        .expect("read");
    assert_eq!(after.0, crate::grid::DEFAULT_WIDTHS[0] + 30.0);
    assert_eq!(after.1, before, "only the dragged column changes");
}

#[gpui::test]
fn ui_load_without_a_database_shows_the_database_banner(cx: &mut TestAppContext) {
    use crate::ui::Banner;
    let (main, visual) = open_main(cx, None);
    assert_eq!(
        main.read_with(visual, |view, _| view.banner).expect("read"),
        None,
        "no database configured is the empty state, not an error"
    );
    main.update(visual, |view, window, cx| view.start_load(window, cx))
        .expect("click");
    visual.run_until_parked();
    assert_eq!(
        main.read_with(visual, |view, _| view.banner).expect("read"),
        Some(Banner::Database)
    );
}

/// Menu items and key bindings dispatch from inside an update of the active window; the
/// handler must still reach the main view (it once did nothing while the window had focus).
#[gpui::test]
fn ui_menu_action_reaches_the_main_view_while_its_window_is_active(cx: &mut TestAppContext) {
    use crate::ui::Banner;
    let (main, visual) = open_main(cx, None);
    visual.update(|_, cx| actions::register_global_handlers(cx));
    visual.dispatch_action(actions::FetchHttp);
    visual.run_until_parked();
    // The test server address refuses connections: the fetch ran and failed.
    for _ in 0..50 {
        if main.read_with(visual, |view, _| view.banner).expect("read") == Some(Banner::Network) {
            return;
        }
        visual.background_executor.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
        visual.run_until_parked();
    }
    panic!("File > Fetch from HTTP did nothing");
}

#[gpui::test]
fn ui_settings_menu_item_opens_the_settings_page(cx: &mut TestAppContext) {
    use crate::router::Route;
    let (main, visual) = open_main(cx, None);
    visual.update(|_, cx| actions::register_global_handlers(cx));
    visual.dispatch_action(actions::Settings);
    visual.run_until_parked();
    let route = main
        .read_with(visual, |view, _| view.route())
        .expect("read");
    assert_eq!(route, Route::Settings);
}

#[gpui::test]
fn ui_sidebar_and_navigation_keys_walk_the_history(cx: &mut TestAppContext) {
    use crate::router::Route;
    let (main, visual) = open_main(cx, None);
    visual.update(|_, cx| actions::register_global_handlers(cx));
    let route = |visual: &mut VisualTestContext| {
        visual.run_until_parked();
        main.read_with(visual, |view, _| view.route())
            .expect("read")
    };
    assert_eq!(route(visual), Route::Home);
    visual.simulate_click(layout::sidebar_item(1), Modifiers::none());
    assert_eq!(route(visual), Route::Data);
    visual.simulate_click(layout::sidebar_item(4), Modifiers::none());
    assert_eq!(route(visual), Route::Settings);
    visual.simulate_keystrokes("cmd-[");
    assert_eq!(route(visual), Route::Data);
    visual.simulate_keystrokes("cmd-]");
    assert_eq!(route(visual), Route::Settings);
    // The back and forward buttons of a mouse.
    visual.simulate_mouse_down(
        point(px(500.0), px(300.0)),
        gpui::MouseButton::Navigate(gpui::NavigationDirection::Back),
        Modifiers::none(),
    );
    assert_eq!(route(visual), Route::Data);
    visual.simulate_mouse_down(
        point(px(500.0), px(300.0)),
        gpui::MouseButton::Navigate(gpui::NavigationDirection::Forward),
        Modifiers::none(),
    );
    assert_eq!(route(visual), Route::Settings);
    // A two-finger swipe to the right arrives as horizontal scrolling.
    for _ in 0..10 {
        visual.simulate_event(ScrollEvent {
            position: point(px(500.0), px(300.0)),
            delta: ScrollDelta::Pixels(point(px(20.0), px(0.0))),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            source: gpui::ScrollSource::Pointer,
        });
    }
    assert_eq!(route(visual), Route::Data, "one step per swipe");
}

#[gpui::test]
fn ui_home_keeps_its_search_text_and_scroll_position(cx: &mut TestAppContext) {
    use crate::router::Route;
    let (main, visual) = open_main_with_rows(cx, "keep", 10_000);
    visual.simulate_event(ScrollEvent {
        position: layout::list(),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-5_000.0))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    });
    visual.run_until_parked();
    let before = main
        .read_with(visual, |view, _| view.last_visible.start)
        .expect("read");
    assert!(
        before > 100,
        "the list scrolled (first visible row {before})"
    );
    for route in [Route::Settings, Route::Home] {
        main.update(visual, |view, window, cx| view.navigate(route, window, cx))
            .expect("navigate");
        visual.run_until_parked();
    }
    let after = main
        .read_with(visual, |view, _| view.last_visible.start)
        .expect("read");
    assert_eq!(after, before, "Home keeps its scroll position");

    visual.simulate_click(layout::search(), Modifiers::none());
    visual.simulate_input("delta");
    visual.run_until_parked();
    for route in [Route::About, Route::Home] {
        main.update(visual, |view, window, cx| view.navigate(route, window, cx))
            .expect("navigate");
        visual.run_until_parked();
    }
    let (text, rows) = main
        .read_with(visual, |view, cx| {
            (view.search.read(cx).content().to_string(), view.rows.len())
        })
        .expect("read");
    assert_eq!((text.as_str(), rows), ("delta", 2_000));
}

#[gpui::test]
fn ui_settings_is_rebuilt_on_every_visit(cx: &mut TestAppContext) {
    use crate::router::Route;
    use std::sync::atomic::Ordering;
    let (main, visual) = open_main(cx, None);
    let built = || crate::routes::SETTINGS_BUILT.load(Ordering::Relaxed);
    let start = built();
    for _ in 0..2 {
        main.update(visual, |view, window, cx| {
            view.navigate(Route::Settings, window, cx);
            assert!(view.settings_page.is_some());
            view.navigate(Route::Home, window, cx);
            assert!(view.settings_page.is_none(), "leaving drops the page");
        })
        .expect("navigate");
        visual.run_until_parked();
    }
    // Other tests may build Settings too (the counter is process wide): at least two here.
    assert!(built() >= start + 2);
}

#[gpui::test]
fn ui_item_route_shows_a_loaded_row_and_looks_up_a_missing_one(cx: &mut TestAppContext) {
    use crate::router::Route;
    use crate::routes::ItemState;
    let (main, visual) = open_main_with_rows(cx, "item", 100);
    let state = |visual: &mut VisualTestContext| {
        visual.run_until_parked();
        main.read_with(visual, |view, _| {
            view.item.as_ref().map(|page| match &page.state {
                ItemState::Loading => "loading".to_string(),
                ItemState::Found(row) => format!("found {}", row.name),
                ItemState::Missing => "missing".to_string(),
            })
        })
        .expect("read")
    };
    main.update(visual, |view, window, cx| {
        view.navigate(Route::Item(5), window, cx)
    })
    .expect("navigate");
    assert!(state(visual).is_some_and(|text| text.starts_with("found ")));
    main.update(visual, |view, window, cx| {
        view.navigate(Route::Item(999_999), window, cx)
    })
    .expect("navigate");
    assert_eq!(state(visual).as_deref(), Some("missing"));
    main.update(visual, |view, window, cx| {
        view.navigate(Route::Home, window, cx)
    })
    .expect("navigate");
    assert_eq!(state(visual), None, "the item page is dropped on leaving");
}

/// Accessibility (phase 2 item 4): with a screen reader attached the window reports roles and
/// labels for the search box, the toolbar buttons, the sidebar, and the list rows.
#[gpui::test]
fn ui_accessibility_tree_has_roles_and_labels(cx: &mut TestAppContext) {
    let (_main, visual) = open_main_with_rows(cx, "a11y", 20);
    visual.simulate_accessibility_activation();
    visual.run_until_parked();
    visual.update(|window, cx| window.draw(cx).clear(cx));
    let tree = visual
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("a tree is built while a screen reader is attached");
    for needle in [
        "Search items",
        "Hide Sidebar",
        "Items",
        "Home",
        "Button",
        "Link",
        "ListItem",
    ] {
        assert!(tree.contains(needle), "{needle} is missing from {tree}");
    }
}

/// Labels and checkmarks of the View > Theme submenu.
fn theme_menu_labels(state: &UiState) -> Vec<(String, bool)> {
    use gpui::MenuItem;
    let menus = actions::menus(state);
    let view = menus.iter().find(|menu| menu.name == "View").expect("View");
    let Some(MenuItem::Submenu(theme)) = view
        .items
        .iter()
        .find(|item| matches!(item, MenuItem::Submenu(menu) if menu.name == "Theme"))
    else {
        panic!("View has no Theme submenu");
    };
    theme
        .items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Action { name, checked, .. } => Some((name.to_string(), *checked)),
            _ => None,
        })
        .collect()
}

#[test]
fn view_theme_menu_has_four_entries_and_checks_the_chosen_one() {
    use crate::theme::ThemeChoice;
    let mut state = UiState::default();
    let pair = |name: &str, checked: bool| (name.to_string(), checked);
    assert_eq!(
        theme_menu_labels(&state),
        [
            pair("System", true),
            pair("Light", false),
            pair("Dark", false),
            pair("High Contrast", false)
        ]
    );
    state.theme = ThemeChoice::HighContrast;
    assert_eq!(theme_menu_labels(&state)[3], pair("High Contrast", true));
    assert!(!theme_menu_labels(&state)[0].1);
}

/// File > Insert 10k is enabled when idle and disabled while a write runs.
#[test]
fn file_insert_10k_is_disabled_only_while_writing() {
    use gpui::MenuItem;
    let insert_disabled = |writing: bool| {
        let state = UiState {
            writing,
            ..UiState::default()
        };
        let menus = actions::menus(&state);
        let file = menus.iter().find(|menu| menu.name == "File").expect("File");
        file.items
            .iter()
            .find_map(|item| match item {
                MenuItem::Action { name, disabled, .. } if name.as_ref() == "Insert 10k" => {
                    Some(*disabled)
                }
                _ => None,
            })
            .expect("Insert 10k")
    };
    assert!(!insert_disabled(false));
    assert!(insert_disabled(true));
}

/// Every label `actions.rs` passes to `note_recent` has an entry that runs an action.
#[test]
fn file_recent_entries_run_their_action_again() {
    use gpui::MenuItem;
    let labels: Vec<&str> = include_str!("actions.rs")
        .split("note_recent(cx, \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(labels.len(), 8);
    for label in labels {
        let state = UiState {
            recent: vec![label.to_string()],
            ..UiState::default()
        };
        let menus = actions::menus(&state);
        let file = menus.iter().find(|menu| menu.name == "File").expect("File");
        let entry = file.items.iter().find_map(|item| match item {
            MenuItem::Submenu(menu) if menu.name == "Recent" => menu.items.first(),
            _ => None,
        });
        let Some(MenuItem::Action {
            name,
            action,
            disabled,
            ..
        }) = entry
        else {
            panic!("no Recent entry for {label}");
        };
        assert_eq!(name.as_ref(), label);
        assert!(!disabled && !action.partial_eq(&actions::Noop), "{label}");
    }
}

#[gpui::test]
fn ui_theme_choice_reaches_every_window(cx: &mut TestAppContext) {
    use crate::theme::{Theme, ThemeChoice};
    let (_main, visual) = open_main(cx, None);
    visual.simulate_click(layout::open_child(), Modifiers::none());
    visual.run_until_parked();
    assert_eq!(visual.windows().len(), 2);
    visual.update(|_, cx| actions::register_global_handlers(cx));
    let dark = |visual: &mut VisualTestContext| {
        visual.run_until_parked();
        visual.update(|_, cx| Theme::current(cx).is_dark_theme())
    };
    visual.dispatch_action(actions::ThemeDark);
    assert!(dark(visual));
    visual.dispatch_action(actions::ThemeLight);
    assert!(!dark(visual));
    visual.dispatch_action(actions::ThemeHighContrast);
    assert!(dark(visual));
    let choice = visual.update(|_, cx| cx.global::<UiState>().theme);
    assert_eq!(choice, ThemeChoice::HighContrast);
}

fn open_editor_view<'a>(
    cx: &'a mut TestAppContext,
    kind: crate::editor::Kind,
    text: &str,
) -> (
    WindowHandle<crate::editor::EditorView>,
    &'a mut VisualTestContext,
) {
    cx.update(|cx| {
        cx.set_global(Fonts::system());
        cx.set_global(UiState::default());
        actions::bind_keys(cx, &Default::default());
    });
    let text = text.to_string();
    let window =
        crate::tests::open_window_in(cx, gpui::WindowOptions::default(), move |window, cx| {
            let view = cx.new(|cx| crate::editor::EditorView::new_for_test(kind, &text, cx));
            window.focus(&view.read(cx).focus_handle_ref().clone(), cx);
            view
        });
    let visual = VisualTestContext::from_window(window.into(), cx).into_mut();
    visual.run_until_parked();
    (window, visual)
}

fn editor_text(
    window: WindowHandle<crate::editor::EditorView>,
    visual: &mut VisualTestContext,
) -> String {
    window
        .read_with(visual, |view, _| view.text())
        .expect("read")
}

#[gpui::test]
fn ui_editor_types_breaks_lines_and_undoes(cx: &mut TestAppContext) {
    use crate::editor::Kind;
    let (window, visual) = open_editor_view(cx, Kind::Code, "fn main() {}");
    visual.simulate_keystrokes("cmd-down");
    visual.simulate_input("!");
    visual.simulate_keystrokes("enter");
    visual.simulate_input("x");
    assert_eq!(editor_text(window, visual), "fn main() {}!\nx");
    visual.simulate_keystrokes("cmd-z");
    assert_eq!(editor_text(window, visual), "fn main() {}!\n");
    visual.simulate_keystrokes("shift-cmd-z");
    assert_eq!(editor_text(window, visual), "fn main() {}!\nx");
    visual.simulate_keystrokes("backspace backspace");
    assert_eq!(editor_text(window, visual), "fn main() {}!");
}

#[gpui::test]
fn ui_editor_select_all_delete_and_undo_restore_every_line(cx: &mut TestAppContext) {
    use crate::editor::Kind;
    let text = (0..2_000)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (window, visual) = open_editor_view(cx, Kind::Plain, &text);
    visual.simulate_keystrokes("cmd-a backspace");
    assert_eq!(editor_text(window, visual), "");
    visual.simulate_keystrokes("cmd-z");
    assert_eq!(editor_text(window, visual), text);
    assert_eq!(
        window
            .read_with(visual, |view, _| view.line_count())
            .expect("read"),
        2_000
    );
}

#[gpui::test]
fn ui_editor_arrow_keys_and_word_jumps_move_the_caret(cx: &mut TestAppContext) {
    use crate::buffer::Pos;
    use crate::editor::Kind;
    let (window, visual) = open_editor_view(cx, Kind::Plain, "one two\nthree");
    let caret = |visual: &mut VisualTestContext| {
        window
            .read_with(visual, |view, _| view.cursor())
            .expect("read")
    };
    visual.simulate_keystrokes("alt-right");
    assert_eq!(caret(visual), Pos::new(0, 3));
    visual.simulate_keystrokes("down");
    assert_eq!(caret(visual), Pos::new(1, 3));
    visual.simulate_keystrokes("cmd-right left");
    assert_eq!(caret(visual), Pos::new(1, 4));
    visual.simulate_keystrokes("cmd-up");
    assert_eq!(caret(visual), Pos::new(0, 0));
}

#[gpui::test]
fn ui_editor_accepts_input_method_composition(cx: &mut TestAppContext) {
    use crate::editor::Kind;
    use gpui::EntityInputHandler as _;
    let (window, visual) = open_editor_view(cx, Kind::Code, "");
    // A Japanese composition: marked text is replaced while it is composed, then committed.
    window
        .update(visual, |view, window, cx| {
            view.replace_and_mark_text_in_range(None, "\u{306b}", Some(1..1), window, cx);
            assert_eq!(view.marked_text_range(window, cx), Some(0..1));
            view.replace_and_mark_text_in_range(None, "\u{306b}\u{307b}", Some(2..2), window, cx);
            assert_eq!(view.marked_text_range(window, cx), Some(0..2));
            view.replace_text_in_range(None, "\u{65e5}\u{672c}", window, cx);
            assert_eq!(view.marked_text_range(window, cx), None);
        })
        .expect("update");
    assert_eq!(editor_text(window, visual), "\u{65e5}\u{672c}");
    // Arabic (right to left) goes in through the same path.
    window
        .update(visual, |view, window, cx| {
            view.replace_text_in_range(None, " \u{645}\u{631}\u{62d}\u{628}\u{627}", window, cx)
        })
        .expect("update");
    assert_eq!(
        editor_text(window, visual),
        "\u{65e5}\u{672c} \u{645}\u{631}\u{62d}\u{628}\u{627}"
    );
}

#[gpui::test]
fn ui_open_editor_action_opens_one_editor_window(cx: &mut TestAppContext) {
    let (_main, visual) = open_main(cx, None);
    visual.update(|_, cx| actions::register_global_handlers(cx));
    for _ in 0..3 {
        visual.dispatch_action(actions::OpenEditor);
        visual.run_until_parked();
    }
    assert_eq!(visual.windows().len(), 2, "one editor window, not three");
}

#[gpui::test]
fn ui_layout_demo_action_opens_one_window(cx: &mut TestAppContext) {
    let (_main, visual) = open_main(cx, None);
    visual.update(|_, cx| actions::register_global_handlers(cx));
    for _ in 0..3 {
        visual.dispatch_action(actions::ShowLayout);
        visual.run_until_parked();
    }
    assert_eq!(visual.windows().len(), 2, "one layout window, not three");
}

#[gpui::test]
fn ui_background_panic_shows_an_error_and_the_window_keeps_working(cx: &mut TestAppContext) {
    let (main, visual) = open_main(cx, None);
    main.update(visual, |view, _, cx| {
        view.show_crash(
            crate::crash::PanicReport {
                thread: "battle-worker".into(),
                message: "boom".into(),
            },
            cx,
        )
    })
    .expect("report");
    visual.run_until_parked();
    assert!(
        main.read_with(visual, |view, _| view.crash.is_some())
            .expect("read")
    );
    // The window still handles input: a click on "Open Window" opens a child.
    visual.simulate_click(layout::open_child(), Modifiers::none());
    visual.run_until_parked();
    assert_eq!(visual.windows().len(), 2);
}

#[gpui::test]
fn ui_images_action_opens_one_window(cx: &mut TestAppContext) {
    let (_main, visual) = open_main(cx, None);
    visual.update(|_, cx| actions::register_global_handlers(cx));
    for _ in 0..3 {
        visual.dispatch_action(actions::ShowImages);
        visual.run_until_parked();
    }
    assert_eq!(visual.windows().len(), 2, "one images window, not three");
}

/// A file dropped on the window (or chosen in the open panel, which a headless test cannot
/// open) shows the Files page and loads the file there. `ExternalPaths` cannot be built outside
/// GPUI (KI-077), so the drop handler's target is called directly.
#[gpui::test]
fn ui_a_file_opens_on_the_files_page(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("gpui-fast-bench-files-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("t.csv"), "id,name\n1,a\n2,b\n3,c\n").expect("write");
    let (main, visual) = open_main(cx, None);
    main.update(visual, |view, window, cx| {
        view.open_in_files(dir.join("t.csv"), window, cx)
    })
    .expect("open");
    visual.run_until_parked();
    let (route, rows) = main
        .read_with(visual, |view, cx| {
            (
                view.route(),
                view.files_page
                    .as_ref()
                    .map_or(0, |files| files.read(cx).csv_rows()),
            )
        })
        .expect("read");
    assert_eq!((route, rows), (crate::router::Route::Files, 3));
}

/// `battle-gpui-fast://row/<id>` and `battle-gpui-fast://route/<path>` navigate; a link to nothing says so. (The URL
/// scheme itself is registered by the bundle, which a test cannot have.)
#[gpui::test]
fn ui_deep_links_open_a_row_or_a_route(cx: &mut TestAppContext) {
    use crate::integration::{DeepLink, parse_deep_link};
    let (main, visual) = open_main_with_rows(cx, "deeplink", 20);
    for (url, expected) in [
        ("battle-gpui-fast://row/5", crate::router::Route::Item(5)),
        (
            "battle-gpui-fast://route/settings",
            crate::router::Route::Settings,
        ),
    ] {
        let link = parse_deep_link(url).expect("a link");
        main.update(visual, |view, window, cx| {
            view.open_deep_link(link, window, cx)
        })
        .expect("open");
        visual.run_until_parked();
        assert_eq!(
            main.read_with(visual, |view, _| view.route())
                .expect("read"),
            expected
        );
    }
    main.update(visual, |view, window, cx| {
        view.open_deep_link(DeepLink::Route("/nowhere".into()), window, cx)
    })
    .expect("open");
    let status = main
        .read_with(visual, |view, _| view.status.to_string())
        .expect("read");
    assert!(status.contains("does not name a page"), "{status}");
}

fn search_text(main: WindowHandle<MainView>, visual: &mut VisualTestContext) -> String {
    main.read_with(visual, |view, cx| {
        view.search.read(cx).content().to_string()
    })
    .expect("read")
}

/// IME composition in the search box: marked text is replaced while it is composed, then
/// committed; Arabic goes in through the same path; an emoji ZWJ family is one grapheme, so
/// one Backspace removes all of it.
#[gpui::test]
fn ui_search_box_accepts_composition_arabic_and_emoji_sequences(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;
    let (main, visual) = open_main(cx, None);
    visual.simulate_click(layout::search(), Modifiers::none());
    let search = main
        .read_with(visual, |view, _| view.search.clone())
        .expect("read");
    visual.update(|window, cx| {
        search.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "\u{306b}", Some(1..1), window, cx);
            assert_eq!(input.marked_text_range(window, cx), Some(0..1));
            input.replace_and_mark_text_in_range(None, "\u{306b}\u{307b}", Some(2..2), window, cx);
            input.replace_text_in_range(None, "\u{65e5}\u{672c}", window, cx);
            assert_eq!(input.marked_text_range(window, cx), None);
            input.replace_text_in_range(None, " \u{645}\u{631}\u{62d}\u{628}\u{627}", window, cx);
        })
    });
    assert_eq!(
        search_text(main, visual),
        "\u{65e5}\u{672c} \u{645}\u{631}\u{62d}\u{628}\u{627}"
    );
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";
    visual.simulate_input(family);
    assert!(search_text(main, visual).ends_with(family));
    visual.simulate_keystrokes("backspace");
    assert_eq!(
        search_text(main, visual),
        "\u{65e5}\u{672c} \u{645}\u{631}\u{62d}\u{628}\u{627}",
        "the whole ZWJ sequence goes with one Backspace"
    );
}

/// Keyboard-only use: Tab visits every control once, in `tab_index` order (sidebar toggle, search box, the
/// six toolbar buttons, the two empty-state buttons, the list, the six sidebar entries), then
/// wraps; Shift+Tab walks the same way back. (The test calls `focus_next` and `focus_prev`, which
/// the Tab bindings call: the headless app has no active window for the global handler.)
#[gpui::test]
fn ui_tab_visits_every_control_once_and_shift_tab_goes_back(cx: &mut TestAppContext) {
    let (_main, visual) = open_main(cx, None);
    visual.simulate_click(layout::search(), Modifiers::none());
    let focused = |visual: &mut VisualTestContext| visual.update(|window, cx| window.focused(cx));
    let first = focused(visual);
    assert!(first.is_some(), "the search box has focus");
    let mut forward = vec![first.clone()];
    for _ in 0..40 {
        visual.update(|window, cx| window.focus_next(cx));
        let next = focused(visual);
        if next == first {
            break;
        }
        forward.push(next);
    }
    assert_eq!(forward.len(), 1 + 1 + 6 + 2 + 1 + 6);
    for (index, handle) in forward.iter().enumerate() {
        assert!(
            forward[..index].iter().all(|seen| seen != handle),
            "control {index} was visited twice"
        );
    }
    let mut backward = Vec::new();
    for _ in 1..forward.len() {
        visual.update(|window, cx| window.focus_prev(cx));
        backward.push(focused(visual));
    }
    backward.reverse();
    assert_eq!(backward[..], forward[1..], "Shift+Tab retraces the order");
}

fn clipboard_text(visual: &mut VisualTestContext) -> Option<String> {
    visual.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
}

/// Copy a row as text (Cmd+C on the list) and as JSON (the context menu's action).
#[gpui::test]
fn ui_copy_puts_the_row_on_the_clipboard_as_text_and_as_json(cx: &mut TestAppContext) {
    let (main, visual) = open_main_with_rows(cx, "clipboard", 20);
    visual.simulate_click(layout::grid_row(2), Modifiers::none());
    visual.simulate_keystrokes("cmd-c");
    let (tabbed, json) = main
        .read_with(visual, |view, _| {
            let row = view.row_at(2).expect("row");
            (row.tab_separated(), row.json())
        })
        .expect("read");
    assert_eq!(clipboard_text(visual), Some(tabbed.clone()));
    assert_eq!(tabbed.split('\t').count(), 5);
    main.update(visual, |view, _, cx| view.copy_json(cx))
        .expect("copy json");
    let copied = clipboard_text(visual).expect("json on the clipboard");
    assert_eq!(copied, json);
    let value: serde_json::Value = serde_json::from_str(&copied).expect("valid JSON");
    assert_eq!(value["id"], 3);
}

#[test]
fn rows_round_trip_through_json_and_bad_input_is_explained() {
    let rows = db::rows_from_json(
        "\u{feff}[{\"id\":7,\"name\":\"a-7\",\"category\":\"books\",\"price\":1.5,\"created_at\":\"2024-01-02 03:04:05\"}]",
    )
    .expect("rows");
    assert_eq!((rows[0].id, rows[0].price), (7, 1.5));
    let text = db::rows_to_json(rows.iter());
    let again = db::rows_from_json(&text).expect("round trip");
    assert_eq!(again[0].json(), rows[0].json());
    // One object is accepted like a list of one.
    assert_eq!(
        db::rows_from_json("{\"id\":1,\"name\":\"n\",\"category\":\"c\",\"price\":2}")
            .expect("object")
            .len(),
        1
    );
    assert!(db::rows_from_json("{\"id\":1").unwrap_err().contains("EOF"));
    assert_eq!(
        db::rows_from_json("[{\"id\":1,\"name\":\"n\",\"price\":2}]").unwrap_err(),
        "item 1 has no valid \"category\""
    );
    assert!(db::rows_from_json("42").is_err());
}

/// Importing a JSON file (what dropping it on the list and File > Import run) appends its rows
/// off the UI thread; another file type is refused with a message.
#[gpui::test]
fn ui_importing_a_json_file_appends_its_rows(cx: &mut TestAppContext) {
    let (main, visual) = open_main_with_rows(cx, "import", 10);
    let dir = std::env::temp_dir().join(format!("gpui-fast-bench-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("rows.json");
    std::fs::write(
        &file,
        "[{\"id\":901,\"name\":\"imported-1\",\"category\":\"c\",\"price\":1},\
          {\"id\":902,\"name\":\"imported-2\",\"category\":\"c\",\"price\":2}]",
    )
    .expect("write");
    main.update(visual, |view, window, cx| {
        view.import_file(file.clone(), window, cx)
    })
    .expect("import");
    visual.run_until_parked();
    let (count, status) = main
        .read_with(visual, |view, _| {
            (view.row_count(), view.status.to_string())
        })
        .expect("read");
    assert_eq!(count, 12);
    assert!(status.contains("Imported 2 from"), "{status}");
    let text = dir.join("notes.txt");
    std::fs::write(&text, "x").expect("write");
    main.update(visual, |view, window, cx| {
        view.import_file(text.clone(), window, cx)
    })
    .expect("import");
    visual.run_until_parked();
    let (count, status) = main
        .read_with(visual, |view, _| {
            (view.row_count(), view.status.to_string())
        })
        .expect("read");
    assert_eq!(count, 12);
    assert!(
        status.contains("Could not read rows from notes.txt"),
        "{status}"
    );
}

#[test]
fn a_dragged_row_becomes_a_json_file_with_a_safe_name() {
    let row = db::format_row(5, "bravo/../x 5", "books", 3.25, "2024-01-01 00:00:00");
    let path = crate::transfer::write_drag_file(&row).expect("file");
    assert_eq!(path.file_name().unwrap(), "bravo____x_5.json");
    let back = db::rows_from_json(&std::fs::read_to_string(&path).expect("read")).expect("rows");
    assert_eq!(back[0].json(), row.json());
}

/// Cmd+V in the editor: text is inserted, an image is shown above the editor (not saved).
#[gpui::test]
fn ui_editor_shows_a_pasted_image_and_still_pastes_text(cx: &mut TestAppContext) {
    use crate::editor::Kind;
    let (window, visual) = open_editor_view(cx, Kind::Plain, "");
    visual.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string("hello".into())));
    visual.simulate_keystrokes("cmd-v");
    assert_eq!(editor_text(window, visual), "hello");
    assert!(
        window
            .read_with(visual, |view, _| view.pasted_image().is_none())
            .expect("read")
    );
    let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, vec![0x89, b'P', b'N', b'G']);
    visual.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image)));
    visual.simulate_keystrokes("cmd-v");
    assert_eq!(
        editor_text(window, visual),
        "hello",
        "an image adds no text"
    );
    let pasted = window
        .read_with(visual, |view, _| view.pasted_image())
        .expect("read")
        .expect("the image is kept");
    assert_eq!(pasted.bytes(), image.bytes());
    window
        .update(visual, |view, _, cx| view.clear_pasted_image(cx))
        .expect("clear");
    assert!(
        window
            .read_with(visual, |view, _| view.pasted_image().is_none())
            .expect("read")
    );
}

/// Delete Row asks first. Cancel (the default button) keeps the row; Delete removes it from the
/// list only.
#[gpui::test]
fn ui_delete_row_asks_for_confirmation(cx: &mut TestAppContext) {
    let (main, visual) = open_main_with_rows(cx, "delete", 10);
    visual.simulate_click(layout::grid_row(3), Modifiers::none());
    let count = |visual: &mut VisualTestContext| {
        main.read_with(visual, |view, _| view.row_count())
            .expect("read")
    };
    main.update(visual, |view, window, cx| {
        view.confirm_delete_row(window, cx)
    })
    .expect("ask");
    visual.run_until_parked();
    assert!(visual.has_pending_prompt(), "a confirmation is shown");
    let (message, detail) = visual.pending_prompt().expect("prompt");
    assert!(message.starts_with("Delete \u{201c}"), "{message}");
    assert!(detail.contains("database is not changed"), "{detail}");
    visual.simulate_prompt_answer("Cancel");
    visual.run_until_parked();
    assert_eq!(count(visual), 10);
    main.update(visual, |view, window, cx| {
        view.confirm_delete_row(window, cx)
    })
    .expect("ask again");
    visual.run_until_parked();
    visual.simulate_prompt_answer("Delete");
    visual.run_until_parked();
    assert_eq!(count(visual), 9);
}

/// File > Export: the save panel starts in the Settings folder and the rows are written as JSON
/// in display order; cancelling writes nothing.
#[gpui::test]
fn ui_export_writes_the_rows_to_the_chosen_file(cx: &mut TestAppContext) {
    let (main, visual) = open_main_with_rows(cx, "export", 12);
    let dir = std::env::temp_dir().join(format!("gpui-fast-bench-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    visual.update(|_, cx| {
        cx.update_global::<UiState, _>(|state, _| state.export_dir = Some(dir.clone()))
    });
    // Cancel first.
    main.update(visual, |view, window, cx| view.choose_export(window, cx))
        .expect("export");
    visual.run_until_parked();
    visual.simulate_new_path_selection(|_| None);
    visual.run_until_parked();
    assert!(!dir.join("out.json").exists());
    main.update(visual, |view, window, cx| view.choose_export(window, cx))
        .expect("export");
    visual.run_until_parked();
    let target = dir.join("out.json");
    let wanted = target.clone();
    visual.simulate_new_path_selection(move |start| {
        assert_eq!(
            start,
            wanted.parent().unwrap(),
            "starts in the Settings folder"
        );
        Some(wanted.clone())
    });
    visual.run_until_parked();
    for _ in 0..50 {
        if target.exists() {
            break;
        }
        visual.background_executor.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
        visual.run_until_parked();
    }
    let rows =
        db::rows_from_json(&std::fs::read_to_string(&target).expect("written")).expect("json");
    assert_eq!(rows.len(), 12);
    assert_eq!(rows[0].id, 1);
    let status = main
        .read_with(visual, |view, _| view.status.to_string())
        .expect("read");
    assert!(status.starts_with("12 rows \u{b7} Exported to"), "{status}");
}

/// File > Import: the open panel is shown (`prompt_for_paths`), and the chosen file is imported.
/// gpui-fast's test platform queues the panel and `simulate_path_prompt_response` answers it.
#[gpui::test]
fn ui_import_dialog_imports_the_chosen_file(cx: &mut TestAppContext) {
    let (main, visual) = open_main_with_rows(cx, "import-dialog", 5);
    let dir = std::env::temp_dir().join(format!(
        "gpui-fast-bench-import-dialog-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("rows.json");
    std::fs::write(
        &file,
        "[{\"id\":901,\"name\":\"imported-1\",\"category\":\"c\",\"price\":1}]",
    )
    .expect("write");
    main.update(visual, |view, window, cx| view.choose_import(window, cx))
        .expect("import");
    visual.run_until_parked();
    assert!(visual.did_prompt_for_paths(), "the open panel is shown");
    let chosen = file.clone();
    visual.simulate_path_prompt_response(move |options| {
        assert!(options.files && !options.directories && !options.multiple);
        Some(vec![chosen])
    });
    visual.run_until_parked();
    let (count, status) = main
        .read_with(visual, |view, _| {
            (view.row_count(), view.status.to_string())
        })
        .expect("read");
    assert_eq!(count, 6);
    assert!(status.contains("Imported 1 from"), "{status}");
}

/// Choose Database: the rows, the Trend column and an open Charts window read the chosen file.
#[gpui::test]
fn ui_choose_database_reloads_the_trend_and_the_charts(cx: &mut TestAppContext) {
    let (main, visual) = open_main(cx, None);
    main.update(visual, |view, _, cx| view.open_charts_window(cx))
        .expect("charts");
    visual.run_until_parked();
    main.update(visual, |view, window, cx| view.choose_database(window, cx))
        .expect("choose");
    visual.run_until_parked();
    let chosen = crate::charts::tests::database("choose");
    visual.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    visual.run_until_parked();
    let (rows, trend) = main
        .read_with(visual, |view, _| (view.row_count(), view.metrics.is_some()))
        .expect("read");
    assert_eq!(rows, 200);
    assert!(trend, "the Trend column reads the chosen file");
    let points = visual.update(|_, cx| {
        cx.windows()
            .into_iter()
            .find_map(|w| w.downcast::<crate::charts::ChartsView>())
            .expect("the Charts window")
            .read_with(cx, |view, _| view.points_len())
            .expect("read charts")
    });
    assert_eq!(points, 200);
}

/// "Insert 10,000 Rows" tells the notifier once it has finished, with the row counts.
#[gpui::test]
fn ui_finished_insert_sends_a_notification(cx: &mut TestAppContext) {
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (main, visual) = open_main_with_rows(cx, "notify", 50);
    visual.update(|_, cx| cx.set_global(crate::notify::Notifier::recording(calls.clone())));
    main.update(visual, |view, window, cx| view.start_insert(window, cx))
        .expect("insert");
    for _ in 0..200 {
        if !calls.lock().unwrap().is_empty() {
            break;
        }
        visual.background_executor.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
        visual.run_until_parked();
    }
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1, "one notification per finished insert");
    assert_eq!(
        (calls[0].0, calls[0].2),
        (db::INSERT_ROWS, 50 + db::INSERT_ROWS as i64)
    );
}

/// The sidebar width on screen after any animation has ended.
fn sidebar_width(main: WindowHandle<MainView>, visual: &mut VisualTestContext) -> f32 {
    std::thread::sleep(std::time::Duration::from_millis(260));
    main.update(visual, |view, _, _| {
        view.sidebar.current(std::time::Instant::now())
    })
    .expect("read")
}

fn view_menu_first_label(state: &UiState) -> String {
    let view = actions::menus(state)
        .into_iter()
        .find(|menu| menu.name == "View")
        .expect("View menu");
    match &view.items[0] {
        gpui::MenuItem::Action { name, .. } => name.to_string(),
        _ => panic!("the first View item is an action"),
    }
}

/// Collapse and expand: the width goes to 0 and back, the route stays, the View menu label
/// follows, and the state survives a route change and a child window.
#[gpui::test]
fn ui_sidebar_collapses_and_expands_and_keeps_its_state(cx: &mut TestAppContext) {
    use crate::router::Route;
    let (main, visual) = open_main(cx, None);
    assert_eq!(sidebar_width(main, visual), 200.0);
    let label = |visual: &mut VisualTestContext| {
        visual.update(|_, cx| view_menu_first_label(cx.global::<UiState>()))
    };
    assert_eq!(label(visual), "Hide Sidebar");
    main.update(visual, |view, window, cx| {
        view.navigate(Route::Settings, window, cx);
        view.toggle_sidebar(cx);
    })
    .expect("collapse");
    assert_eq!(sidebar_width(main, visual), 0.0);
    assert_eq!(label(visual), "Show Sidebar");
    // Route changes and a child window leave it collapsed; the route is still Settings.
    main.update(visual, |view, window, cx| {
        view.navigate(Route::Data, window, cx);
        view.open_child(cx);
    })
    .expect("navigate");
    visual.run_until_parked();
    assert_eq!(sidebar_width(main, visual), 0.0);
    assert_eq!(
        main.read_with(visual, |view, _| view.route())
            .expect("read"),
        Route::Data
    );
    main.update(visual, |view, _, cx| view.toggle_sidebar(cx))
        .expect("expand");
    assert_eq!(sidebar_width(main, visual), 200.0);
    assert_eq!(label(visual), "Hide Sidebar");
    assert_eq!(
        main.read_with(visual, |view, _| view.route())
            .expect("read"),
        Route::Data,
        "the selected route stays selected"
    );
}

/// The divider resizes the sidebar; dragging it below 120 px collapses it.
#[gpui::test]
fn ui_dragging_the_sidebar_divider_resizes_and_then_collapses(cx: &mut TestAppContext) {
    let (main, visual) = open_main(cx, None);
    let divider = |dx: f32| point(px(layout::SIDEBAR - 3.0 + dx), px(300.0));
    visual.simulate_mouse_down(divider(0.0), gpui::MouseButton::Left, Modifiers::none());
    visual.simulate_mouse_move(
        divider(50.0),
        Some(gpui::MouseButton::Left),
        Modifiers::none(),
    );
    visual.simulate_mouse_up(divider(50.0), gpui::MouseButton::Left, Modifiers::none());
    assert_eq!(sidebar_width(main, visual), 250.0);
    // A new press: 250 - 140 = 110 px is below the minimum.
    visual.simulate_mouse_down(
        point(px(247.0), px(300.0)),
        gpui::MouseButton::Left,
        Modifiers::none(),
    );
    visual.simulate_mouse_move(
        point(px(107.0), px(300.0)),
        Some(gpui::MouseButton::Left),
        Modifiers::none(),
    );
    assert_eq!(sidebar_width(main, visual), 0.0);
    assert!(
        visual.update(|_, cx| cx.global::<UiState>().sidebar_collapsed),
        "the menu state says collapsed"
    );
}
