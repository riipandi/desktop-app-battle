//! Tests. State logic runs against a real SQLite file; UI tests drive the app through cpui's own
//! headless host layer (`Context` + `Offscreen`, simulated pointer/keyboard input, accessibility
//! tree for finding widgets). None of them opens a window or needs a display.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use cpui::accesskit::{Node, Role};
use cpui::{Context, FrameOutput, Offscreen, Theme, Waker, Window};
use rusqlite::Connection;

use crate::app::{Bench, child_window, should_quit, want_accessory};
use crate::cli::Config;
use crate::cmd::{Cmd, default_keymap};
use crate::data::Source;
use crate::db::INSERT_ROWS;

const FIXTURE_ROWS: i64 = 1_000;

/// A temporary database with the bench schema and `FIXTURE_ROWS` rows named like the seed data.
struct TempDb(PathBuf);

impl TempDb {
    fn new(name: &str) -> TempDb {
        let path =
            std::env::temp_dir().join(format!("cpui-bench-test-{}-{name}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, category TEXT, price REAL,
                 created_at TEXT);",
            )
            .unwrap();
        let words = ["alpha", "bravo", "charlie", "delta", "echo"];
        let mut insert = connection
            .prepare("INSERT INTO items VALUES (?1, ?2, 'books', 1.5, '2024-01-01 00:00:00')")
            .unwrap();
        for id in 1..=FIXTURE_ROWS {
            let name = format!("{}-{id:06}", words[id as usize % words.len()]);
            insert.execute(rusqlite::params![id, name]).unwrap();
        }
        drop(insert);
        TempDb(path)
    }

    fn count_like(&self, pattern: &str) -> usize {
        Connection::open(&self.0)
            .unwrap()
            .query_row(
                "SELECT count(*) FROM items WHERE name LIKE ?1",
                [format!("%{pattern}%")],
                |row| row.get::<_, i64>(0),
            )
            .unwrap() as usize
    }

