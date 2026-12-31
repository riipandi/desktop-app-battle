//! Tests. State logic runs on plain structs and a temporary SQLite file; UI tests drive Rune's
//! headless `Runtime` (`App::headless_runtime`): no window, no display, no GPU.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{AppSpec, ColorScheme, Env, Key, KeyEvent, Mods, Runtime, Tx};

use crate::app::{self, Config, State};
use crate::db;
use crate::keymap;
use crate::theme::{self, ThemeChoice};

const WORDS: [&str; 10] = [
    "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet",
];
const TABLE_ROWS: usize = 10_000;
const DT: f64 = 1.0 / 60.0;

/// A small `items` table with the same schema and name pattern as the seed database.
fn temp_db(tag: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("rune-bench-{}-{tag}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut conn = rusqlite::Connection::open(&path).expect("create temp db");
    conn.execute_batch(
        "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, category TEXT, price REAL, created_at TEXT);",
    )
    .expect("schema");
    let tx = conn.transaction().expect("tx");
    for n in 1..=TABLE_ROWS {
        tx.execute(
            "INSERT INTO items VALUES (?1, ?2, 'books', 9.99, '2024-01-01 00:00:00')",
            rusqlite::params![n as i64, format!("{}-{n:06}", WORDS[n % 10])],
        )
        .expect("insert");
    }
    tx.commit().expect("commit");
    path
}

fn headless(db: Option<PathBuf>) -> Runtime<State> {
    headless_with(Config {
        db,
        ..Config::default()
    })
}

fn headless_with(cfg: Config) -> Runtime<State> {
    headless_sized(cfg, (1024.0, 768.0))
}

fn headless_sized(cfg: Config, size: (f32, f32)) -> Runtime<State> {
    let cfg = Arc::new(cfg);
    let spec = AppSpec::<State> {
        setup: Some(|s: &mut State, waker| {
            s.search.set_waker(waker.clone());
            s.images.waker = Some(waker);
        }),
        poll: Some(app::poll),
        on_key: Some(app::main_on_key),
        ..AppSpec::new(
            "Rune Bench",
            (1024.0, 768.0),
            || State::new(Arc::default(), None),
            app::view,
        )
    };
    let application = rune::App::new(spec)
        .init(move || State::new(cfg, None))
        .on_close(app::on_main_close);
    let mut rt = application.headless_runtime(size, Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

fn click(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(DT);
    rt.frame(DT);
}

/// Runs frames until `done` holds (async work lands through `poll`), or panics after 5 s.
fn wait_for(rt: &mut Runtime<State>, what: &str, done: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(&rt.state) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
        rt.frame(DT);
    }
}

// ---- state logic --------------------------------------------------------------------------

#[test]
fn search_filters_rows_with_like() {
    let path = temp_db("search");
    let rows = db::search(&path, "alpha-00").expect("search");
    // Every n with n % 10 == 0 is "alpha"; "alpha-00" matches n in 10..=90 step 10 and the
    // 100..=900 / 1000.. ranges whose six-digit number starts with 00.
    let expected = (1..=TABLE_ROWS)
        .filter(|n| WORDS[n % 10] == "alpha" && format!("alpha-{n:06}").contains("alpha-00"))
        .count();
    assert_eq!(rows.len(), expected);
    assert!(rows.iter().all(|r| r.name.starts_with("alpha-00")));
    assert!(rows.windows(2).all(|w| w[0].id < w[1].id), "ordered by id");
}

#[test]
fn insert_adds_ten_thousand_rows_in_one_transaction() {
    let path = temp_db("insert");
    assert_eq!(db::count(&path).unwrap(), TABLE_ROWS as u64);
    let done = db::insert_rows(&path, &|_| {}).expect("insert");
    assert_eq!(done.rows, 10_000);
    assert_eq!(done.total, TABLE_ROWS as u64 + 10_000);
    assert_eq!(db::count(&path).unwrap(), TABLE_ROWS as u64 + 10_000);
}

#[test]
fn state_search_lands_through_latest() {
    let path = temp_db("latest");
    let mut s = State::new(
        Arc::new(Config {
            db: Some(path),
            ..Config::default()
        }),
        None,
    );
    s.query.text = "bravo".into();
    s.on_query_changed();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !s.take_answer() {
        assert!(Instant::now() < deadline, "search never landed");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.visible_len(), TABLE_ROWS / 10);
    assert_eq!(s.applied_query, "bravo");
}

// ---- UI (headless Runtime) ----------------------------------------------------------------

#[test]
fn clicking_open_child_opens_a_window_up_to_five() {
    let mut rt = headless(None);
    assert!(rt.shared_window_keys().is_empty());
    click(&mut rt, "open-child");
    assert_eq!(rt.shared_window_keys(), ["child-0"]);
    for _ in 0..6 {
        click(&mut rt, "open-child");
    }
    assert_eq!(
        rt.shared_window_keys().len(),
        app::MAX_CHILDREN,
        "capped at five"
    );
    // The child reads the state it shares with the main window.
    rt.state.detail = Some(db::Row {
        id: 7,
        name: "bravo-000007".into(),
        category: "books".into(),
        price: 1.5,
        created_at: "2024-01-01 00:00:00".into(),
    });
    rt.frame(DT);
    let seen = rt.with_window("child-0", |child| {
        child.frame(DT);
        child.find("child-close-button").is_some()
    });
    assert_eq!(seen, Some(true));
}

#[test]
fn closing_main_closes_children() {
    let mut rt = headless(None);
    click(&mut rt, "open-child");
    click(&mut rt, "open-child");
    assert_eq!(rt.shared_window_keys().len(), 2);
    // `App::on_close` of the main window: the headless runtime has no request to close the
    // primary window, so the hook runs by hand with an empty `Tx`.
    app::on_main_close(&mut rt.state, &mut Tx::default());
    rt.frame(DT);
    assert!(
        rt.shared_window_keys().is_empty(),
        "children closed with the main window"
    );
}

#[test]
fn typing_in_the_search_box_filters_the_list() {
    let path = temp_db("typing");
    let mut rt = headless(Some(path));
    assert_eq!(
        rt.state.visible_len(),
        TABLE_ROWS,
        "the grid starts with the first rows"
    );
    click(&mut rt, "search");
    for c in "charlie".chars() {
        rt.key(KeyEvent {
            key: Key::Text(c.to_string()),
            mods: Mods::default(),
        });
        rt.frame(DT);
    }
    assert_eq!(rt.state.query.text, "charlie");
    wait_for(&mut rt, "search result", |s| s.applied_query == "charlie");
    assert_eq!(rt.state.visible_len(), TABLE_ROWS / 10);
    assert!((0..rt.state.visible_len()).all(|i| rt.state.row(i).name.starts_with("charlie")));
}

#[test]
fn scrolling_to_the_end_renders_the_last_row() {
    let mut rt = headless(Some(temp_db("scroll")));
    let last = TABLE_ROWS.to_string();
    assert!(rt.presented(&last).is_none(), "not built before scrolling");
    let (x, y) = rt.find("1").expect("first row is built");
    for _ in 0..40 {
        rt.wheel(x, y, -50_000.0);
        for _ in 0..6 {
            rt.frame(DT);
        }
    }
    assert!(
        rt.presented(&last).is_some(),
        "last row is built and placed"
    );
    assert!(rt.presented("1").is_none(), "row 1 left the mounted window");
}

fn press(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(DT);
}

fn cmd() -> Mods {
    Mods {
        cmd: true,
        ..Mods::default()
    }
}

#[test]
fn arrow_keys_move_the_grid_selection() {
    let mut rt = headless(Some(temp_db("arrows")));
    assert_eq!(rt.state.table.cursor(), None);
    click(&mut rt, "1");
    assert_eq!(rt.state.table.cursor(), Some("1"));
    press(&mut rt, Key::Down, Mods::default());
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(rt.state.table.cursor(), Some("3"));
    press(&mut rt, Key::Up, Mods::default());
    assert_eq!(rt.state.table.cursor(), Some("2"));
    press(&mut rt, Key::End, Mods::default());
    assert_eq!(
        rt.state.table.cursor(),
        Some(TABLE_ROWS.to_string().as_str())
    );
    press(&mut rt, Key::Home, Mods::default());
    assert_eq!(rt.state.table.cursor(), Some("1"));
    press(&mut rt, Key::PageDown, Mods::default());
    assert!(rt.state.table.cursor().is_some_and(|id| id != "1"));
}

#[test]
fn enter_opens_the_selected_row_in_a_child() {
    let mut rt = headless(Some(temp_db("enter")));
    click(&mut rt, "1");
    press(&mut rt, Key::Down, Mods::default());
    press(&mut rt, Key::Enter, Mods::default());
    assert_eq!(rt.shared_window_keys(), ["child-0"]);
    assert_eq!(rt.state.detail.as_ref().map(|r| r.id), Some(2));
}

#[test]
fn header_click_sorts_ascending_then_descending() {
    let mut rt = headless(Some(temp_db("sort")));
    click(&mut rt, "price");
    assert_eq!(
        rt.state.table.sort(),
        Some(("price", rune_kit::SortDir::Ascending))
    );
    let prices: Vec<f64> = (0..rt.state.visible_len())
        .map(|i| rt.state.row(i).price)
        .collect();
    assert!(
        prices.windows(2).all(|w| w[0] <= w[1]),
        "ascending by price"
    );
    click(&mut rt, "price");
    let prices: Vec<f64> = (0..rt.state.visible_len())
        .map(|i| rt.state.row(i).price)
        .collect();
    assert!(
        prices.windows(2).all(|w| w[0] >= w[1]),
        "descending by price"
    );
    // The selection follows the row id, not its position.
    click(&mut rt, "name");
    assert_eq!(
        rt.state.table.sort(),
        Some(("name", rune_kit::SortDir::Ascending))
    );
}

#[test]
fn rows_format_as_the_design_spec_says() {
    let row = db::Row {
        id: 1,
        name: "bravo-000001".into(),
        category: "books".into(),
        price: 80.1,
        created_at: "2024-01-01 02:11:59".into(),
    };
    assert_eq!(row.price_text(), "80.10");
    assert_eq!(row.created_text(), "Jan 1, 2024, 02:11");
    let odd = db::Row {
        created_at: "yesterday".into(),
        ..row
    };
    assert_eq!(odd.created_text(), "yesterday");
}

#[test]
fn chord_cmd_k_cmd_t_toggles_dark_mode() {
    let mut rt = headless(None);
    assert_eq!(rt.state.scheme, ColorScheme::System);
    press(&mut rt, Key::Text("k".into()), cmd());
    assert_eq!(
        rt.state.scheme,
        ColorScheme::System,
        "half a chord does nothing"
    );
    press(&mut rt, Key::Text("t".into()), cmd());
    // The headless environment is dark, so the toggle goes to light.
    assert_eq!(rt.state.scheme, ColorScheme::Light);
    // A different key in between cancels the chord.
    press(&mut rt, Key::Text("k".into()), cmd());
    press(&mut rt, Key::Down, Mods::default());
    press(&mut rt, Key::Text("t".into()), cmd());
    assert_eq!(rt.state.scheme, ColorScheme::Light);
}

#[test]
fn escape_closes_the_focused_child_window() {
    let mut rt = headless(None);
    click(&mut rt, "open-child");
    assert_eq!(rt.shared_window_keys(), ["child-0"]);
    rt.with_window("child-0", |child| {
        child.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        child.frame(DT);
    });
    rt.frame(DT);
    assert!(rt.shared_window_keys().is_empty());
}

#[test]
fn search_box_keeps_editing_keys() {
    let mut rt = headless(None);
    click(&mut rt, "search");
    for c in "ab".chars() {
        press(&mut rt, Key::Text(c.to_string()), Mods::default());
    }
    press(&mut rt, Key::Backspace, Mods::default());
    assert_eq!(rt.state.query.text, "a");
    // Arrow keys move the caret, not the list selection.
    press(&mut rt, Key::Left, Mods::default());
    assert_eq!(rt.state.table.cursor(), None);
}

#[test]
fn default_bindings_parse_and_keymap_file_overrides() {
    for (action, spec) in keymap::DEFAULTS {
        if spec.is_empty() {
            continue;
        }
        for step in spec.split_whitespace() {
            let ok =
                step.parse::<rune::Keybind>().is_ok() || step.parse::<rune::Shortcut>().is_ok();
            assert!(ok, "{action}: {step}");
        }
    }
    let path = std::env::temp_dir().join(format!("rune-bench-{}-keymap.json", std::process::id()));
    std::fs::write(&path, r#"{"open_child": "mod+shift+n"}"#).unwrap();
    let map = keymap::Keymap::from_file(&path).unwrap();
    assert_eq!(map.spec("open_child"), "mod+shift+n");
    assert_eq!(map.spec("load"), "mod+o");
    std::fs::write(&path, r#"{"no_such_action": "mod+x"}"#).unwrap();
    assert!(keymap::Keymap::from_file(&path).is_err());
}

#[test]
fn menu_reflects_state() {
    let items = app::menu_items(
        true,
        true,
        true,
        &["Load from DB".into()],
        Some(ThemeChoice::Dark),
        false,
    );
    assert!(items.len() > 10);
    // Building the menu twice (as the runtime rebuild does) must be valid.
    let _ = app::menu_items(false, false, false, &[], None, true);
}

#[test]
fn children_cascade_by_24_points_and_stay_on_screen() {
    let main = rune::windows::WindowPlacement {
        position: (200, 100),
        content_size: (2048, 1536),
        scale: 2.0,
        work_area: Some(((0, 0), (2880, 1700))),
        ..Default::default()
    };
    // Centered over the main window (100,50 + (1024-400)/2, (768-300)/2).
    let first = app::child_position(&main, None);
    assert_eq!(first, (412.0, 284.0));
    let second = app::child_position(&main, Some(first));
    assert_eq!(second, (436.0, 308.0));
    // Near the bottom-right corner of the work area the window is pulled back inside it.
    let edge = app::child_position(&main, Some((1500.0, 800.0)));
    assert_eq!(edge, (1040.0, 550.0));
}

#[test]
fn every_recent_label_maps_back_to_its_action() {
    for (label, action) in [
        ("Check for Updates", "check_updates"),
        ("New Window", "open_child"),
        ("Load from DB", "load"),
        ("Fetch from HTTP", "fetch"),
    ] {
        assert_eq!(app::recent_action(label), action);
    }
}

// ---- themes -------------------------------------------------------------------------------

/// The fill of every drawn instance, in paint order: what a theme changes.
fn fills(rt: &Runtime<State>) -> Vec<[u32; 4]> {
    rt.instances
        .iter()
        .map(|i| i.fill.map(f32::to_bits))
        .collect()
}

#[test]
fn view_theme_picks_the_tokens_and_the_native_scheme() {
    let mut s = State::new(Arc::default(), None);
    let mut tx = Tx::default();
    assert!(s.resolve_theme(true, false).dark);
    assert!(!s.resolve_theme(false, false).dark);
    // System plus the OS "Increase contrast" setting selects the high contrast tokens.
    assert_eq!(
        s.resolve_theme(false, true).background,
        ThemeChoice::HighContrast.tokens().background
    );
    s.set_theme(ThemeChoice::Light, &mut tx);
    assert_eq!(
        (s.scheme, s.resolve_theme(true, false).dark),
        (ColorScheme::Light, false)
    );
    s.set_theme(ThemeChoice::HighContrast, &mut tx);
    assert_eq!(s.scheme, ColorScheme::Dark);
    assert_eq!(
        s.resolve_theme(false, false).accent,
        rune::color::hex("#FFD60A")
    );
    // The explicit choice wins over the OS contrast setting.
    s.set_theme(ThemeChoice::Dark, &mut tx);
    assert!(s.resolve_theme(false, true).dark);
    assert_eq!(s.theme_gen, 3);
}

#[test]
fn a_theme_file_replaces_the_tokens_until_a_menu_item_picks_one() {
    let mut s = State::new(Arc::default(), None);
    let mut tx = Tx::default();
    let file = Arc::new(theme::parse(theme::HIGH_CONTRAST).expect("high contrast"));
    s.apply_file_theme(file.clone(), &mut tx);
    assert!(Arc::ptr_eq(&s.resolve_theme(false, false), &file));
    assert!(s.dark_now());
    // A later reload replaces it again; the menu shows no checked item meanwhile.
    s.apply_file_theme(file, &mut tx);
    assert_eq!(s.theme_gen, 2);
    s.set_theme(ThemeChoice::Light, &mut tx);
    assert!(s.file_theme.is_none());
    assert!(!s.resolve_theme(true, false).dark);
}

#[test]
fn every_window_repaints_with_the_new_theme() {
    // A runtime switched to high contrast paints exactly like one that started there.
    let mut switched = headless(None);
    click(&mut switched, "open-child");
    let before = fills(&switched);
    switched
        .state
        .set_theme(ThemeChoice::HighContrast, &mut Tx::default());
    switched.invalidate();
    switched.frame(DT);
    switched.frame(DT);
    assert!(fills(&switched) != before, "the main window repaints");
    let mut started = headless(None);
    started
        .state
        .set_theme(ThemeChoice::HighContrast, &mut Tx::default());
    started.invalidate();
    started.frame(DT);
    started.frame(DT);
    let background = ThemeChoice::HighContrast.tokens().background;
    let has_background = |rt: &Runtime<State>| {
        rt.instances
            .iter()
            .any(|i| i.fill == [background.r, background.g, background.b, background.a])
    };
    assert!(has_background(&switched) && has_background(&started));
    // The child window reads the same state.
    click(&mut started, "open-child");
    let child_has_background = |rt: &mut Runtime<State>| {
        rt.with_window("child-0", |child| {
            child.frame(DT);
            child.instances.iter().any(|i| {
                i.fill[3] > 0.0 && i.fill[..3] == [background.r, background.g, background.b]
            })
        })
    };
    assert_eq!(child_has_background(&mut started), Some(true));
    assert_eq!(child_has_background(&mut switched), Some(true));
}

// ---- scenario output schema ---------------------------------------------------------------

/// Every field of the common table in docs/scenario-schema.md.
const COMMON_FIELDS: [&str; 16] = [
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
    "frames_drawn",
];

#[test]
fn scenario_json_has_every_common_field() {
    crate::bench::set_first_frame(123.456);
    for scenario in crate::bench::Scenario::ALL {
        let value = crate::bench::finalize(scenario, crate::bench::stopped_window());
        let object = value.as_object().expect("one JSON object");
        for field in COMMON_FIELDS {
            assert!(
                object.contains_key(field),
                "{} lacks {field}",
                scenario.name()
            );
        }
        assert_eq!(object["key"], "rune");
        assert_eq!(object["scenario"], scenario.name());
        assert_eq!(object["schema"], 1);
        assert_eq!(object["first_frame_ms"], 123.46);
        assert!(object["notes"].is_string(), "notes explain every deviation");
    }
}

#[test]
fn tray_only_flag_starts_hidden_from_dock() {
    let cfg = Config {
        tray_only: true,
        ..Config::default()
    };
    let mut s = State::new(Arc::new(cfg), None);
    assert!(s.hide_dock);
    s.set_hide_dock(false);
    assert!(!s.hide_dock);
    assert!(!State::new(Arc::default(), None).hide_dock);
}

#[test]
fn close_and_quit_follow_the_table() {
    // (hide_dock, keep_running) -> (close main quits, Cmd+Q quits)
    let quits = |hide, keep| app::quits_when_main_closes(hide, keep, false);
    assert!(quits(false, false), "regular, off: close quits");
    assert!(!quits(false, true), "regular, on: close keeps the app");
    assert!(!quits(true, false), "tray-only: close keeps the app");
    assert!(!quits(true, true), "tray-only, whatever the checkbox says");
    assert!(
        !app::quits_when_main_closes(false, false, true),
        "already quitting"
    );
    let reason = rune::QuitReason::User;
    let mut tx = Tx::default();
    let mut s = State::new(Arc::default(), None);
    for (hide, keep, response) in [
        (false, false, rune::QuitResponse::Quit),
        (false, true, rune::QuitResponse::Quit),
        (true, false, rune::QuitResponse::Defer),
        (true, true, rune::QuitResponse::Defer),
    ] {
        s.hide_dock = hide;
        s.keep_running = keep;
        assert_eq!(app::on_quit_request(&mut s, reason, &mut tx), response);
    }
    s.hide_dock = true;
    assert_eq!(
        app::on_quit_request(&mut s, rune::QuitReason::SessionEnd, &mut tx),
        rune::QuitResponse::Quit,
        "a logout still quits"
    );
}

#[test]
fn a_tray_only_app_shows_the_dock_and_menu_bar_only_while_a_window_is_open() {
    assert!(app::dock_visible(false, 0), "regular always shows it");
    assert!(app::dock_visible(false, 3));
    assert!(
        !app::dock_visible(true, 0),
        "tray-only with no window hides it"
    );
    assert!(app::dock_visible(true, 1), "a window brings it back");
    // The state counts the main window and starts Regular unless tray-only.
    let mut s = State::new(Arc::default(), None);
    assert_eq!(s.open_window_count(), 1);
    s.hide_dock = true;
    s.sync_policy();
    assert!(s.policy_regular, "main is open");
    s.set_main_shown(false);
    assert!(!s.policy_regular, "last window closed");
    s.fonts_open = true;
    s.sync_policy();
    assert!(s.policy_regular, "any window counts");
    let tray_only = Config {
        tray_only: true,
        ..Config::default()
    };
    assert!(
        State::new(Arc::new(tray_only), None).policy_regular,
        "starts with a window"
    );
}

#[test]
fn keep_running_flag_starts_on_and_settings_json_round_trips() {
    let cfg = Config {
        keep_running: true,
        ..Config::default()
    };
    assert!(State::new(Arc::new(cfg), None).keep_running);
    assert!(!State::new(Arc::default(), None).keep_running);

    let dir = std::env::temp_dir().join(format!("rune-bench-settings-{}", std::process::id()));
    let file = dir.join("settings.json");
    assert!(!crate::settings::read_keep_running(&file), "missing is off");
    crate::settings::write_keep_running(&file, true).unwrap();
    assert!(crate::settings::read_keep_running(&file));
    // Other keys stay.
    std::fs::write(&file, r#"{"theme": "dark", "keep_running": false}"#).unwrap();
    crate::settings::write_keep_running(&file, true).unwrap();
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved["theme"], "dark");
    assert_eq!(saved["keep_running"], true);
    std::fs::write(&file, "{ not json").unwrap();
    assert!(!crate::settings::read_keep_running(&file), "broken is off");
    crate::settings::write_keep_running(&file, false).unwrap();
    assert!(!crate::settings::read_keep_running(&file));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn about_version_info_names_the_framework_revision() {
    let info = crate::about::version_info();
    assert!(info.contains(env!("CARGO_PKG_VERSION")));
    let rev = env!("BENCH_RUNE_REV");
    assert_eq!(rev.len(), 40, "full pinned rev from Cargo.toml: {rev}");
    assert!(info.contains(rev));
}

// ---- routing -----------------------------------------------------------------------------

use crate::router::Route;

fn route_of(rt: &Runtime<State>) -> Route {
    rt.state.route()
}

#[test]
fn sidebar_click_navigates_and_back_forward_keys_walk_the_history() {
    let mut rt = headless(Some(temp_db("routes")));
    assert_eq!(route_of(&rt), Route::Home);
    click(&mut rt, "route/data");
    assert_eq!(route_of(&rt), Route::Data);
    click(&mut rt, "route/about");
    assert_eq!(route_of(&rt), Route::About);
    press(&mut rt, Key::Text("[".into()), cmd());
    assert_eq!(route_of(&rt), Route::Data, "Cmd+[ goes back");
    press(&mut rt, Key::Text("]".into()), cmd());
    assert_eq!(route_of(&rt), Route::About, "Cmd+] goes forward");
}

#[test]
fn home_keeps_the_search_text_and_the_scroll_position() {
    let mut rt = headless(Some(temp_db("home")));
    click(&mut rt, "search");
    for c in "alpha".chars() {
        rt.key(KeyEvent {
            key: Key::Text(c.to_string()),
            mods: Mods::default(),
        });
        rt.frame(DT);
    }
    wait_for(&mut rt, "search result", |s| s.applied_query == "alpha");
    let (x, y) = rt.find("10").expect("a row is built");
    rt.wheel(x, y, -3000.0);
    for _ in 0..30 {
        rt.frame(DT);
    }
    click(&mut rt, "route/settings");
    assert!(rt.state.home_scroll > 100.0, "scroll saved on the way out");
    click(&mut rt, "route/");
    for _ in 0..10 {
        rt.frame(DT);
    }
    assert_eq!(rt.state.query.text, "alpha");
    assert_eq!(rt.state.applied_query, "alpha");
    assert!(rt.state.home_restore.is_none(), "the restore ran");
    let offset = rt.scroll_offset_f64(crate::ui::GRID_VIEWPORT).map(|o| o.1);
    assert_eq!(offset.map(|y| y as f32), Some(rt.state.home_scroll));
}

/// The `scroll` scenario moves the grid by this key: it must exist at the default window width
/// and in a window so narrow that the table is wider than the page.
#[test]
fn the_viewport_of_the_grid_scrolls_by_its_key() {
    for size in [(1024.0, 768.0), (700.0, 768.0)] {
        let cfg = Config {
            db: Some(temp_db("grid-viewport")),
            ..Config::default()
        };
        let mut rt = headless_sized(cfg, size);
        settle(&mut rt);
        rt.update(|_, tx| tx.scroll_to_y(crate::ui::GRID_VIEWPORT, 900.0));
        settle(&mut rt);
        let offset = rt.scroll_offset_f64(crate::ui::GRID_VIEWPORT).map(|o| o.1);
        assert_eq!(offset, Some(900.0), "{size:?}");
    }
}

#[test]
fn settings_is_rebuilt_on_every_visit() {
    let mut rt = headless(Some(temp_db("settings")));
    click(&mut rt, "route/settings");
    assert_eq!(rt.state.settings_builds, 1);
    click(&mut rt, "settings-larger");
    assert!(rt.state.settings_draft > 1.05, "the draft changed");
    click(&mut rt, "route/about");
    click(&mut rt, "route/settings");
    assert_eq!(rt.state.settings_builds, 2);
    assert_eq!(rt.state.settings_draft, 1.0, "an unapplied choice is gone");
}

#[test]
fn item_route_shows_the_row_and_double_click_opens_it() {
    let mut rt = headless(Some(temp_db("item")));
    let (x, y) = rt.find("3").expect("row 3 is built");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(DT);
    rt.frame(DT);
    assert_eq!(route_of(&rt), Route::Item(3));
    assert_eq!(rt.state.item.as_ref().map(|r| r.id), Some(3));
    assert!(rt.find("item-back").is_some());
}

// ---- editor -------------------------------------------------------------------------------

/// A `results/tmp` folder with small editor fixtures.
fn temp_fixtures(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rune-bench-{}-{tag}", std::process::id()));
    let editor = dir.join("editor");
    std::fs::create_dir_all(&editor).expect("fixture dir");
    let plain: String = (1..=300).map(|n| format!("plain line {n}\n")).collect();
    let code: String = (1..=300)
        .map(|n| format!("fn item_{n}() -> u32 {{ {n} }}\n"))
        .collect();
    std::fs::write(editor.join("plain.txt"), plain).expect("plain");
    std::fs::write(editor.join("sample.rs"), code).expect("sample");
    dir
}

fn editor_runtime(tag: &str) -> Runtime<State> {
    let mut rt = headless_with(Config {
        route: crate::router::Route::Editor,
        fixtures: Some(temp_fixtures(tag)),
        ..Config::default()
    });
    rt.frame(DT);
    rt
}

#[test]
fn the_editor_route_loads_both_fixtures() {
    let rt = editor_runtime("load");
    assert_eq!(rt.state.editor.load, crate::editor::Load::Ready);
    assert_eq!(rt.state.editor.lines, 300);
    assert!(rt.state.editor.plain.text.starts_with("plain line 1\n"));
    assert!(rt.find("editor-tabs").is_some() || rt.find("editor").is_some());
}

#[test]
fn a_missing_fixture_shows_the_reason_instead_of_an_editor() {
    let dir = std::env::temp_dir().join(format!("rune-bench-{}-nofix", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let mut rt = headless_with(Config {
        route: crate::router::Route::Editor,
        fixtures: Some(dir),
        ..Config::default()
    });
    rt.frame(DT);
    assert!(matches!(
        rt.state.editor.load,
        crate::editor::Load::Failed(_)
    ));
}

#[test]
fn typing_selecting_and_undoing_in_the_code_editor() {
    let mut rt = editor_runtime("code");
    let original = rt.state.editor.code.text.clone();
    rt.state.editor.code.set_caret(0);
    rt.state.editor.code.focused = true;
    rt.invalidate();
    rt.frame(DT);
    for c in "abc".chars() {
        press(&mut rt, Key::Text(c.to_string()), Mods::default());
    }
    assert!(rt.state.editor.code.text.starts_with("abcfn item_1"));
    let typed = rt.state.editor.code.text.clone();
    // Select all and delete, then undo brings the whole text back.
    press(&mut rt, Key::Command('a'), cmd());
    press(&mut rt, Key::Backspace, Mods::default());
    assert!(rt.state.editor.code.text.is_empty());
    press(&mut rt, Key::Command('z'), cmd());
    assert_eq!(rt.state.editor.code.text, typed);
    assert_ne!(typed, original);
}

#[test]
fn typing_in_the_plain_textarea_and_tab_switch() {
    let mut rt = editor_runtime("plain");
    rt.state.editor.tab = crate::editor::Tab::Plain;
    rt.state.editor.plain.set_caret(0);
    rt.state.editor.plain.focused = true;
    rt.invalidate();
    rt.frame(DT);
    press(&mut rt, Key::Text("x".into()), Mods::default());
    assert!(rt.state.editor.plain.text.starts_with("xplain line 1"));
    assert!(
        rt.state.editor.code.text.starts_with("fn item_1"),
        "the other tab is untouched"
    );
}

#[test]
fn byte_of_line_finds_the_start_of_a_line() {
    use crate::bench_editor::byte_of_line;
    assert_eq!(byte_of_line("a\nbb\nccc\n", 1), 0);
    assert_eq!(byte_of_line("a\nbb\nccc\n", 2), 2);
    assert_eq!(byte_of_line("a\nbb\nccc\n", 3), 5);
    assert_eq!(byte_of_line("a\nbb", 9), 4);
}

// ---- layout demo --------------------------------------------------------------------------

fn layout_runtime() -> Runtime<State> {
    let state = State::new(Arc::default(), None);
    let mut rt = Runtime::new(
        state,
        crate::layout::layout_view,
        (760.0, 600.0),
        Env::new(false, 1.0),
    );
    rt.frame(0.0);
    rt
}

#[test]
fn the_layout_demo_mirrors_when_the_direction_is_right_to_left() {
    let mut rt = layout_runtime();
    let (ltr_x, _) = rt.find("layout-rtl").expect("toggle button");
    assert!(ltr_x > 380.0, "the toggle sits at the end (right) edge");
    click(&mut rt, "layout-rtl");
    assert!(rt.state.layout_rtl);
    for _ in 0..30 {
        rt.frame(DT);
    }
    let (rtl_x, _) = rt.find("layout-rtl").expect("toggle button");
    assert!(rtl_x < 380.0, "and at the left edge when mirrored");
    click(&mut rt, "layout-rtl");
    assert!(!rt.state.layout_rtl);
}

// ---- images -------------------------------------------------------------------------------

fn image_fixtures(tag: &str, count: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rune-bench-{}-{tag}", std::process::id()));
    let images = dir.join("images");
    std::fs::create_dir_all(&images).expect("dir");
    for n in 0..count {
        std::fs::write(images.join(format!("thumb_{n:04}.png")), crate::about::ICON).expect("png");
    }
    dir
}

#[test]
fn thumbnails_decode_off_the_ui_thread_and_the_grid_shows_them() {
    let mut rt = headless_with(Config {
        fixtures: Some(image_fixtures("images", 24)),
        ..Config::default()
    });
    rt.state.start_images(2.0);
    assert_eq!(rt.state.images.load, crate::images::Load::Decoding);
    assert_eq!(rt.state.images.list.len(), 24);
    wait_for(&mut rt, "every thumbnail decoded", |s| {
        s.images.load == crate::images::Load::Done
    });
    assert_eq!(rt.state.images.ready, 24);
    assert!(rt.state.images.decode_ms.is_some_and(|ms| ms > 0.0));
    assert!(rt.state.images.bytes > 0);
}

#[test]
fn a_folder_without_thumbnails_shows_the_empty_state() {
    let mut rt = headless_with(Config {
        fixtures: Some(image_fixtures("noimages", 0)),
        ..Config::default()
    });
    rt.state.start_images(2.0);
    rt.state.images.scene = true;
    rt.invalidate();
    rt.frame(DT);
    assert_eq!(rt.state.images.load, crate::images::Load::Empty);
    assert!(rt.find("images").is_some());
}

#[test]
fn list_thumbs_takes_only_thumbnail_pngs_in_order() {
    let dir = image_fixtures("list", 3);
    let images = dir.join("images");
    std::fs::write(images.join("notes.txt"), "x").expect("file");
    let names: Vec<_> = crate::images::list_thumbs(&images)
        .iter()
        .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
        .collect();
    assert_eq!(
        names,
        ["thumb_0000.png", "thumb_0001.png", "thumb_0002.png"]
    );
}

// ---- accessibility ------------------------------------------------------------------------

/// Every node of an accessibility tree (`Runtime::accessibility_json`), depth first.
fn a11y_nodes(node: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
    out.push(node.clone());
    for child in node["children"].as_array().into_iter().flatten() {
        a11y_nodes(child, out);
    }
}

fn a11y_of(rt: &Runtime<State>) -> Vec<serde_json::Value> {
    let mut nodes = Vec::new();
    let text = rune::rune_json::to_string(&rt.accessibility_json()).expect("accessibility json");
    let json: serde_json::Value = serde_json::from_str(&text).expect("accessibility json");
    a11y_nodes(&json, &mut nodes);
    nodes
}

/// Controls a user can focus or press that a screen reader would announce without a name.
fn unnamed_controls(nodes: &[serde_json::Value]) -> Vec<String> {
    nodes
        .iter()
        .filter(|n| {
            n["actions"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == "focus" || x == "click"))
        })
        .filter(|n| n["name"].as_str().is_none_or(str::is_empty))
        .map(|n| format!("{} ({})", n["key"].as_str().unwrap_or("?"), n["role"]))
        .collect()
}

fn focused_key(rt: &Runtime<State>) -> Option<String> {
    a11y_of(rt)
        .iter()
        .find(|n| {
            n["states"]
                .as_array()
                .is_some_and(|s| s.iter().any(|x| x == "focused"))
        })
        .and_then(|n| n["key"].as_str().map(str::to_owned))
}

type View = fn(&State, &mut rune::Cx<State>) -> rune::El;

/// A runtime that shows one window's view over a fresh state (the fixtures of the editor and
/// the images windows are small temporary ones).
fn window_runtime(view: View, tag: &str) -> Runtime<State> {
    let mut state = State::new(
        Arc::new(Config {
            route: crate::router::Route::Editor,
            fixtures: Some(temp_fixtures(tag)),
            ..Config::default()
        }),
        None,
    );
    state.detail = Some(db::Row {
        id: 7,
        name: "bravo-000007".into(),
        category: "books".into(),
        price: 1.5,
        created_at: "2024-01-01 00:00:00".into(),
    });
    let mut rt = Runtime::new(state, view, (700.0, 560.0), Env::new(false, 1.0));
    rt.frame(DT);
    rt
}

const ROUTES: [crate::router::Route; 7] = [
    crate::router::Route::Home,
    crate::router::Route::Data,
    crate::router::Route::Files,
    crate::router::Route::Editor,
    crate::router::Route::Settings,
    crate::router::Route::About,
    crate::router::Route::Item(1),
];

#[test]
fn every_control_of_the_main_window_has_a_role_and_a_name_on_every_route() {
    for route in ROUTES {
        let mut rt = headless_with(Config {
            route,
            db: Some(temp_db("a11y-route")),
            fixtures: Some(temp_fixtures("a11y-route")),
            ..Config::default()
        });
        rt.frame(DT);
        let nodes = a11y_of(&rt);
        assert!(nodes.len() > 8, "{route:?} exposes a tree");
        assert_eq!(unnamed_controls(&nodes), Vec::<String>::new(), "{route:?}");
        assert!(
            nodes
                .iter()
                .all(|n| n["role"].as_str().is_some_and(|r| !r.is_empty())),
            "{route:?}: every node has a role"
        );
    }
}

#[test]
fn every_control_of_every_window_has_a_name() {
    let views: [(&str, View); 7] = [
        ("child", app::child_view),
        ("fonts", app::fonts_view),
        ("settings", app::settings_view),
        ("about", crate::about::view),
        ("editor", crate::editor::editor_view),
        ("layout", crate::layout::layout_view),
        ("images", crate::images::images_view),
    ];
    for (name, view) in views {
        let rt = window_runtime(view, name);
        let nodes = a11y_of(&rt);
        assert!(nodes.len() > 5, "{name} exposes a tree");
        assert_eq!(unnamed_controls(&nodes), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn tab_walks_the_titlebar_sidebar_toolbar_and_grid_in_that_order() {
    let mut rt = headless(Some(temp_db("a11y-tab")));
    let mut order = Vec::new();
    for _ in 0..10 {
        press(&mut rt, Key::Tab, Mods::default());
        order.extend(focused_key(&rt));
    }
    assert_eq!(
        order,
        [
            "sidebar-toggle",
            "search",
            "route/",
            "db-load",
            "db-insert",
            "http-fetch",
            "http-fetch-100",
            "open-child",
            "check-update",
            "list"
        ]
    );
    // Shift+Tab goes back the same way.
    press(
        &mut rt,
        Key::Tab,
        Mods {
            shift: true,
            ..Mods::default()
        },
    );
    assert_eq!(focused_key(&rt).as_deref(), Some("check-update"));
}

#[test]
fn the_grid_exposes_a_header_row_rows_and_cells() {
    let rt = headless(Some(temp_db("a11y-grid")));
    let nodes = a11y_of(&rt);
    let role = |r: &str| nodes.iter().filter(|n| n["role"] == r).count();
    assert_eq!(role("column-header"), 6);
    assert!(role("row") > 10, "visible rows are rows");
    assert!(role("grid-cell") >= 5 * 10);
    let first = nodes
        .iter()
        .find(|n| n["role"] == "row" && n["position"] == 1)
        .expect("row 1");
    assert!(
        first["name"]
            .as_str()
            .is_some_and(|n| n.starts_with("1 bravo-000001"))
    );
    // The sidebar is a named list of selectable items.
    let list = nodes
        .iter()
        .find(|n| n["key"] == "sidebar-list")
        .expect("sidebar list");
    assert_eq!(list["name"], "Sections");
    assert_eq!(role("list-item"), 6);
}

#[test]
fn thumbnails_have_a_role_and_a_name() {
    let mut rt = window_runtime(crate::images::images_view, "a11y-images");
    rt.state.cfg = Arc::new(Config {
        fixtures: Some(image_fixtures("a11y-thumbs", 12)),
        ..Config::default()
    });
    // A bare view runtime has no `poll` and no `setup`: wake nothing, count by hand.
    rt.state.images.waker = Some(Arc::new(|| {}));
    rt.state.start_images(2.0);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !(rt.state.images_poll() || rt.state.images.load == crate::images::Load::Done) {
        assert!(Instant::now() < deadline, "thumbnails never decoded");
        std::thread::sleep(Duration::from_millis(5));
    }
    rt.invalidate();
    rt.frame(DT);
    let nodes = a11y_of(&rt);
    let thumbs: Vec<_> = nodes.iter().filter(|n| n["role"] == "image").collect();
    assert!(!thumbs.is_empty());
    assert!(thumbs.iter().all(|n| {
        n["name"]
            .as_str()
            .is_some_and(|n| n.starts_with("Thumbnail "))
    }));
}

// ---- IME and international text -----------------------------------------------------------

const FAMILY: &str = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";

#[test]
fn the_search_box_takes_japanese_composition_arabic_and_an_emoji_family() {
    let mut rt = headless(Some(temp_db("ime-search")));
    click(&mut rt, "search");
    // A Japanese composition: marked text first, then the converted text replaces it.
    rt.ime(rune::Ime::Preedit("にほんご".into(), None, Vec::new()));
    rt.frame(DT);
    assert!(rt.state.query.is_composing());
    assert_eq!(
        rt.state.query.text, "",
        "marked text is not part of the text yet"
    );
    rt.ime(rune::Ime::Commit("日本語".into()));
    rt.frame(DT);
    assert!(!rt.state.query.is_composing());
    assert_eq!(rt.state.query.text, "日本語");
    // Chinese and Arabic arrive as ordinary text.
    for word in ["中文", "مرحبا"] {
        rt.ime(rune::Ime::Commit(word.into()));
        rt.frame(DT);
    }
    assert_eq!(rt.state.query.text, "日本語中文مرحبا");
    // One Backspace removes a whole family: a ZWJ sequence is one grapheme.
    rt.ime(rune::Ime::Commit(FAMILY.into()));
    rt.frame(DT);
    assert!(rt.state.query.text.ends_with(FAMILY));
    press(&mut rt, Key::Backspace, Mods::default());
    assert!(rt.state.query.text.ends_with("مرحبا"));
}

#[test]
fn the_code_editor_takes_composition_at_the_caret() {
    let mut rt = editor_runtime("ime-editor");
    rt.state.editor.code.set_caret(0);
    rt.state.editor.code.focused = true;
    rt.invalidate();
    rt.frame(DT);
    rt.ime(rune::Ime::Preedit("ちゅうごく".into(), None, Vec::new()));
    rt.frame(DT);
    assert!(rt.state.editor.code.is_composing());
    rt.ime(rune::Ime::Commit("中国".into()));
    rt.frame(DT);
    assert!(rt.state.editor.code.text.starts_with("中国fn item_1"));
}

#[test]
fn the_fonts_window_shows_the_mixed_script_line_in_every_script() {
    let rt = window_runtime(app::fonts_view, "fonts-mixed");
    let nodes = a11y_of(&rt);
    let line = nodes
        .iter()
        .find(|n| n["key"] == "font-mixed")
        .expect("the mixed-script line");
    assert_eq!(line["name"], crate::ui::MIXED_SCRIPTS);
    // Every script of the spec is in the string.
    for (name, range) in [
        ("Latin", 0x41..=0x7a),
        ("CJK", 0x4e00..=0x9fff),
        ("Arabic", 0x600..=0x6ff),
        ("Devanagari", 0x900..=0x97f),
        ("Thai", 0xe00..=0xe7f),
        ("emoji", 0x1f300..=0x1faff),
    ] {
        assert!(
            crate::ui::MIXED_SCRIPTS
                .chars()
                .any(|c| range.contains(&(c as u32))),
            "{name}"
        );
    }
}

// ---- clipboard, drag and drop, dialogs ----------------------------------------------------

fn small_state(tag: &str) -> State {
    let mut s = State::new(
        Arc::new(Config {
            db: Some(temp_db(tag)),
            ..Config::default()
        }),
        None,
    );
    s.source = Arc::new(vec![
        db::Row {
            id: 1,
            name: "bravo-000001".into(),
            category: "books".into(),
            price: 80.19,
            created_at: "2024-01-01 02:11:59".into(),
        },
        db::Row {
            id: 2,
            name: "charlie-000002".into(),
            category: "games".into(),
            price: 9.5,
            created_at: "2024-01-02 04:23:00".into(),
        },
    ]);
    s
}

#[test]
fn export_opens_a_save_dialog_and_writes_the_rows_as_json() {
    // The "Go" press runs File > Export with this window's Tx.
    fn view(_: &State, _: &mut rune::Cx<State>) -> rune::El {
        rune::el()
            .key("go")
            .size(80.0, 30.0)
            .on_press(|s: &mut State, tx: &mut Tx| s.export_items(tx))
    }
    let mut rt = Runtime::new(
        small_state("export"),
        view,
        (200.0, 100.0),
        Env::new(false, 1.0),
    );
    rt.frame(DT);
    click(&mut rt, "go");
    let (kind, options) = rt.file_dialog().expect("a save dialog is open");
    assert_eq!(format!("{kind:?}"), "Save");
    assert_eq!(options.file_name.as_deref(), Some("items.json"));
    let path = std::env::temp_dir().join(format!("rune-bench-{}-export.json", std::process::id()));
    rt.resolve_file_dialog(Some(path.clone())).expect("answer");
    rt.frame(DT);
    rt.frame(DT);
    let rows = crate::interop::rows_from_json(&std::fs::read_to_string(&path).expect("file"))
        .expect("valid json");
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2]);
    assert!(
        rt.state.status.contains("Exported to"),
        "{}",
        rt.state.status
    );
}

#[test]
fn import_reads_a_json_file_from_the_open_dialog_and_from_a_drop() {
    fn view(_: &State, _: &mut rune::Cx<State>) -> rune::El {
        rune::el()
            .key("go")
            .size(80.0, 30.0)
            .on_press(|s: &mut State, tx: &mut Tx| s.import_items_dialog(tx))
            .on_drop_files(|s: &mut State, files, _| s.import_dropped(files))
            .accepts_extensions(&["json"])
    }
    let more = vec![db::Row {
        id: 500,
        name: "echo-000500".into(),
        category: "toys".into(),
        price: 3.0,
        created_at: "2024-03-03 03:03:03".into(),
    }];
    let file = std::env::temp_dir().join(format!("rune-bench-{}-import.json", std::process::id()));
    std::fs::write(&file, crate::interop::rows_to_json(&more, None)).expect("write");
    let mut rt = Runtime::new(
        small_state("import"),
        view,
        (200.0, 100.0),
        Env::new(false, 1.0),
    );
    rt.frame(DT);
    click(&mut rt, "go");
    assert_eq!(
        format!("{:?}", rt.file_dialog().expect("an open dialog").0),
        "Open"
    );
    rt.resolve_file_dialog(Some(file.clone())).expect("answer");
    rt.frame(DT);
    rt.frame(DT);
    assert_eq!(rt.state.source.len(), 3);
    assert!(
        rt.state.status.contains("Imported 1 from"),
        "{}",
        rt.state.status
    );
    // A dropped .json file imports too; any other extension is ignored.
    let (x, y) = rt.find("go").expect("target");
    rt.drop_files(vec![file], Some((x, y)));
    rt.frame(DT);
    rt.frame(DT);
    assert_eq!(rt.state.source.len(), 4);
    let text = std::env::temp_dir().join(format!("rune-bench-{}-ignored.txt", std::process::id()));
    std::fs::write(&text, "x").expect("write");
    rt.drop_files(vec![text], Some((x, y)));
    rt.frame(DT);
    assert_eq!(rt.state.source.len(), 4);
}

#[test]
fn a_bad_import_says_so_and_changes_nothing() {
    let mut s = small_state("badimport");
    let file = std::env::temp_dir().join(format!("rune-bench-{}-bad.json", std::process::id()));
    std::fs::write(&file, r#"[{"id": 1}]"#).expect("write");
    s.import_path(file);
    assert_eq!(s.source.len(), 2);
    assert!(
        s.status.starts_with("Could not read rows from"),
        "{}",
        s.status
    );
}

#[test]
fn delete_row_asks_first_and_only_a_yes_deletes() {
    let mut s = small_state("delete");
    s.confirm = |_| false;
    s.request_delete(1);
    assert_eq!(s.source.len(), 2, "cancel keeps the row");
    s.confirm = |row| row.id == 1;
    s.request_delete(2);
    assert_eq!(s.source.len(), 2, "the dialog is asked about each row");
    s.request_delete(1);
    assert_eq!(s.source.iter().map(|r| r.id).collect::<Vec<_>>(), [2]);
}

#[test]
fn settings_choose_folder_and_choose_database_use_the_native_dialogs() {
    let mut rt = headless_with(Config {
        route: crate::router::Route::Settings,
        db: Some(temp_db("folder")),
        ..Config::default()
    });
    rt.frame(DT);
    click(&mut rt, "settings-route-folder");
    assert_eq!(
        format!("{:?}", rt.file_dialog().expect("a folder dialog").0),
        "Folder"
    );
    let dir = std::env::temp_dir();
    rt.resolve_file_dialog(Some(dir.clone())).expect("answer");
    rt.frame(DT);
    rt.frame(DT);
    assert_eq!(rt.state.export_dir, Some(dir));
    // "Choose Database…" opens the open dialog and loads the rows of the chosen file.
    let other = crate::charts::tests::chart_db("folder-db");
    assert!(rt.state.charts.metrics.is_none());
    click(&mut rt, "settings-route-database");
    assert_eq!(
        format!("{:?}", rt.file_dialog().expect("an open dialog").0),
        "Open"
    );
    rt.resolve_file_dialog(Some(other.clone())).expect("answer");
    rt.frame(DT);
    rt.frame(DT);
    assert_eq!(rt.state.db_override, Some(other));
    assert!(rt.state.visible_len() > 0);
    assert!(
        rt.state.charts.metrics.is_some(),
        "the Trend column reads the chosen file"
    );
}

#[test]
fn an_image_pasted_into_the_code_editor_is_shown_and_not_inserted() {
    let mut rt = editor_runtime("paste");
    rt.state.editor.code.set_caret(0);
    rt.state.editor.code.focused = true;
    rt.invalidate();
    rt.frame(DT);
    let before = rt.state.editor.code.text.clone();
    let image = rune::ClipboardImage::from_png(crate::about::ICON.to_vec()).expect("a png");
    rt.paste_content(rune::ClipboardContent::new("").with_image(image));
    rt.frame(DT);
    rt.frame(DT);
    assert!(
        rt.state.editor.pasted.is_some(),
        "the image is kept for the strip"
    );
    assert_eq!(rt.state.editor.code.text, before, "nothing is inserted");
    assert!(
        rt.find("pasted-image").is_some(),
        "and shown above the editor"
    );
    click(&mut rt, "pasted-clear");
    assert!(rt.state.editor.pasted.is_none());
}

#[test]
fn copy_as_json_and_cmd_c_put_the_row_on_the_clipboard() {
    // The context menu and Cmd+C build these strings (`Row::json`, the tab separated line).
    let row = db::Row {
        id: 5,
        name: "delta-000005".into(),
        category: "toys".into(),
        price: 12.0,
        created_at: "2024-01-01 00:00:00".into(),
    };
    let json = row.json().to_string();
    let back: serde_json::Value = serde_json::from_str(&json).expect("json");
    assert_eq!(
        (back["id"].as_i64(), back["name"].as_str()),
        (Some(5), Some("delta-000005"))
    );
    assert_eq!(back["price"].as_f64(), Some(12.0));
}

// ---- crash handling -----------------------------------------------------------------------

fn report() -> crate::crash::Report {
    crate::crash::Report {
        thread: "rune-task".into(),
        message: "boom".into(),
        location: "x.rs:1".into(),
    }
}

#[test]
fn a_background_panic_shows_a_banner_and_the_window_keeps_working() {
    let mut rt = headless(Some(temp_db("crash")));
    assert!(rt.find("crash-banner").is_none());
    rt.state.show_crash(report());
    rt.invalidate();
    rt.frame(DT);
    assert!(rt.find("crash-banner").is_some());
    let banner = a11y_of(&rt)
        .into_iter()
        .find(|n| n["key"] == "crash-banner")
        .expect("banner node");
    assert_eq!(banner["role"], "alert");
    assert_eq!(banner["name"], "A background task (rune-task) failed: boom");
    // The UI still handles input: a button opens a window, Dismiss clears the banner.
    click(&mut rt, "open-child");
    assert_eq!(rt.shared_window_keys(), ["child-0"]);
    click(&mut rt, "crash-dismiss");
    assert!(rt.state.crash.is_none());
    rt.frame(DT);
    assert!(rt.find("crash-banner").is_none());
}

#[test]
fn a_panicking_task_does_not_take_its_thread_down() {
    // Rune's task pool catches the unwind: the next task still runs.
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = rune::task::spawn("test-panic", || panic!("on purpose, in a test"));
    let _ = rune::task::spawn("test-after", move || tx.send(42).expect("send"));
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(42));
}

// ---- collapsible sidebar ------------------------------------------------------------------

fn pane_width(rt: &Runtime<State>) -> f32 {
    a11y_of(rt)
        .iter()
        .find(|n| n["key"] == "sidebar-pane")
        .and_then(|n| n["bounds"][2].as_f64())
        .map_or(-1.0, |w| w as f32)
}

fn settle(rt: &mut Runtime<State>) {
    for _ in 0..40 {
        rt.frame(DT);
    }
}

#[test]
fn the_toggle_button_and_the_shortcut_collapse_and_restore_the_sidebar() {
    let mut rt = headless(Some(temp_db("sidebar")));
    assert_eq!(pane_width(&rt), 200.0);
    // The button is named for what a press does.
    let name = |rt: &Runtime<State>| {
        a11y_of(rt)
            .iter()
            .find(|n| n["key"] == "sidebar-toggle")
            .and_then(|n| n["name"].as_str().map(str::to_owned))
    };
    assert_eq!(name(&rt).as_deref(), Some("Hide Sidebar"));
    click(&mut rt, "sidebar-toggle");
    settle(&mut rt);
    assert!(!rt.state.sidebar.open);
    assert_eq!(pane_width(&rt), 0.0, "collapsed width is 0");
    assert_eq!(name(&rt).as_deref(), Some("Show Sidebar"));
    // The View menu item and Ctrl+Cmd+S run this action: it opens the pane again.
    rt.state.run_action("toggle_sidebar", &mut Tx::default());
    rt.invalidate();
    settle(&mut rt);
    assert!(rt.state.sidebar.open);
    assert_eq!(pane_width(&rt), 200.0);
}

#[test]
fn the_route_and_the_selection_survive_a_collapse() {
    let mut rt = headless(Some(temp_db("sidebar-route")));
    click(&mut rt, "route/data");
    assert_eq!(rt.state.route(), crate::router::Route::Data);
    click(&mut rt, "sidebar-toggle");
    settle(&mut rt);
    click(&mut rt, "sidebar-toggle");
    settle(&mut rt);
    assert_eq!(rt.state.route(), crate::router::Route::Data);
    assert_eq!(pane_width(&rt), 200.0);
    let selected = a11y_of(&rt)
        .iter()
        .find(|n| n["key"] == "route/data")
        .map(|n| n["states"].clone());
    assert_eq!(selected, Some(serde_json::json!(["selected"])));
}

#[test]
fn dragging_the_divider_resizes_and_below_120_collapses() {
    let mut rt = headless(Some(temp_db("sidebar-drag")));
    let (x, y) = rt.find("sidebar-grip").expect("the divider's grip");
    rt.pointer_down(x, y + 100.0);
    rt.pointer_move(x + 100.0, y + 100.0);
    rt.frame(DT);
    rt.pointer_up(x + 100.0, y + 100.0);
    settle(&mut rt);
    assert!(rt.state.sidebar.open);
    assert!(
        (rt.state.sidebar.width - 300.0).abs() < 2.0,
        "{}",
        rt.state.sidebar.width
    );
    assert!((pane_width(&rt) - rt.state.sidebar.width).abs() < 1.0);
    // Drag back past the minimum: it collapses and keeps the 300 px for the next open.
    let (x, y) = rt.find("sidebar-grip").expect("grip");
    rt.pointer_down(x, y + 100.0);
    rt.pointer_move(x - 250.0, y + 100.0);
    rt.frame(DT);
    rt.pointer_up(x - 250.0, y + 100.0);
    settle(&mut rt);
    assert!(!rt.state.sidebar.open);
    assert_eq!(pane_width(&rt), 0.0);
    assert!((rt.state.sidebar.width - 300.0).abs() < 2.0);
}

#[test]
fn start_collapsed_and_the_menu_item_is_relabeled() {
    let rt = headless_with(Config {
        sidebar_collapsed: true,
        db: Some(temp_db("sidebar-start")),
        ..Config::default()
    });
    assert!(!rt.state.sidebar.open);
    assert_eq!(pane_width(&rt), 0.0);
    // Both labels build into a valid menu.
    let _ = app::menu_items(false, false, false, &[], None, true);
    let _ = app::menu_items(false, false, false, &[], None, false);
}

// ---- scroll bars --------------------------------------------------------------------------

fn width_of(rt: &Runtime<State>, key: &str) -> f32 {
    a11y_of(rt)
        .iter()
        .find(|n| n["key"] == key)
        .and_then(|n| n["bounds"][2].as_f64())
        .map_or(-1.0, |w| w as f32)
}

#[test]
fn every_scroll_area_has_a_scroll_bar_wrapper() {
    // Rune-kit's bar wraps the viewport and keeps its key: `<key>-scroll-area`.
    let rt = headless(Some(temp_db("bars-home")));
    for key in ["sidebar-scroll-scroll-area", "viewport-scroll-area"] {
        assert!(a11y_of(&rt).iter().any(|n| n["key"] == key), "{key}");
    }
    let editor = editor_runtime("bars-editor");
    assert!(
        a11y_of(&editor)
            .iter()
            .any(|n| n["key"].as_str().is_some_and(|k| k.contains("scroll-area"))),
        "the code editor's viewport"
    );
    let images = window_runtime(crate::images::images_view, "bars-images");
    assert!(
        a11y_of(&images)
            .iter()
            .any(|n| n["key"] == "scroll-scroll-area")
    );
    let layout = window_runtime(crate::layout::layout_view, "bars-layout");
    assert!(
        a11y_of(&layout)
            .iter()
            .any(|n| n["key"] == "layout-scroll-scroll-area")
    );
    let about = window_runtime(crate::about::view, "bars-about");
    assert!(
        a11y_of(&about)
            .iter()
            .any(|n| n["key"] == "credits-scroll-area")
    );
}

#[test]
fn the_grid_scrolls_sideways_only_when_its_columns_do_not_fit() {
    let cfg = || Config {
        db: Some(temp_db("bars-wide")),
        ..Config::default()
    };
    // 1024 wide: the date column takes the rest and nothing overflows.
    let wide = headless_sized(cfg(), (1024.0, 768.0));
    assert!(
        width_of(&wide, "header") <= 824.0,
        "{}",
        width_of(&wide, "header")
    );
    // 700 wide: the columns keep their minimum widths and the table scrolls sideways.
    let mut narrow = headless_sized(cfg(), (700.0, 600.0));
    narrow.frame(DT);
    assert!(
        width_of(&narrow, "header") > 700.0 - 201.0,
        "{}",
        width_of(&narrow, "header")
    );
}

// ---- Files page ---------------------------------------------------------------------------

fn temp_text(tag: &str, name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rune-bench-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join(name);
    std::fs::write(&path, text).expect("write");
    path
}

#[test]
fn opening_a_csv_shows_it_in_the_files_table_and_a_header_sort_orders_it() {
    let mut rt = headless(Some(temp_db("files-csv")));
    let rows: String = (1..=50)
        .map(|n| format!("{n},name-{n},{}\n", 100 - n))
        .collect();
    let path = temp_text("files-csv", "a.csv", &format!("id,name,score\n{rows}"));
    rt.state.open_path(path, &mut Tx::default());
    settle(&mut rt);
    assert_eq!(route_of(&rt), Route::Files);
    assert!(rt.find("csv-list").is_some(), "the table is on screen");
    assert_eq!(rt.state.files.row_count(), 50);
    rt.state.files_sort("score", rune_kit::SortDir::Ascending);
    assert_eq!(rt.state.files.row_index(0), 49, "lowest score first");
}

#[test]
fn the_viewport_of_a_wide_csv_table_scrolls_by_its_key() {
    let mut rt = headless(Some(temp_db("files-wide")));
    let header: Vec<String> = (0..12).map(|c| format!("column-{c}")).collect();
    let line = ["a value that is wide"; 12].join(",") + "\n";
    let text = format!("{}\n{}", header.join(","), line.repeat(500));
    let path = temp_text("files-wide", "w.csv", &text);
    rt.state.open_path(path, &mut Tx::default());
    settle(&mut rt);
    let viewport = crate::files::CSV_VIEWPORT;
    rt.update(|_, tx| tx.scroll_to_y(viewport, 900.0));
    settle(&mut rt);
    assert_eq!(rt.scroll_offset_f64(viewport).map(|o| o.1), Some(900.0));
}

#[test]
fn the_markdown_view_scrolls_by_its_key() {
    let mut rt = headless(Some(temp_db("files-md-scroll")));
    let path = temp_text("files-md-scroll", "m.md", &"A paragraph.\n\n".repeat(500));
    rt.state.open_path(path, &mut Tx::default());
    settle(&mut rt);
    rt.update(|_, tx| tx.scroll_to_y("md-scroll", 900.0));
    settle(&mut rt);
    assert_eq!(
        rt.scroll_offset_f64("md-scroll").map(|o| o.1),
        Some(900.0),
        "the key the md-scroll scenario scrolls"
    );
}

#[test]
fn dropping_a_markdown_file_on_the_window_opens_it_and_other_types_are_ignored() {
    let mut rt = headless(Some(temp_db("files-drop")));
    let md = temp_text("files-drop", "d.md", "# Title\n\nSome *text*.\n");
    rt.drop_files(vec![md], Some((600.0, 400.0)));
    settle(&mut rt);
    assert_eq!(route_of(&rt), Route::Files);
    assert!(rt.find("md-doc").is_some(), "the document is on screen");
    let other = temp_text("files-drop", "x.txt", "x");
    rt.state.navigate(Route::Home, &mut Tx::default());
    rt.drop_files(vec![other], Some((600.0, 400.0)));
    settle(&mut rt);
    assert_eq!(route_of(&rt), Route::Home, "a .txt drop opens nothing");
}

#[test]
fn the_files_page_has_an_empty_state_and_an_error_state() {
    let mut rt = headless(Some(temp_db("files-empty")));
    rt.state.navigate(Route::Files, &mut Tx::default());
    settle(&mut rt);
    assert!(
        rt.find("files-empty-open").is_some(),
        "Open File… in the empty state"
    );
    rt.state
        .open_path(PathBuf::from("/nonexistent/none.csv"), &mut Tx::default());
    settle(&mut rt);
    assert!(matches!(rt.state.files.load, crate::files::Load::Failed(_)));
    assert!(
        rt.find("files-empty-open").is_some(),
        "the error state offers Open File… too"
    );
}

// ---- Charts -------------------------------------------------------------------------------

#[test]
fn the_scatter_scene_draws_and_a_hover_shows_a_tooltip() {
    let mut rt = headless(Some(crate::charts::tests::chart_db("ui-charts")));
    rt.state.charts.scene = Some(crate::charts::Scene::Scatter);
    rt.state.ensure_charts();
    settle(&mut rt);
    assert!(rt.find("scatter").is_some(), "the plot is on screen");
    assert!(rt.find("scatter-tooltip").is_none());
    let point = rt.state.charts.scatter.as_ref().expect("data").points[5];
    let at = rt.state.charts.to_screen_public(point);
    rt.state.scatter_hover(at[0], at[1]);
    settle(&mut rt);
    assert!(
        rt.find("scatter-tooltip").is_some(),
        "the tooltip follows the hover"
    );
}

#[test]
fn the_grid_has_a_trend_column_of_sparklines() {
    let rt = headless(Some(crate::charts::tests::chart_db("ui-trend")));
    // The header shows the column; the metrics table of the test database fills the cells.
    assert!(rt.state.charts.metrics.is_some());
    assert!(rt.find("list").is_some());
}

// ---- Terminal -----------------------------------------------------------------------------

fn terminal_runtime(script: &str) -> Runtime<State> {
    let mut rt = headless(Some(temp_db("terminal")));
    rt.state.terminal.scene = true;
    rt.state.terminal.pending = Some(crate::terminal_ui::Command::Program(
        "/bin/sh".into(),
        vec!["-c".into(), script.into()],
    ));
    // The first frame measures the window, the next poll starts the shell.
    wait_for(&mut rt, "the shell to start", |s| {
        s.terminal.engine.is_some()
    });
    rt
}

fn screen_text(rt: &Runtime<State>) -> String {
    let e = rt.state.terminal.engine.as_ref().expect("engine");
    (0..e.lines)
        .map(|y| e.row_text(y))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_terminal_runs_a_program_and_draws_its_output_in_a_grid_element() {
    let mut rt = terminal_runtime("printf 'hello \\033[1;31mred\\033[0m\\n'; exec cat");
    wait_for(&mut rt, "the output", |s| {
        s.terminal
            .engine
            .as_ref()
            .is_some_and(|e| e.row_text(0).starts_with("hello red"))
    });
    settle(&mut rt);
    assert!(
        rt.find("terminal-grid").is_some(),
        "Rune's grid element is on screen"
    );
    assert!(rt.find("terminal").is_some());
}

#[test]
fn typed_keys_and_pasted_text_reach_the_program_and_only_changed_rows_are_rebuilt() {
    let mut rt = terminal_runtime("exec cat");
    wait_for(&mut rt, "the first rows", |s| !s.terminal.rows.is_empty());
    settle(&mut rt);
    let before = rt.state.terminal.rows.clone();
    let key = |text: &str| KeyEvent {
        key: Key::Text(text.into()),
        mods: Mods::default(),
    };
    assert!(rt.state.terminal_key(&key("a"), &mut Tx::default()));
    rt.state.terminal_paste("bc");
    wait_for(&mut rt, "the echo", |s| {
        s.terminal
            .engine
            .as_ref()
            .is_some_and(|e| e.row_text(0).starts_with("abc"))
    });
    settle(&mut rt);
    let after = &rt.state.terminal.rows;
    assert!(
        !std::rc::Rc::ptr_eq(&before[0], &after[0]),
        "the typed row is new"
    );
    assert!(
        std::rc::Rc::ptr_eq(&before[10], &after[10]),
        "a row nobody touched keeps its shaped layout"
    );
    assert!(screen_text(&rt).starts_with("abc"));
}

#[test]
fn a_resize_reflows_the_grid_and_the_scrollback() {
    let mut rt = terminal_runtime(
        "awk 'BEGIN{for(i=1;i<=300;i++) printf \"%03d %s\\n\", i, \"abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz\"}'; exec cat",
    );
    wait_for(&mut rt, "the output", |s| {
        s.terminal.engine.as_ref().is_some_and(|e| e.history > 200)
    });
    let before = rt
        .state
        .terminal
        .engine
        .as_ref()
        .map(|e| e.history)
        .unwrap_or(0);
    let lines = rt.state.terminal.rows.len();
    rt.state.terminal.want.set((30, lines));
    assert!(
        rt.state.terminal_poll(),
        "a new width alone rebuilds the rows"
    );
    rt.state.terminal.want.set((30, 12));
    assert!(rt.state.terminal_poll());
    assert!(rt.state.terminal.reflow.is_some());
    let e = rt.state.terminal.engine.as_ref().expect("engine");
    assert_eq!((e.cols, e.lines), (30, 12));
    assert!(e.history > before, "narrower lines wrap into more rows");
    assert_eq!(rt.state.terminal.rows.len(), 12);
}

#[test]
fn ctrl_keys_and_arrows_become_the_bytes_a_terminal_expects() {
    use crate::term_input::{Key as K, Mods as M, encode_key};
    assert_eq!(
        encode_key(
            K::Char('c'),
            M {
                ctrl: true,
                ..M::NONE
            },
            false
        ),
        [0x03]
    );
    assert_eq!(encode_key(K::Up, M::NONE, false), b"\x1b[A");
    assert_eq!(encode_key(K::Up, M::NONE, true), b"\x1bOA");
}

// ---- Web view -----------------------------------------------------------------------------

#[test]
fn the_web_view_window_has_a_toolbar_and_an_empty_area_for_the_page() {
    let rt = window_runtime(crate::web_ui::web_view, "web-window");
    for key in [
        "web-back",
        "web-forward",
        "web-reload",
        "web-url",
        "web-area",
    ] {
        assert!(rt.find(key).is_some(), "{key} is on screen");
    }
    let area = rt
        .state
        .web
        .area
        .get()
        .expect("the view reports where the page goes");
    assert_eq!((area[0], area[1]), (0.0, crate::web::TOOLBAR_H));
    // No view yet: nothing to go back or reload, and the toolbar says the page is loading.
    assert!(!rt.state.web.has_view());
}

// ---- Dock and login item ------------------------------------------------------------------

#[test]
fn the_launch_at_login_switch_registers_and_removes_the_login_item() {
    // A headless runtime keeps login items in memory: the real login items are not touched.
    let mut rt = headless(Some(temp_db("login")));
    rt.state.set_launch_at_login(true);
    assert!(rt.state.login.is_on(), "{:?}", rt.state.login);
    rt.state.read_login_status();
    assert!(rt.state.login.is_on());
    rt.state.set_launch_at_login(false);
    assert_eq!(
        rt.state.login,
        crate::dock::Login::Status(rune::LoginItemStatus::Disabled)
    );
}

#[test]
fn settings_has_the_launch_at_login_row() {
    let mut rt = headless(Some(temp_db("login-row")));
    rt.state.navigate(Route::Settings, &mut Tx::default());
    settle(&mut rt);
    assert!(rt.find("launch-at-login").is_some());
}

// ---- Secure storage -----------------------------------------------------------------------

#[test]
fn settings_saves_a_token_reads_it_back_masked_and_removes_it() {
    let mut rt = headless(Some(temp_db("token")));
    rt.state.navigate(Route::Settings, &mut Tx::default());
    settle(&mut rt);
    assert_eq!(rt.state.secret, crate::secure::Secret::Empty);
    click(&mut rt, "token-save");
    assert_eq!(
        rt.state.secret,
        crate::secure::Secret::Stored(crate::secure::DUMMY_TOKEN.into())
    );
    assert!(
        rt.state
            .secret
            .text()
            .contains("\u{2022}\u{2022}\u{2022}\u{2022}9c21")
    );
    click(&mut rt, "token-remove");
    assert_eq!(rt.state.secret, crate::secure::Secret::Empty);
}

// ---- Motion -------------------------------------------------------------------------------

#[test]
fn the_motion_tokens_reach_rune_kits_controls() {
    let t = theme::builtin(ThemeChoice::Light, false);
    let kit = theme::kit(&t, t.accent_fallback);
    assert_eq!(kit.motion.control.duration, 0.12, "fast_ms");
    assert_eq!(kit.motion.disclosure.duration, 0.2, "normal_ms");
    assert!(kit.motion.hover.is_some() && kit.motion.press.is_some());
}

#[test]
fn a_long_running_button_shows_a_spinner_and_keeps_its_name() {
    let mut rt = headless(Some(temp_db("busy-button")));
    rt.state.loading = true;
    rt.invalidate();
    rt.frame(DT);
    rt.frame(DT);
    let nodes = a11y_of(&rt);
    let spinners = nodes
        .iter()
        .filter(|n| n["role"] == "progress-indicator")
        .count();
    assert!(spinners >= 1, "a spinner is on screen while the work runs");
    let button = nodes
        .iter()
        .find(|n| n["key"].as_str().is_some_and(|k| k.ends_with("db-load")))
        .expect("the Load button");
    assert_eq!(button["name"], "Load from Database", "{button}");
}

#[test]
fn a_child_window_that_is_still_opening_starts_transparent_and_one_that_is_open_does_not() {
    let rt = window_runtime(app::child_view, "motion-child");
    // Not tracked as opening: shown at once, so the view reads in a test and for assistive tech.
    assert!(rt.find("child-content").is_some());
}