    fn count(&self) -> i64 {
        Connection::open(&self.0)
            .unwrap()
            .query_row("SELECT count(*) FROM items", [], |row| row.get(0))
            .unwrap()
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn bench(db: Option<&TempDb>) -> Bench {
    let config = Config {
        db: db.map(|db| db.0.clone()),
        tray: false,
        // Without a database the grid shows generated rows (the empty state otherwise).
        placeholder: db.is_none(),
        ..Config::default()
    };
    Bench::new(config, default_keymap())
}

/// The headless host: an in-memory window and the interface state of one window.
struct Harness {
    target: Offscreen,
    ctx: Context,
    app: Bench,
    waker: Waker,
    /// Windows the app is told are open (the main window, plus what a test opens).
    windows: Vec<Window>,
}

impl Harness {
    fn new(app: Bench) -> Harness {
        let theme = Theme {
            motion: 0.0,
            ..Theme::light()
        };
        let mut harness = Harness {
            target: Offscreen::new(1024.0, 768.0, 1.0).expect("a system font is available"),
            ctx: Context::new(theme),
            app,
            waker: Waker::new(|| {}),
            windows: vec![Window::MAIN],
        };
        harness.ctx.set_keymap(default_keymap());
        harness.update();
        harness.ctx.set_windows(Window::MAIN, &[Window::MAIN]);
        harness.frame();
        harness
    }

    /// What the framework does on a wake-up: run `App::update`, then draw.
    fn update(&mut self) {
        let waker = self.waker.clone();
        self.app.update_core(&self.windows, &waker, false);
    }

    fn frame(&mut self) -> FrameOutput {
        self.ctx.frame(&mut self.target, &mut self.app)
    }

    fn node(&self, role: Role, starts_with: &str) -> Node {
        self.ctx
            .accessibility()
            .nodes
            .into_iter()
            .map(|(_, node)| node)
            .find(|node| node.role() == role && text_of(node).starts_with(starts_with))
            .unwrap_or_else(|| panic!("no {role:?} starting with {starts_with:?}"))
    }

    fn has_label(&self, text: &str) -> bool {
        self.ctx
            .accessibility()
            .nodes
            .iter()
            .any(|(_, node)| text_of(node) == text)
    }

    fn click_at(&mut self, at: (f32, f32)) -> FrameOutput {
        self.ctx.input.pointer = Some(at);
        (self.ctx.input.pressed, self.ctx.input.down) = (true, true);
        self.frame();
        (self.ctx.input.released, self.ctx.input.down) = (true, false);
        self.frame()
    }

    fn click(&mut self, role: Role, label: &str) -> FrameOutput {
        let bounds = self
            .node(role, label)
            .bounds()
            .expect("the node has bounds");
        self.click_at((
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        ))
    }

    /// Runs update + frame until `done` holds or five seconds pass: how async DB work is awaited.
    fn wait_for(&mut self, what: &str, done: impl Fn(&Bench) -> bool) {
        let started = Instant::now();
        while !done(&self.app) {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "timed out waiting for {what}"
            );
            std::thread::sleep(Duration::from_millis(2));
            self.update();
            self.frame();
        }
        self.frame();
    }
}

/// The text a node shows: buttons carry it as label, labels and inputs as value.
fn text_of(node: &Node) -> String {
    node.label()
        .or_else(|| node.value())
        .unwrap_or_default()
        .to_string()
}

fn wait_done(bench: &Bench) -> bool {
    bench
        .track
        .as_ref()
        .is_some_and(|track| track.done.is_some())
}

// ---- state logic -------------------------------------------------------------------------

#[test]
fn filter_returns_the_rows_sqlite_matches() {
    let db = TempDb::new("filter");
    let mut harness = Harness::new(bench(Some(&db)));
    harness.app.search = "alpha-0001".into();
    harness.app.on_search_changed();
    harness.wait_for("the query", wait_done);
    let Source::Rows(rows) = &harness.app.source else {
        panic!("the list should show query rows");
    };
    assert!(!rows.is_empty());
    assert_eq!(rows.len(), db.count_like("alpha-0001"));
    assert!(rows.iter().all(|row| row.name().contains("alpha-0001")));
}

#[test]
fn insert_adds_ten_thousand_rows_and_updates_the_count() {
    let db = TempDb::new("insert");
    let mut harness = Harness::new(bench(Some(&db)));
    assert_eq!(db.count(), FIXTURE_ROWS);
    harness.app.start_insert();
    assert!(harness.app.insert_busy());
    harness.wait_for("the insert", |app| app.insert_done.is_some());
    assert!(!harness.app.insert_busy());
    assert_eq!(
        harness.app.table_rows,
        Some(FIXTURE_ROWS + INSERT_ROWS as i64)
    );
    assert_eq!(db.count(), FIXTURE_ROWS + INSERT_ROWS as i64);
}

#[test]
fn closing_main_quits_unless_the_tray_hid_it_or_tray_only() {
    let child = child_window(1);
    assert!(
        should_quit(&[child], false, false),
        "children go with the main window"
    );
    assert!(
        !should_quit(&[child], true, false),
        "hidden from the tray: keep running"
    );
    assert!(
        !should_quit(&[], false, true),
        "tray-only mode: only the tray's Quit exits"
    );
    assert!(!should_quit(&[Window::MAIN, child], false, false));
    let mut app = bench(None);
    let waker = Waker::new(|| {});
    assert!(
        app.update_core(&[child_window(1), child_window(2)], &waker, false)
            .quit
    );
    assert!(
        !app.update_core(&[Window::MAIN, child_window(1)], &waker, false)
            .quit
    );
}

#[test]
fn tray_only_keeps_running_when_the_windows_close() {
    let waker = Waker::new(|| {});
    let (child1, child2) = (child_window(1), child_window(2));
    let config = Config {
        tray: false,
        tray_only: true,
        placeholder: true,
        ..Config::default()
    };
    let mut app = Bench::new(config, default_keymap());
    // The user closed main: the children close with it, the app and tray stay.
    let closed = app.update_core(&[child1, child2], &waker, false);
    assert!(!closed.quit);
    assert_eq!(closed.close, vec![child1, child2]);
    assert!(app.hidden_by_tray, "the tray item reads Show");
    // The next update (windows gone) neither quits nor closes anything again.
    let idle = app.update_core(&[], &waker, false);
    assert!(!idle.quit && idle.close.is_empty());
    // Tray Show opens main again and the label state follows.
    app.cmd_tx.send(Cmd::Show).unwrap();
    let shown = app.update_core(&[], &waker, false);
    assert!(shown.open.iter().any(|(window, _)| *window == Window::MAIN));
    assert!(!shown.quit && !app.hidden_by_tray);
    // Quit from the app menu closes the windows but keeps the process.
    app.cmd_tx.send(Cmd::QuitApp).unwrap();
    let quit = app.update_core(&[Window::MAIN, child1], &waker, false);
    assert!(!quit.quit);
    assert_eq!(quit.close, vec![Window::MAIN, child1]);
    assert!(app.hidden_by_tray);
    // The tray's Quit exits.
    app.cmd_tx.send(Cmd::Quit).unwrap();
    assert!(app.update_core(&[], &waker, false).quit);
}

#[test]
fn keep_running_in_regular_mode_closes_windows_but_cmd_q_quits() {
    let waker = Waker::new(|| {});
    let (child1, child2) = (child_window(1), child_window(2));
    let config = Config {
        tray: false,
        keep_running: true,
        placeholder: true,
        ..Config::default()
    };
    let mut app = Bench::new(config, default_keymap());
    assert!(!app.dock_hidden && app.keep_running);
    // Close main: the children close, the process stays.
    let closed = app.update_core(&[child1, child2], &waker, false);
    assert!(!closed.quit);
    assert_eq!(closed.close, vec![child1, child2]);
    assert!(app.hidden_by_tray, "the tray item reads Show");
    // A Dock click (reopen) opens main again with no window open.
    let reopened = app.update_core(&[], &waker, true);
    assert!(
        reopened
            .open
            .iter()
            .any(|(window, _)| *window == Window::MAIN)
    );
    assert!(!reopened.quit && !app.hidden_by_tray);
    // Quit from the app menu exits, and so does the tray's Quit.
    app.cmd_tx.send(Cmd::QuitApp).unwrap();
    assert!(app.update_core(&[Window::MAIN], &waker, false).quit);
    app.cmd_tx.send(Cmd::Quit).unwrap();
    assert!(app.update_core(&[Window::MAIN], &waker, false).quit);
}

#[test]
fn keep_running_toggles_and_saves_to_the_data_folder() {
    let waker = Waker::new(|| {});
    let dir = std::env::temp_dir().join(format!("cpui-keep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config {
        tray: false,
        data_dir: Some(dir.clone()),
        placeholder: true,
        ..Config::default()
    };
    let mut app = Bench::new(config, default_keymap());
    assert!(!app.keep_running, "off by default");
    // Off: closing main quits.
    assert!(app.update_core(&[child_window(1)], &waker, false).quit);
    app.cmd_tx.send(Cmd::ToggleKeepRunning).unwrap();
    app.update_core(&[Window::MAIN], &waker, false);
    assert!(app.keep_running && crate::settings::load_keep_running(&dir));
    app.cmd_tx.send(Cmd::ToggleKeepRunning).unwrap();
    app.update_core(&[Window::MAIN], &waker, false);
    assert!(!app.keep_running && !crate::settings::load_keep_running(&dir));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tray_only_is_accessory_only_while_no_window_is_open() {
    assert!(
        want_accessory(true, 0),
        "tray-only, no window: no Dock, no menu bar"
    );
    assert!(!want_accessory(true, 1), "a window needs the menu bar");
    assert!(!want_accessory(true, 3));
    assert!(
        !want_accessory(false, 0),
        "Hide from Dock off: always regular"
    );
    assert!(!want_accessory(false, 2));
}

#[test]
fn app_menu_quit_exits_in_regular_mode() {
    let mut app = bench(None);
    let waker = Waker::new(|| {});
    app.cmd_tx.send(Cmd::QuitApp).unwrap();
    assert!(app.update_core(&[Window::MAIN], &waker, false).quit);
}

#[test]
fn show_from_the_tray_reopens_main_without_quitting() {
    let mut app = bench(None);
    let waker = Waker::new(|| {});
    app.cmd_tx.send(Cmd::Hide).unwrap();
    let hidden = app.update_core(&[Window::MAIN], &waker, false);
    assert_eq!(hidden.close, vec![Window::MAIN]);
    assert!(!hidden.quit, "hiding keeps the app running");
    // The window list handed to `update` still lacks the main window when Show arrives.
    app.cmd_tx.send(Cmd::Show).unwrap();
    let shown = app.update_core(&[], &waker, false);
    assert!(shown.open.iter().any(|(window, _)| *window == Window::MAIN));
    assert!(!shown.quit, "Show must not quit the app");
}

#[test]
fn hide_from_dock_toggles_and_tray_only_starts_hidden() {
    let mut app = bench(None);
    let waker = Waker::new(|| {});
    assert!(!app.dock_hidden);
    app.cmd_tx.send(Cmd::ToggleDock).unwrap();
    app.update_core(&[Window::MAIN], &waker, false);
    assert!(app.dock_hidden);
    app.cmd_tx.send(Cmd::ToggleDock).unwrap();
    app.update_core(&[Window::MAIN], &waker, false);
    assert!(!app.dock_hidden);

    let config = Config {
        tray: false,
        tray_only: true,
        ..Config::default()
    };
    let mut app = Bench::new(config, default_keymap());
    app.update_core(&[Window::MAIN], &waker, false);
    assert!(app.dock_hidden);
}

#[test]
fn about_content_names_the_pinned_framework_and_the_fonts() {
    use crate::about;
    for (name, license) in about::FONT_LICENSES {
        assert!(license.contains("SIL OPEN FONT LICENSE"));
        assert!(
            about::CREDITS
                .iter()
                .any(|(credit, _)| credit.starts_with(name))
        );
    }
    assert_eq!(about::CREDITS[0].0, about::framework_label());
    assert!(
        include_str!("../Cargo.toml").contains(&format!(
            "cpui = {{ version = \"={}\"",
            about::FRAMEWORK_VERSION
        )),
        "update about::FRAMEWORK_VERSION to the pinned cpui version"
    );
    let text = about::version_text();
    assert!(text.contains(about::version()) && text.contains(about::FRAMEWORK_VERSION));
    assert!(about::icon().is_some(), "the 256 px app icon decodes");
}

#[test]
fn about_window_copies_version_info() {
    use crate::app::about_window;
    let mut harness = Harness::new(bench(None));
    harness
        .ctx
        .set_windows(about_window(), &[Window::MAIN, about_window()]);
    harness.frame();
    assert!(harness.has_label("Battle CPUI"));
    let copied = harness.click(Role::Button, "Copy Version Info");
    assert_eq!(copied.clipboard, Some(crate::about::version_text()));
}

#[test]
fn about_command_opens_one_window_and_the_standard_panel_is_separate() {
    use crate::app::about_window;
    let mut app = bench(None);
    let waker = Waker::new(|| {});
    app.cmd_tx.send(Cmd::About).unwrap();
    let outcome = app.update_core(&[Window::MAIN], &waker, false);
    assert_eq!(outcome.open.len(), 1);
    assert_eq!(outcome.open[0].0, about_window());
    assert_eq!(Cmd::from_id("about"), Some(Cmd::About));
    assert_ne!(Cmd::About, Cmd::AboutPanel);
}

#[test]
fn commands_open_at_most_five_children_and_track_recent_actions() {
    let mut app = bench(None);
    let waker = Waker::new(|| {});
    let mut windows = vec![Window::MAIN];
    for expected in 1..=5 {
        app.cmd_tx.send(Cmd::OpenChild).unwrap();
        let outcome = app.update_core(&windows, &waker, false);
        assert_eq!(outcome.open.len(), 1, "child {expected}");
        // The Dock badge counts the child this pass opens.
        assert_eq!(crate::app::children_after(&windows, &outcome), expected);
        windows.push(outcome.open[0].0);
    }
    let mut closing = crate::app::Outcome::default();
    closing.close.push(child_window(2));
    assert_eq!(crate::app::children_after(&windows, &closing), 4);
    app.cmd_tx.send(Cmd::OpenChild).unwrap();
    assert!(app.update_core(&windows, &waker, false).open.is_empty());
    assert_eq!(app.recent.len(), 1);
}

#[test]
fn keymap_overrides_apply_and_report_problems() {
    let (keymap, problems) =
        crate::cmd::keymap_from_json(r#"{"find": "mod-g", "nonsense": "mod-x"}"#).unwrap();
    assert_eq!(
        crate::cmd::accelerator(&keymap, crate::cmd::Command::Find).as_deref(),
        Some("CmdOrCtrl+G")
    );
    assert_eq!(problems.len(), 1);
}

// ---- UI (headless) -----------------------------------------------------------------------

#[test]
fn clicking_open_child_requests_a_child_window() {
    let mut harness = Harness::new(bench(None));
    let output = harness.click(Role::Button, "Open Window");
    let (window, options) = output.open_windows.first().expect("a window was requested");
    assert_eq!(*window, child_window(1));
    assert_eq!(options.size, (400.0, 300.0));
    assert!(!options.decorations, "children are frameless");
}

#[test]
fn typing_in_the_search_box_filters_the_list() {
    let db = TempDb::new("typing");
    let mut harness = Harness::new(bench(Some(&db)));
    harness.click(Role::TextInput, "");
    harness.ctx.input.text.push_str("alpha-00");
    harness.frame();
    assert_eq!(harness.app.search, "alpha-00");
    harness.wait_for("the search", wait_done);
    let expected = db.count_like("alpha-00");
    assert!(expected > 0);
    assert_eq!(harness.app.source.len(), expected);
    assert!(
        harness.has_label("alpha-000010  books      1.50  2024-01-01 00:00:00")
            || harness
                .ctx
                .accessibility()
                .nodes
                .iter()
                .any(|(_, n)| text_of(n).starts_with("alpha-0000"))
    );
}

#[test]
fn scrolling_to_the_end_renders_row_9999() {
    let mut harness = Harness::new(bench(None));
    assert!(harness.has_label("placeholder item 1"));
    assert!(!harness.has_label("placeholder item 10000"));
    for _ in 0..8 {
        harness.ctx.input.pointer = Some((500.0, 400.0));
        harness.ctx.input.scroll = 60_000.0;
        harness.frame();
    }
    harness.frame();
    assert!(
        harness.has_label("placeholder item 10000"),
        "the last row is built"
    );
    assert!(
        !harness.has_label("placeholder item 1"),
        "the first row is not"
    );
}

#[test]
fn keyboard_navigation_moves_the_selection_and_scrolls() {
    let mut harness = Harness::new(bench(None));
    harness
        .ctx
        .input
        .shortcuts
        .push(cpui::Shortcut::parse("end").unwrap());
    harness.frame();
    harness.frame();
    assert_eq!(harness.app.selected, Some(9_999));
    assert!(harness.has_label("placeholder item 10000"));
    harness
        .ctx
        .input
        .shortcuts
        .push(cpui::Shortcut::parse("up").unwrap());
    harness.frame();
    assert_eq!(harness.app.selected, Some(9_998));
}

// ---- data grid -----------------------------------------------------------------------------

#[test]
fn grid_shows_the_five_columns_with_formatted_cells() {
    let db = TempDb::new("grid-cells");
    let mut harness = Harness::new(bench(Some(&db)));
    harness.app.start_query(None);
    harness.wait_for("the load", wait_done);
    for header in ["ID", "Name", "Category", "Price", "Created"] {
        assert!(harness.has_label(header), "header {header}");
    }
    // Row 1 is `bravo-000001`, 80.19 in the real seed; the fixture writes 1.50 and Jan 1.
    assert!(harness.has_label("bravo-000001"));
    assert!(harness.has_label("1.50"));
    assert!(harness.has_label("Jan 1, 2024, 00:00"));
}

#[test]
fn clicking_a_header_sorts_off_the_ui_thread_and_again_reverses() {
    let db = TempDb::new("grid-sort");
    let mut harness = Harness::new(bench(Some(&db)));
    harness.app.start_query(None);
    harness.wait_for("the load", wait_done);
    // Ascending by name: the fixture's names are `<word>-<id>`, so `alpha-000005` comes first.
    harness.click(Role::ColumnHeader, "Name");
    harness.wait_for("the sort", |app| app.order.is_some());
    assert_eq!(harness.app.sort.map(|s| s.column), Some(1));
    let first = harness.app.row_at(0).unwrap();
    assert!(first.name().starts_with("alpha-"), "{}", first.name());
    let last_ascending = harness.app.row_at(FIXTURE_ROWS as usize - 1).unwrap();
    // A second click sorts descending: the old last row comes first.
    harness.app.order = None;
    harness.click(Role::ColumnHeader, "Name");
    harness.wait_for("the second sort", |app| app.order.is_some());
    assert_eq!(harness.app.row_at(0).unwrap().id, last_ascending.id);
    // A third click clears the sort and the loaded order returns.
    harness.click(Role::ColumnHeader, "Name");
    harness.frame();
    assert!(harness.app.sort.is_none() && harness.app.order.is_none());
    assert_eq!(harness.app.row_at(0).unwrap().id, 1);
}

#[test]
fn dragging_state_in_column_widths_resizes_a_column() {
    let db = TempDb::new("grid-resize");
    let mut harness = Harness::new(bench(Some(&db)));
    harness.app.start_query(None);
    harness.wait_for("the load", wait_done);
    let width_of = |harness: &Harness| {
        let bounds = harness.node(Role::ColumnHeader, "Name").bounds().unwrap();
        bounds.x1 - bounds.x0
    };
    let before = width_of(&harness);
    harness.app.col_widths[crate::grid::NAME_COLUMN] = 400.0;
    harness.frame();
    harness.frame();
    assert!(width_of(&harness) > before + 100.0, "the Name column grew");
}

// ---- design spec ---------------------------------------------------------------------------

#[test]
fn counts_and_durations_follow_the_design_formats() {
    use crate::app::{format_duration, thousands};
    assert_eq!(thousands(0), "0");
    assert_eq!(thousands(999), "999");
    assert_eq!(thousands(10_000), "10,000");
    assert_eq!(thousands(100_000), "100,000");
    assert_eq!(thousands(1_234_567), "1,234,567");
    assert_eq!(format_duration(59.4), "59 ms");
    assert_eq!(format_duration(999.0), "999 ms");
    assert_eq!(format_duration(1400.0), "1.4 s");
}

#[test]
fn a_database_that_does_not_open_ends_the_loading_state() {
    let config = Config {
        tray: false,
        db: Some("/nonexistent/battle.db".into()),
        ..Config::default()
    };
    let mut harness = Harness::new(Bench::new(config, default_keymap()));
    harness.frame();
    harness.app.start_query_limit(None, Some(10));
    harness.wait_for("the error", |app| {
        app.db_status.starts_with("database error")
    });
    harness.frame();
    assert!(harness.has_label("No data loaded"));
    assert!(harness.has_label("0 rows \u{b7} Could not open the database."));
}

#[test]
fn the_empty_state_and_no_match_message_use_the_design_text() {
    // No database and no placeholder rows: nothing loaded.
    let config = Config {
        tray: false,
        ..Config::default()
    };
    let mut harness = Harness::new(Bench::new(config, default_keymap()));
    harness.frame();
    assert!(harness.has_label("No data loaded"));
    assert!(harness.has_label("Load items from the database or fetch them from the server."));
    assert!(harness.has_label("0 rows"));
    // A search with no match, against a database.
    let db = TempDb::new("empty-state");
    let mut harness = Harness::new(bench(Some(&db)));
    harness.app.search = "zzz-nothing".into();
    harness.app.on_search_changed();
    harness.wait_for("the query", wait_done);
    assert!(harness.has_label("No items match \u{201c}zzz-nothing\u{201d}."));
}

#[test]
fn the_status_bar_reports_rows_source_and_time() {
    let db = TempDb::new("status");
    let mut harness = Harness::new(bench(Some(&db)));
    harness.app.start_query(None);
    harness.wait_for("the load", wait_done);
    let text = harness
        .ctx
        .accessibility()
        .nodes
        .iter()
        .map(|(_, node)| text_of(node))
        .find(|text| text.contains("rows \u{b7} Loaded from SQLite in"))
        .expect("a status line");
    assert!(text.starts_with("1,000 rows"), "{text}");
}

#[test]
fn ui_tests_run_without_a_window() {
    // `Offscreen::new` is a CPU image: no winit window, no event loop, no display connection.
    let harness = Harness::new(bench(None));
    assert_eq!(harness.target.snapshot().width, 1024);
}

// ---- routing -----------------------------------------------------------------------------

use crate::router::Route;

fn press(harness: &mut Harness, shortcut: &str) {
    harness
        .ctx
        .input
        .shortcuts
        .push(cpui::Shortcut::parse(shortcut).unwrap());
    harness.frame();
}

#[test]
fn sidebar_clicks_navigate_and_the_shortcuts_walk_the_history() {
    let mut harness = Harness::new(bench(None));
    assert_eq!(harness.app.router.current(), Route::Home);
    harness.click(Role::Link, "Data");
    assert_eq!(harness.app.router.current(), Route::Data);
    assert!(harness.has_label("Fetch 100 Requests"));
    harness.click(Role::Link, "About");
    assert_eq!(harness.app.router.current(), Route::About);
    press(&mut harness, "mod-[");
    assert_eq!(harness.app.router.current(), Route::Data);
    press(&mut harness, "mod-]");
    assert_eq!(harness.app.router.current(), Route::About);
    press(&mut harness, "mod-[");
    press(&mut harness, "mod-[");
    assert_eq!(harness.app.router.current(), Route::Home);
    assert!(!harness.app.router.can_go_back());
}

#[test]
fn a_horizontal_swipe_goes_back_once_per_swipe() {
    let mut harness = Harness::new(bench(None));
    harness.app.navigate(Route::Data);
    harness.app.navigate(Route::About);
    harness.frame();
    // Fingers moving right arrive as negative horizontal scroll.
    for _ in 0..6 {
        harness.ctx.input.pointer = Some((600.0, 400.0));
        harness.ctx.input.scroll_x = -50.0;
        harness.frame();
    }
    assert_eq!(
        harness.app.router.current(),
        Route::Data,
        "300 px of one swipe is one step, not two"
    );
}

#[test]
fn home_keeps_search_text_and_scroll_and_settings_is_rebuilt() {
    let mut harness = Harness::new(bench(None));
    harness.app.search = "keep me".into();
    harness.app.selected = Some(5_000);
    for _ in 0..3 {
        harness.frame();
    }
    assert!(harness.has_label("placeholder item 5001"));
    assert!(
        !harness.has_label("placeholder item 1"),
        "the grid scrolled"
    );
    harness.click(Role::Link, "Settings");
    harness.frame();
    assert_eq!(harness.app.router.current(), Route::Settings);
    // The lowest text input is the note; the search box sits in the title bar.
    let note = harness
        .ctx
        .accessibility()
        .nodes
        .into_iter()
        .filter(|(_, node)| node.role() == Role::TextInput)
        .filter_map(|(_, node)| node.bounds())
        .max_by(|a, b| a.y0.total_cmp(&b.y0))
        .expect("the note input");
    harness.click_at((
        ((note.x0 + note.x1) / 2.0) as f32,
        ((note.y0 + note.y1) / 2.0) as f32,
    ));
    harness.ctx.input.text.push_str("scratch");
    harness.frame();
    assert_eq!(harness.app.settings.as_ref().unwrap().note, "scratch");
    harness.click(Role::Link, "Home");
    for _ in 0..8 {
        harness.frame();
    }
    assert_eq!(harness.app.search, "keep me");
    assert_eq!(harness.app.selected, Some(5_000));
    assert!(
        harness.has_label("placeholder item 5001") && !harness.has_label("placeholder item 1"),
        "back on Home, the grid shows the rows it showed before"
    );
    assert!(harness.app.settings.is_none(), "Settings state is dropped");
    harness.click(Role::Link, "Settings");
    harness.frame();
    assert_eq!(harness.app.settings.as_ref().unwrap().note, "");
}

#[test]
fn the_detail_route_shows_the_row_or_an_empty_state() {
    let mut harness = Harness::new(bench(None));
    harness.app.navigate(Route::Item(7));
    harness.frame();
    assert!(harness.has_label("Item 7"));
    assert!(harness.has_label("placeholder item 7"));
    harness.click(Role::Button, "Copy as JSON");
    harness.click(Role::Button, "Back");
    assert_eq!(harness.app.router.current(), Route::Home);
    harness.app.navigate(Route::Item(20_000));
    harness.frame();
    assert!(harness.has_label("Item 20000 is not loaded"));
}

// ---- themes ------------------------------------------------------------------------------

#[test]
fn theme_commands_switch_the_choice_and_the_menu_checkmark() {
    use crate::theme::ThemeChoice;
    let mut harness = Harness::new(bench(None));
    assert_eq!(harness.app.menu_theme(), Some(ThemeChoice::System));
    for choice in ThemeChoice::ALL {
        harness.app.cmd_tx.send(Cmd::Theme(choice)).unwrap();
        harness.update();
        harness.frame();
        assert_eq!(harness.app.theme_choice, choice);
        assert_eq!(harness.app.menu_theme(), Some(choice));
        assert_eq!(Cmd::from_id(choice.id()), Some(Cmd::Theme(choice)));
    }
    // Toggle Dark Mode (and Cmd+K Cmd+T) picks Light or Dark by what is shown.
    harness.app.cmd_tx.send(Cmd::ToggleDark).unwrap();
    harness.update();
    harness.frame();
    assert!(matches!(
        harness.app.theme_choice,
        ThemeChoice::Light | ThemeChoice::Dark
    ));
}

#[test]
fn a_theme_file_is_loaded_and_reloaded_when_it_changes() {
    use crate::theme::{DARK, LIGHT};
    let dir = std::env::temp_dir().join(format!("cpui-bench-theme-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("theme.json");
    std::fs::write(&path, LIGHT).unwrap();
    let mut harness = Harness::new(bench(None));
    harness.app.use_theme_file(&path);
    assert_eq!(
        harness.app.menu_theme(),
        None,
        "a file theme checks no item"
    );
    // Motion off in the harness theme only until set_themes runs: step until the fade is over.
    let settle = |harness: &mut Harness| {
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(10));
            harness.update();
            harness.frame();
        }
    };
    settle(&mut harness);
    assert!(!harness.app.is_dark);
    std::fs::write(&path, DARK).unwrap();
    let started = Instant::now();
    while !harness.app.is_dark {
        assert!(started.elapsed() < Duration::from_secs(5), "no reload");
        settle(&mut harness);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- editor ------------------------------------------------------------------------------

/// A bench whose editor reads small fixtures from a temporary directory.
fn editor_bench(name: &str) -> (Harness, PathBuf) {
    let dir = std::env::temp_dir().join(format!("cpui-bench-editor-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let plain: String = (1..=200).map(|i| format!("plain line {i}\n")).collect();
    std::fs::write(dir.join("plain.txt"), plain).unwrap();
    let code: String = (1..=300)
        .map(|i| format!("fn f{i}() {{ let x = {i}; }} // c\n"))
        .collect();
    std::fs::write(dir.join("sample.rs"), code).unwrap();
    let config = Config {
        tray: false,
        placeholder: true,
        editor_dir: Some(dir.clone()),
        ..Config::default()
    };
    let mut harness = Harness::new(Bench::new(config, default_keymap()));
    harness.app.navigate(Route::Editor);
    harness.frame();
    harness.wait_for("the editor files", |app| {
        app.ed.load == crate::editor_ui::Load::Ready
    });
    (harness, dir)
}

#[test]
fn the_code_editor_takes_typing_selection_and_undo() {
    let (mut harness, dir) = editor_bench("code");
    harness.click(Role::Tab, "Code");
    harness.frame();
    harness.click(Role::MultilineTextInput, "Code editor");
    harness.frame();
    let code = |h: &Harness| h.app.ed.code.as_ref().unwrap().text();
    let original = code(&harness);
    // The click put the caret somewhere on a line; typing goes there.
    let at = harness.app.ed.code.as_ref().unwrap().caret;
    harness.ctx.input.text.push_str("xyz");
    harness.frame();
    harness.frame();
    let after = harness.app.ed.code.as_ref().unwrap();
    assert!(after.line(at.line).contains("xyz"), "typed at the caret");
    assert_eq!(after.caret.col, at.col + 3);
    harness
        .ctx
        .input
        .push_shortcut(cpui::Shortcut::parse("mod-z").unwrap());
    harness.frame();
    harness.frame();
    assert_eq!(code(&harness), original, "one undo removes the typed run");
    // Select all, then delete.
    harness.ctx.input.push_key(cpui::Key::SelectAll);
    harness.frame();
    harness.ctx.input.push_key(cpui::Key::Backspace);
    harness.frame();
    assert_eq!(code(&harness), "");
    harness
        .ctx
        .input
        .push_shortcut(cpui::Shortcut::parse("mod-z").unwrap());
    harness.frame();
    assert_eq!(code(&harness), original, "undo restores the 300 lines");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_code_editor_scrolls_and_draws_only_the_visible_lines() {
    let (mut harness, dir) = editor_bench("scroll");
    harness.click(Role::Tab, "Code");
    harness.frame();
    harness.frame();
    assert_eq!(harness.app.ed.scroll, 0.0);
    harness.ctx.input.pointer = Some((500.0, 400.0));
    harness.ctx.input.scroll = 400.0;
    harness.frame();
    assert_eq!(harness.app.ed.scroll, 400.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_plain_tab_is_cpuis_textarea() {
    let (mut harness, dir) = editor_bench("plain");
    assert_eq!(harness.app.ed.plain.lines().count(), 200);
    harness.click(Role::MultilineTextInput, "Plain text");
    harness.ctx.input.text.push_str("hi");
    harness.frame();
    assert!(harness.app.ed.plain.contains("hi"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_missing_fixture_directory_shows_an_error_not_a_crash() {
    let config = Config {
        tray: false,
        placeholder: true,
        editor_dir: Some(std::env::temp_dir().join("cpui-bench-no-such-editor-dir")),
        ..Config::default()
    };
    let mut harness = Harness::new(Bench::new(config, default_keymap()));
    harness.app.navigate(Route::Editor);
    harness.frame();
    harness.wait_for("the failure", |app| {
        matches!(app.ed.load, crate::editor_ui::Load::Failed(_))
    });
    assert!(harness.has_label("Could not open the documents"));
}

// ---- what the framework cannot test ------------------------------------------------------

#[test]
#[ignore = "AppControl has no public constructor, so App::update cannot be driven with a real \
            window list from outside cpui; the decision is tested through should_quit instead"]
fn app_update_closes_children_when_main_closes() {}

#[test]
#[ignore = "tray and native menu events need a running NSApplication and a user click; \
            cpui offers no way to synthesise them"]
fn tray_and_menu_clicks_reach_the_app() {}

#[test]
#[ignore = "Edit menu items send responder-chain selectors to the first responder; a headless \
            host has no NSView or responder chain. Checked by hand through System Events (KI-012)"]
fn edit_menu_actions_reach_the_search_box() {}

// ---- fonts -------------------------------------------------------------------------------

/// Draws one line of text and returns how much ink it put on a white 600x60 canvas.
fn ink(fonts: &cpui::FontSet, kind: cpui::FontKind, weight: cpui::FontWeight, text: &str) -> u64 {
    struct Line(cpui::FontKind, cpui::FontWeight, String);
    impl cpui::App for Line {
        fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
            ui.text(&self.2)
                .font(self.0)
                .font_weight(self.1)
                .text_size(24);
        }
    }
    let mut target = Offscreen::with_fonts(600.0, 60.0, 1.0, fonts).expect("fonts open");
    let mut ctx = Context::new(Theme::light());
    let mut line = Line(kind, weight, text.to_string());
    ctx.frame(&mut target, &mut line);
    target
        .snapshot()
        .pixels
        .iter()
        .map(|pixel| 255 - u64::from(pixel & 0xff))
        .sum()
}

#[test]
fn embedded_fonts_load_and_weights_differ() {
    use crate::fonts::{HELVETICA_NEUE, MENLO, font_set};
    use cpui::{FontKind, FontWeight};
    let embedded = font_set(true);
    let system = font_set(false);
    let text = "Hamburgefonstiv 0123";
    let weights = [FontWeight::NORMAL, FontWeight::MEDIUM, FontWeight::BOLD];
    for (name, fonts, kind) in [
        ("Allo (embedded CFF otf)", &embedded, FontKind::Ui),
        ("Obel Mono (embedded ttf)", &embedded, FontKind::Mono),
        ("Helvetica Neue (system)", &embedded, HELVETICA_NEUE),
        ("Menlo (system)", &embedded, MENLO),
        (
            "platform UI font (--no-embedded-fonts)",
            &system,
            FontKind::Ui,
        ),
    ] {
        let inks: Vec<u64> = weights.iter().map(|w| ink(fonts, kind, *w, text)).collect();
        eprintln!("font weights {name}: ink regular/medium/bold = {inks:?}");
        assert!(inks[0] > 0, "{name} draws something");
        assert!(inks[0] < inks[2], "{name}: bold is heavier than regular");
    }
    // Embedded Allo is not the platform default font.
    assert_ne!(
        ink(&embedded, FontKind::Ui, FontWeight::NORMAL, text),
        ink(&system, FontKind::Ui, FontWeight::NORMAL, text)
    );
}

/// KI-002: every scenario's JSON carries the common fields of docs/scenario-schema.md.
#[test]
fn scenario_json_has_all_common_fields() {
    use crate::metrics::FrameRecorder;
    use crate::scenario::{Common, build_report};
    use serde_json::{Map, json};

    let mut recorder = FrameRecorder::default();
    recorder.start();
    let at = Instant::now();
    for frame in 0..4u64 {
        recorder.tick(at + Duration::from_millis(frame * 17));
    }
    recorder.stop();
    let mut extra = Map::new();
    extra.insert("rows".into(), json!(10_000));
    extra.insert("rows_per_s".into(), json!(2_000.0));
    let report = build_report(
        Common {
            scenario: "scroll",
            first_frame_ms: Some(120.456),
            start_basis: "process_start",
            rss_bytes: Some(1 << 27),
            window_ms: 10_000.4,
            cpu_percent: 22.0,
            frames: recorder.stats(1000.0 / 60.0),
            notes: Vec::new(),
        },
        extra,
    );
    for field in [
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
        "rows",
        "rows_per_s",
    ] {
        assert!(report.get(field).is_some(), "missing field {field}");
    }
    assert_eq!(report["key"], "cpui");
    assert_eq!(report["schema"], 1);
    assert_eq!(report["frames"], 4);
    assert_eq!(report["first_frame_ms"], 120.46);
    assert!(report["notes"].is_null());
    assert!(report["frame_ms_p50"].is_number());
}

/// A window with fewer than two frames reports null intervals and says why in `notes`.
#[test]
fn scenario_json_explains_null_frame_fields() {
    use crate::metrics::FrameRecorder;
    use crate::scenario::{Common, build_report};
    use serde_json::Map;

    let mut recorder = FrameRecorder::default();
    recorder.start();
    let report = build_report(
        Common {
            scenario: "idle",
            first_frame_ms: None,
            start_basis: "main_entry",
            rss_bytes: None,
            window_ms: 10_000.0,
            cpu_percent: 0.5,
            frames: recorder.stats(1000.0 / 60.0),
            notes: Vec::new(),
        },
        Map::new(),
    );
    assert!(report["frame_ms_p50"].is_null());
    assert_eq!(report["frames"], 0);
    assert!(report["notes"].as_str().is_some_and(|n| !n.is_empty()));
}

// ---- accessibility, IME and i18n -----------------------------------------------------------

/// Roles a user can focus or act on: each must have a name for a screen reader.
fn acts(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::Link
            | Role::TextInput
            | Role::MultilineTextInput
            | Role::ColumnHeader
            | Role::Splitter
            | Role::Switch
            | Role::CheckBox
    )
}

fn unnamed(harness: &Harness) -> Vec<String> {
    harness
        .ctx
        .accessibility()
        .nodes
        .into_iter()
        .filter(|(_, node)| acts(node.role()))
        // cpui's `resizable` divider (the sidebar's) cannot be named (KI-086); it does report its
        // width as a numeric value, which the test below checks.
        .filter(|(_, node)| !(node.role() == Role::Splitter && node.numeric_value().is_some()))
        .filter(|(_, node)| node.label().unwrap_or_default().trim().is_empty())
        .map(|(_, node)| format!("{:?}", node.role()))
        .collect()
}

#[test]
fn every_control_in_every_window_has_a_role_and_a_name() {
    use crate::app::{about_window, child_window, editor_window, fonts_window, layout_window};
    let mut harness = Harness::new(bench(None));
    // The main window on every route, then each other window.
    for route in [
        Route::Home,
        Route::Data,
        Route::Files,
        Route::Editor,
        Route::Settings,
        Route::About,
        Route::Item(1),
    ] {
        harness.app.navigate(route);
        harness.frame();
        harness.frame();
        assert_eq!(unnamed(&harness), Vec::<String>::new(), "route {route:?}");
    }
    for window in [
        about_window(),
        fonts_window(),
        layout_window(),
        editor_window(),
        child_window(1),
    ] {
        harness.ctx.set_windows(window, &[Window::MAIN, window]);
        harness.frame();
        harness.frame();
        assert_eq!(unnamed(&harness), Vec::<String>::new(), "window {window:?}");
    }
}

#[test]
fn the_grid_exposes_a_table_with_header_cells_and_selectable_rows() {
    let harness = Harness::new(bench(None));
    let nodes: Vec<Node> = harness
        .ctx
        .accessibility()
        .nodes
        .into_iter()
        .map(|(_, node)| node)
        .collect();
    let count = |role| nodes.iter().filter(|node| node.role() == role).count();
    assert_eq!(count(Role::Table), 1);
    assert_eq!(count(Role::ColumnHeader), 5);
    // Only the rows that are built exist in the tree: a 10,000-row table exposes a window of them.
    let rows = count(Role::Row);
    assert!((10..=40).contains(&rows), "{rows} rows in the tree");
    assert_eq!(
        nodes
            .iter()
            .filter(|node| node.role() == Role::Row && node.is_selected() == Some(true))
            .count(),
        1,
        "the selected row is marked"
    );
    // The search box has a name and a placeholder; the sidebar marks its routes as links.
    assert_eq!(
        harness.node(Role::TextInput, "").label(),
        Some("Search items")
    );
    assert_eq!(count(Role::Link), 6);
}

/// The name of the focused node: `Role text`.
fn focused(harness: &Harness) -> String {
    let tree = harness.ctx.accessibility();
    tree.nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .map(|(_, node)| format!("{:?} {}", node.role(), text_of(node)))
        .unwrap_or_else(|| "(none)".into())
}

#[test]
fn tab_walks_the_controls_in_reading_order_and_shift_tab_goes_back() {
    let mut harness = Harness::new(bench(None));
    let mut order: Vec<String> = Vec::new();
    for _ in 0..15 {
        harness.ctx.input.keys.push(cpui::Key::Tab);
        harness.frame();
        order.push(focused(&harness));
    }
    // Sidebar button, search box, the six routes, the sidebar divider, then the toolbar buttons:
    // top to bottom, left to right.
    let expected = [
        "Button Hide Sidebar",
        "TextInput Search items",
        "Link Home",
        "Link Data",
        "Link Files",
        "Link Editor",
        "Link Settings",
        "Link About",
        "Splitter ",
        "Button Load from Database",
        "Button Insert 10,000 Rows",
        "Button Fetch from Server",
        "Button Fetch 100 Requests",
        "Button Open Window",
        "Button Check for Updates…",
    ];
    assert_eq!(order, expected);
    harness.ctx.input.shift = true;
    harness.ctx.input.keys.push(cpui::Key::Tab);
    harness.frame();
    assert_eq!(focused(&harness), expected[13]);
}

#[test]
fn the_search_box_takes_ime_composition_and_right_to_left_text() {
    let mut harness = Harness::new(bench(None));
    harness.click(Role::TextInput, "");
    assert_eq!(
        harness.node(Role::TextInput, "").placeholder(),
        Some("Search items")
    );
    // Composition: the preedit replaces the placeholder but is not part of the text until commit.
    harness.ctx.input.preedit = "\u{306b}\u{307b}\u{3093}\u{3054}".into();
    harness.ctx.input.preedit_cursor = Some((12, 12));
    harness.frame();
    assert_eq!(harness.app.search, "");
    assert_eq!(harness.node(Role::TextInput, "").placeholder(), None);
    // Commit: Japanese text, then Arabic appended to it.
    harness.ctx.input.preedit.clear();
    harness.ctx.input.preedit_cursor = None;
    harness.ctx.input.text = "\u{65e5}\u{672c}\u{8a9e}".into();
    harness.frame();
    assert_eq!(harness.app.search, "\u{65e5}\u{672c}\u{8a9e}");
    harness.ctx.input.text = " \u{645}\u{631}\u{62d}\u{628}\u{627}".into();
    harness.frame();
    assert_eq!(
        harness.node(Role::TextInput, "").value(),
        Some("\u{65e5}\u{672c}\u{8a9e} \u{645}\u{631}\u{62d}\u{628}\u{627}")
    );
}

#[test]
fn the_fonts_window_has_the_mixed_script_line() {
    use crate::app::fonts_window;
    use crate::fonts::MIXED_SCRIPTS;
    let mut harness = Harness::new(bench(None));
    harness
        .ctx
        .set_windows(fonts_window(), &[Window::MAIN, fonts_window()]);
    harness.frame();
    assert!(harness.has_label(MIXED_SCRIPTS));
    // Every script of the spec is in the line: Latin, CJK, Arabic, Devanagari, Thai, emoji ZWJ.
    for (name, range) in [
        ("Latin", 0x41..=0x7a),
        ("CJK", 0x4e00..=0x9fff),
        ("Hiragana-Kanji", 0x3040..=0x9fff),
        ("Arabic", 0x600..=0x6ff),
        ("Devanagari", 0x900..=0x97f),
        ("Thai", 0xe00..=0xe7f),
        ("emoji", 0x1f300..=0x1faff),
        ("ZWJ", 0x200d..=0x200d),
    ] {
        assert!(
            MIXED_SCRIPTS.chars().any(|c| range.contains(&(c as u32))),
            "{name}"
        );
    }
}

// ---- images --------------------------------------------------------------------------------

/// `count` tiny PNGs named like the fixtures (`thumb_0000.png`, ...) in a fresh temporary folder.
fn thumbnail_dir(name: &str, count: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cpui-bench-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for index in 0..count {
        let file = std::fs::File::create(dir.join(format!("thumb_{index:04}.png"))).unwrap();
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 8, 8);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let pixels = [(index % 251) as u8, (index / 4 % 251) as u8, 90].repeat(64);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
    dir
}

#[test]
fn thumbnails_are_listed_in_order_and_decoded_by_cpui() {
    use crate::images::{decode_file, list_thumbnails};
    let dir = thumbnail_dir("list", 12);
    std::fs::write(dir.join("notes.txt"), "not an image").unwrap();
    let files = list_thumbnails(&dir);
    assert_eq!(files.len(), 12);
    assert!(files[0].ends_with("thumb_0000.png") && files[11].ends_with("thumb_0011.png"));
    assert_eq!(decode_file(&files[3]).unwrap().size(), (8, 8));
    std::fs::write(dir.join("thumb_9999.png"), "broken").unwrap();
    assert!(decode_file(&dir.join("thumb_9999.png")).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_images_window_decodes_in_the_background_and_scrolls_to_a_row() {
    use crate::app::images_window;
    use crate::images::State;
    let dir = thumbnail_dir("window", 400);
    let mut app = bench(None);
    app.images = crate::images::ImagesState::new(Some(dir.clone()));
    let mut harness = Harness::new(app);
    harness
        .ctx
        .set_windows(images_window(), &[Window::MAIN, images_window()]);
    harness.frame();
    harness.wait_for("the thumbnails", |app| app.images.state == State::Done);
    assert_eq!(harness.app.images.loaded, 400);
    assert!(harness.app.images.decode_ms().is_some());
    let status = harness
        .ctx
        .accessibility()
        .nodes
        .into_iter()
        .map(|(_, node)| text_of(&node))
        .find(|text| text.starts_with("400 thumbnails \u{b7} Decoded in "));
    assert!(status.is_some(), "the status line reports the decode time");
    // The first row is built; the last thumbnail is not, until the grid scrolls to its row.
    let named = |harness: &Harness, name: &str| {
        harness
            .ctx
            .accessibility()
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Image && node.label() == Some(name))
    };
    assert!(named(&harness, "Thumbnail 1"));
    assert!(!named(&harness, "Thumbnail 400"));
    harness.app.images.scroll_to = Some(harness.app.images.row_count() - 1);
    harness.frame();
    harness.frame();
    assert!(named(&harness, "Thumbnail 400"));
    assert!(!named(&harness, "Thumbnail 1"), "the grid is virtual");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_images_window_explains_a_missing_folder() {
    use crate::app::images_window;
    use crate::images::State;
    let mut app = bench(None);
    app.images = crate::images::ImagesState::new(Some(std::env::temp_dir().join("cpui-no-thumbs")));
    let mut harness = Harness::new(app);
    harness
        .ctx
        .set_windows(images_window(), &[Window::MAIN, images_window()]);
    harness.frame();
    harness.wait_for("the empty state", |app| app.images.state == State::Empty);
    assert!(harness.has_label("No thumbnails"));
}

// ---- clipboard, drag and drop ---------------------------------------------------------------

#[test]
fn copy_row_puts_the_selected_row_as_text_on_the_clipboard() {
    let mut harness = Harness::new(bench(None));
    harness.app.selected = Some(2);
    harness
        .ctx
        .input
        .shortcuts
        .push(cpui::Shortcut::command('c'));
    let out = harness.frame();
    let row = harness.app.row_at(2).unwrap();
    assert_eq!(out.clipboard, Some(row.line()));
    assert!(row.line().starts_with("3  placeholder item 3  none  0.30"));
}

#[test]
fn copy_as_json_from_the_row_menu_puts_the_row_object_on_the_clipboard() {
    let mut harness = Harness::new(bench(None));
    let rect = harness.app.table_rect.expect("the grid was drawn");
    // A right click on the third row (header 28 px, rows 28 px), then the menu item.
    harness.ctx.input.pointer = Some((rect.x + 300.0, rect.y + 28.0 + 28.0 * 2.5));
    harness.ctx.input.secondary = true;
    harness.frame();
    harness.ctx.input.secondary = false;
    harness.frame();
    let out = harness.click(Role::MenuItem, "Copy as JSON");
    let json: serde_json::Value = serde_json::from_str(&out.clipboard.expect("copied")).unwrap();
    assert_eq!(json["id"], 3);
    assert_eq!(json["name"], "placeholder item 3");
    assert_eq!(json["category"], "none");
}

fn drop_json(name: &str, content: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cpui-bench-test-{}-drop", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

#[test]
fn dropping_a_json_file_imports_its_rows_off_the_ui_thread() {
    let path = drop_json(
        "rows.json",
        r#"[{"id": 7, "name": "dropped-a", "category": "books", "price": 1.5, "created_at": "2024-02-01 10:00:00"},
            {"id": 8, "name": "dropped-b", "category": "games", "price": 2.25, "created_at": "2024-02-02 11:30:00"}]"#,
    );
    let mut harness = Harness::new(bench(None));
    harness.ctx.input.dropped = vec![path];
    harness.frame();
    harness.wait_for("the import", |app| app.source.len() == 2);
    let row = harness.app.row_at(1).unwrap();
    assert_eq!(
        (row.id, row.name(), row.category()),
        (8, "dropped-b", "games")
    );
    assert!(harness.app.last_op.starts_with("Imported 2 from rows.json"));
    // A single object (what "Copy as JSON" puts on the clipboard) is one row.
    let single = drop_json(
        "one.json",
        r#"{"id": 9, "name": "solo", "category": "books", "price": 3.0, "created_at": "2024-03-01 00:00:00"}"#,
    );
    harness.app.start_import(single);
    harness.wait_for("the second import", |app| app.source.len() == 3);
}

#[test]
fn dropping_the_wrong_kind_of_file_says_why() {
    let mut harness = Harness::new(bench(None));
    harness.ctx.input.dropped = vec![drop_json("notes.txt", "hello")];
    harness.frame();
    assert_eq!(harness.app.router.current(), Route::Files);
    assert!(harness.has_label("Could not open the file"));
    harness.app.navigate(Route::Home);
    harness
        .app
        .start_import(drop_json("bad.json", "{ not json"));
    harness.wait_for("the failure", |app| {
        app.last_op
            .starts_with("Could not read rows from bad.json.")
    });
    assert_eq!(
        harness.app.source.len(),
        crate::data::PLACEHOLDER_ROWS,
        "rows are unchanged"
    );
}

#[test]
fn a_pasted_image_shows_in_the_editor_window_and_clears() {
    use crate::app::editor_window;
    let mut harness = Harness::new(bench(None));
    harness.app.pasted = cpui::Bitmap::from_rgba(40, 20, vec![200u8; 40 * 20 * 4]);
    harness
        .ctx
        .set_windows(editor_window(), &[Window::MAIN, editor_window()]);
    harness.frame();
    harness.frame();
    assert!(harness.has_label("Pasted image"));
    assert!(harness.has_label("40 \u{d7} 20 px \u{b7} not saved"));
    harness.click(Role::Button, "Clear");
    harness.frame();
    assert!(harness.app.pasted.is_none());
}

// ---- dialogs ---------------------------------------------------------------------------------

/// Runs a command, draws, and returns the system dialog the frame asked for.
fn dialog_for(harness: &mut Harness, command: Cmd) -> (cpui::Id, cpui::FileDialog) {
    let waker = harness.waker.clone();
    harness.app.cmd_tx.send(command).unwrap();
    harness.app.update_core(&[Window::MAIN], &waker, false);
    harness
        .frame()
        .file_dialog
        .expect("the frame asks for a dialog")
}

/// What the user choosing `path` in the dialog `id` looks like to the next frame.
fn choose(harness: &mut Harness, id: cpui::Id, path: PathBuf) {
    harness.ctx.input.file_dialog = Some((id, vec![path]));
    harness.frame();
    harness.ctx.input.file_dialog = None;
}

#[test]
fn export_saves_the_rows_as_json_and_import_reads_them_back() {
    let dir = std::env::temp_dir().join(format!("cpui-bench-test-{}-export", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("items.json");
    let mut harness = Harness::new(bench(None));
    let (id, dialog) = dialog_for(&mut harness, Cmd::Export);
    assert_eq!(dialog.kind, cpui::FileDialogKind::SaveFile);
    assert_eq!(dialog.file_name.as_deref(), Some("items.json"));
    assert_eq!(dialog.filters[0].extensions, ["json"]);
    choose(&mut harness, id, file.clone());
    harness.wait_for("the export", |app| app.last_op.starts_with("Exported"));
    assert!(
        harness
            .app
            .last_op
            .starts_with("Exported to items.json in ")
    );
    let written: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        written.as_array().unwrap().len(),
        crate::data::PLACEHOLDER_ROWS
    );
    assert_eq!(written[2]["name"], "placeholder item 3");
    // Import opens a file dialog and replaces the placeholder rows with what it reads.
    let (id, dialog) = dialog_for(&mut harness, Cmd::Import);
    assert_eq!(dialog.kind, cpui::FileDialogKind::OpenFile);
    choose(&mut harness, id, file);
    harness.wait_for("the import", |app| app.last_op.starts_with("Imported"));
    assert!(matches!(harness.app.source, Source::Rows(_)));
    assert_eq!(harness.app.source.len(), crate::data::PLACEHOLDER_ROWS);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_settings_folder_picker_sets_where_export_starts() {
    let mut harness = Harness::new(bench(None));
    harness.app.navigate(Route::Settings);
    harness.frame();
    assert!(harness.has_label("Not chosen"));
    let out = harness.click(Role::Button, "Choose Folder");
    let out = if out.file_dialog.is_some() {
        out
    } else {
        harness.frame()
    };
    let (id, dialog) = out.file_dialog.expect("the folder dialog");
    assert_eq!(dialog.kind, cpui::FileDialogKind::OpenFolder);
    let folder = std::env::temp_dir();
    choose(&mut harness, id, folder.clone());
    assert_eq!(harness.app.export_dir.as_deref(), Some(folder.as_path()));
    let (_, dialog) = dialog_for(&mut harness, Cmd::Export);
    assert_eq!(dialog.directory.as_deref(), Some(folder.as_path()));
}

/// Right-click the third row and pick "Delete Row" from its menu.
fn ask_to_delete(harness: &mut Harness) {
    let rect = harness.app.table_rect.expect("the grid was drawn");
    harness.ctx.input.pointer = Some((rect.x + 300.0, rect.y + 28.0 + 28.0 * 2.5));
    harness.ctx.input.secondary = true;
    harness.frame();
    harness.ctx.input.secondary = false;
    harness.frame();
    harness.click(Role::MenuItem, "Delete Row");
    harness.frame();
    harness.frame();
}

#[test]
fn delete_row_asks_first_and_cancel_keeps_the_row() {
    let mut harness = Harness::new(bench(None));
    ask_to_delete(&mut harness);
    assert!(harness.has_label("Delete \u{201c}placeholder item 3\u{201d}?"));
    assert_eq!(
        harness.app.source.len(),
        crate::data::PLACEHOLDER_ROWS,
        "nothing is deleted yet"
    );
    harness.click(Role::Button, "Cancel");
    harness.frame();
    harness.frame();
    assert_eq!(harness.app.source.len(), crate::data::PLACEHOLDER_ROWS);
    assert!(harness.app.pending_delete.is_none());
    assert!(!harness.has_label("Delete \u{201c}placeholder item 3\u{201d}?"));
}

#[test]
fn delete_row_removes_the_row_after_the_confirmation() {
    let mut harness = Harness::new(bench(None));
    ask_to_delete(&mut harness);
    harness.click(Role::Button, "Delete");
    harness.frame();
    assert_eq!(harness.app.source.len(), crate::data::PLACEHOLDER_ROWS - 1);
    assert!(harness.app.pending_delete.is_none());
    assert_ne!(harness.app.row_at(2).unwrap().name(), "placeholder item 3");
}

// ---- notifications -----------------------------------------------------------------------------

#[test]
fn the_insert_notification_says_how_many_rows_and_how_long() {
    let (title, body) = crate::alerts::insert_text(10_000, 37.4);
    assert_eq!(title, "Insert finished");
    assert_eq!(
        body,
        "10,000 rows were added in 37 ms. Click to show the list."
    );
    assert!(
        crate::alerts::insert_text(10_000, 1400.0)
            .1
            .contains("1.4 s")
    );
}

#[cfg(target_os = "macos")]
#[test]
fn an_unbundled_macos_run_keeps_the_reason_instead_of_a_notification() {
    // The test binary is not an app bundle, so cpui-notify returns `NotBundled`.
    let alerts = crate::alerts::Alerts::new("Battle CPUI", Waker::new(|| {}));
    let (status, can_ask) = alerts.status();
    assert_eq!(status, "Run the bundled app to get notifications.");
    assert!(!can_ask);
    let error = alerts.insert_finished(10_000, 40.0).unwrap_err();
    assert!(error.contains("app bundle"), "{error}");
    assert!(!alerts.clicked());
}

#[test]
fn settings_says_when_notifications_are_not_available() {
    let mut harness = Harness::new(bench(None));
    harness.app.navigate(Route::Settings);
    harness.frame();
    assert!(harness.has_label("Notifications"));
    assert!(harness.has_label("Not available in this run."));
}

// ---- crash handling -----------------------------------------------------------------------------

#[test]
fn a_background_panic_shows_an_error_banner_and_the_window_keeps_working() {
    crate::crash::install_hook();
    let config = Config {
        tray: false,
        placeholder: true,
        watch_panics: true,
        ..Config::default()
    };
    let mut harness = Harness::new(Bench::new(config, default_keymap()));
    crate::crash::panic_in_background("boom on purpose");
    harness.wait_for("the panic report", |app| app.crash.is_some());
    let banner = "A background task failed.";
    assert!(harness.has_label(banner));
    assert!(harness.has_label("battle-worker: boom on purpose"));
    // The UI still works: a click on a sidebar link navigates.
    harness.click(Role::Link, "Data");
    assert_eq!(harness.app.router.current(), Route::Data);
    assert!(harness.has_label(banner), "the banner stays on every route");
    harness.click(Role::Button, "Dismiss");
    harness.frame();
    assert!(harness.app.crash.is_none());
    assert!(!harness.has_label(banner));
}

// ---- collapsible sidebar ---------------------------------------------------------------------

fn sidebar_bench(collapsed: bool) -> Harness {
    let config = Config {
        tray: false,
        placeholder: true,
        sidebar_collapsed: collapsed,
        ..Config::default()
    };
    Harness::new(Bench::new(config, default_keymap()))
}

#[test]
fn the_titlebar_button_and_the_shortcut_hide_and_show_the_sidebar() {
    let mut harness = sidebar_bench(false);
    assert!(harness.app.sidebar_open);
    assert_eq!(harness.app.sidebar_px, 200.0);
    // The divider has no name (KI-086) but reports its width to assistive technology.
    assert_eq!(
        harness.node(Role::Splitter, "").numeric_value(),
        Some(200.0)
    );
    harness.click(Role::Button, "Hide Sidebar");
    harness.frame();
    harness.frame();
    assert!(!harness.app.sidebar_open);
    assert_eq!(harness.app.sidebar_px, 0.0, "collapsed width is 0");
    assert!(
        harness.has_label("Show Sidebar"),
        "the button says what it does next"
    );
    // The shortcut (Ctrl+Cmd+S) is the same command as the button.
    press(&mut harness, "mod-ctrl-s");
    harness.frame();
    assert!(harness.app.sidebar_open);
    assert_eq!(harness.app.sidebar_px, 200.0);
    assert!(harness.has_label("Hide Sidebar"));
    assert_eq!(
        crate::cmd::accelerator(&default_keymap(), crate::cmd::Command::ToggleSidebar).as_deref(),
        Some("CmdOrCtrl+Ctrl+S")
    );
}

#[test]
fn the_sidebar_keeps_the_route_and_its_width_across_toggles_and_routes() {
    let mut harness = sidebar_bench(false);
    harness.click(Role::Link, "Settings");
    harness.frame();
    assert_eq!(harness.app.router.current(), Route::Settings);
    harness.app.sidebar_width = 260.0;
    harness.frame();
    press(&mut harness, "mod-ctrl-s");
    harness.frame();
    assert_eq!(harness.app.sidebar_px, 0.0);
    // A route change while collapsed leaves it collapsed; opening again restores width and route.
    harness.app.navigate(Route::Data);
    harness.frame();
    assert_eq!(harness.app.sidebar_px, 0.0);
    press(&mut harness, "mod-ctrl-s");
    harness.frame();
    assert_eq!(harness.app.sidebar_px, 260.0);
    assert_eq!(harness.app.router.current(), Route::Data);
}

#[test]
fn starting_collapsed_has_no_sidebar_width() {
    let harness = sidebar_bench(true);
    assert!(!harness.app.sidebar_open);
    assert_eq!(harness.app.sidebar_px, 0.0);
    assert!(harness.has_label("Show Sidebar"));
}

#[test]
fn dragging_the_divider_resizes_and_below_120_px_collapses() {
    let mut harness = sidebar_bench(false);
    let bounds = harness
        .node(Role::Splitter, "")
        .bounds()
        .expect("the divider");
    let (x, y) = (
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    // Press on the divider and move it to 300 px: the sidebar is 300 px wide.
    harness.ctx.input.pointer = Some((x, y));
    (harness.ctx.input.pressed, harness.ctx.input.down) = (true, true);
    harness.frame();
    harness.ctx.input.pressed = false;
    harness.ctx.input.pointer = Some((x + 100.0, y));
    harness.frame();
    harness.frame();
    assert!(
        (harness.app.sidebar_width - 300.0).abs() < 8.0,
        "{}",
        harness.app.sidebar_width
    );
    assert!(harness.app.sidebar_open);
    // Move it to 60 px: below the minimum, so the sidebar collapses and remembers the width.
    harness.ctx.input.pointer = Some((60.0, y));
    harness.frame();
    harness.frame();
    (harness.ctx.input.released, harness.ctx.input.down) = (true, false);
    harness.frame();
    harness.frame();
    assert!(!harness.app.sidebar_open);
    harness.ctx.input.released = false;
    press(&mut harness, "mod-ctrl-s");
    harness.frame();
    assert!(harness.app.sidebar_open);
    assert!(
        harness.app.sidebar_width >= 120.0,
        "reopens at the width before the drag"
    );
}

// ---- files ---------------------------------------------------------------------------------

fn files_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cpui-bench-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn files_harness() -> Harness {
    let mut harness = Harness::new(bench(None));
    harness.app.navigate(Route::Files);
    harness.frame();
    harness
}

fn files_ready(harness: &mut Harness) {
    use crate::files::Phase;
    harness.wait_for("the file", |app| app.files.phase != Phase::Loading);
}

#[test]
fn the_files_page_starts_empty_and_shows_a_csv_in_a_table() {
    let dir = files_dir("csv");
    let path = dir.join("people.csv");
    std::fs::write(&path, "name,age\nAda,36\nGrace,45\n").unwrap();
    let mut harness = files_harness();
    assert!(harness.has_label("No file open"));
    harness.app.files.open(path);
    harness.update();
    files_ready(&mut harness);
    assert!(!harness.has_label("No file open"));
    assert!(harness.has_label("Ada") && harness.has_label("Grace"));
    assert!(harness.has_label("name"), "the header row");
    assert!(
        harness
            .app
            .files
            .status()
            .starts_with("2 rows \u{b7} 2 columns")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_header_click_sorts_the_csv_rows_off_the_ui_thread() {
    let dir = files_dir("csv-sort");
    let path = dir.join("n.csv");
    std::fs::write(&path, "k,n\nx,3\ny,1\nz,2\n").unwrap();
    let mut harness = files_harness();
    harness.app.files.open(path);
    harness.update();
    files_ready(&mut harness);
    harness.app.files.csv.sort = Some(cpui::Sort::descending(1));
    harness.app.files.start_sort();
    harness.wait_for("the sort", |app| app.files.csv.order.is_some());
    assert_eq!(harness.app.files.csv.order.as_deref(), Some(&[0, 2, 1][..]));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_files_page_renders_markdown_and_reloads_when_the_file_changes() {
    let dir = files_dir("md");
    let path = dir.join("doc.md");
    std::fs::write(&path, "# First title\n\nSome **bold** text.\n").unwrap();
    let mut harness = files_harness();
    harness.app.files.open(path.clone());
    harness.app.files.set_watch(true);
    harness.update();
    files_ready(&mut harness);
    assert!(harness.has_label("First title"));
    let loads = harness.app.files.loads;
    // Rewritten next to the file and renamed over it, as an editor saves.
    let tmp = dir.join("doc.md.tmp");
    std::fs::write(&tmp, "# Second title\n\nChanged.\n").unwrap();
    std::fs::rename(&tmp, &path).unwrap();
    harness.wait_for("the reload", |app| app.files.loads > loads);
    harness.frame();
    assert!(harness.has_label("Second title"));
    assert!(!harness.has_label("First title"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn markdown_rows_are_virtual() {
    let dir = files_dir("md-long");
    let path = dir.join("long.md");
    let text: String = (0..3_000)
        .map(|n| format!("Paragraph number {n}.\n\n"))
        .collect();
    std::fs::write(&path, text).unwrap();
    let mut harness = files_harness();
    harness.app.files.open(path);
    harness.update();
    files_ready(&mut harness);
    harness.frame();
    assert!(harness.has_label("Paragraph number 0."));
    assert!(!harness.has_label("Paragraph number 2999."));
    let last = harness.app.files.md.row_count() - 1;
    harness.app.files.scroll_to = Some(last);
    harness.frame();
    harness.frame();
    assert!(harness.has_label("Paragraph number 2999."));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_failed_open_offers_try_again_and_cancel_stops_a_load() {
    use crate::files::Phase;
    let mut harness = files_harness();
    harness
        .app
        .files
        .open(std::env::temp_dir().join("cpui-no-such-file.csv"));
    harness.update();
    files_ready(&mut harness);
    assert!(matches!(harness.app.files.phase, Phase::Failed(_)));
    assert!(harness.has_label("Could not open the file"));
    let dir = files_dir("cancel");
    let path = dir.join("big.csv");
    std::fs::write(&path, "n\n1\n2\n").unwrap();
    harness.app.files.open(path);
    harness.app.files.cancel_load();
    assert_eq!(harness.app.files.phase, Phase::Cancelled);
    // Messages of the cancelled load are ignored.
    std::thread::sleep(Duration::from_millis(50));
    harness.update();
    harness.frame();
    assert_eq!(harness.app.files.phase, Phase::Cancelled);
    assert!(harness.has_label("Opening was cancelled"));
    let _ = std::fs::remove_dir_all(dir);
}

// ---- charts --------------------------------------------------------------------------------

/// A database with the three chart tables, small: 4 x 20,000 metrics, 2,000 points, and items
/// spread over the 8 categories.
fn chart_db(name: &str) -> TempDb {
    let db = TempDb::new(name);
    let connection = Connection::open(&db.0).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE metrics (series INTEGER NOT NULL, t INTEGER NOT NULL, value REAL NOT NULL,
               PRIMARY KEY (series, t)) WITHOUT ROWID;
             CREATE TABLE points (id INTEGER PRIMARY KEY, x REAL NOT NULL, y REAL NOT NULL,
               category TEXT NOT NULL);
             BEGIN;
             WITH RECURSIVE n(t) AS (SELECT 0 UNION ALL SELECT t + 1 FROM n WHERE t < 19999)
               INSERT INTO metrics SELECT s.v, n.t, (s.v * 10) + (n.t % 7) FROM n,
               (SELECT 0 AS v UNION SELECT 1 UNION SELECT 2 UNION SELECT 3) AS s;
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
               INSERT INTO points SELECT i, (i % 100) + 0.5, ((i * 7) % 100) + 0.5,
               'cat' || (i % 8) FROM n;
             UPDATE items SET category = 'cat' || (id % 8);
             COMMIT;",
        )
        .unwrap();
    db
}

fn charts_harness(db: &TempDb) -> Harness {
    use crate::app::charts_window;
    let mut harness = Harness::new(bench(Some(db)));
    harness
        .ctx
        .set_windows(charts_window(), &[Window::MAIN, charts_window()]);
    harness.frame();
    harness
}

#[test]
fn the_charts_read_the_seed_tables_off_the_ui_thread() {
    use crate::charts::HISTORY;
    let db = chart_db("charts");
    let mut harness = charts_harness(&db);
    harness.wait_for("the charts data", |app| {
        app.charts.live_ready() && app.charts.scatter.is_some() && !app.charts.bars.is_empty()
    });
    let charts = &harness.app.charts;
    assert_eq!(charts.bars.len(), 8);
    assert_eq!(
        charts.bars.iter().map(|(_, n)| *n as i64).sum::<i64>(),
        FIXTURE_ROWS
    );
    assert_eq!(charts.scatter.as_ref().unwrap().xs.len(), 2_000);
    // Series 2 reads 20 + t % 7 (new rows have pushed the oldest ones out by now).
    assert!(charts.live[2].iter().all(|v| (20.0..27.0).contains(v)));
    assert_eq!(charts.live[0].len(), HISTORY);
    assert!(harness.has_label("Live Metrics") && harness.has_label("Items per Category"));
}

#[test]
fn another_database_reloads_the_trend_column() {
    let (first, second) = (TempDb::new("trend-first"), chart_db("trend-second"));
    let mut harness = Harness::new(bench(Some(&first)));
    harness.frame();
    assert!(harness.app.charts.metrics.is_none());
    harness.app.use_database(second.0.clone());
    harness.wait_for("the metrics of the second file", |app| {
        app.charts.metrics.is_some()
    });
}

#[test]
fn the_live_chart_appends_the_next_rows_at_a_fixed_rate() {
    let db = chart_db("charts-live");
    let mut harness = charts_harness(&db);
    harness.wait_for("the history", |app| app.charts.live_ready());
    let before = harness.app.charts.appended;
    // 60 rows per second: about 12 in 200 ms. The window stays at 10,000 points.
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(200) {
        std::thread::sleep(Duration::from_millis(5));
        harness.update();
        harness.frame();
    }
    let added = harness.app.charts.appended - before;
    // The schedule is absolute (row n is due at n / 60 s after the history), so a stalled machine
    // catches up but never runs ahead of it: the total stays under 60 per second.
    let since = harness
        .app
        .charts
        .history_at
        .unwrap()
        .elapsed()
        .as_secs_f64();
    let limit = (since * 60.0) as usize + 8;
    assert!(added >= 3, "{added} rows in 200 ms");
    assert!(
        harness.app.charts.appended <= limit,
        "{} rows in {since:.2} s",
        harness.app.charts.appended
    );
    assert_eq!(harness.app.charts.live[1].len(), crate::charts::HISTORY);
    // Row t = 10,000 is the first one after the history: series 1 reads 10 + 10000 % 7.
    assert_eq!(
        harness.app.charts.live[1]
            .back()
            .copied()
            .map(|v| v as i64 >= 10),
        Some(true)
    );
}

#[test]
fn hovering_a_point_shows_a_tooltip_and_the_view_zooms_and_pans() {
    let db = chart_db("charts-hover");
    let mut harness = charts_harness(&db);
    harness.wait_for("the charts data", |app| {
        app.charts.scatter.is_some() && app.charts.rects[2].is_some()
    });
    let rect = harness.app.charts.rects[2].unwrap();
    let plot = rect;
    let data = harness.app.charts.scatter.clone().unwrap();
    let at = harness
        .app
        .charts
        .view
        .to_screen(plot, data.xs[41], data.ys[41]);
    harness.app.charts.pointer_override = Some(at);
    harness.frame();
    harness.frame();
    assert!(harness.app.charts.hover.is_some());
    let tooltip = harness
        .ctx
        .accessibility()
        .nodes
        .into_iter()
        .map(|(_, node)| text_of(&node))
        .find(|text| text.starts_with('#') && text.contains("cat"));
    assert!(
        tooltip.is_some(),
        "the tooltip names the point and its category"
    );
    harness.app.charts.pointer_override = None;
    harness.frame();
    harness.frame();
    assert!(harness.app.charts.hover.is_none());
    // The Zoom In button halves the view; Reset brings it back.
    harness.click(Role::Button, "Zoom In");
    assert!((harness.app.charts.view.width() - 50.0).abs() < 1e-3);
    harness.click(Role::Button, "Reset View");
    assert_eq!(harness.app.charts.view, crate::charts::View::FULL);
}

#[test]
fn the_grid_has_a_sparkline_column_from_the_metrics_table() {
    let db = chart_db("charts-spark");
    let mut harness = Harness::new(bench(Some(&db)));
    harness.app.start_query(None);
    harness.wait_for("the rows", wait_done);
    harness.wait_for("the metrics", |app| app.charts.metrics.is_some());
    assert!(harness.has_label("Trend"));
    let metrics = harness.app.charts.metrics.clone().unwrap();
    // Row 1 draws series 1 from t = 1.
    assert_eq!(metrics.spark(1).unwrap().len(), crate::charts::SPARK_POINTS);
    assert_eq!(metrics.spark(1).unwrap()[0], 11.0);
}

// ---- terminal ------------------------------------------------------------------------------

fn terminal_harness(program: &str, args: &[&str]) -> Harness {
    use crate::app::terminal_window;
    let mut app = bench(None);
    app.terminal.command = Some((
        program.to_string(),
        args.iter().map(|a| a.to_string()).collect(),
    ));
    let mut harness = Harness::new(app);
    harness.windows.push(terminal_window());
    harness
        .ctx
        .set_windows(terminal_window(), &[Window::MAIN, terminal_window()]);
    harness.frame();
    harness
}

fn terminal_text(harness: &Harness, row: usize) -> String {
    harness
        .app
        .terminal
        .term
        .as_ref()
        .map_or(String::new(), |t| t.row_text(row))
}

#[test]
fn the_terminal_window_runs_a_command_and_paints_only_the_rows_that_changed() {
    let mut harness = terminal_harness(
        "/bin/sh",
        &[
            "-c",
            "printf 'first\nsecond\n'; sleep 0.4; printf 'third\n'; sleep 3",
        ],
    );
    harness.wait_for("the first output", |app| {
        app.terminal
            .term
            .as_ref()
            .is_some_and(|t| t.row_text(1).starts_with("second"))
    });
    assert!(terminal_text(&harness, 0).starts_with("first"));
    assert!(harness.app.terminal.painted > 0, "the rows were painted");
    // Nothing changes: no row gets a new revision, so none is painted again in a real window
    // (the headless host paints every area each frame; the revision is what cpui compares).
    let before = harness.app.terminal.revisions();
    harness.frame();
    harness.frame();
    assert_eq!(harness.app.terminal.revisions(), before);
    // One new line changes about that row (and the cursor's old and new rows).
    harness.wait_for("the third line", |app| {
        app.terminal
            .term
            .as_ref()
            .is_some_and(|t| t.row_text(2).starts_with("third"))
    });
    let after = harness.app.terminal.revisions();
    let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    assert!(
        (1..=4).contains(&changed),
        "{changed} rows got a new revision"
    );
    assert_eq!(after.len(), before.len());
}

#[test]
fn typed_text_and_special_keys_reach_the_program_as_terminal_bytes() {
    let mut harness = terminal_harness("/bin/cat", &[]);
    harness.wait_for("the terminal", |app| app.terminal.painted > 0);
    // A click on the grid focuses it.
    let area = harness.app.terminal_area().expect("the grid was painted");
    harness.click_at((area.x + 20.0, area.y + 20.0));
    harness.ctx.input.text = "hi".into();
    harness.ctx.input.keys.push(cpui::Key::Enter);
    harness.frame();
    harness.ctx.input.text.clear();
    harness.ctx.input.keys.clear();
    assert_eq!(harness.app.terminal.sent, b"hi\r");
    harness.wait_for("the echo", |app| {
        app.terminal
            .term
            .as_ref()
            .is_some_and(|t| t.row_text(0).starts_with("hi"))
    });
    // Ctrl+C is the byte 3, an arrow is ESC [ A, and Cmd+anything is left to the app.
    harness.app.terminal.sent.clear();
    harness.ctx.input.shortcuts.push(cpui::Shortcut {
        mods: cpui::Mods {
            ctrl: true,
            ..Default::default()
        },
        key: cpui::KeyCode::Char('c'),
    });
    harness.frame();
    harness.ctx.input.shortcuts.clear();
    harness.ctx.input.keys.push(cpui::Key::Up);
    harness.frame();
    harness.ctx.input.keys.clear();
    assert_eq!(harness.app.terminal.sent, b"\x03\x1b[A");
    // cpui reports a paste as text and as Cmd+V in one frame: the text must not be sent too.
    harness.app.terminal.sent.clear();
    harness.ctx.input.text = "pasted".into();
    harness
        .ctx
        .input
        .shortcuts
        .push(cpui::Shortcut::command('v'));
    harness.frame();
    let sent = String::from_utf8_lossy(&harness.app.terminal.sent).into_owned();
    assert!(!sent.contains("pasted"), "{sent}");
}

#[test]
fn dragging_selects_cells_and_copy_puts_them_on_the_clipboard() {
    let mut harness = terminal_harness("/bin/sh", &["-c", "printf 'select this text\n'; sleep 5"]);
    harness.wait_for("the output", |app| {
        app.terminal
            .term
            .as_ref()
            .is_some_and(|t| t.row_text(0).starts_with("select this"))
    });
    let area = harness.app.terminal_area().expect("the grid was painted");
    let cell_w = harness.app.terminal_cell_width();
    let y = area.y + 9.0;
    harness.ctx.input.pointer = Some((area.x + cell_w * 0.2, y));
    (harness.ctx.input.pressed, harness.ctx.input.down) = (true, true);
    harness.frame();
    harness.ctx.input.pressed = false;
    harness.ctx.input.pointer = Some((area.x + cell_w * 6.8, y));
    harness.frame();
    (harness.ctx.input.released, harness.ctx.input.down) = (true, false);
    harness.frame();
    harness.ctx.input.released = false;
    harness.frame();
    assert!(
        harness
            .app
            .terminal
            .term
            .as_ref()
            .unwrap()
            .has_selection_text()
    );
    // Cmd+C copies the selected cells.
    harness.ctx.input.keys.push(cpui::Key::Copy);
    let out = harness.frame();
    harness.ctx.input.keys.clear();
    assert_eq!(out.clipboard.as_deref(), Some("select"));
}

#[test]
fn closing_the_terminal_window_ends_its_shell() {
    let mut harness = terminal_harness("/bin/cat", &[]);
    harness.wait_for("the terminal", |app| app.terminal.term.is_some());
    harness
        .windows
        .retain(|w| *w != crate::app::terminal_window());
    harness.update();
    assert!(harness.app.terminal.term.is_none());
}

// ---- web view ------------------------------------------------------------------------------

#[test]
fn the_web_view_window_has_a_toolbar_and_explains_when_there_is_no_window_to_embed_in() {
    use crate::app::web_window;
    let mut harness = Harness::new(bench(None));
    harness.windows.push(web_window());
    harness
        .ctx
        .set_windows(web_window(), &[Window::MAIN, web_window()]);
    for _ in 0..4 {
        harness.update();
        harness.frame();
    }
    // The toolbar is cpui widgets; the page is a native view that a headless host cannot add.
    assert!(harness.has_label("The web view could not open"));
    for label in ["Back", "Forward", "Reload"] {
        assert!(harness.has_label(label), "{label}");
    }
    // Back needs a page before the current one.
    let back = harness.node(Role::Button, "Back");
    assert!(back.is_disabled());
    assert!(harness.has_label("https://browserleaks.com/webgl"));
}

// ---- single instance and deep links -----------------------------------------------------------

#[test]
fn a_row_link_loads_the_list_and_shows_the_rows_page_and_a_route_link_navigates() {
    use crate::app::Outcome;
    use crate::router::Route;
    let db = TempDb::new("links");
    let mut harness = Harness::new(bench(Some(&db)));
    let mut outcome = Outcome::default();
    harness
        .app
        .apply_links(vec!["open battle-cpui://row/7".into()], true, &mut outcome);
    assert_eq!(harness.app.router.current(), Route::Item(7));
    // The row is not loaded yet: the link started the load, and the page shows it when it is in.
    harness.wait_for("the list", wait_done);
    assert!(harness.has_label("Item 7"));
    assert!(harness.has_label("Name"));
    harness.app.apply_links(
        vec!["open battle-cpui://route/settings".into()],
        true,
        &mut outcome,
    );
    assert_eq!(harness.app.router.current(), Route::Settings);
    // A link that is not one of the two forms, and a bare `focus`, change nothing.
    harness.app.apply_links(
        vec!["open battle-cpui://row/x".into(), "focus".into()],
        true,
        &mut outcome,
    );
    assert_eq!(harness.app.router.current(), Route::Settings);
    assert!(outcome.open.is_empty(), "the main window was open already");
    // With the main window closed, a link asks to open it.
    harness
        .app
        .apply_links(vec!["focus".into()], false, &mut outcome);
    assert_eq!(outcome.open.len(), 1);
}

// ---- Dock and launch at login ------------------------------------------------------------------

#[test]
fn the_launch_at_login_switch_writes_and_removes_the_agent_file() {
    use crate::router::Route;
    let dir = std::env::temp_dir().join(format!("cpui-bench-test-{}-login", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = bench(None);
    app.login_dir = dir.clone();
    let mut harness = Harness::new(app);
    harness.app.navigate(Route::Settings);
    harness.frame();
    harness.frame();
    assert!(harness.has_label("Startup"));
    assert!(!crate::login::enabled(&dir));
    harness.click(Role::Switch, "Launch at login");
    assert!(crate::login::enabled(&dir), "the agent file exists");
    // The page is rebuilt on each visit and reads the folder again.
    harness.app.navigate(Route::Home);
    harness.frame();
    harness.app.navigate(Route::Settings);
    harness.frame();
    harness.frame();
    harness.click(Role::Switch, "Launch at login");
    assert!(!crate::login::enabled(&dir), "turned off again");
    let _ = std::fs::remove_dir_all(dir);
}

// ---- secure storage ------------------------------------------------------------------------

#[test]
fn settings_saves_a_token_in_the_keychain_and_reads_it_back() {
    use crate::router::Route;
    let service = format!("dev.battle.cpui.test-ui.{}", std::process::id());
    let mut app = bench(None);
    app.token = crate::keychain::TokenState::new(&service);
    let mut harness = Harness::new(app);
    harness.app.navigate(Route::Settings);
    harness.frame();
    harness.frame();
    assert!(harness.has_label("API token"));
    harness.click(Role::Button, "Save Token");
    harness.wait_for("the save", |app| !app.token.busy);
    assert_eq!(harness.app.token.status, "Saved to the Keychain.");
    harness.frame();
    harness.click(Role::Button, "Read Back");
    harness.wait_for("the read", |app| !app.token.busy);
    assert!(harness.app.token.status.contains("matches what was saved"));
    harness.frame();
    harness.click(Role::Button, "Remove");
    harness.wait_for("the removal", |app| !app.token.busy);
    assert_eq!(harness.app.token.status, "Removed from the Keychain.");
}

// ---- motion ----------------------------------------------------------------------------------

#[test]
fn the_theme_tokens_set_cpuis_widget_motion_and_reduce_motion_turns_it_off() {
    let mut harness = Harness::new(bench(None));
    harness.frame();
    assert!(
        (harness.app.widget_motion - 0.12).abs() < 1e-6,
        "fast_ms is 120"
    );
    assert_eq!(harness.app.motion.normal, 0.2);
    let config = Config {
        tray: false,
        placeholder: true,
        reduce_motion: true,
        ..Config::default()
    };
    let mut harness = Harness::new(Bench::new(config, default_keymap()));
    harness.frame();
    assert!(harness.app.reduce_now());
    assert_eq!(harness.app.widget_motion, 0.0);
}

#[test]
fn a_child_window_opens_with_a_fade_that_ends_at_full_opacity() {
    use crate::app::child_window;
    let mut app = bench(None);
    app.note_child_open(1);
    let mut harness = Harness::new(app);
    harness.windows.push(child_window(1));
    harness
        .ctx
        .set_windows(child_window(1), &[Window::MAIN, child_window(1)]);
    harness.frame();
    assert!(harness.app.child_first_ui[0].is_some());
    // The fade lasts the `normal` token (200 ms); after it the progress is exactly 1.
    std::thread::sleep(Duration::from_millis(230));
    harness.frame();
    let first = harness.app.child_first_ui[0].unwrap();
    assert_eq!(
        crate::motion::progress(first, harness.app.motion.normal, false),
        1.0
    );
    assert!(harness.has_label("Close Window"));
}

// ---- scrollbars ------------------------------------------------------------------------------

#[test]
fn the_terminal_scrollbar_pages_when_the_track_is_clicked_and_drags_the_scrollback() {
    let mut harness = terminal_harness(
        "/bin/sh",
        &[
            "-c",
            "i=0; while [ $i -lt 200 ]; do echo line$i; i=$((i+1)); done; sleep 5",
        ],
    );
    harness.wait_for("the output", |app| {
        app.terminal.term.as_ref().is_some_and(|t| t.history > 100)
    });
    harness.frame();
    let area = harness.app.terminal_area().expect("the grid was painted");
    let bar_x = area.x + area.w + 8.0 - 7.0;
    assert_eq!(
        harness.app.terminal.term.as_ref().unwrap().display_offset,
        0
    );
    // A click on the track above the thumb (which sits at the bottom) pages up.
    harness.click_at((bar_x, area.y + 6.0));
    harness.frame();
    let paged = harness.app.terminal.term.as_ref().unwrap().display_offset;
    let lines = harness.app.terminal.term.as_ref().unwrap().lines;
    assert!(paged >= lines / 2, "paged {paged} lines of {lines}");
    // Dragging the thumb to the very top shows the oldest line.
    let term = harness.app.terminal.term.as_ref().unwrap();
    let (rows, history, offset) = (term.lines as f32 * 18.0, term.history, term.display_offset);
    let extent = (history as f32 + term.lines as f32) * 18.0;
    let from_top = (history - offset) as f32 * 18.0;
    let (len, top) = crate::scrollbar::thumb(rows, rows, extent, from_top).unwrap();
    let thumb_y = area.y + top + len / 2.0;
    harness.ctx.input.pointer = Some((bar_x, thumb_y));
    (harness.ctx.input.pressed, harness.ctx.input.down) = (true, true);
    harness.frame();
    harness.ctx.input.pressed = false;
    harness.ctx.input.pointer = Some((bar_x, area.y - 20.0));
    harness.frame();
    harness.frame();
    (harness.ctx.input.released, harness.ctx.input.down) = (true, false);
    harness.frame();
    let term = harness.app.terminal.term.as_ref().unwrap();
    assert!(
        term.display_offset >= term.history - 2,
        "{} of {}",
        term.display_offset,
        term.history
    );
}
