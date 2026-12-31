# CPUI research notes

Researched 2026-12-04. Paths below are relative to the repository root. `vendor/cpui` is a
shallow clone and is gitignored.

## Bump to crates.io 0.4.3 (2026-12-30)

The bench app now pins `cpui = { version = "=0.4.3", features = ["png"] }` and
`cpui-notify = "=0.4.3"`. crates.io 0.4.3 has the tray-oriented hooks the git pin used to
provide (`run_in_background`, `App::update`, `Waker`). `TextInput` records undo. `.ime()`
claims `Key::Undo` and `Key::Redo`, so Cmd+Z arrives as those keys.

`cpui-desktop` 0.4.3 has a tray (`Tray::new`, icon, tooltip, menu, submenu, checked,
disabled). It has no macOS status-item title and no screen rect. The app keeps `tray-icon`
0.29.0 so the tray can show `42%` and so a popup can be placed on the icon (KI-153).
`cpui-desktop` GlobalShortcuts and SingleInstance are not adopted; the existing protocol
stays aligned with the other apps.

The sections below still describe the 2026-12-04 git pin unless a later section says
otherwise.

## Summary

- CPUI is a real Rust desktop GUI framework, published on crates.io as `cpui`, so it can be used as
  a normal library dependency. It is **not** a fork of GPUI and shares no code with it.
  - GPUI is retained-mode and GPU-rendered. CPUI is **immediate-mode and CPU-rendered**: the
    interface is rebuilt every frame in `App::ui` and drawn with a software rasteriser
    (`vendor/cpui/README.md:21,35`, `vendor/cpui/docs/design.md:8-11`).
  - Windowing is `winit` 0.30, presentation is `softbuffer` or a native layer, and accessibility is
    `accesskit` (`vendor/cpui/Cargo.toml:21,47,50-51`, `vendor/cpui/crates/cpui/Cargo.toml:21-27`).
  - The README thanks GPUI as an inspiration only (`vendor/cpui/README.md:145`). The renderer
    was split out of an earlier project, Winc, from the same authors
    (`vendor/cpui/NOTICE:5-9`, `vendor/cpui/README.md:159`).
  - The API shape is closer to egui or SwiftUI than to GPUI.
- The project is **very young**. The repository was created 2026-11-28 and the first crates.io
  release was the same day (GitHub API `createdAt`, crates.io API `created_at`). Four releases
  exist, v0.1.0 to v0.1.3. About 90 commits landed in the week up to 2026-12-04.
  Expect API churn: 0.x minors may break (`vendor/cpui/docs/versioning.md:8-16`).
- **Multi-window: yes**, with several native windows sharing one `App`. There is **no OS-level
  parent/child, modal or owned-window API**. Closing with the parent, and passing state, is done by
  hand and is easy.
- **System tray: no.** It is not built in and it is on the roadmap
  (`vendor/cpui/docs/roadmap.md:51-53`). It has to come from an external crate such as
  `tray-icon`. The tray-oriented hooks (`run_in_background`, `App::update`, `Waker`) exist **only on
  `main`, not in crates.io 0.1.3**.
- **Packaging: no bundler of its own.** It officially documents `cargo-packager` for `.app`, `.dmg`,
  NSIS `.exe`, WiX `.msi`, `.deb`, AppImage and pacman, with signing and notarization
  (`vendor/cpui/docs/distribution.md:3-11`).
- **Background work: no executor and no async runtime.** The pattern is `std::thread` plus a channel
  plus `Waker::wake()`. A plain rusqlite worker thread fits this directly.
- **Virtual list: yes**, `ui.list(count).row_height(h).show(|ui, i| ..)`. It builds only visible
  rows, and the shipped example uses 100,000 rows.
- **First frame:** no public callback. Use `CPUI_TRACE=1` (prints
  `cpui: first frame drawn at N ms`), or the first `App::update` call on `main`. See the notes
  section.

## Version/commit

| Item                       | Value                                                                                                 | Evidence                                           |
| -------------------------- | ----------------------------------------------------------------------------------------------------- | -------------------------------------------------- |
| Repo                       | <https://github.com/DEEIX-AI/cpui>                                                                    | `gh repo view`                                     |
| Cloned commit (main)       | `f4a1586cfb76d04543f7b0e1c56543852edfc572` (2026-12-04, "feat: follow the system's text size (#134)") | `git -C vendor/cpui rev-parse HEAD`                |
| Latest release / crates.io | `cpui 0.1.3`, 2026-12-03                                                                              | `gh release list`, <https://crates.io/crates/cpui> |
| Tag v0.1.3                 | `46909fbde09a492cbeaf75837361cd49ad2d877a`                                                            | `gh api repos/DEEIX-AI/cpui/commits/v0.1.3`        |
| License                    | Apache-2.0 (the name and logo are trademarked, `vendor/cpui/TRADEMARKS.md:1-11`)                      | `vendor/cpui/LICENSE`                              |
| MSRV and edition           | Rust 1.89, edition 2024                                                                               | `vendor/cpui/Cargo.toml:8-9`                       |
| Stars and forks            | 657 and 36 at research time                                                                           | `gh repo view`                                     |

**Pinning caveat.** `main` is not a descendant of the `v0.1.3` tag. `gh api compare` reports
`diverged`, with `main` 26 commits ahead and 3 behind. The crates.io 0.1.3 source does **not**
contain `run_in_background`, `App::update`, `AppControl` or `Waker` on `AppControl`. A `grep` of
`crates/cpui/src/app.rs` at the v0.1.3 tag finds zero matches for `run_in_background`. The
`CHANGELOG.md` lists "keep apps running without windows" (#130) under `[Unreleased]`
(`vendor/cpui/CHANGELOG.md:11`). `main` still reports `version = "0.1.3"` in `Cargo.toml`, so a git
dependency on `main` looks like 0.1.3 while differing from the crates.io 0.1.3.

Recommended pin for the bench app, which needs tray plus hide/show:

```toml
cpui = { git = "https://github.com/DEEIX-AI/cpui", rev = "f4a1586cfb76d04543f7b0e1c56543852edfc572" }
```

The workspace members are found by package name from the git checkout. `cpui` has `publish = true`,
so it resolves as a git dependency (`vendor/cpui/crates/cpui/Cargo.toml:6-9`). Fallback if only
crates.io is acceptable: `cpui = "=0.1.3"`. Then there is no `update` hook, no `AppControl` and
no hide/show. The multi-window part is unchanged, because `Ui::open_window` and
`Window::named` exist at v0.1.3.

Dependency count for the library alone:
`cargo tree -p cpui --locked --prefix none -e normal | sort -u | wc -l` gives **74** on
aarch64-apple-darwin, measured inside `vendor/cpui`. This counts lines including `(*)` duplicates
and includes the workspace crates. The bench app will add `rusqlite` and `tray-icon`, so re-measure
it there. Features are off by default (`default = []`); `png`, `jpeg`, `word-break` and `i18n` are
optional (`vendor/cpui/crates/cpui/Cargo.toml:30-44`).

## Multi-window

Verdict: **yes** for multiple windows, **no** for parent/child or modal relationships.

- Open: `Ui::open_window(Window, Options)` while building a frame, or
  `AppControl::open_window` from `App::update`. It opens the window after the frame, or raises it
  if already open (`vendor/cpui/crates/cpui/src/window.rs:153-155`,
  `vendor/cpui/crates/cpui/src/app.rs:217-219`).
- Identity: `Window::MAIN` and `Window::named(key)`. Any hashable key works, for example
  `Window::named(("child", n))` for several windows of the same kind
  (`vendor/cpui/crates/cpui/src/window.rs:98-112`).
- Options per window: title, `size(w,h)`, `position`, `min_size`, `max_size`, `resizable`,
  `fullscreen`, `always_on_top`, `decorations`, `transparent`, `click_through`, `focused`,
  `skip_taskbar`, `integrated_title_bar`, `icon` (`vendor/cpui/crates/cpui/src/app.rs:400-440`).
  Theme, fonts, keymap and locale are shared, and the per-window values are ignored
  (`vendor/cpui/crates/cpui/src/window.rs:136-140`).
- One `App` value serves every window. `App::ui` runs once per window per frame and
  `ui.window()` says which one. After one window handles input, the other windows are rebuilt, so
  **passing state between windows is just a field on the app struct**
  (`vendor/cpui/docs/guide.md:620-624`, `vendor/cpui/crates/cpui/src/app/runner.rs:260-268`).
- Query and close: `ui.is_window_open(w)`, `ui.close_window()` (closes the window being built),
  `AppControl::close_window(w)`, `AppControl::windows()`
  (`vendor/cpui/crates/cpui/src/window.rs:170-189`,
  `vendor/cpui/crates/cpui/src/app.rs:185,232`).
- Example: `vendor/cpui/crates/cpui/examples/windows.rs`, run with
  `cargo run --release -p cpui --example windows`. It opens note windows and a settings window
  from the main window. It uses `Options::new("Notes").size(420, 320)` and
  `Window::named(("note", id))`.
- Mobile: only a single window, and open requests are ignored there
  (`vendor/cpui/crates/cpui/src/window.rs:139-140`).

Parent/child behaviours against the spec:

| Behaviour                     | Status                                                                                                                                                                                                                                                                                          | Evidence                                                                                  |
| ----------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| Child opened from main window | yes                                                                                                                                                                                                                                                                                             | `windows.rs` example                                                                      |
| Modal child (blocks parent)   | **no**. I found no modal-window, `set_parent` or owner API; `grep` for `parent`, `owner` and `WindowLevel` in `crates/cpui/src` finds only in-window modal dialogs and the `always_on_top` level. In-window `Dialog`, `Sheet` and `AlertDialog` widgets exist, but they draw inside one window. | `vendor/cpui/crates/cpui/src/app/view.rs:111-117,444-445`, `vendor/cpui/README.md:37`     |
| Always on top of parent       | partial. `Options::always_on_top(true)` and `Ui::set_always_on_top` keep a window above **all** other windows, not just the parent. Ignored on Wayland, web and mobile.                                                                                                                         | `vendor/cpui/crates/cpui/src/app.rs:628-631`, `vendor/cpui/crates/cpui/src/ui.rs:697-712` |
| Closes with parent            | **manual**. By default the app quits only when the **last** window closes, and the main window may close before the others. The documented fix is `App::update` (main only): `if !app.windows().contains(&Window::MAIN) { app.quit(); }`                                                        | `vendor/cpui/docs/guide.md:654-656`, `vendor/cpui/crates/cpui/src/app.rs:176-188`         |
| Passing state                 | yes, shared `App` struct                                                                                                                                                                                                                                                                        | above                                                                                     |
| Focus and raise               | `ui.focus_window()`, `ui.request_attention(..)`, `ui.set_badge(..)`                                                                                                                                                                                                                             | `vendor/cpui/crates/cpui/src/window.rs:321,344,382`                                       |

Overhead: windows share fonts and the glyph cache, so the extra cost per window is mainly its
presentation buffers (`vendor/cpui/docs/guide.md:657-658`). On macOS an idle 800x600 window at 2x
needs about 7.5 MB for one presentation buffer, and presentation buffers are released while a
window is idle, unfocused or covered (`vendor/cpui/docs/performance.md:50-58`). This is the
vendor's own number and is **unverified** here.

## System tray

Verdict: **no**, not built in.

- The roadmap lists "native integration as optional crates: system menus, tray icons, global
  shortcuts, single instance, deep links ..." as planned, not done
  (`vendor/cpui/docs/roadmap.md:51-53`). `grep -ri tray` over `crates/` and `tools/` finds only
  doc comments in `crates/cpui/src/app.rs` and an icon name in `cpui-icons`. No `Cargo.toml` in the
  repo depends on a tray crate.
- CPUI ships hooks for building a tray app yourself (**main only, not in 0.1.3**):
  - `cpui::run_in_background(options, app)` starts with no window and keeps running with no window
    open (`vendor/cpui/crates/cpui/src/app.rs:988-1029`). The cfg excludes Android, iOS and wasm.
  - `App::update(&mut self, &mut AppControl)` runs at start, on `Waker::wake` and after a window
    closes, "also with no window open". The docs say: here the app reads what other threads sent
    it, such as the clicks on a tray icon (`vendor/cpui/crates/cpui/src/app.rs:73-121`). The
    default `update` quits when no window is open.
  - `AppControl::open_window(Window::MAIN, ..)` reopens the main window, `close_window` closes it,
    `quit`, `waker()`, and `reopened()` for a macOS Dock click
    (`vendor/cpui/crates/cpui/src/app.rs:185-263`).
  - `vendor/cpui/docs/guide.md:662-722` (section "Without a window") has a full tray-style example
    (channel plus `Waker`).
  - `LSUIElement` in the bundle hides the Dock icon (`vendor/cpui/crates/cpui/src/app.rs:994`).
- **Required external crate: `tray-icon`** (tauri-apps, 0.28.0 on crates.io, with `muda` for
  menus). Facts from its docs (<https://docs.rs/tray-icon/latest/tray_icon/>):
  - On macOS an event loop must be running on the main thread, and the icon must be created on that
    thread after the loop is running. With winit the earliest point is `StartCause::Init`.
  - On Windows an event loop is needed on the creating thread.
  - On Linux it needs GTK plus libappindicator or libayatana-appindicator, or the `ksni` backend.
  - Events come from `TrayIconEvent::set_event_handler` and `MenuEvent::set_event_handler`, to be
    forwarded to wake the loop.
  - Whether CPUI's winit loop satisfies this is a **reasoned inference, unverified by running**.
    `App::update`'s first call happens inside winit `resumed`, so the loop is running and it is on
    the main thread (`vendor/cpui/crates/cpui/src/app/runner.rs:395-427`). On macOS an
    `NSStatusItem` should work there. Linux would additionally need a GTK loop, which CPUI does not
    run, so use the `ksni` backend there. Treat Linux tray support as **unverified**.
- Show / Hide / dynamic update:
  - **No public hide or show API for a window.** Searching `crates/cpui/src` for `set_visible`,
    `hide` and `minimi` finds only internal first-show and double-click handling.
    `focus_window` restores a minimised window (`vendor/cpui/crates/cpui/src/platform.rs:221-232`).
  - Workable emulation: Hide means `app.close_window(Window::MAIN)`, and Show means
    `app.open_window(Window::MAIN, options)`. Application state survives because it lives in
    the `App` value. Per-window UI state (scroll position, focus) is lost, and the main window is
    recreated, which costs a window and renderer creation. This only works with `run` replaced by
    `run_in_background` and an overridden `update`, otherwise the app quits when the last window
    closes. That is a gap to record, "not faked".
  - Dynamic icon and menu update are `tray-icon` APIs (`set_icon`, `set_menu`). I did not verify
    their names, since the docs page did not list them. Check docs.rs for `TrayIcon`.

### Tray-only mode (hidden from Dock and the app switcher)

Built in `apps/cpui-bench` (macOS), checked on the running app with System Events and `lsappinfo`.

- **API**: cpui has none. The app calls `[NSApp setActivationPolicy:]` through `objc2`
  (`platform::set_dock_hidden`): 0 (Regular) and 1 (Accessory). `LSUIElement` in a bundle would do
  the same at launch (`app.rs:994` mentions it), but `cpui::run` always starts Regular, so
  `--tray-only` switches in the first `update`. The Dock icon can therefore flash for a moment at
  start. About 30 lines of platform code.
- **Entry points**: the "Hide from Dock" check item in the tray menu and in the View menu (both
  `CheckMenuItem`s, kept in step through `MenuState` and `Tray::set_dock_hidden`), and
  `--tray-only` (also `--state=tray-only`). The window is still shown at start; tray-only here
  means "no Dock icon", not "no window".
- **What kept working** in Accessory mode (one running process, switched with the View item and the
  tray item): the open windows (count stayed 2 and 1), the tray icon and its menu, Hide and Show
  from the tray (0 windows, then 1; the app stays alive), window creation, and menu key equivalents
  (Cmd+M minimized the main window). The global hotkey stays registered across the switch by
  construction (the manager is untouched), but it could not be pressed: another process held the
  first hotkey, Ctrl+Opt+Cmd+B, during testing ("HotKey already registered"). `lsappinfo` reports
  `type="UIElement"` in Accessory mode and `type="Foreground"` in Regular mode; the View item's
  check mark follows the tray item in both directions.
- **What changes in Accessory mode**:
  - No Dock icon and no Cmd+Tab entry.
  - The menu bar is **not** the app's. With the app frontmost (`lsappinfo front` returned its ASN)
    the bar still showed the previous regular app's menus. The menus still exist in the
    accessibility tree and their key equivalents work, so the app is usable from the keyboard,
    but the user cannot open its menus with the mouse; the tray menu is the only visible menu.
  - System Events cannot make an accessory app frontmost (`set frontmost to true` has no effect),
    and `first process whose frontmost is true` finds nothing while it is active.
  - Opening a window from the tray or the hotkey needs `activateIgnoringOtherApps:` to take focus;
    `show_main` and `apply_dock_policy` call it.
- **Bug found on the way**: "Show" (tray, hotkey, Dock click) quit the app. `update_core` decided
  `should_quit` from the window list taken before the update, so after Hide the list had no main
  window and the Show it had just handled looked like a closed main window. The decision now
  counts the windows the update itself opened or closed. Covered by
  `show_from_the_tray_reopens_main_without_quitting`; this was never exercised before because
  tray clicks had not been tried.

### About window

Built in `apps/cpui-bench` (`src/about.rs`, `App::about_ui`), checked on the running app.

- **Custom window** (menu "About Battle CPUI", `--state=about`): the app icon (`assets/icon`
  256 px PNG decoded with the `png` crate into a `cpui::Bitmap`, drawn with `ui.image`), name,
  version, build (`git` short hash and profile, from a small `build.rs`), the framework name and
  the pinned cpui revision (`build.rs` reads the `rev` from `Cargo.toml`, so the text cannot drift
  from the pin), three links (`ui.rich_text` with `link`; click runs `open <url>`), a scrollable
  credits and licenses area (`ui.scroll()`, libraries with their licenses, and the full OFL 1.1
  text of Allo and Obel Mono from `assets/fonts`), "Copy version info" (`ui.copy_text`) and Close.
- **Single instance**: `Ui::open_window` with the same `Window::named("about")` raises the open
  window, so a second click focuses it. Checked: the window count stayed at 2.
- **Not resizable**: `Options::resizable(false)`; System Events reports the zoom button disabled.
- **Esc and Cmd+W**: Esc is the `close_child` action, Cmd+W is a `close_window` action plus the
  File > Close Window item. Checked through System Events: Esc closed the About window and left
  the main window; Cmd+W (key) and File > Close Window (menu) did too.
- **Standard panel**: `orderFrontStandardAboutPanelWithOptions:` with name, version, build and
  copyright (`platform::show_standard_about`). Opt+click on the menu item opens it instead of
  the custom window: the menu handler reads `[NSEvent modifierFlags]` while it runs. Checked with
  `key down option` plus a menu click: an untitled `AXDialog` appeared and the custom window did
  not. The panel shows a generic folder icon because the binary is not in a bundle.
- **App menu names**: the items read "About Battle CPUI", "Hide Battle CPUI" and "Quit Battle
  CPUI" (muda's predefined Hide and Quit take a label). The bold name in the menu bar still reads
  `cpui-bench`: AppKit takes it from the process or bundle name, not from the submenu title. It
  should read "Battle CPUI" in the packaged `.app`; not checked yet.
- **Windows and Linux**: the menu is macOS only (KI-011), so the About window opens only from
  the `--state=about` flag there. A Help menu entry would need the in-window `Ui::menu_bar`.
- Tests: `about_content_names_the_pinned_framework_and_the_fonts`,
  `about_window_copies_version_info_and_closes` (clicks the buttons headlessly and reads
  `FrameOutput::clipboard` and `close_window`), `about_command_opens_one_window_...`.

### Dynamic tray icon

Built in `apps/cpui-bench` (`tray_anim.rs`, `tray.rs`, `work.rs`) on `tray-icon` 0.28.

- **While work runs** (the 10,000-row insert, the `items.json` fetch, "Fetch 100"; the Files
  window does not exist yet, so a file load has no hook): the eight frames of
  `assets/tray/macos/anim` play at 10 fps through `TrayIcon::set_icon_templated`, so the template
  flag is set again on every frame. The progress is the tray title (`42%`, `TrayIcon::set_title`,
  macOS only) and the tooltip (`cpui-bench: working, 42%`). When the work ends the busy badge
  stays for 2 s, then the idle icon returns and the tooltip goes back to the window state.
  A screenshot of the menu bar mid-run shows the bars with `28%` next to them, tinted white by
  the system (a lost template flag would draw them black on this dark bar), after an insert it
  shows the badge at 1 s and the idle icon at 3.5 s.
- **Progress is real**: the insert loop publishes rows written (`work::DB`), the fetch publishes
  body bytes over `Content-Length` (`work::HTTP`), "Fetch 100" uses requests answered. Statics
  keep the worker signatures unchanged.
- **The state machine** (`Anim::step`) is pure and unit-tested; `Ticker` is a thread that blocks
  until the animation starts, then calls `Waker::wake()` every 100 ms. This is the cpui-specific
  cost: `App::update` only runs on a wake, `tray-icon` is not `Send` (the icon must be updated on
  the main thread), and a wake makes cpui **redraw every window**. So the animation needs a timer
  thread and each tick also repaints the windows, even though nothing in them changed.
- **`--scenario=tray-anim`** (60 s by default, `--duration` overrides): a synthetic task with
  linear progress. One run on this laptop: 577 image updates in 60 s (9.62 per second), CPU 7.2 %
  of one core, RSS 121.6 MB at the start and +3.5 MB at the end (the growth includes decoding the
  eight frames on first use; not checked for a leak over a longer run), 578 frames (the redraws
  the ticks caused). `dropped_frames` is 0 by definition for passive scenarios. In a 12 s run the
  update rate was 9.67 per second, so the tick drifts about 3 % slow (a `recv_timeout` of 100 ms
  plus the update itself).
- No flicker seen in the two screenshots; a leak or flicker over a long run was not measured.

### Data grid

**Built in.** cpui ships `Ui::table(&columns, rows)` (`vendor/cpui/crates/cpui/src/ui/table.rs`,
1,300 lines with docs and tests): a fixed header row, a virtualized body (only visible rows are
declared), column widths (fixed or `w_fill`), per-column alignment, `sortable()` headers with an
arrow and keyboard activation, `resizable()` columns (drag the right edge, double click restores
the declared width, Left/Right on a focused edge), `selected(&mut Option<usize>)` or a multi
`selection`, Up/Down/PageUp/PageDown/Home/End and Enter, scroll-into-view of a changed
selection, and accessibility roles (`Table`, `Row`, `ColumnHeader`). What it does **not** do:
sort (the app sorts and tells the table with `Table::sort(&mut Option<Sort>)`; a click cycles
ascending, descending, none), column reorder, horizontal scrolling or column virtualization,
striping (KI-050), and a per-row context menu (the context menu attaches to the whole table; a
secondary click selects the row first, so the menu acts on the selection).

The app's grid (`src/grid.rs` 130 lines, the table block in `app.rs` about 70 lines, the sort
plumbing in `app.rs` about 90 lines, `data.rs` 120 lines): five columns (ID in Obel Mono,
right-aligned, Name, Category, Price right-aligned with two decimals, Created as `Jan 1, 2024,
02:11`) with the design spec's widths; cells use `TableRow::text` so the grid declares only the
rows that are on screen.

- **Sorting 100,000 rows off the UI thread**: `Source::Rows` holds `Arc<Vec<Row>>`, so the sort
  thread (`grid::spawn_sort`) reads the rows without copying them and sends back a `Vec<u32>`
  order. The table follows `order[view_row]`; the grid keeps showing the old order until the
  result arrives, so the UI never waits. A new query or a delete clears the order and, with a
  sort active, starts another. Header clicks arrive as `TableResponse::sort_changed()`; the
  scenario calls the same `start_sort`. `Row` stores its three text columns in one `String` with
  two offsets, so loading 100,000 rows still costs one allocation per row.
- **Resizing**: `Table::column_widths(&mut Vec<f32>)` keeps the widths; the `table-resize`
  scenario writes the Name width (240 to 480 px, linear, 1 s) into that vector before each frame
  is built, the same state a drag changes, because a windowed cpui app cannot synthesize a drag.
- **Scroll scenario**: `Table` does not expose its scroll area, so `scroll` moves the selection
  (2,000 rows per second, wrapping) and the table scrolls it into view; the old list used
  `scroll_to_row`. Same row rate, different mechanism.
- **Start state**: with `--db` the grid loads the first 10,000 rows at start (`LIMIT 10000`);
  "Load" brings in all rows. Without `--db` it shows 10,000 placeholder rows built while
  drawing (unit tests, startup and idle runs); with a database every row comes from `items`.
- Measured, one run each on this laptop (loaded machine, 60 Hz): `table-sort` by price over
  100,000 rows: sort thread 5.3 ms, new order visible 7.6 ms after the click; `table-resize`:
  61 frames in the 1 s resize, p50 16.67 ms, p95 17.1 ms, 0 dropped. `scroll` (10,000 rows):
  600 frames, p50 16.67 ms, p95 18.3 ms. Smoke values, not results.
- Tests: `grid_shows_the_five_columns_with_formatted_cells`,
  `clicking_a_header_sorts_off_the_ui_thread_and_again_reverses` (ascending, descending, none),
  `dragging_state_in_column_widths_resizes_a_column`, plus unit tests for the comparison, the
  date format and the row layout.

### Design spec (docs/design.md)

Applied in `apps/cpui-bench` and reviewed with light and dark screenshots of the main window, the
empty state, a child window, the Fonts window and the About window (captured with
`screencapture -o -x -l <WINDOW_ID>`, not committed).

- **Tokens**: `src/theme.rs` lays `assets/themes/light.json` and `dark.json` (embedded with
  `include_str!`) over `Theme::light()` and `Theme::dark()` through the public fields of `Theme`
  (colors, the 12/14/18/24 type scale, radii, row height) and `with_accent`; `Options::themes`
  installs them. 90 lines with two tests. Reading a theme file at run time and the system accent
  color are phase 2; the accent is the token's fallback color.
- **Layout**: 40 px title bar (product name in Allo Bold, search field centered between two equal
  flexible sides, `CPUI f4a1586` right), 44 px toolbar in three groups (8 px inside, 16 between),
  28 px rows and header, 28 px status bar with the progress bar only while work runs, minimum
  window 800×560. The row count moved from the title bar to the status bar.
- **States and text**: empty state (`ui.empty`), "No items match “q”.", the loading, loaded,
  inserting and fetching status texts, thousands separators, `59 ms` and `1.4 s` durations, update
  results, and two error banners (`ui.alert(..).danger()` with a button). "Choose Database…" opens
  cpui's file dialog (`FileDialog::open_file`, `ui.show_file_dialog`) and reloads from the file;
  "Try Again" repeats the fetch. The banners are shown from real errors (a failed query, a failed
  request), not tested by forcing one.
- **Windows**: children are `Window <n>` with a 32 px drag area, `Window n of 5`, `Opened in N ms`
  (request to first presented frame) and `Close`; the counter button is gone. Fonts has one row per
  font and weight (`Allo Regular` and so on); About has `Copy Version Info`; the tray menu is
  `Hide Battle CPUI` (the label follows the window state), `Open Window`, `Check for Updates…`,
  a separator, an `Options` submenu (`Hide from Dock` and `Keep Running When Closed`, both check
  items), a separator and `Quit Battle CPUI`. Menu bar labels follow docs/test-app.md item
  3 (`New Window`, `Load from DB`, `Insert 10k`, `Toggle Dark Mode`, `Reset Zoom`).
- **Deviations** (KNOWN_ISSUES): no alternating row background (KI-050), focus ring 3 px (KI-051),
  search field in the interface font (KI-010); the toolbar now wraps (KI-052, fixed). Not framework
  caused: Allo ships Regular, Medium and Bold only, so the "semibold" title uses Bold; the bold
  menu bar name is still `cpui-bench` until the app runs from the `.app` bundle.
- **No data without `--db`**: the grid starts empty (the empty state). Scenarios and unit tests
  that run without a database set `Config::placeholder` and get 10,000 generated rows, so
  `scroll` and the startup runs are unchanged.

## Packaging & distribution

Verdict: **external tool, documented, no first-party bundler**.

- "CPUI does not package apps itself." Desktop packaging uses `cargo-packager` (crabnebula-dev)
  (`vendor/cpui/docs/distribution.md:3-11`). Current `cargo-packager` release is 0.11.8 on
  crates.io.
- Formats: `.app` and `.dmg`, NSIS `.exe`, WiX `.msi`, `.deb`, AppImage, pacman
  (`vendor/cpui/docs/distribution.md:7-11,159,206-212,238-242`).
- Config: `[package.metadata.packager]` in `Cargo.toml` with `product-name`, `identifier`,
  `description`, `icons`, `before-packaging-command`, plus `[...macos] minimum-system-version`
  (`vendor/cpui/docs/distribution.md:92-155`). Command:
  `cargo packager --release --formats app,dmg` (`vendor/cpui/docs/distribution.md:138-147`).
- Vendor-reported sizes for the `dirsize` sample: `.app` 2.2 MB and `.dmg` 1.2 MB
  (`vendor/cpui/docs/distribution.md:146-148`). **Unverified**, measure in the bench.
- Signing and notarization on macOS: `signing-identity` in config, plus `APPLE_KEYCHAIN_PROFILE`, or
  `APPLE_API_KEY`/`APPLE_API_ISSUER`/`APPLE_API_KEY_PATH`, or
  `APPLE_ID`/`APPLE_PASSWORD`/`APPLE_TEAM_ID`. cargo-packager signs with the hardened runtime,
  notarizes and staples (`vendor/cpui/docs/distribution.md:171-204`). Windows signing uses
  `certificate-thumbprint` or `sign-command` (`vendor/cpui/docs/distribution.md:212-236`).
- Icons: the app icon (`.icns`, `.ico`, PNG sizes) goes in the packager config, and the window icon
  uses `Options::icon(Bitmap)` with the `png` feature (`vendor/cpui/docs/distribution.md:58-90`).
- Auto-update: CPUI has none. It points to `cargo-packager-updater`
  (`vendor/cpui/docs/distribution.md:668-669`).
- Flatpak: not mentioned, so **no**.
- Windows no-console flag: `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`
  (`vendor/cpui/docs/distribution.md:34-56`).
- Mobile has Xcode (XcodeGen) and Gradle templates in `tools/mobile-gallery`
  (`vendor/cpui/docs/distribution.md:292-300`). Mobile is out of scope here.
- Linux glibc floor is 2.28 and builds should happen on an old distro
  (`vendor/cpui/docs/distribution.md:265-290`).
- The vendor's own recommended release profile is `lto = "fat"`, `panic = "abort"`, `opt-level = 2`
  (`vendor/cpui/Cargo.toml:97-102`). The bench must use the shared profile from AGENTS.md instead
  (thin LTO, `opt-level = 3`).

## Platform support

| Platform           | Status                                                    | Evidence                                                                                          |
| ------------------ | --------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| macOS 13+          | Verified (vendor claim); primary target here              | `vendor/cpui/README.md:125-135`                                                                   |
| Windows 10+        | Verified (vendor claim)                                   | same                                                                                              |
| Linux glibc 2.28+  | Verified (vendor claim). X11 and Wayland both handled     | `vendor/cpui/docs/distribution.md:243-263`, `vendor/cpui/crates/cpui/src/platform/linux.rs:28-32` |
| iOS 16 / Android 8 | Experimental, simulator and emulator only                 | `vendor/cpui/docs/roadmap.md:7-17`                                                                |
| Web                | Compiles to wasm for the site, **not a supported target** | `vendor/cpui/docs/design.md:30-32`                                                                |

- Several features are limited on Wayland: `always_on_top` and window positioning are ignored
  (`vendor/cpui/crates/cpui/src/window.rs:229`, `vendor/cpui/crates/cpui/src/app.rs:617`).
- Linux dialogs need `zenity` or `kdialog`. Fonts are loaded through fontconfig
  (`vendor/cpui/docs/distribution.md:243-263`).
- On macOS the renderer uses native Apple code (display link, IOSurface, objc2)
  (`vendor/cpui/crates/cpui/src/platform/apple.rs:1-30`). Windows and Linux use `softbuffer`
  (`vendor/cpui/Cargo.toml:47`, `vendor/cpui/docs/design.md:91`).
- I only read the source for non-macOS platforms. Nothing was run in this research.

## Maturity

- License: Apache-2.0. The name and logo are trademarked, so a fork must be renamed.
- Age and activity: created 2026-11-28, 4 releases in 6 days, 30+ commits per busy day (GitHub API).
  Contributors: chenyme (59 commits), CPU-JIA (19), a few others. About 34 open issues.
  Essentially two active authors, a bus-factor risk.
- Release process: every merge into `main` creates a tag and a draft release
  (`vendor/cpui/.github/workflows/release.yml:1-9`), and publishing the draft uploads to crates.io.
- Versioning policy is documented (0.minor may break, `vendor/cpui/docs/versioning.md`).
  Sources of friction are unreleased main features, as noted above.
- Docs: a good set of guides (`vendor/cpui/docs/*.md`, mirrored at <https://cpui.io>), and doc tests
  for every guide (`vendor/cpui/crates/cpui/src/lib.rs:55-110`). Public items require docs
  (`vendor/cpui/Cargo.toml:73-75`, workspace lint `missing_docs = "warn"`). Chinese translations
  exist.
- Examples: `hello`, `gallery`, `catalog`, `list`, `canvas`, `icons`, `theme`, `windows`, `overlay`,
  `i18n` in `vendor/cpui/crates/cpui/examples/`.
- Widgets: 40+, including table, tree, virtual list, select, dialogs and menu bar
  (`vendor/cpui/README.md:37,55-75`).
- crates.io: `cpui` 0.1.3 and `cpui-render`, `cpui-icons`, `cpui-notify` (same version). About 380
  downloads in total at research time.
- Vendor performance claims (27 MB idle, 0.2 ms per frame for a 100k-row list) come from the
  vendor's own M4 Pro run (`vendor/cpui/docs/performance.md:3-5,16-31`). The comparison tables
  against iced, Slint, egui, Rune and GPUI are not reproducible from the repo. They are
  **unverified** and will be re-measured in this bench.
- Text rendering is custom. CJK support is a stated strength, but IME on Linux and other edge
  areas are unverified.
- No text selection or rich editing guarantees were checked.

## Notes for the bench app

### Dependency block

```toml
[dependencies]
cpui = { git = "https://github.com/DEEIX-AI/cpui", rev = "f4a1586cfb76d04543f7b0e1c56543852edfc572" }
rusqlite = { version = "=0.43.0", features = ["bundled"] }  # pin per AGENTS.md; 0.43.0 is crates.io max_stable at research time
tray-icon = "0.28"      # external, needed for the tray; verify the exact version at build time
# image decoding for the tray icon: use the `png` crate, or tray_icon::Icon::from_rgba
```

Rust is 1.89 or newer (edition 2024). A macOS app bundle is only needed for `cpui-notify`, which is
not used here.

### App skeleton (main-only API)

```rust
use cpui::{App, AppControl, Options, Ui, Window};

impl App for Bench {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.drain_channel();                       // try_recv on the mpsc Receiver
        if ui.window() == Window::MAIN { self.main_ui(ui) } else { self.child_ui(ui) }
    }
    fn update(&mut self, app: &mut AppControl<'_>) { /* tray messages, first-frame mark, quit-with-parent */ }
}
fn main() -> Result<(), cpui::Error> {
    cpui::run(Options::new("bench").size(1024, 768), Bench::new())   // run_in_background if tray hide must keep the app alive
}
```

### Child windows (up to 5)

- Button: `ui.button("Open child").clicked()` then
  `ui.open_window(Window::named(("child", n)), Options::new("Child").size(400, 300))`. Track `n`
  in the app struct and stop at 5.
- Child body: `if ui.window() != Window::MAIN { ... ui.close_window() }`.
- Closes with parent: in `App::update`, `if !app.windows().contains(&Window::MAIN) { app.quit(); }`.
  This fires after the main window closes (`vendor/cpui/crates/cpui/src/app.rs:176-188`).
- Optional "on top": `.always_on_top(true)` on the child's `Options`. It is global, not
  parent-relative. Record modal as "no".
- The multiwindow scenario can call `app.open_window(...)` five times from `update`, or from `ui`
  on a timer driven by `ui.request_repaint()`.

### 10,000-row list

```rust
ui.list(self.rows.len()).row_height(24).fill().show(|ui, i| {
    let r = &self.rows[i];
    ui.text(format_args!("{} {}", r.id, r.name));
});
```

- Needs a fixed row height. Only visible rows plus about one screen on each side are built
  (`vendor/cpui/crates/cpui/src/ui/list.rs:19-36,105-115`).
- Programmatic scroll for the scenario:
  `let list = ui.list(..).show(..); ui.scroll_to_row(&list, row);`
  (`vendor/cpui/crates/cpui/src/ui/list.rs:135`).
- Keep the redraw loop alive with `ui.request_repaint()`, which redraws at the display refresh
  rate (`vendor/cpui/crates/cpui/src/ui.rs:845`).
- Row content must be cheap (short strings). `format_args!` avoids allocation.
- Reference: `vendor/cpui/crates/cpui/examples/list.rs` (100,000 rows).

### Background work and SQLite

- No built-in executor or async runtime (`vendor/cpui/docs/guide.md:380-383`). The documented
  pattern is **thread plus `std::sync::mpsc` plus `Waker`** (`vendor/cpui/docs/guide.md:380-425`).
  Get the waker with `ui.waker()` or `app.waker()`, which is `Send + Sync + Clone`
  (`vendor/cpui/crates/cpui/src/app.rs:292-327`).
- Pattern for the bench: open `rusqlite::Connection` on a `std::thread::spawn`ed worker (or one
  long-lived worker with a command channel), send `Vec<Row>` batches over an `mpsc::Sender`,
  call `waker.wake()` after each batch. The app drains `Receiver::try_iter()` at the top of `ui`
  or in `update`. `wake()` runs `update` and then redraws every window
  (`vendor/cpui/crates/cpui/src/app/runner.rs:360-364`).
- For streaming "first rows visible", send the first chunk (for example 200 rows) early, then the
  rest, and call `wake()` for each.
- Search: send the query string to the worker on every `text_input(..).changed()`. Drop stale
  results by tagging requests with a sequence number. Time from keystroke to list update is
  `Instant` at `changed()` until the batch is applied.
- Write: "Insert 10k" spawns a thread with one transaction, then wakes the UI.
- Loading state: `ui.button("Load").loading(bool)` exists (used in the guide example).
- Do not do blocking I/O inside `ui` or `update`: they run on the main thread, which is the draw
  thread.
- Rendering uses its own helper threads for pixel work
  (`vendor/cpui/crates/cpui-render/src/parallel.rs:1-20`). This may add CPU load during stress runs.

### Cold start / first frame

- CPUI exposes **no first-frame callback**. Options, best first:
  1. `App::update` first call (main only). The startup `update` runs at the end of
     `resumed`, after `create()` has already drawn the first frame and called `set_visible(true)`
     on macOS and Windows (`DRAW_ON_CREATE`, `vendor/cpui/crates/cpui/src/platform.rs:442-445`,
     `vendor/cpui/crates/cpui/src/app/runner.rs:232-237,395-427`,
     `vendor/cpui/crates/cpui/src/app/view.rs:419-427`). Record
     `Instant::now() - process_start` there, print `FIRST_FRAME_MS=..`, then `app.quit()`.
     On Linux the first frame is drawn on a later redraw request, so this proxy is early there
     (unverified).
  2. `CPUI_TRACE=1` prints `cpui: first frame drawn at N ms` and `cpui: window shown at N ms`
     to stderr, measured from `Runner::new`, so after process start and runtime init
     (`vendor/cpui/crates/cpui/src/app/view.rs:122-135,395-427`,
     `vendor/cpui/crates/cpui/src/app/runner.rs:81-83`). The vendor's own benchmark parses
     `cpui: window shown at` (`vendor/cpui/tools/cpui-bench/src/main.rs:484-486`). The log format is
     explicitly **not covered by semver** (`vendor/cpui/docs/versioning.md:37`).
  3. `hyperfine` over `--exit-after-first-frame` (wall time from process start). Start the clock
     with `std::time::Instant` at the top of `main`, and say so in the report, because it
     excludes dynamic linking and `exec`.
  - First call of `App::ui` happens before the frame is drawn and presented, so it
    underestimates.
- State clearly in the results that each framework's "first frame" is defined differently.

### Frame-time measurement

- There is no per-frame timing callback in a real window. `FrameOutput` has `drawn`, `damaged` and
  `repaint` but no duration (`vendor/cpui/crates/cpui/src/context.rs:150-162`).
- Use `Instant` deltas between successive `App::ui` calls on `Window::MAIN` while
  `ui.request_repaint()` drives continuous redraw. `ui` can run more than once per frame
  ("a frame is rebuilt until it settles", `vendor/cpui/docs/design.md:55-57`), so count one sample
  per tick. The sample excludes the present step, so note it as a limitation.
- Alternatively, CPUI's host layer (`Context`, `Offscreen`) can time frames headlessly
  (`vendor/cpui/crates/cpui/src/lib.rs:41-46`). That is what the vendor's `cpui-bench` does, so it
  would not be comparable to windowed numbers from the other two frameworks.
- Dropped-frame accounting is not available. Estimate from deltas above 1.5x the refresh interval.
- An idle window draws nothing (0 frames in 5 s per vendor, `vendor/cpui/docs/performance.md:38`).
  This matters for the idle CPU metric, so do not call `request_repaint` during the idle scenario.

### Pitfalls

1. **Version drift**: git `main` is not crates.io 0.1.3. Pin the rev exactly and record it in the
   report. Rebuilding against a later `main` may break the API.
2. `update`, `run_in_background` and `AppControl` do not exist on crates.io 0.1.3.
3. No tray, no hide or show, no modal, and no parent relation. Record these as gaps and do not
   fake them. Closest approximations: external `tray-icon`, Hide as close of the main window
   (needs `run_in_background`), `always_on_top` as a global flag.
4. `App::ui` runs for **every** window. Anything that mutates shared state per frame (draining the
   channel, incrementing counters, timing) must be idempotent or guarded by
   `ui.window() == Window::MAIN`.
5. Child window UI state is keyed by `Window`. Reopening a closed window starts with fresh scroll
   and focus state.
6. The list needs a uniform row height. The 100k-row list is virtual, but data must be in memory
   (`Vec`). For 100,000 rows from SQLite hold them in a `Vec<Row>` in the app state.
7. `Options::keymap` is only used for the main window
   (`vendor/cpui/crates/cpui/src/app.rs:440-441`).
8. macOS: `cpui-notify` and some features need an app bundle. A bare binary is fine for the
   benchmarks.
9. CPU rendering is cheap at 1024x768 but redraws scale with window area. Pointer movement keeps
   the window redrawing and holds extra buffers (about 43 MB peak vs 27 MB idle per vendor,
   `vendor/cpui/docs/performance.md:56-58`). Keep the mouse still during the idle runs.
10. The vendor release profile uses `panic = "abort"` and fat LTO. The shared bench profile does
    not, so binary size will differ from the vendor numbers.
11. The vendor claims verified platform status; every runtime claim above that I did not run is
    marked unverified. Nothing in `vendor/cpui` was built or executed (only `cargo tree`, which
    reads metadata).

## Bench app implementation

Built 2026-12-04 in `apps/cpui-bench` on cpui `f4a1586cfb76d04543f7b0e1c56543852edfc572`. Every
dependency is pinned with `=x.y.z`; `Cargo.lock` is committed. Numbers below come from one noisy
laptop session (other agents were building at the same time), so treat them as smoke-test values,
not results. The tester re-measures.

### Layout and size

| File                                                          | Role                                                                           |
| ------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| `src/app.rs`                                                  | `Bench` state, `App` impl, main/child/fonts/settings windows, command dispatch |
| `src/scenario.rs`                                             | `--scenario` state machines and the `--state` screenshot runner                |
| `src/db.rs`, `src/http.rs`, `src/update.rs`                   | worker threads (SQLite, `ureq` pool, updater)                                  |
| `src/cmd.rs`, `src/menu.rs`, `src/tray.rs`, `src/hotkey.rs`   | commands, native menu, tray, global hotkey                                     |
| `src/platform.rs`                                             | `objc2` helpers (traffic lights, minimize, vibrancy, window number)            |
| `src/metrics.rs`, `src/cli.rs`, `src/fonts.rs`, `src/data.rs` | shared plumbing                                                                |

Release binary (shared profile, stripped): 10,643,984 bytes. `cargo tree --prefix none -e normal |
sort -u | wc -l`: 254 lines. Rust in `src/` is about 4,360 lines, of which 425 are tests.
Cold release build from scratch (all dependencies, including `cargo bloat` build): 61 s on this
machine. Incremental release build after touching `src/app.rs`: about 17 s. `cargo test --release`
needs 19.8 s wall including the test build and runs in 0.47 s.

### Metric definitions

- **FIRST_FRAME_MS**: milliseconds from process start to the first `App::update` call. The kernel
  start time comes from `proc_pidinfo(PROC_PIDTBSDINFO)` (microsecond resolution; `start_basis`
  reads `process_start` in the JSON). It falls back to `main()` entry elsewhere. cpui runs the
  startup `update` at the end of `resumed`, after `create()` has drawn and shown the first frame
  (`runner.rs:395-427`, `view.rs:419-427`), so this is "first frame presented". Quiet-machine
  runs gave 117 to 130 ms; runs under load gave 230 to 590 ms.
- **Frame time**: interval between the display ticks that follow consecutive painted frames of the
  main window while a recording runs; two draws before one tick are one frame (KI-176). A heartbeat
  `custom_area` (96x8 px, always redrawn) gets an `App::paint` callback just before presentation.
  **`paint` runs once per damaged rectangle**, so a frame calls it two or three times (my first
  version counted 709 "frames" for 237 real ones). The fix: count one frame per distinct
  `Ui::elapsed()` value, which is fixed for all passes and paints of a frame (`context.rs:855-864`).
- **Dropped frame**: interval above 2x the nominal refresh interval of the main display, read from
  `CVDisplayLinkGetNominalOutputVideoRefreshPeriod` (60 Hz fallback). The JSON carries
  `refresh_hz` and, as an extra, `dropped_threshold_ms`.
- Percentiles use nearest rank. RSS comes from `task_info(MACH_TASK_BASIC_INFO)` in-process; CPU
  from `getrusage`.

### Scenarios (one JSON line each, schema 1)

Every scenario prints the common fields of `docs/scenario-schema.md` (`key`, `scenario`, `schema`,
`first_frame_ms`, `rss_bytes`, `cpu_percent`, `window_ms`, the frame fields, `refresh_hz`, `notes`)
plus its own. `scripts/check-schema.sh` passes on one run of each of the ten.

| Scenario          | Trigger and window                                                                                          | Own fields                                                                                                  |
| ----------------- | ----------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `idle`            | window starts 5 s after the first frame, lasts `--duration`; a timer thread wakes the loop at both ends     | `duration_s`, `rss_at_window_start_bytes`                                                                   |
| `scroll`          | after 1 s settle, `scroll_to_row` at 2,000 rows/s over the 10,000 rows, wrapping, for `--duration`          | `rows`, `rows_per_s`, `duration_s`                                                                          |
| `multiwindow`     | after 1 s settle, five children one after another; each timed from the request to its first presented frame | `children`, `open_ms_each`, `open_ms_total`, `rss_before_bytes`, `rss_after_bytes`, `vibrancy_applied`      |
| `db-load`         | click Load; window ends at the first presented frame after the last chunk                                   | `rows`, `query_done_ms`, `rows_visible_ms`, `all_rows_visible_ms`, `query_ms`                               |
| `db-search`       | load, 1 s settle, then type `alpha-00` one character at a time, no debounce, 100 ms between keystrokes      | `keystrokes`, `query`, `key_to_visible_ms_p50`, `key_to_visible_ms_max`, `key_to_done_ms_p50`, `final_rows` |
| `db-write`        | click "Insert 10k"; ends at the first frame after the result status is applied                              | `rows_inserted`, `write_done_ms`, `rows_visible_ms`, `insert_ms`, `table_rows`                              |
| `http-load`       | click Fetch (`items.json`); ends when the rows are presented                                                | `rows`, `fetch_done_ms`, `rows_visible_ms`, `client`, `fetch_ms`, `parse_ms`, `bytes`                       |
| `http-slow`       | same with `?delay_ms=2000`                                                                                  | `delay_ms`, `fetch_done_ms`, `rows`, `client`                                                               |
| `http-concurrent` | click "Fetch 100" on 8 threads; ends at the first frame after the last answer                               | `requests`, `concurrency`, `all_done_ms`, `client`, `ok`, `failed`, `bytes`                                 |
| `update-check`    | click "Check for updates"; ends when the result is presented                                                | `check_ms`, `verify_ms`, `result`, `signature_valid`                                                        |

Definitions that differ from the first version of this app (the cause of KI-002):

- **Presented**: cpui has no present or frame-presented hook, and `App::paint` runs while the
  frame is drawn, before the present call (see "Presented-frame audit" below for the first
  version, which stopped the clock there). A frame's marks are still decided in the paint of a
  marker custom area (the 96x8 heartbeat in the main window, an invisible 1x1 per child), because
  that is where the app knows what the frame shows. Their time is the later of the start of the
  next main-window frame (the present call has returned) and the first tick of a free-running
  `CVDisplayLink` after the draw (the earliest the display shows it). GPUI's "next frame"
  callback is a tick of the same kind. `metrics::Vsync` runs the link only in scenarios other than
  `idle` and `tray-anim`, so idle CPU is unchanged.
- **`*_done_ms`** is stamped on the worker thread when the work ends (`Instant` inside the
  `QueryDone`, `Inserted`, `Items`, `Small` messages), not when the UI thread drains the message.
- **`*_visible_ms`** is the first painted frame after the message was applied. For db-load and
  http-load "rows visible" is the first chunk (200 rows for SQLite); `all_rows_visible_ms` is the
  last chunk.
- **Windows** are opened one at a time. The window of every scenario starts at the trigger and
  ends at the first frame that shows the result; frame and CPU fields cover exactly that window.
  Settle time is 1 s after the first frame (5 s for `idle`).
- A window with fewer than two frames has `null` frame intervals and a note. `idle` always has
  one or two frames, because the wake-up that starts the window redraws once.
- **No debounce**: the search box has none; each simulated keystroke starts its query at once.
- **update-check**: `signature_valid` is `true` or `false` only when the manifest announced a
  newer version, because only the download verifies the signature (KI-032). With `current.json`
  both `verify_ms` and `signature_valid` are `null`, with a note.
- Typing is simulated by setting the search string: a windowed cpui app cannot inject key events.
- Frame-time sample from one run on a loaded machine: scroll p50 16.67 ms, p95 18.31 ms, p99 28.32
  ms, 1 dropped frame in 599; db-load first rows visible 3.3 ms, all 100,000 in 52 ms; db-write
  done 37 ms, visible 39 ms; http-load done 19 ms, visible 30 ms; update-check 157 ms plus 110 ms
  verify. These are smoke values for the schema check, not results.

### Presented-frame audit (2026-12-05)

The quick benchmark showed `routes` warm p50 0.33 ms, cold max 4.6 ms, `db-load` rows visible
11 ms and `db-search` 6.5 ms, all under one 60 Hz frame (16.7 ms). A frame cannot reach the
display faster than that, so the mark was early.

- **Cause**: `mark_visible` ran in `App::paint` of the heartbeat. The heartbeat sits in the title
  bar, so its paint runs first in the paint pass, before the body (the new route) is rasterized,
  and the present call comes after the whole pass (`cpui-render/src/present/soft.rs:107-141`,
  softbuffer `present` or `present_with_damage`). The scenario also calls `navigate()` inside the
  same `ui` pass that builds the route, so the stamp came about one `ui` build plus the start of
  a paint after the trigger: 0.3 ms.
- **Step 1** (`0aa2581`): decide the marks at paint (what the frame shows) but stamp them at the
  start of the next main-window frame, after the present has returned. `layout-stress` keeps
  its `*_layout_ms` at paint time (`FrameInfo::drawn`). Result: table-sort 16.6 ms, layout leaf
  16.6 ms, but `routes`, `db-load` and `db-search` still read 1 to 5 ms. Those scenarios wake the
  loop from the app itself (`navigate()` and the worker waker both nudge it), so the next frame
  starts about 1 ms after the draw, not at a display tick: the present call has returned, but the
  display shows the frame at the next refresh.
- **Step 2** (`e4b7794`): time a frame at the later of that start and the first tick of an own
  `CVDisplayLink` after the draw (`metrics::Vsync`, `next_tick_after`; ticks are periodic, so the
  next one is computed from the latest tick and the refresh period). GPUI's "next frame"
  callback is a tick of the same kind (research/gpui.md), so the two now stop the clock the same
  way; Rune has a real presented callback. `routes` waits for the stamp before the next visit.
- **Limit**: both bounds are lower bounds on the present; the display-link tick has an unknown
  constant phase to the actual flip, and a frame that takes longer than one refresh to draw is
  timed from the next frame start. Pixels on screen cannot be observed from the app. Recorded as
  KI-140. Every scenario with a trigger-to-frame time says this in `notes`.
- **Not changed**: `db-load.rows_visible_ms` is the first chunk of 200 rows (the query streams),
  so it is below `query_done_ms` by design. `db-search.key_to_visible_ms` is that too, and can be
  under `key_to_done_ms_p50`.
- **Missed here, fixed on 2026-12-31** (KI-176): the frame intervals were the time between paints,
  so two draws before one tick counted as two frames; they are now the time between display ticks.
  The marks of the terminal scenarios and of the chart hover were still paint times, so the
  `term-*` values above and under "Terminal" and "Charts" are too low.

Before and after, median of 3 runs (`scripts/bench-scenario.sh --runs=3 --warmup=1`, results in
`results/tmp/cpui-check/`, not committed). Before is the quick benchmark
(`results/2026-12-05-quick`) where it has the scenario, else an earlier run of the same code in
`results/tmp/cpui-check`. The machine was also building another app during the "after" runs, so
worker times (`*_done_ms`) moved too; read the `visible` minus `done` gap, not the absolutes.

| Scenario and field                  | Before (paint) | Step 1 (next frame) | After (display tick) |
| ----------------------------------- | -------------- | ------------------- | -------------------- |
| `routes` warm p50 (ms)              | 0.33           | 1.0                 | 9.8                  |
| `routes` cold max (ms)              | 4.7            | 5.8                 | 11.6                 |
| `db-load` `rows_visible_ms`         | 11.2           | 5.0                 | 26.3                 |
| `db-load` `query_done_ms`           | 63.7           | 30.7                | 62.7                 |
| `db-search` p50 visible (ms)        | 6.5            | 5.2                 | 16.5                 |
| `table-sort` `rows_visible_ms`      | 29.5           | 34.6                | 42.3                 |
| `table-sort` `sort_done_ms`         | 27.1           | 28.8                | 28.7                 |
| `http-load` `rows_visible_ms`       | 21.2           | 34.9                | 34.0                 |
| `layout-stress` leaf visible (ms)   | 0.88           | 16.65               | 16.7                 |
| `layout-stress` first visible (ms)  | 2.7            | 28.7                | 29.7                 |
| `input-latency` key to frame p50    | 16.6           | 18.0                | 26.2                 |
| `textarea-type` key to frame p50    | 17.3           | 18.4                | 25.6                 |
| `editor-open` `open_visible_ms`     | 40.9           | 68.9                | 74.7                 |
| `csv-sort` `rows_visible_ms`        | 6.3            | 33.1                | 42.9                 |
| `file-watch` write to visible p50   | 14.0           | 25.5                | 33.2                 |
| `panic-bg` `error_visible_ms`       | 4.9            | 33.3                | 16.5                 |
| `term-resize` `resize_visible_ms`   | 3.8            | 7.2                 | 17.3                 |
| `term-flood` `drain_visible_ms`     | 132.1          | 117.3               | 144.5                |

`term-flood`, `md-load`, `chart-interact`, `images` and `csv-load` moved by less than their
run-to-run spread or are dominated by work much longer than a frame. All 25 scenarios that carry
a trigger-to-frame time passed `scripts/check-schema.sh` after the change.

### Patterns

- **Background work**: `std::thread` plus `std::sync::mpsc` plus `Waker::wake()`; no executor and
  no async runtime. SQLite uses one long-lived worker that owns the `rusqlite` connection; queries
  stream 200 rows first, then 5,000 per chunk, and an `AtomicU64` sequence number cancels stale
  queries. HTTP uses a fixed pool of 8 threads sharing one `ureq::Agent`; cancellation is a
  generation counter checked before each request and between 32 KiB body reads, because `ureq` has
  no abort handle (a request blocked on a slow server finishes first). The update check spawns a
  thread per click. Results are drained in `App::update`, which runs on every `wake()` before the
  windows redraw.
- **Closing with the parent**: `should_quit(windows, hidden_by_tray, dock_hidden)` quits when the
  main window is gone, the tray did not hide it and the app is not in tray-only mode; quitting
  closes the children.
- **Tray-only keeps running when the windows close**: with `dock_hidden` on, a closed main window
  (button, Cmd+W) closes the children and marks the app as hidden (tray item reads "Show"); the
  app-menu Quit does the same. cpui keeps running with zero windows because `update` is the
  owner of the quit decision (`run` with an overridden `update`). The app menu's Quit had to be
  replaced: muda's `PredefinedMenuItem::quit` calls `[NSApp terminate:]`, which exits before the
  app sees an event. It is now a normal item (id `app_quit`, `Cmd+Q`) that maps to `Cmd::QuitApp`;
  the tray's Quit (`Cmd::Quit`) still exits. Checked on the release binary with `--tray-only`
  (System Events): window close button, then pgrep (alive) and the tray item "Show Battle CPUI";
  tray Show opened a new `WINDOW_ID`; app-menu Quit closed the window and kept the process;
  tray Quit exited; without `--tray-only` the close button exited the process. Not driven: the
  Cmd+W and Cmd+Q key presses and File > Close Window, because an Accessory app never became
  frontmost under System Events (`frontmost` stayed false), so a key press could have gone to
  another app (KI-143). Dock-icon Quit also calls `terminate:`, but tray-only mode has no Dock icon.
- **Keep Running When Closed** (`settings.rs`, `Bench::keep_running`): `should_quit` takes
  `dock_hidden || keep_running`, so the same close path as tray-only applies in regular mode; only
  the app-menu Quit differs (`close_all` is set only when `dock_hidden`, otherwise it quits). cpui
  delivers the Dock click: `AppControl::reopened()` comes from an
  `applicationShouldHandleReopen:hasVisibleWindows:` method that cpui adds to winit's delegate
  (`crates/cpui/src/platform/apple/delegate.rs:46-70`), so no platform code was needed. The
  setting is a tray `CheckMenuItem` plus a Settings switch, saved to `<data>/settings.json`.
  Checked on the release binary in a hand-made bundle with a unique executable name (System Events
  picks the first process of a given name, so a second `cpui-bench` running on the machine made
  the first runs hit the wrong process): close button with `--keep-running` left the process and
  Dock icon, an `AXPress` on the Dock item opened a new `WINDOW_ID`, the tray checkbox flipped
  `settings.json` and its check mark, the saved value turned it on at the next start without the
  flag, app-menu Quit exited, and with the setting off the close button quit. A bare binary (no
  bundle) did not react to the Dock item, so the Dock check needs a bundle. The Settings switch
  was built but not clicked (KI-146).
- **Menu bar in tray-only mode**: an accessory app has no menu bar, so `Hide from Dock` now means
  accessory only while no window is open (`want_accessory(dock_hidden, open_windows)`). A window
  opening, counted from the window list plus what the update itself opens, switches the policy to
  regular and activates the app; the last close switches back (the update that runs after the
  close sees the empty list). `--tray-only` therefore starts regular (no Dock flash) and drops to
  accessory when its window closes. Each switch is logged with its reason. Checked by process id
  on the release binary: with `--tray-only` and the window open `background only` was false and
  `menu bar 1` had 7 items; after the close button `background only` was true and the process
  stayed alive; tray Show made it regular again.
- **Tray Options submenu**: `Hide from Dock` and `Keep Running When Closed` sit in an `Options`
  `Submenu` (muda) between two separators. Check marks still follow the state (`✓` read through
  System Events) and a click on the submenu item reaches the same command (`settings.json` changed).
- **Tray** (`tray-icon 0.28.0`): created inside the first `update`. Verified on macOS: the status
  item has a real screen rectangle after 5 s (`TrayIcon::rect()` gave `(2276, 0, 76, 78)`;
  right after creation it reads `(0, 2338, 76, 0)`, so poll later). Menu clicks, icon clicks and
  the global hotkey are not verified: nothing here can synthesize them. Show/Hide close and reopen
  the main window (cpui has no hide), which loses scroll position; app state survives.
  The icon is `assets/tray/macos/trayTemplate@2x.png`, decoded with the `png` crate and passed to
  `TrayIconBuilder::with_icon_templated` (scale 2, drawn at 18 pt). While a DB write or an HTTP
  fetch runs, `TrayIcon::set_icon_templated` swaps in `trayBusyTemplate@2x.png`; a screenshot of
  the menu bar shows the badge during `http-slow` and none when idle. Only the dark-looking menu
  bar was checked: switching the system appearance was not done. Windows and Linux use the
  colour PNGs (`tray-32`), unbuilt there. Tray state changes only reach `update` through
  `Waker::wake()`, so starting an action also wakes the loop once.
- **Fonts**: `FontSet.ui` and `.mono` hold the three weights as `FontSpec::Bytes`; Helvetica Neue
  and Menlo are `FontStack`s added to `FontSet::stacks` (`FontKind::Custom(0/1)`). The Fonts window
  draws each family at 400, 500 and 700.

### Where the research was wrong or incomplete

1. **Tray works** under cpui's winit loop on macOS (the research marked it unverified).
2. `cargo-packager-updater::check()` does **not** verify any signature. It fetches and parses the
   manifest. The signature is checked in `Update::download()` against the downloaded bytes. The
   bench therefore downloads the (8 KiB fixture) artifact after a positive check.
3. `paint` is not once per frame (see above), so "count `ui` calls or paint callbacks" in the
   research would over-count.
4. `AppControl` cannot be constructed outside cpui, so `App::update` cannot be unit tested with a
   window list; the app keeps the decision in plain functions.
5. `Options::fonts` is a public field and the struct update syntax works; `Options::keymap` and
   `integrated_title_bar` are builder methods.
6. `TextInput` cannot take a font (`text_input/editor.rs:67-69` hard-codes `Font::ui`), so the
   search box uses the interface font, not Obel Mono. This is a gap against the spec.
7. cpui has a real keymap and action system, an in-window menu bar, context menus, a
   `TitleBarInsets` API and an `integrated_title_bar` option. The research listed none of them.

### Gaps (not faked)

- Search box in Obel Mono: impossible with the public API (item 6 above).
- Parent-relative "always on top" and modal children: no API; children are normal windows.
- Native menu bar on Windows and Linux: `muda` needs an `HWND` or GTK window and cpui exposes no
  window handle. The in-window `Ui::menu_bar` would be the fallback; it is not implemented here.
- Edit menu items reaching the search box: Cut, Copy, Paste and Select All work (KI-012); Undo
  and Redo do nothing because `TextInput` has no undo.
- Global hotkey: wired, never pressed (another process held it). Tray menu clicks and menu key
  equivalents: exercised through System Events.
- Alternating row backgrounds and a 2 px focus ring: see KI-050 and KI-051. The wrapping toolbar
  (KI-052) was not a gap: `ui.flow()` wraps.
- Linux and Windows code paths: written to compile, never built or run.

### KI-001: crash at exit in `multiwindow`

`--scenario=multiwindow` died with SIGSEGV in about 1 run in 500 (two crash reports in
`~/Library/Logs/DiagnosticReports`, both with the same stack, both after the JSON line was
printed). The crashed thread is the main thread, inside `-[NSApplication run]`:

```text
objc_release  <-  object_cxxDestructFromClass  <-  _objc_rootDealloc  <-  -[NSResponder dealloc]
<-  -[NSView dealloc]  <-  -[NSFrameView dealloc]  <-  -[NSTitledFrame dealloc]
<-  -[NSThemeFrame dealloc]  <-  NSKVODeallocate  <-  autorelease pool drain
```

A strong instance variable of the frame view holds an address that is not mapped
(`0x5b6f32ae89d0`, `0x147af53cb3c8`). The class being destroyed is `NSGlassContentFrameView`, a
subclass of `NSThemeFrame` on macOS 26 and later. All `cpui-paint` threads were idle in
`pthread_cond_wait`, so it was not a race with painting. No `cpui-bench` frame is above
`NSApplication run`.

What was tried to reproduce it (all on the same binary, macOS 27.2.1, Apple silicon):

| Attempt                                                       | Runs | Crashes |
| ------------------------------------------------------------- | ---- | ------- |
| plain loop                                                    | 30   | 0       |
| loop with 6 busy processes                                    | 80   | 1       |
| 6 parallel workers with 4 busy processes                      | 300  | 0       |
| 3 parallel workers with 16 busy processes                     | 75   | 0       |
| `MallocScribble`, `MallocPreScribble`, `MallocGuardEdges`     | 30   | 0       |
| `libgmalloc` (guard page per allocation)                      | 27   | 0       |
| `NSZombieEnabled=YES`, grep for zombie messages               | 9    | 0       |
| shortened waits (150 ms instead of 1 s), 4 busy processes     | 400  | 0       |
| `--exit-after-first-frame`                                    | 300  | 0       |
| main window closed and reopened 150 ms apart (tray Hide/Show) | 450  | 0       |

So window creation and destruction on their own are fine, and so are our `objc2` helpers during
those 450 cycles (`fit_traffic_lights` runs on every cycle). The crash needs the whole exit path
with six windows. It is rare enough that a before and after comparison of code variants is not
practical (about 2,000 runs per variant).

Mitigation: the app now quits with `std::process::exit(0)` after `shutdown()` and the JSON line,
so winit never drops the windows. Nothing is lost: SQLite transactions are atomic, and the OS
closes windows and removes the status item. The check that this works is a soak of 500 runs of
the fixed binary.

Result of the soak (`0f59a4e`, 500 sequential `--scenario=multiwindow` runs of the
fixed binary): 498 clean exits. The other two runs ended with status 137 because the run was
killed by hand to clear the screen for a UI check, not by a crash. At the observed rate of about
one crash in 500 runs of the old binary, 498 clean runs are weak evidence (the chance of seeing
none by luck is about 37 %), so the entry stays at `workaround`, not `fixed`.

Whether this is a winit/cpui teardown bug or an AppKit bug on the macOS 26+ glass frame is not
decided. The gap counts against the stack as a whole: a bench app has no way to run the normal
`app.quit()` path 500 times in a row without risking a crash.

## Fonts

- Allo static `.otf` (CFF) loads: `swash`/`skrifa` read `CFF` outlines (`font/face.rs:230` lists
  `glyf`, `CFF `, `CFF2`, `sbix`, `CBDT`). No fallback to `AlloVariable.ttf` was needed.

- Weights: listing Regular, Medium and Bold as three `FontSpec::Bytes` lets cpui find the other
  weights as siblings among the listed bytes (`font/weight.rs:12-90`). The test
  `embedded_fonts_load_and_weights_differ` renders one line per weight and compares the ink:

  | Font                    | Regular | Medium  | Bold    |
  | ----------------------- | ------- | ------- | ------- |
  | Allo (embedded)         | 300,458 | 351,660 | 449,748 |
  | Obel Mono (embedded)    | 318,069 | 340,914 | 390,679 |
  | Helvetica Neue (system) | 293,649 | 367,752 | 436,251 |
  | Menlo (system)          | 320,962 | 342,289 | 458,625 |
  | platform UI font        | 280,654 | 334,101 | 438,463 |

  All three weights differ for every family. Whether Medium is a real face or derived is not
  checked.

- System fonts by name work (`FontSpec::Name`, CoreText resolves family and PostScript names;
  `font_path.rs:24-33`).

- Fallback: missing glyphs (CJK, arrows in the sample line) use the platform fallback list; the
  Fonts window sample includes `日本語` and an arrow. Not inspected pixel by pixel.

- Cost: the six files add 1,577,980 bytes to the binary. Startup delta (10 runs each, loaded
  machine): median 317 ms with embedded fonts and 302 ms with `--no-embedded-fonts`, inside the
  noise. Font files are mapped lazily, so the tester should repeat this on a quiet machine.

## Testing

The framework ships a headless test layer, and it is public: `cpui::Context` (interface state),
`cpui::Offscreen` (a CPU image target) and `cpui::Input` (pointer, keys, text, scroll fields).
`Offscreen::new` is documented as "drawing into memory without a window"
(`offscreen.rs:1-35`); `Context` "needs no window: tests drive it with an `Offscreen`"
(`context.rs:203-237`). The accessibility tree (`Context::accessibility()`, `accesskit` re-export)
is the way to find widgets, as cpui's own integration tests do (`tests/integration/common.rs`).
cpui's repository has about 60 integration test modules built this way.

- **Headless**: yes. Nothing in these tests creates a winit window, event loop or display
  connection. The only machine dependency is a system font for `Offscreen::new`.
- **Simulated input**: set `ctx.input.pointer`, `pressed`/`released`/`down`, `scroll`, `text`,
  `keys` and `shortcuts`, then call `ctx.frame(&mut target, &mut app)`. Press and release take a
  frame each.
- **Async work**: nothing is built in. The tests run `update_core` (what the framework calls on a
  wake) and a frame in a loop until the worker result arrives (5 s timeout).
- **Snapshots**: `Offscreen::snapshot()` returns ARGB pixels. The font test uses it to measure ink.
- **Gotchas**: `Context::new` starts with an empty keymap, so actions silently do nothing until
  `ctx.set_keymap(..)`; actions are triggered by `input.shortcuts`, not `input.keys`; labels of
  text nodes sit in `Node::value()`, buttons use `label()`. `Context::set_windows` is needed for
  window-aware UI.

Result in `apps/cpui-bench/src/tests.rs` (425 lines, 14 tests; 7 more unit tests live in `cli.rs`
and `metrics.rs`): 18 pass in total and 3 are `#[ignore]` with reasons (`AppControl` has no public
constructor; tray and menu clicks cannot be synthesized; Edit-menu responder actions need a real
responder chain). Required cases:

| Case                                                  | Status                                                                              |
| ----------------------------------------------------- | ----------------------------------------------------------------------------------- |
| filter results for a query                            | passes against a real SQLite file                                                   |
| insert updates the count                              | passes (+10,000 rows)                                                               |
| click "Open child" opens a window                     | passes (`FrameOutput::open_windows`)                                                |
| closing main closes children                          | passes through `should_quit` and `update_core`; the `AppControl` version is ignored |
| typing in the search box filters the list, DB awaited | passes                                                                              |
| scrolling renders row 9,999                           | passes (real `input.scroll`)                                                        |
| headless                                              | yes, see above                                                                      |

`cargo test --release`: 19.8 s wall from a built app (compile of the test profile dominates), 0.47 s
of test run.

## Window customization

| Capability                                             | macOS                                                                                                | Windows                                    | Linux                                        | Evidence                                                                                                                                         |
| ------------------------------------------------------ | ---------------------------------------------------------------------------------------------------- | ------------------------------------------ | -------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| Custom title bar (native bar hidden, content under it) | built in: `Options::integrated_title_bar`                                                            | system bar kept, zero insets               | system bar kept                              | `app.rs:734-752`, `view.rs:342-350` (`titlebar_transparent`, `fullsize_content_view`, `title_hidden`)                                            |
| Bar drags the window, double click zooms               | built in: `Container::drag_window()`; follows the system double-click setting                        | built in (maximize)                        | built in                                     | `container.rs:469`, `640-646`, `apple/title_bar.rs:104-129`                                                                                      |
| Traffic lights kept                                    | built in; `Ui::title_bar_insets()` reports the space they take                                       | n/a                                        | n/a                                          | `apple/title_bar.rs:57-101`                                                                                                                      |
| Traffic lights repositioned for a 40 px bar            | needs `objc2`: cpui only measures them                                                               | n/a                                        | n/a                                          | `platform.rs` here, verified by screenshot                                                                                                       |
| Frameless window                                       | built in: `Options::decorations(false)`                                                              | built in                                   | built in                                     | `app.rs:633-652`                                                                                                                                 |
| Custom close button                                    | built in: `Ui::close_window()`                                                                       | built in                                   | built in                                     | `window.rs`                                                                                                                                      |
| Custom minimize button                                 | **no cpui API**; needs `objc2` (`miniaturize:` on the window found by title)                         | unverified                                 | unverified                                   | `grep minimi crates/cpui/src` finds only internals                                                                                               |
| Transparency                                           | built in: `Options::transparent` (frame drawn twice, whole when anything changes; for small windows) | built in (bitmap window, no decorations)   | needs a compositor on X11; opaque on Wayland | `app.rs:653-673`                                                                                                                                 |
| Rounded corners                                        | draw them: rounded container over a transparent window                                               | same                                       | same                                         | `child_ui` here                                                                                                                                  |
| Translucent fill                                       | built in: colors with alpha (`Color::alpha`)                                                         | same                                       | same                                         | `child_ui` here                                                                                                                                  |
| Vibrancy / blur                                        | **not built in**; needs `objc2` (`NSVisualEffectView` behind the content view)                       | unverified                                 | unverified                                   | `platform.rs::add_vibrancy` returned success for 5 of 5 children; the backdrop is not visible in window-only captures, so the look is unverified |
| Window shadow                                          | cpui turns the system shadow **off** for transparent windows                                         | n/a                                        | n/a                                          | `view.rs:352` (`with_has_shadow(!transparent)`)                                                                                                  |
| Min/max size, always on top, fullscreen                | built in (`Options`, `Ui::set_always_on_top`, `set_fullscreen`)                                      | built in; always-on-top ignored on Wayland | same                                         | `app.rs:400-440`                                                                                                                                 |
| Light/dark follows the system, live                    | built in: `Appearance::System`, desktop settings watcher                                             | built in (registry)                        | built in (portal/XSETTINGS)                  | `runner.rs` `Event::Settings`; a live OS switch was not tried, `set_appearance(Dark/Light)` was (screenshot)                                     |
| Theming                                                | `Theme` structs, `Options::themes`, `Ui::set_theme`                                                  | same                                       | same                                         | `theme.rs`                                                                                                                                       |
| Custom cursors                                         | standard `CursorIcon` set only; no image cursor API found                                            | same                                       | same                                         | `input.rs:187`                                                                                                                                   |

Windows and Linux rows come from reading source only.

## Application menu

- **In-window**: built in. `Ui::menu_bar()`, `Ui::menu(..)`, `menu_item(..).action(..)` (shows the
  key of the action), `menu_separator`, `Ui::context_menu(&Response)` (`ui/menu_bar.rs`,
  `ui/menu.rs`, `ui/popup.rs:184`). Row context menu in the app uses this: Copy Name, Copy as
  JSON, Delete Row, one per visible row.
- **Native macOS menu bar**: not built in. winit installs a default app menu; cpui only hooks
  `applicationShouldTerminate` and Dock reopen (`apple/delegate.rs`). The app builds the full menu
  with `muda` 0.22.1 (the crate behind `tray-icon`, reached as `tray_icon::menu`): app-name menu
  (About, Check for Updates, Settings, Services, Hide, Hide Others, Show All, Quit), File (Open
  child, Load, Fetch, Insert 10k, Recent with 3 relabelled entries, Close Window), Edit, View
  (checkmark Dark Mode, Fonts, zoom, full screen), Window, Help. `init_for_nsapp`,
  `set_as_windows_menu_for_nsapp` and `set_as_help_menu_for_nsapp` run inside the first `update`.
  A screenshot shows `cpui-bench File Edit View Window Help` in the menu bar.
- `muda` keeps **one process-wide event handler**, shared by the tray menu and the menu bar; both
  produce the same `Cmd` values over an `mpsc` channel and `Waker::wake()`.
- Dynamic state: Insert is disabled while a write runs, the Dark Mode check follows the theme,
  Recent entries are rewritten. `AppMenu::sync` compares against the last state before touching
  AppKit.
- Accelerators come from the effective cpui keymap (`cmd::accelerator`), so `--keymap` changes them.
  Verified by unit test, not by looking at the menu.
- **Edit actions in the search box** (KI-012, solved except Undo/Redo): the predefined items send
  `cut:`, `copy:`, `paste:`, `selectAll:` to the first responder, which is winit's view
  (`AccessKitSubclassOfWinitView`). cpui's view implements none of them and cpui handles the
  same operations as key events (`input.rs:556-560`, `editor.rs:503-523`). Before the fix, a menu
  click did nothing (a beep) while the keyboard shortcut worked. The app now adds the four
  selectors to the view class with `class_addMethod` (`platform::install_edit_actions`, the same
  trick cpui uses for `mouseDownCanMoveWindow`, `apple/title_bar.rs:28-48`). Each implementation
  builds an `NSEvent` Cmd+X/C/V/A (key down and up) and calls `keyDown:` and `keyUp:` on the view,
  so winit emits the same `KeyboardInput` as a real key press and cpui decides: the focused text
  input cuts or copies its selection, otherwise the app action runs (Cmd+C copies the selected
  row). A thread-local flag stops recursion. Checked through System Events on the running app
  (clipboard set to `zzz` first): Edit > Select All highlighted the text, Copy put `alpha` on the
  clipboard, Cut put `alpha` on the clipboard and emptied the box (the list went back to 100,000
  rows), Paste restored it and re-filtered. The Cmd+X key through the menu's key equivalent also
  reaches the new method. **Undo and Redo do not work**: cpui's `TextInput` has no undo stack
  (`grep -i undo` over `crates/cpui/src` finds only docs), so there is nothing to call. The items
  stay in the menu, unanswered.
- System-added Edit items (AutoFill, Emoji, Dictation), the Windows list and the Help search field
  come from AppKit when the menus are registered; not inspected.
- Per-window menus: macOS has one app-wide menu; the in-window `menu_bar` is per window.
- Windows and Linux: `muda` needs `init_for_hwnd` or a GTK window, and cpui exposes no window
  handle (no `window_handle` in `ui.rs`, `window.rs`, `app.rs`). A native bar is impossible
  without patching cpui; a custom-drawn `Ui::menu_bar` is the route, and it sits inside the
  content, so it coexists with a custom title bar. Not implemented in the bench.

## Keyboard shortcuts

- **Built in**: `cpui::actions!` enums, `Keymap::bind`, `Shortcut::parse` (`mod-shift-o`, `mod` is
  Command on macOS and Ctrl elsewhere), `Ui::action(a)`, `set_action_enabled`, `trigger`,
  `key_for`, `Keymap::with_overrides(text)` and `to_text()` (`action.rs:162-360`,
  `guide.md:555-590`). Buttons and in-window menu items bound with `.action(..)` show the key and
  disable with the action.
- **Which wins**: keys the focused widget handles never reach actions (typing, Home/End and
  Cmd+A in the search box; `guide.md:578-581`). The list actions (Up, Down, Home, End, Enter) are
  therefore dead while the search box has focus, which is the wanted behaviour.
- **List navigation**: actions in `cmd.rs` move `selected`, then `scroll_to_row` keeps it in view;
  Enter opens the row in a child; Cmd+C copies it. A test drives End and Up through
  `input.shortcuts`.
- **Escape** closes the focused child (`ui.action` runs per window).
- **Tab / Shift+Tab**: cpui handles Tab in `context.rs:1172`; not separately tested here.
- **Chords**: not built in. `mod-k` then `mod-t` is two actions: the second one is enabled only
  for two seconds after the first (`set_action_enabled`), so Cmd+T does nothing otherwise.
- **Runtime rebinding**: `--keymap=<file.json>` holds `{"action": "shortcut"}` or an array; the
  app rewrites it into cpui's `name = key, key` text and calls `with_overrides`. Problems print on
  stderr. Unit test covers it; the file is read once at startup.
- **Global hotkey**: external `global-hotkey` 0.11.0, Ctrl+Opt+Cmd+; (semicolon, `Code::Semicolon`;
  it was Ctrl+Opt+Cmd+B until another app held that), toggles the main window by closing and
  reopening it. Registration succeeded and System Events `key code 41` with control, option and
  command down closed the window and, pressed again, opened it (checked by window count; the app
  itself was frontmost, not another app).
- **Layout independence**: shortcut keys are characters (`KeyCode::Char`, `input.rs:595-605`),
  so bindings follow the typed character. Behaviour on AZERTY or Dvorak is unverified.

## HTTP fetch

cpui has no HTTP client (no `reqwest`, `ureq` or `hyper` in any cpui `Cargo.toml`). The app uses
`ureq` 3.5.2 with default features (rustls) on 8 threads, as the spec asks. Results flow back
through `mpsc` and `Waker::wake()`. Progress is a counter drawn with `ui.progress`. Cancellation
is cooperative (see Patterns); closing the main window drops the handle, which bumps the
generation. There is no per-request abort in `ureq`, so a request waiting on the server cannot be
cut short.

## Application update

`cargo-packager-updater` 0.2.3, as the cpui docs recommend (`docs/distribution.md:668`). It
needs `reqwest` (blocking, rustls with native roots), which brings `hyper`, `tokio` and a second
rustls stack next to `ureq`. `scripts/update-fixtures.sh` generates a throwaway minisign key pair
and three manifests with the `minisign` crate:

| Manifest                                    | Result in the app                                                |
| ------------------------------------------- | ---------------------------------------------------------------- |
| `latest.json` (0.2.0, valid signature)      | "update available: 0.2.0 (signature verified)"                   |
| `current.json` (0.1.0)                      | "up to date"                                                     |
| `tampered.json` (signature for other bytes) | "download or signature check: The signature verification failed" |

The public key goes in with `--update-pubkey=<base64>` (extra flag: the key is random per run).
Timing: manifest 119 to 214 ms (most of it creating a `reqwest` blocking client and loading the
system roots), download plus verify of the 8 KiB artifact 109 to 185 ms. Progress and rollback
are not wired; the crate offers `download_extended` with a chunk callback and `install`, with no
rollback and no channels.

**Install and relaunch** (wired in the packaging stage, `src/update.rs`). The check keeps the
verified bytes, so the main window shows "Install and Relaunch" next to "Check for Updates…" once
the status reads "Version <v> is available." The button runs `Update::install` on a worker thread
(it extracts the `.app.tar.gz`, moves the running bundle to a temp folder, renames the new one into
place and touches it), then spawns `sh` that waits for this process to exit and runs
`open -n <bundle>`; the app quits on the install result. The new process has to start after the old
one has gone, because the single-instance socket would otherwise send it away. The button path was
not clicked (KI-136); the scenario path was run. `--scenario=update-install` opens no window and
does the same steps in `main`, then spawns `<exe> --exit-after-first-frame` with its stdout appended
to `BATTLE_RELAUNCH_LOG`. `make update-e2e APP=cpui` (0.1.0 installed in a temp folder, signed 0.2.0
payload, local fixture server) passes, last run on this laptop:

| Field                     | Value                                                                           |
| ------------------------- | ------------------------------------------------------------------------------- |
| `download_ms`             | 120.93 (first run 124.86): request to verified bytes                            |
| `install_ms`              | 62.6 (first run 66.45): extract, swap, touch                                    |
| `relaunch_first_frame_ms` | 532.6 (first run 564.5): the relaunched 0.2.0 instance                          |
| `total_ms`                | 1120 (first run 1138): positive case, launch to the relaunch's first frame line |
| `bundle_version_after`    | `0.2.0`; `codesign --verify --deep --strict` passes                             |
| `tamper_rejected`         | `true`: `signature_valid` false, bundle stays `0.1.0`                           |

`Update::install` swaps the directory and does not re-sign it; the bundle still verifies because
the 0.2.0 payload was packaged (ad-hoc signed) before it was archived. A replaced bundle is a new
code identity for Gatekeeper and the Keychain in a signed release; that was not tried.

**Binary size added by the updater**: not measured by removing it (a build without it was not
allowed in this session). `cargo bloat --crates` on an unstripped build (11.8 MiB file, 6.3 MiB
`.text`) lists crates only the updater brings: `reqwest` 135 KiB, `tokio` 78, `http` 72,
`hyper_util` 72, `hyper` 67, `minisign_verify` 41, `cargo_packager_updater` 41, `futures_util` 21,
`tokio_rustls` 18, `hyper_rustls` 15: about 560 KiB of `.text`, plus a share of `rustls`
(362 KiB), `ring` and `webpki` that `ureq` also uses. The tester should confirm with two real
builds.

## Hot reload

Something exists and it works on a plain cpui app: Dioxus' **subsecond** hot patcher, driven by
the `dx` CLI (dioxus-cli 0.7.11, installed with `cargo binstall dioxus-cli`; 35 s). No cpui or
Dioxus UI code is involved; only `subsecond` and `dioxus-devtools` 0.7.10.

Setup in the app (all behind the `hot-reload` cargo feature, so the release build never links it):

- `Cargo.toml`: optional `subsecond` and `dioxus-devtools`.
- `main`: `dioxus_devtools::connect_subsecond()`.
- `App::ui`: `subsecond::call(|| self.ui_inner(ui))`.
- First `update`: `subsecond::register_handler(..)` calling `Waker::wake()`. **Without it nothing
  is visible**: cpui draws on demand, so the first attempt patched the code (dx printed
  `Hot-patching: src/app.rs took 3670ms`) and the window did not change until something else
  redrew it.
- Run: `dx serve --hot-patch --platform macos --features hot-reload --interactive false --open
  false` from `apps/cpui-bench`. dx builds a `.app` under `target/dx/`. `--args` is not accepted,
  so `--db` cannot be passed.

What I tried (by hand, main window):

| Change                                                               | dx time | Visible                                        |
| -------------------------------------------------------------------- | ------- | ---------------------------------------------- |
| first patch after the initial build (title text, red text color)     | 3.67 s  | no (no wake handler)                           |
| same kind of change with the wake handler (title text and red color) | 1.06 s  | yes, screenshot shows the red "CPUI Bench HOT" |
| add a widget (`ui.button("Hot button")`)                             | 2.57 s  | patch applied, same process id                 |

The first full dx build took 70 s (it uses its own target directory); the second start 7 s.
Patched kinds: function bodies reachable from `ui_inner`, so labels, colors, layout and new
widgets. Not tried: changes to struct layouts (dx documents that these need a rebuild), changes
outside the `subsecond::call` path (startup code does not rerun), and click-state persistence
(the process id stayed the same and app state lives in memory, but I did not click before and
after). Platform limits: dx hot patching supports macOS, Linux and Windows; only macOS was tried.
The rebuild-and-restart baseline is `scripts/bench-iterate.sh` and was not run by me.

## Routing

Verdict: **no router in cpui; hand-built** (`apps/cpui-bench/src/router.rs`, 150 lines with tests).

- cpui ships only the sidebar row, `Ui::sidebar_item(&mut current, value, label).icon(..)`, which
  sets a bound value on click and reads to screen readers as a link, the selected one as the current
  page (`vendor/cpui/crates/cpui/src/ui/sidebar.rs:63-130`). There is no route table, history,
  parameters or transitions.
- The app keeps a `Router` (a list of visited `Route` values and a position). `Route::parse` turns
  `/data` and `/item/42` into values for `--route=<path>`. A detail route highlights the Home entry.
- Back and forward: the actions `go_back` (`mod-[`) and `go_forward` (`mod-]`) are in the keymap, so
  `--keymap` can rebind them. Both are tested headless.
- Trackpad swipe: **partial and unverified on hardware** (now `shared/swipe.rs`, 80 px, not on
  Files; KI-177). cpui gets no swipe gesture and no mouse back/forward buttons (`app/view.rs`
  handles `MouseButton::Left` and `Right` only). A two-finger horizontal swipe arrives as
  `Input::scroll_x`; the app adds it up, goes back or forward after 120 px and ignores the inertia
  events that follow (250 ms of quiet re-arms it). The headless test pushes synthetic `scroll_x`.
  Shift plus wheel also produces `scroll_x` and is ignored.
- **Home keeps its state.** The search text and the selection are fields of the app, so they live
  on. The scroll position does not: cpui drops the scroll state of any widget not drawn in a frame
  (`context.rs:1162-1168`), and `Table` has no public scroll offset. The app records the last row
  the grid built, and on return holds a stand-in selection on that row for 4 frames, which makes the
  table scroll it to the bottom edge, then restores the real selection. Exact while the selected row
  is inside the old view; otherwise the view jumps to the selection. A test checks that rows 5,001
  and not 1 are on screen after the round trip.
- **Settings is rebuilt each visit**: its state (a scratch note field) is created on entering and
  dropped on leaving. cpui forgets the caret and focus of an undrawn text input by itself.
- Lazy loading: nothing to do, a route's widgets exist only while it is drawn. The Files and Editor
  routes show an empty state until those windows are built (ledger items 16 and 1).
- Detail route from the list: double click opens `/item/<id>`; Enter still opens a child window
  (docs/test-app.md, item 3), because `Table::activated` reports both the same way and the app
  tells them apart by looking at the Enter key in the frame's input.
- Deep link `battle-cpui://route/<path>` is out of scope here (verified at packaging, phase 2 item
  9).
- Nested routes inside a child window: not built.
- `routes` scenario: `navigate()` is the call a sidebar click makes; the time runs to the app's
  presented-frame mark (as in the other scenarios, see "Presented-frame audit"); the next visit
  waits until that time has passed. Measured on the M-series test machine after the audit fix,
  3 runs: cold 8 to 19 ms, warm p50 9.8 ms and p95 93 ms (the Editor, Files and Data routes are
  the heavy ones), RSS +20 MB over 693 warm visits. The 0.3 ms warm p50 and 0.4 to 7.6 ms cold
  of the first version stopped the clock before the frame was presented.

### Collapsible sidebar

Built with cpui's own `Ui::resizable` (a divider with drag and arrow keys, announced as a
`Splitter`) and `Ui::animate_with`; about 80 lines in `app.rs`.

- **Controls**: a titlebar button right of the traffic lights (icon `Sidebar`, tooltip and
  accessible name "Hide Sidebar" / "Show Sidebar"), View > Hide Sidebar / Show Sidebar with
  Ctrl+Cmd+S (a cpui action, `mod-ctrl-s`, so `--keymap` can rebind it and the menu shows the
  effective key; the menu item relabels itself through `MenuState`), and dragging the divider.
  `--sidebar=collapsed` starts collapsed.
- **Drag**: the pane's width is the `size` that `resizable` reads and writes (min 0, max 360). A
  drawn width that differs from the animated one is a user move: at 120 px or more it is the new
  width; below 120 px the sidebar collapses, and the width from before the drag is kept for the
  next "Show".
- **Animation**: `animate_with("sidebar", target, Motion::new(0.2))` moves a fraction from 0 to 1
  in 200 ms and the pane is `width * fraction`; the route list keeps its full width inside the
  pane, which clips it, so it slides. Reduce Motion is read with `NSWorkspace`
  (`accessibilityDisplayShouldReduceMotion`, `objc2`) and gives `Motion::new(0.0)`; cpui has no API
  for it. State (open, width, route, selection) lives in `Bench`, so route changes and child windows
  do not touch it.
- **Constant tree**: the `resizable` is always declared, because ids come from the position in the
  tree and Home's table would lose its scroll state if the structure changed on collapse. The
  price is cpui's fixed 5 px divider handle, which stays at the left edge when collapsed (KI-086).
- **`sidebar-toggle`**: ten toggles sent through the command channel (what the menu item and the
  shortcut send), each timed to the first presented frame whose sidebar width differs from the
  width before, and waited out until the width settles. One run: 10 toggles, p50 3.8 to 16.4 ms (one
  frame at most), max 17.6 ms, 145 frames at 16.67 ms p50, no dropped frame, 6 % of a core.
- **Checked**: headless tests (button and shortcut, width and route kept across routes, collapsed
  start, a drag to 300 px and a drag below 120 px); on the running app View > Hide Sidebar clicked
  by menu path relabelled to "Show Sidebar", and light and dark screenshots show the button, the
  divider and the collapsed layout. Not checked: a drag with a real mouse, and Reduce Motion turned
  on in System Settings (KI-087).

## Themes

Verdict: **theme system built in; accent, theme files and the menu are app code.**

- cpui ships `Theme` (public fields: colors, font sizes, radii, spacing, `motion`), `Theme::light()`
  and `dark()`, `with_accent`, and `Appearance::{System, Light, Dark}`. `Ui::set_themes`,
  `set_theme` and `set_appearance` apply to every window at once (`ui.rs:337-392`; the
  `Context` is shared), so "all windows switch together" needs no code. Built-in widgets follow the
  theme with no per-widget work.
- Design tokens: `theme.rs` maps `assets/themes/*.json` onto `Theme` fields (about 70 lines);
  light, dark and high contrast are embedded, so `View > Theme` is four radio items
  (System, Light, Dark, High Contrast) over `muda` check items kept to one checked by `sync`.
- Accent: cpui has no system accent API. `platform::system_accent()` reads
  `NSColor.controlAccentColor` through `objc2` (sRGB), and a token `"accent": "system"` uses it
  (the selection color becomes the accent at 20% alpha). It is read every frame and re-applied on
  change, because cpui gets no event for it. A live change in System Settings was not exercised.
- `--theme-file=<file>`: loaded at start, watched with `notify` 8 (FSEvents, one watch on the
  parent directory, so a save that replaces the file also fires) and re-applied on every change; a
  half-written file that does not parse keeps the current theme. While a file theme is active no
  menu item is checked. A test rewrites a file and waits for the app to turn dark.
- The OS "Increase Contrast" setting is not followed (cpui has no API for it); High Contrast is a
  menu choice only.
- **Theme changes fade.** `set_themes` blends the old theme into the new one over
  `2 * Theme::motion` (240 ms for the default 0.12 s; `context/settings.rs:274-287`). That is a nice
  default and it dominates `theme-switch`: all six windows reach the new colors about 250 ms after
  the trigger, but the first changed frame is presented after about 9 ms. The scenario reports both
  (`switch_visible_ms_*` is the end of the fade; `switch_first_change_ms_p50` the start).
- Menu checkmarks: `update` pushes the checked item, and it runs only on a wake, so a theme or
  appearance change calls `nudge()` after applying; without it the check stayed on the old item
  (found with System Events: after "High Contrast" the menu still showed System).
- `theme-switch` (one run): 20 light/dark switches, p50 250.3 ms, max 250.8 ms; first visible
  change p50 8.8 ms; `file_load_ms` 0.12; `file_visible_ms` 267 ms (fade plus about 17 ms of
  watcher latency).

## Text input and editor

Verdict: **built-in single and multi-line text input; no undo, no code editor.** The code editor
is hand-built (`editor.rs` 816 lines with tests, `editor_ui.rs` 580 lines).

- `Ui::text_input` and `Ui::textarea` (`textarea` is `multiline(3)`) give selection, caret by
  grapheme and word (`edit.rs`), IME composition, bidi, password and clear buttons, and wrapping
  (`ui/text_input.rs`, `ui/text_input/editor.rs`). They have no undo and redo (KI-012), no font
  option (KI-010: the UI font, so the plain tab is not Obel Mono) and no line numbers.
- The plain tab is that textarea with the 10,001-line `plain.txt`: 300 keystrokes at 30 keys/s cost
  17.3 ms p50 and 25.5 ms p99 to the presented frame, 23 % of a core. It did not choke on 500 KB.
- The code tab is a `canvas` that takes focus, keys and text (`.focusable().keys(..).ime()`), draws
  only the visible lines, and keeps its own scroll offset. `syntect` 5 (pure-Rust `regex-fancy`, no
  `onig`) highlights: parse state is saved every 64 lines so any window costs a few dozen lines,
  and an edit drops the cache below the changed line. Features: line numbers, current-line
  highlight, selection (keys, mouse drag, double click for a word), undo and redo with typing runs
  joined, Home to the first non-blank, word movement, auto-indent on Enter, copy and cut through the
  clipboard, IME preedit at the caret. Missing: multiple cursors, find, folding, horizontal scroll,
  a blinking caret (a blink would keep the idle app redrawing, because cpui draws on demand), and
  paste of a rich selection (paste arrives as text).
- Immediate mode costs one trick here: `Canvas::paint` returns the `Response` after drawing, so a
  key would show one frame late. The pass handles input first, from the focus and rectangle of the
  previous pass, and draws from the result (`editor_ui.rs` header). cpui runs several passes per
  frame and clears the input after the first, so the input is applied exactly once.
- Open (`editor-open`, one run): read both files, build the buffer, load syntect and highlight
  48 lines on a thread: 36 ms; first frame with the code editor 41 ms.
- Typing (`editor-type`): 20.8 ms p50, 45.8 ms p95, 59.2 ms p99 over 300 keys; select all + delete
  0.8 ms to the frame; undo 13 ms. Scrolling at 2,000 lines/s (`editor-scroll`): 16.4 ms p50, 27 ms
  p99, 35 % of a core, 589 frames in 10 s.
- `input-latency` (100 clicks and 100 keys): click to frame 16.8 ms p50, 24.8 ms p99; key to frame
  16.6 ms p50, 17.5 ms p99. The frame interval is the floor: cpui presents at the display rate.
- Synthetic input: cpui exposes no way to push input into a windowed app, and winit's
  `insertText:` ignores text without a marked range. The scenarios deliver `NSEvent` key and mouse
  events to the content view (`keyDown:`, `mouseDown:`), which winit and cpui handle as a real
  keyboard and mouse (`platform::send_key`, `send_click`). The key code is a stand-in; the text
  decides.

## Layout system

Verdict: **flexbox-style rows and columns, equal-column grid, stacks and overlays; no margins, no
absolute positioning inside a container, no RTL mirroring.** Demo: View > Layout Demo
(`layout_ui.rs`).

- Sizes per axis: fit, fixed, fill, weighted (`Sizing::Grow(2.0)`), fraction (`Sizing::Percent`),
  plus `min_w`, `max_w`, `min_h`, `max_h` (`docs/layout.md` section 2). The 1 : 2 : 1 columns use
  weights.
- Grid: `grid(min_width)` (as many equal columns as fit) and `grid_cols(n)` with `col_span`. There
  are no tracks of different widths, so "1fr 2fr 1fr" is a 4-column grid with a span of 2 in the
  middle (shown in the demo).
- Wrapping: text wraps at its container, `max_w` caps the line length, `flow()` wraps children.
- Absolutely positioned overlay: `ui.overlay(Place::At(x, y))` floats above the content and takes
  no space. Positioning inside a layout (anchors, margins) is on the roadmap, not built
  (`docs/roadmap.md`).
- RTL: text is shaped and ordered by cpui (the Arabic paragraph in the demo renders right to
  left), but the layout is not mirrored (roadmap). The demo's switch reverses the child order and
  alignment of its rows by hand; `flow` rows stay left-aligned.
- Responsive: `available_width()` returns the width of the container being built and the tree
  is rebuilt in the same frame when it changes.
- Debugging: no layout overlay or inspector (roadmap); `CPUI_TRACE=1` only.
- `layout-stress`: the 5,000-node tree (1,555 nested containers: row, column, 3-column grid; 3,445
  leaf boxes) lays out in 2.7 ms, 1.9 ms after a resize and 0.9 ms after one leaf changed; the
  headless frame takes 5.8 ms. cpui rebuilds and lays out the whole tree every frame, so the
  numbers are the cost of the whole frame (from the first `ui` pass to the presented-frame mark),
  not of an incremental update. The ui build happens inside the same span; the framework gives
  no separate layout timer.
- `resize` (800x600 to 1600x1000 and back, 60 steps each way, one `set_window_size` per frame):
  132 frames, p50 2.6 ms, p99 16.7 ms, no dropped frames, 78 % of a core. The app does not count
  blank or stretched frames (`artifacts` is null); the CPU rasteriser draws each size from scratch.

## Accessibility

Verdict: **built in, one AccessKit tree per window; labels and roles come with the widgets, the
data grid is the weak spot.** Evidence: `crates/cpui/src/access.rs` (the tree), `ui/widget.rs`
(`aria_label`, `aria_role`, `aria_value`, `aria_range`), `docs/widgets.md` section 5.

- **Tree**: widgets record a role, label, value, toggled, selected, sort direction and actions as
  they are built; `Context::accessibility()` turns that into an AccessKit `TreeUpdate`, and the
  winit adapter hands it to the platform (NSAccessibility on macOS, UI Automation on Windows,
  AT-SPI through `zbus` on Linux). The tree is only built while assistive technology is on.
- **App code needed**: two `.aria_label(..)` calls (the search box and the Settings note field,
  whose only text was a placeholder). Everything else already had a name: buttons and sidebar
  links take it from their label, column headers from the column title, child-window buttons from
  the label given with `icon_only()`, images from `.alt(..)`.
- **Checked headless** (`tests.rs`, no display):
  `every_control_in_every_window_has_a_role_and_a_name` walks the main window on all seven routes
  and the About, Fonts, Layout, Editor and child windows and fails on any button, link, text input,
  column header, splitter or switch without a label;
  `the_grid_exposes_a_table_with_header_cells_and_selectable_rows`;
  `tab_walks_the_controls_in_reading_order_and_shift_tab_goes_back` (the sidebar button, search box,
  six sidebar links, the sidebar divider, six toolbar buttons, then the column headers; Shift+Tab
  goes back one).
- **Checked on the running app** (`osascript`, System Events reading the AX tree of the process):
  `AXTextField` "Search items", six `AXLink`, six `AXButton`, one `AXTable` with five `AXCell`
  headers and five `AXSplitter`, then `AXRow` elements whose children are `AXStaticText` with the
  cell values (`1 | bravo-000001 | books | 80.19 | Jan 1, 2024, 02:11`). The tree is created on
  the first AX query: the first dump of a fresh process listed only the three window buttons and
  an empty group, the second one (a second later) had everything.
- **Gaps**:
  - `Table` cannot be named (`TableBuilder` has no `aria_label`) and reports no row count: only
    the rows that are built exist in the tree (24 of 10,000 at 1024x768), and `size_of_set` is
    set for `List` only. A screen reader cannot say "row 3 of 10,000".
  - System Events read `selected` of the selected row as `missing value`; the headless node says
    selected. Not traced further.
  - No Reduce Motion or Increase Contrast API in the crate (`grep -ri reduce.motion` finds
    nothing); the OS settings could be read with `objc2` (`NSWorkspace`), not done here.
  - VoiceOver itself was **not run** (it needs a person to turn it on and listen); the AX tree
    above is what it would read. Accessibility Inspector was not opened either.

## IME and internationalization

Verdict: **works through cpui's own shaper and winit's input-method path; the live composition
check is open.**

- **Mixed-script line**: the Fonts window starts with one line: Latin, Japanese and Chinese,
  Arabic, Devanagari, Thai and an emoji ZWJ family (`fonts::MIXED_SCRIPTS`). Screenshots (light
  and dark, `--state=fonts`): the Han and kana come from the platform fallback, the Arabic is
  joined and runs right to left inside the line, the Devanagari conjunct and the Thai marks are
  shaped, and the ZWJ sequence is one family glyph (color emoji bitmap). No tofu boxes.
- **Search box composition (headless)**:
  `the_search_box_takes_ime_composition_and_right_to_left_text` sets `Input::preedit` (the
  composition string winit reports) while the box is focused: the text stays empty, the placeholder
  is replaced by the preedit, and a committed `日本語` and then an Arabic word land in the text.
- **Editor**: the canvas editor already draws the preedit at the caret and calls `p.ime_caret`
  (see "Text input and editor"); not driven by a real input source either.
- **Not verified**: composition with a real input source (Japanese Hiragana, Pinyin), because
  that needs a person to switch the input source and type. An attempt to inject
  `setMarkedText:` / `insertText:` into the content view from inside the app (a temporary
  patch, removed) did not reach the search box: the box stayed unfocused, so even a synthetic
  `keyDown:` sent in the same run was ignored. That says nothing about the real IME path; it
  stays in KNOWN_ISSUES as a manual check.
- **Locale text**: `Locale::ja()` etc. exist for framework strings; the app does not switch
  locales.

## Images

Verdict: **built in: `Bitmap::from_png`, `ui.image`, and a virtual list; no lazy or sized
decode.** Window: View > Images (`images.rs`); the `images` scenario shows the same grid in the
main window next to the sidebar.

- **Decoding**: `Bitmap::from_png` (cpui's `png` cargo feature, turned on in `Cargo.toml`; it pulls
  in no new crate, `png` was already in the tree for the tray icon). Output is always RGBA8, so a
  256x256 thumbnail costs 256 KiB whatever the file holds. There is no decode-to-size and no
  cache: 1,000 thumbnails are 250 MB of RGBA in memory and are uploaded and scaled to 96 px by the
  CPU rasteriser on each draw.
- **Background pattern**: `std::thread` plus `mpsc` plus `Waker::wake()`: one thread lists the
  folder, then cores-minus-one workers pull the next index from an atomic counter and send each
  decoded `Bitmap` (an `Arc` inside, so cheap to move). The UI thread stores them in `drain` and
  the grid draws a gray square for a slot that is not decoded yet. Wake-ups come every 8
  thumbnails to keep the redraws down.
- **Grid**: `ui.list(rows).row_height(104)` with one row per line of thumbnails; the column count
  comes from the window width. The list builds only the visible rows (checked headless: with 400
  thumbnails "Thumbnail 400" is not in the accessibility tree until the grid scrolls to its row,
  and "Thumbnail 1" leaves it again). Each image carries its alt text as accessible name.
- **Scenario**: trigger is the first action after the 1 s settle; `decode_done_ms` is from the
  start to the last worker result, `first_visible_ms` to the first presented frame that drew a
  thumbnail; `rss_after_bytes` is read 1 s after the last decode. Smoke run on a loaded machine
  (one run, `--duration=5`): 1,000 images in 67 ms (30 to 35 ms in the screenshot runs), first
  frame with thumbnails 9.7 ms, RSS 135 MB before and 425 MB after, scroll at 20 grid rows/s with
  p50 16.67 ms, p99 18.8 ms, no dropped frames, 35 % of a core. Not results; the tester
  re-measures.
- **Gaps**: none against the spec. Memory is the cost of keeping full-size RGBA (no resize on
  decode); scrolling re-scales 256 px images on the CPU every frame.

## Clipboard and drag and drop

Verdict: **text clipboard and file drop in are built in; image clipboard and drag out are not.**
Evidence: `ui.rs` (`copy_text`, `clipboard_text`, `dropped_files`, `files_hovering`),
`platform/apple/clipboard.rs` (string type only), `app/view.rs:948-954` (Cmd+V pushes clipboard
text, or nothing).

| Item                     | Result                                                                                                                                                                                                                                                                                                  |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Copy a row as text       | built in: Cmd+C and the context menu call `ui.copy_text(row.line())`; test checks the `FrameOutput::clipboard` value                                                                                                                                                                                    |
| Copy a row as JSON       | same call with `row.json()`; test right-clicks a row, clicks "Copy as JSON", parses the clipboard                                                                                                                                                                                                       |
| Paste an image           | **not in cpui** (text only). The editor window reads `public.png`, or `public.tiff` converted with `NSBitmapImageRep`, from `NSPasteboard` through `objc2` (`platform::clipboard_png`, about 30 lines), decodes it with `Bitmap::from_png`, and shows it under the editor with its size and "not saved" |
| Drop a `.json` on a list | built in: `ui.dropped_files()` (this frame's paths) and `ui.files_hovering()` (the status bar says "Release to import rows from a JSON file"); the file is read and parsed on a thread (`import.rs`) and the rows are appended to the grid                                                              |
| Drag a row out as a file | **not implemented**: cpui has no drag source API (`grep -i drag` finds only `drag_window`). It would need an `NSDraggingSource` class and `beginDraggingSessionWithItems:` through `objc2`; left out, not faked                                                                                         |

- **Checked on the running app**: with a 256x256 PNG on the system clipboard (set with
  `osascript`), Edit > Paste clicked by menu path in the editor window showed the image and its
  caption (screenshots, light and dark); the clipboard was emptied afterwards. The menu item
  reaches cpui through the `paste:` method the app adds to the view (KI-012), which sends Cmd+V.
- **Headless** (`tests.rs`): row copy as text and JSON, dropping a valid array, a single object
  (what "Copy as JSON" puts out), a `.txt` and a broken `.json` (each with its message in the status
  bar, rows unchanged), and the pasted-image strip with its Clear button.
- **Not verified**: a real drag of a file from Finder onto the window. The headless tests set
  `Input::dropped`; whether winit's drag-and-drop events reach `dropped_files()` on this macOS was
  not exercised (nothing here can start a drag).

## Native dialogs

Verdict: **native open, save and folder panels are built in; the confirm dialog is cpui's own,
drawn in the window; no native alert, color or font picker.** Evidence: `file_dialog.rs`
(`FileDialog::open_file`, `open_files`, `open_folder`, `save_file`, `Ui::show_file_dialog`,
`file_dialog_result`), `ui/popup.rs` (`alert_dialog`).

| Item                      | Result                                                                                                                                                                                                                  |
| ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| File > Export…            | `FileDialog::save_file()` with the name `items.json`, a JSON filter and the Settings folder as start directory; the rows are written on a thread (`import::spawn_export`) and the status bar reports the count and time |
| File > Import…            | `FileDialog::open_file()` with the JSON filter; same reader as the file drop                                                                                                                                            |
| Folder picker in Settings | `FileDialog::open_folder()`; the chosen folder is shown and becomes the start directory of Export and Import                                                                                                            |
| Confirm before Delete Row | `ui.alert_dialog(..).description(..).confirm("Delete").danger()`: modal, Escape cancels, focus starts on Cancel because of `danger()`; the app keeps the row in `pending_delete` until the answer                       |
| Color and font pickers    | no native panel; cpui has an in-window `color_picker` widget, and no font picker                                                                                                                                        |

- **Pattern**: dialogs do not block. `show_file_dialog(key, dialog)` records a request that the
  frame hands to the platform; the answer arrives in a later frame through `file_dialog_result(key)`
  (`FrameOutput::file_dialog` carries the request, which is how the tests see it). A menu command
  has no `Ui`, so it sets `dialog_request` and wakes the loop; the next main-window frame shows
  the dialog.
- **Checked on the running app**: File > Export… clicked by menu path opened the system "Save"
  window in the process (System Events lists it next to "Battle CPUI"). Its buttons are not
  reachable through the accessibility tree (the panel is a remote view), so the process was killed
  to close it; no file was written there.
- **Headless** (`tests.rs`): the Export command asks for a save dialog with the right name and
  filter; a chosen path (fed to the app as `Input::file_dialog`) writes 10,000 rows of valid JSON;
  Import of that file reads them back; the Settings button asks for a folder dialog and the next
  Export starts in it; Delete Row shows the question, Cancel keeps the row, Delete removes it.
  Light and dark screenshots of the confirm dialog came from the headless `Offscreen::snapshot()`
  (throwaway test, not committed).
- **Gaps**: the confirm dialog is not a native sheet, so it does not look like an `NSAlert` and
  is not announced by VoiceOver as one (not checked). Choosing a file in the real panels was not
  exercised.

## Notifications

Verdict: **built in as an optional crate (`cpui-notify`, same git rev); needs an app bundle on
macOS; a notification has a title, body and click, but no action buttons.** Evidence:
`docs/notifications.md`, `crates/cpui-notify/src/lib.rs`.

- **What the app does** (`alerts.rs`): when "Insert 10,000 Rows" finishes, one notification, "Insert
  finished", body "10,000 rows were added in 37 ms. Click to show the list.", sent under the key
  `insert-done` (a second insert replaces it). `show_in_front(true)` is set so it also shows while
  the window is in front (by default cpui-notify hides a notification the window already shows). A
  click is the "Show" action: `Notifications::clicked()` is read in `update`, and the app navigates
  to Home and brings the main window back (reopening it if the tray hid it).
- **Permission flow**: `permission()` is shown in Settings > Notifications (Allowed, Off,
  Not asked yet with an "Allow Notifications" button that calls `request_permission()`). Without
  the button the first `send` asks.
- **No actions**: the spec asks for a "Show" action. `Notification` has `body`, `silent` and
  `show_in_front` only, and the macOS backend registers no `UNNotificationCategory`, so there is no
  action button; the click does what Show would do. Recorded as a gap (KI-080).
- **Unbundled runs**: `Notifications::new` returns `Error::NotBundled`, so `cargo run` and the
  tests cannot send. The app keeps the error text (Settings says "Run the bundled app to get
  notifications.") and a unit test checks that on macOS. Scenarios and unit tests create no
  `Notifications`, so a permission prompt and a notification never enter a benchmark.
- **Checked live** with a minimal ad-hoc signed bundle (`dev.battle.cpui.notifytest`, in
  `target/`, not committed): File > Insert 10k clicked by menu path sent without an error from
  `send`, and Settings then read "Off. Turn them on in System Settings." That is what cpui's guide
  says the state looks like while the system's permission question is open. The question could
  not be answered from a script, so the banner, its click and the "Allowed" state were **not
  seen**. The system keeps a pending permission question for that test bundle id.
- **Cost**: the crate adds `block2` and `objc2` calls only; the binary grew by the size of the
  UserNotifications glue (not measured separately).

## Crash handling

Verdict: **no crash reporter or panic isolation in cpui; a panic hook plus a channel to the UI is
enough for a background thread.** `panic = "unwind"` (the default) keeps a panicking worker
from touching the UI thread.

- **Pattern** (`crash.rs`): `std::panic::set_hook` runs the previous hook (the stderr message),
  skips the main thread, and pushes `{thread, message}` onto a static `Mutex<Vec<_>>`; then it calls
  the `Waker` that `update` stored, because cpui draws on demand and would not redraw otherwise.
  `Bench::drain` takes the reports and keeps the latest; the main window draws an alert ("A
  background task failed.") with the thread name and message and a Dismiss button, on every route.
  The hook is installed in `main` before `cpui::run`.
- **`panic-bg`**: a thread named `battle-worker` panics 1 s after the first frame;
  `error_visible_ms` runs from its spawn to the presented frame that drew the banner (heartbeat
  paint callback), and `ui_alive` is true when ten more frames follow within 2 s. Three runs:
  4.6 to 5.0 ms, `ui_alive` and `error_shown` true each time.
- **Tests**: a headless test panics on a worker, waits for the banner, clicks a sidebar link (the UI
  still works), sees the banner on the next route, and dismisses it; a unit test covers the payload
  text for `&str`, `String` and other payloads. The hook's queue is process-wide, so a second
  `Bench` in another test thread could take the report: `Config::watch_panics` is on for the app and
  off in tests except this one (a full `cargo test` run failed once before that).
- **Not covered**: a panic on the main thread (inside `App::ui` or `update`): the hook leaves
  that to the default behaviour and it was not exercised, so whether cpui or winit unwinds
  through the event loop is unknown. No crash report is written to disk; the hook is the place
  to add one.

## Files

Verdict: **CSV table: built from `Table` plus a worker thread; Markdown: hand-built, cpui has no
Markdown widget.** The view (`files_ui.rs`) is the Files route and the Files window that
File > Open File… (Opt+Cmd+O) opens; both show one `FilesState` (`files.rs`). Flags: `--files-dir`,
`--open=<path>`; states `files-csv` (sorted by name) and `files-md`.

- **CSV**: the `csv` crate (`"1"`) on a worker thread reads the file in a `BufReader`, skips a UTF-8
  BOM after peeking three bytes, turns each field into text with `from_utf8_lossy` (invalid bytes
  become U+FFFD and the status bar says so), and sends chunks of rows over an `mpsc` channel: the
  first 500 rows, then 8,192 at a time, each chunk one `String` plus field offsets. The table shows
  rows while the rest parse. Short rows are padded, long rows trimmed. The table is `ui.table` with
  one `TableColumn` per header: numeric columns (first 200 rows all numbers) are right-aligned,
  header clicks sort on a thread (numbers compare as numbers, ties keep file order), columns
  resize. cpui's `Table` has no horizontal scroll, so it sits in a horizontal scroll area (KI-095).
- **Markdown**: `pulldown-cmark` 0.13 (no default features) on the worker produces blocks
  (heading, paragraph, list item, quote, table, rule, image, code); `syntect` colors code blocks
  for the light and the dark theme in the same pass, so a theme switch needs no re-parse (TOML has
  no grammar in syntect's bundled set, so it shows as plain text, the same in every app). Local
  PNGs are decoded with the `png` crate (cpui's `Bitmap::from_png` keeps the pixels private) and
  cut into strips one row high; a repeated figure is decoded once. Remote images show as
  `[image: alt]`. Layout turns blocks into fixed-height rows for the window width (KI-094), runs
  again on a width change, and `ui.list` draws only the visible rows. A row is one `ui.rich_text`
  (bold, italic, strike, code, links that open web and mail links only).
- **Watch**: `notify` 9 on the file's folder (non-recursive, names compared), so a temp file
  renamed over the file is seen. A change reloads only when size or modification time differ from
  what was loaded; a change during a load schedules one more load. A Markdown document is swapped
  in when the new one is ready; a CSV re-streams.
- **Progress and cancel**: the status bar shows a percent (bytes read for CSV, events consumed
  for Markdown) and Cancel sets an atomic flag the worker polls; messages of a cancelled load are
  ignored by a sequence number.
- **Scenarios**: `csv-load`, `csv-sort`, `md-load`, `md-scroll`, `file-watch` (schema rows in
  `docs/scenario-schema.md`). Smoke runs on a loaded machine, one run each, not results:
  `csv-load` parse 45 ms for 21.6 MB, first rows 6.6 ms, all rows shown 46 ms, RSS 172 MB;
  `csv-sort` 6.1 ms on the thread, 7.8 ms to a frame; `md-load` 18,245 blocks, parsed in about
  320 ms, first frame 330 ms, RSS 135 to 219 MB; `md-scroll` at 2,000 px/s p50 16.65 ms, p99
  25.5 ms, one dropped frame in 3 s; `file-watch` 14 ms p50 for a write to a frame with the new
  heading (about one frame at 60 Hz).
- **Gaps**: no selection across Markdown rows, no reflow on UI zoom, no frozen CSV column; real
  Finder drops and the native Open panel were not exercised (KI-096).

## Charts

Verdict: **drawable with `Frame`, no chart widget; the CPU rasterizer is the limit.** View >
Charts (`charts_ui.rs`, data in `charts.rs`) shows a live line chart, a horizontal bar chart and a
100,000-point scatter plot; the data grid has a Trend column of sparklines. All data comes from the
seed database: `metrics`, `items`, `points`.

- **Drawing**: each chart is a `ui.custom_area(tag, w, h)` painted by `App::paint` with `Frame`:
  `stroke(&[Stroke::Line..], width, color, clip)` for lines and grid, `rect_clipped` for the scatter
  dots (2 px squares in data order; strokes, a 0.01 px line with a 2 px pen per dot, were much
  slower, KI-160), `rect` and `rounded` for the bars and the plot
  background, `text` for labels. Sparklines use `ui.canvas(w, h).paint(|p| p.line(..))` inside
  `cells.cell(..)` of the table. There is no gradient, no concave polygon and no pinch event
  (KI-102).
- **Live feed**: a thread opens its own read-only SQLite connection, reads rows 0 to 9,999 of every
  series at once, then rows `t = 10000, 10001, ...` (four values per `t`) on a fixed 1/60 s
  schedule and sends them through an `mpsc` channel with `Waker::wake()`. The chart keeps the
  newest 10,000 points per series. The thread stops itself when no pass has drawn the charts for
  two seconds (window closed).
- **Bars**: `items` counts per category, loaded by a thread; they grow from zero over 0.6 s with
  an ease-out curve driven by `Instant` (instant with Reduce Motion); "Reload" re-reads and
  re-animates. All eight counts are 12,500 in the seed data, so the bars are equal.
- **Scatter**: points load into three parallel `f32` arrays. Hover finds the nearest point within
  8 px by a linear scan of all 100,000 each pass (about 0.1 ms). Drag pans, Cmd + scroll zooms
  about the pointer, plain scroll pans, and Zoom In, Zoom Out and Reset buttons are there because
  cpui has no pinch (KI-102). The tooltip and ring are cpui overlays (`ui.overlay(Place::At)`)
  with a 1 px custom area whose paint marks the frame; as a custom area covering the plot they
  made every hover change repaint 100,000 dots (about 0.5 s) and one `chart-interact` run took
  over 100 s.
- **Repaint control**: `custom_area(..).revision(n)` on the bars and the scatter (a hash of the
  view, theme and data) keeps them from repainting while the live chart repaints each frame. Before
  that, the 100,000 dots were redrawn every frame and the window ran at about 1 frame per second.
- **Scenarios** (schema rows in `docs/scenario-schema.md`), one run each on a loaded machine, not
  results: `chart-stream` (60 s): 1,063 frames, p50 47.8 ms, p95 98.9 ms, p99 123 ms, every frame
  counted as dropped at 60 Hz, 104 % of a core, RSS flat (155 MB, growth about 0), 3,603 points
  appended per series (60 per second). `chart-interact`: 100 hover probes, pointer move to the
  painted tooltip p50 21.7 ms, p95 31.9 ms; the 2 s pan and zoom ran 25 frames, p50 47.7 ms, p99
  291 ms (a repaint of the dots in view). Decimated lines (`--chart-decimate`) ran at about 35 ms
  per frame, so the polyline is not the whole cost: the rest is the frame (CPU raster of the
  damaged area, and the page rebuilt every frame).
- **Gaps**: no area fills or gradients, no pinch, no hover inside the line chart, and the chart
  does not follow the system font scale.

## Terminal

Verdict: **built from custom areas and `Frame`; `rio-vt` does the terminal.** View > Terminal
(Ctrl+Backquote) opens the window (`terminal_ui.rs`, engine side in `terminal.rs`); the `term-*`
scenarios run a fixed command in the main window. `rio-vt` 0.6.0 and `shared/term_input.rs`
(copied unchanged, `make check-shared` passes) are the engine and the key, paste and mouse
encoder every app uses.

- **Engine**: `Crosswords` in an `Arc<FairMutex<..>>`, `Machine` with its own reader thread on a
  PTY made by `create_pty_with_spawn` (`TERM=xterm-256color`, `COLORTERM=truecolor`, the user's
  login shell through `login`, or a named command for the scenarios), 10,000 lines of scrollback.
  The reader's listener only sets a flag and calls `Waker::wake()`; the UI thread locks the
  terminal once per pass, calls `snapshot_visible` (which copies only changed rows and marks them
  `dirty`) and clears `damage_event_in_flight`, without which the reader raises no more events.
  Compiled first time; the only surprises were the private `row` module path
  (`crosswords::grid::row::Row`) and `Machine::new`'s error type not being `Send`.
- **Drawing**: Obel Mono 13 px (`fonts.mono` carries it, so `Font::mono(13.0)` in a `Frame` call
  uses it; KI-010 is about `TextInput` only), a 18 px row, the cell width measured once from the
  font. Each screen row is a `custom_area(TAG_ROW + y, FILL, 18).revision(n)`: only rows the
  engine marked dirty, and the rows the cursor or selection moved off and onto, get a new
  revision and repaint. Measured in a real window: after the first paint, an idle terminal
  painted row 0 twice in 6 s. In the `term-*` scenarios the main window's heartbeat bar repaints
  every frame, which repaints all rows too, so those numbers include a full repaint per frame.
  A run is a stretch of cells with the same colors, flags and selection state, drawn with one
  `Frame::text` call (wide characters on their own); background, underline, strike-through,
  inverse, dim, hidden, bold and italic are handled; the sixteen ANSI colors come from a light and
  a dark palette in the app, the 256-color cube and true color are exact.
- **Input**: one focusable `custom_area(.., FILL, FILL).keys(..).ime()` over the rows. Typed and
  IME-committed text goes through `encode_text`, named keys (arrows, Home, End, Page keys,
  Delete, Enter, Tab, Escape, F1 to F12, Alt+arrows as word moves) through `encode_key`, Ctrl and
  Alt shortcuts arrive in `Input::shortcuts` and are encoded as keys, Cmd+V pastes through
  `encode_paste` (bracketed when the program asked), Cmd+C copies the selection.
  Mouse reports (click, drag, motion, wheel; SGR and X10) go to the program when it asked for
  them; otherwise a drag selects (double click selects a word through `SelectionType::Semantic`)
  and the wheel scrolls the scrollback (arrows on the alternate screen, reports with mouse mode).
  cpui's `Input` has `shift` and `command` flags only: Ctrl and Alt exist only as `Shortcut`
  modifiers, and `Input` is not `Clone` (a borrow fight, solved by copying the fields).
- **Resize**: the grid size follows the window (`cols` from the measured cell width); a change
  calls `Crosswords::resize` (reflow) and sends `Msg::Resize` for the PTY's window size.
- **Scenarios**, one run each on a loaded machine, not results: `term-flood` (10 MiB `cat`): the
  engine reports the child's exit after 136 ms (77 MiB/s), the first frame with the final screen
  at 139 ms, 42 frames, p99 26.8 ms, RSS 151 MB; `term-resize` (10,000 lines of 105 characters,
  102 to 61 columns): reflow 3.8 ms inside `resize`, 7.3 ms from the `set_window_size` call to the
  end of the reflow, 9.2 ms to a painted frame at the new size, RSS 147 MB with the scrollback
  full; `term-echo` (100 keys into `cat`): key to painted glyph p50 16.8 ms, p99 19.0 ms, max
  29 ms, which is one 60 Hz frame (the scenario asks for a repaint every frame, so the clock
  stops at the next frame boundary).
- **Gaps**: see KI-106 (IME preedit, grapheme clusters, selection autoscroll, cursor blink) and
  KI-107 (nothing was typed by hand).

## Web view

Verdict: **embedded in the native layout with `wry`, through platform code.** View > Web View
(Cmd+Shift+W) opens a window with a cpui toolbar and, under it, a `WKWebView` on
`https://browserleaks.com/webgl` (`webview.rs`, `webview_ui.rs`); the `webview` scenario shows the
same in the main window next to the sidebar. This needs the internet, unlike the other scenarios.

- **Embedding**: cpui has no web view and does not expose its winit window, so the window's
  content `NSView` is found by the window title (`platform::content_view`, the same lookup as the
  traffic-light fit) and wrapped in a `HasWindowHandle` that returns an `AppKitWindowHandle`;
  `wry` 0.58 (`WebViewBuilder::build_as_child`) adds the `WKWebView` as a subview. A transparent
  custom area marks the rectangle in the layout; its rectangle at paint time is given to
  `WebView::set_bounds` each pass, so the view follows window resizes and the sidebar. Two more
  crates (`wry`, macOS only, and `raw-window-handle`) and one `unsafe` block for the handle.
- **Messages**: Rust to JS is `evaluate_script` (a banner in the page); JS to Rust is
  `window.ipc.postMessage` from an initialization script. The page reports `navigator.userAgent`
  and the WebGL renderer (`WEBGL_debug_renderer_info`, "Apple GPU" here) and confirms the banner;
  the toolbar shows both. Because the page is not ours, messages are length-limited and parsed
  strictly (unit tested), navigation is limited to http and https, and a link opened from a
  Markdown file is limited the same way.
- **Navigation**: Reload is `WebView::reload`; Back and Forward are `history.back()` and
  `history.forward()` evaluated in the page (wry has no history API), so both stay enabled except
  Back before a second page loads. The address shown is the last URL from the page-load and
  navigation handlers.
- **WebGL**: works (WebGL 2.0 reported, the fingerprint image drawn). Cookies and storage are
  WKWebView's defaults; no isolation option was set.
- **Coexistence**: the native view sits above everything cpui draws, so cpui tooltips, menus and
  overlays cannot cover it, and keys sent to the page never reach cpui (KI-109, KI-110).
- **Scenario** (one run on a loaded machine, not a result): page `load` event 1.1 to 2.8 s after
  the request, the native UI drew 161 frames meanwhile (p50 16.7 ms, p99 33.9 ms, 2 dropped),
  app RSS 133 to 153 MB, the WebKit helpers went from 1 to 4 processes and from 2 to 138 MB, both
  messages arrived.

## Single instance and deep links

Verdict: **neither is in cpui; both are hand-built (a socket and an Apple event handler).**
`instance.rs` (single instance, link parsing) and `links.rs` (the system URL event).

- **Single instance**: a normal launch (no scenario, state or `--exit-after-first-frame`, and not
  `--no-single-instance`) tries to connect to a Unix socket in the user's temporary folder
  (`battle-cpui-<uid>.sock`, mode 0600). If someone answers, it sends `focus` (or
  `open battle-cpui://...`) and exits printing `INSTANCE=running`; otherwise it removes a stale
  socket, binds, and serves lines from a thread that queues them and wakes the app. The first
  instance handles a queued line in `update`: it brings the main window forward (`show_main`, which
  also reopens it) and follows the link. Verified live: a second launch with `battle-cpui://row/3`
  made the running window show the item 3 page, and a launch without a link only focused it.

- **Links**: `battle-cpui://row/<id>` opens the row's detail page (and starts loading the list when
  the row is not loaded yet); `battle-cpui://route/<path>` navigates to a route. Anything else is
  refused by the parser (unit tested), so the socket and the system event can only navigate.

- **System delivery**: macOS sends a URL as the Apple event `GURL`/`GURL` to an app whose
  `Info.plist` declares the scheme. `links.rs` registers an `NSAppleEventManager` handler through
  `objc2` (`define_class!`) before the event loop starts, so the link that launched the app is kept.
  winit does not forward it and cpui has no URL event. Verified from a packaged bundle
  (`scripts/package-macos.sh --out=results/tmp/phase3/cpui cpui`, never `/Applications`), always
  with `open -a "<path>/Battle CPUI.app" ...` because an installed copy may also be running (each
  app registers its own `battle-<key>://` scheme). The app prints `LINK_OPENED=<url> ROUTE=<route>`
  and `FILE_OPENED=<path>` (read with `open --stdout`):

  | Case                        | Cold (app not running)         | Warm (running)                                                           |
  | --------------------------- | ------------------------------ | ------------------------------------------------------------------------ |
  | `battle-cpui://row/12`      | pass, `ROUTE=/item/12`         | pass (`row/7` gave `/item/7`)                                            |
  | `battle-cpui://route/files` | pass, `ROUTE=/files`           | pass, `ROUTE=/files`                                                     |
  | `data.csv` with `open -a`   | pass, Files shows 100,000 rows | pass                                                                     |
  | `doc.md` with `open -a`     | pass                           | pass                                                                     |
  | second `open -n -a` launch  | n/a                            | pass: `INSTANCE=running`, the new process exited, the first kept its PID |

  The CSV case was also checked on a screenshot of the window (Files route, `data.csv`, status
  "100,000 rows · 12 columns").

- **Open-file events**: not in winit or cpui, so a document opened with the bundle did nothing at
  first (the `Viewer` document types were declared, no handler existed). `links.rs` now also
  handles the `aevt`/`odoc` Apple event and queues `file <path>`; the Files route opens it. The
  handler must be registered from `NSApplicationWillFinishLaunchingNotification`: registered
  before the event loop AppKit's own `odoc` handler replaced it (no event arrived, cold or warm),
  and registered in the first `update` it worked warm but missed the file that launched the app.

- **Effort**: about 1.5 h for the socket and the URL handler; the open-file handler and its
  three tries about 1 h. `define_class!` and `AnyThread::alloc` were the only API lookups.

## Dock and autostart

Verdict: **none of it is in cpui; the badge, the Dock menu and the login item are platform code.**
`dock.rs` and `login.rs`.

- **Badge**: `NSApp.dockTile.badgeLabel` through `objc2`, set from `App::update` whenever the
  number of open child windows changes (scenarios skip it). Read back from the tile, a run with
  three children said `Some("3")`.
- **Dock menu**: AppKit asks the application delegate for `applicationDockMenu:`. winit owns the
  delegate and cpui has no hook, so the method is added to the delegate's class at run time
  (`class_addMethod`, type encoding `@@:@`) and returns an `NSMenu` with "Open Window" whose
  target is a leaked instance of a `define_class!` object that sends `Cmd::OpenChild` through the
  command channel. Asked directly, the delegate answered `["Open Window"]`. Right-clicking the
  Dock was not done by hand (KI-115). It is gone in tray-only mode, as the Dock icon is.
- **Launch at login**: Settings > Startup has a switch that writes or removes
  `~/Library/LaunchAgents/dev.battle.cpui.plist` (`RunAtLoad`, this executable). launchd reads that
  folder at login, so no `launchctl` call is needed and it works without a bundle. The modern
  `SMAppService.mainApp` needs the installed bundle and was not used. The tests write to a
  temporary folder, never to the real one, and `plutil -lint` accepts the file.
- **Effort**: about 2 h; the Dock menu was the only hard part (adding a method to a class cpui does
  not own).

## Secure storage

Verdict: **not in cpui; `security-framework` talks to the Keychain.** `keychain.rs`; Settings > API
token has Save Token, Read Back and Remove for a dummy token.

- **Calls**: `set_generic_password`, `get_generic_password` and `delete_generic_password` on service
  `dev.battle.cpui`, account `api-token`. Saving again replaces the item; a missing item
  (`errSecItemNotFound`, -25300) reads as none and deleting it is not an error. The crate was
  already in the lockfile (3.7.0, the same in all three apps), so it adds no new crate.
- **Threading**: each call runs on a worker thread and reports through a channel and the `Waker`,
  because a read of an item that an older build of an ad-hoc signed binary wrote makes the system
  ask the user for permission, which blocks the calling thread until answered. That prompt was not
  seen: the items were written and read by the same binary.
- **Check**: tests save, read back, replace and delete against the real login Keychain under a
  service name that includes the process id, and click the three Settings buttons the same way. The
  status line says whether the token read matches the one saved in this run, or came from an
  earlier run.
- **Effort**: about 40 minutes; no API surprises.

## App folders and logging

Verdict: **not in cpui; the app wrote the lookup and the logger.** cpui at `f4a1586` has no
per-user data, config, cache or log folder API and no logger: searching `vendor/cpui` for
`application support`, `data_dir`, `app_dir`, `config_dir`, `Library/Logs`, `ProjectDirs`, `log::`,
`tracing` and `env_logger` finds only font-search paths
(`crates/cpui-render/src/text/font_path.rs:331-352`) and unrelated test names. No rotation either.

- **What the app uses**: `shared/app_log.rs` (copied unchanged; `make check-shared` passes) with
  `builtin = None`. Folders: `APP_DATA_DIR` / `APP_LOG_DIR`, else
  `~/Library/Application Support/dev.battle.cpui` and `~/Library/Logs/dev.battle.cpui`. The log is
  `cpui-bench.log` (5 MB rotation to `cpui-bench.1.log`), started in `main` right after the crash
  hook, so panics reach the file through the shared hook. `log = "0.4"` is a direct dependency now
  (it was in the lockfile already, 0.4.35).
- **Data folder use**: without `--db` the app opens `<data>/battle.db` when it exists (not for
  `--scenario=...` runs, which keep their placeholder rows without `--db`). `find_fixture`
  (editor, images, files) tries the CLI flag, then `<data>/<name>`, then the `results/tmp` walk-up.
  `--scenario=term-flood` has no code in this app (no fixture to look up).
- **Log content**: startup line, window open and close, DB query and insert, HTTP fetches, file
  open and load, update check and install, deep links and opened files, activation policy
  switches, quit reason. The old `eprintln!` errors (tray, menu, hotkey, notification, sort
  thread, theme file, activation policy) are `log::error!` now; trace output behind
  `CPUI_BENCH_TRACE`, `fail()` and the CLI errors stay on stderr.
- **Help > Show Log Folder** runs `open <logs>`; the menu item is a normal muda item.
- **Checked**: `APP_DATA_DIR=<tmp>/data make install-data APP=cpui`, then the release binary with
  both variables and no `--db`: the grid loaded 10,000 rows from `battle.db`, the log held the
  startup line, the window, the query (4 ms) and, after the close button, the quit reason; the menu
  item opened a Finder window named `logs`.
- **Gap**: the window-closed line prints cpui's `Window` id (`Window(Id(...))`), not the name,
  because the name is only known when the window opens.

## Animation

Verdict: **a small built-in animation layer that drives cpui's own widgets from one duration;
everything else is hand-built from `animate_with` or a timer.** `motion.rs`; the table is
`docs/design.md` "Motion".

- **What cpui provides**: `Theme::motion` (seconds) drives the hover and press colors of buttons,
  the enabled and disabled fade, the focus ring, checkbox, radio and switch knob, tabs, table row
  hover and selection, the sidebar selection, menus and toasts, so none of those needed code.
  `ui.animate_with(key, target, Motion::new(s).easing(..))` eases a number toward a target with a
  retarget-from-where-it-is rule (interruptible by construction); `Easing` has `Linear`,
  `EaseIn`, `EaseOut`, `EaseInOut` and `CubicBezier(x1, y1, x2, y2)`. A new key starts at its
  target, so an animation that must start from 0 (a fade in) needs its own `Instant`. No springs,
  no transforms (no scale, no rotation), and `Container::opacity` and `offset` are the only ways to
  fade and move a subtree.
- **Tokens**: `motion.fast_ms` of the shared themes becomes `Theme::motion` (`theme.rs`), so a
  theme file changes the speed of every built-in animation, live; the rest (`normal_ms`,
  `press_scale`, `tooltip_delay_ms`) are read into `motion::Tokens` for the hand-built ones. The
  `cubic-bezier(0.2, 0, 0, 1)` curve is passed to the animations written here
  (`motion::TOKEN_CURVE`) and is not used by the built-in ones (they use `EaseOut`).
- **Hand-built**: the child window content fades in and rises 8 px over `normal_ms`; the error
  banners (network, database, background task) slide down 8 px and fade in; the rows fade in when
  a list replaces the empty state; the status bar's progress bar eases to each new value
  (`animate_with`); "Insert 10,000 Rows" turns into a spinner with "Inserting…" while it runs
  (`Button::loading`, built in). The sidebar's 200 ms width animation was already there.
- **Reduce Motion**: read from `NSWorkspace` about twice a second (or `--reduce-motion`); then
  `Theme::motion` is 0 for both themes, which turns every built-in animation off, and the
  hand-built ones drop the movement and keep a `fast_ms` fade. cpui has no per-property switch, so
  colour fades go too (KI-119).
- **Not possible**: the press scale of buttons, the 96 % scale of a window opening, the sort
  arrow turning 180 degrees (the header draws a different glyph), and a tooltip delay of 500 ms
  (fixed at 100 ms in cpui).
- **Cost** (one run each on a loaded machine, not results; `--reduce-motion` against the default):
  `scroll` p50 16.67 ms against 16.66 ms, p99 16.9 against 16.8 ms, 8.2 % against 7.8 % of a
  core, no dropped frames; `multiwindow` opened five windows in 105.7 ms against 104.9 ms. The
  animations did not drop a frame in either.
- **Effort**: about 2.5 h.

## Scrollbars

Verdict: **cpui draws an overlay scrollbar for its scroll containers; the missing parts, and the
views cpui does not scroll, are hand-built.** `scrollbar.rs`; the spec is `docs/design.md`
"Scrollbars".

- **Built in** (`ui/scroll.rs`): every `ui.scroll()` area, `ui.list` and `ui.table` shows a thumb
  on overflow (vertical, or horizontal after `flex_row`) at the pointer's hover, while it is
  scrolled or dragged, and fades it out; the thumb is proportional (24 px minimum), can be dragged,
  and is 6 px wide at 30 % of the text color (50 % under the pointer). No code is needed: the Files
  Markdown list, the CSV table, the Images grid, the data grid, the About credits and the layout
  demo get it. Not there: a track to click (paging, Option-click), an always-visible style that
  follows System Settings, a thumb that widens under the pointer, and theme tokens for the
  thumb (KI-123).
- **Hand-built** (`scrollbar.rs`, one function and a small state): used where cpui scrolls
  nothing, the terminal's scrollback (one area per row, so the offset is `display_offset`) and the
  code editor (its own `scroll` offset). Overlay mode shows the thumb while the content scrolls, is
  dragged or hovered, and fades it over 0.4 s after 0.9 s (`animate_with`); legacy mode
  (`NSScroller.preferredScrollerStyle` is 0, read through `objc2` about twice a second) keeps a
  track and the thumb; the thumb is 7 px and 11 px under the pointer; a click on the track pages
  (90 % of the view), Option-click jumps to the spot; the colors are the theme's `text_muted` at
  50 % and 70 %. The bar and its track are `ui.overlay` boxes, the pointer is read raw from `Input`,
  and the views leave its 14 px grab area out of their own mouse handling. Thumb and offset math
  has unit tests.
- **Horizontal**: the CSV table and the Home grid sit in `ui.scroll().flex_row()` inside a column as
  wide as the columns, so their horizontal bar is cpui's; the Home toolbar used to be the same and
  now wraps in `ui.flow()`. cpui's `Table` has no horizontal scroll of its own (KI-095).
- **Side effect** (KI-124): giving the page an explicit width so a wide toolbar cannot widen it,
  and fitting six columns into 1024 px, changed the Home grid's Name, Category and Price widths.
- **Effort**: about 3 h, of which the horizontal-scroll layout of the Home page was half.

## DX notes

Friction log, in the order it happened. Times are rough.

1. **Pinning** (5 min). The research gave the rev; `cargo fetch` resolved the workspace members
   from the git checkout without trouble. Cold build of the dependency tree was the first
   surprise: reqwest, hyper and tokio arrive through `cargo-packager-updater`, not through cpui.
2. **API guessing** (first build). Almost everything compiled on the first try: `ui.row()
   .children(..)`, `ui.button(format_args!(..)).primary().clicked()`, `ui.list(n).row_height(..)
   .show(..)`. The two errors were mine: `muda` 0.22 takes `Arc<dyn Fn>` in
   `MenuEvent::set_event_handler` while `tray-icon` takes a plain closure (`error[E0308]:
   expected Arc<dyn Fn(MenuEvent) + Send + Sync>, found closure`), and `Action::name` takes the
   action by value. An AI assistant would guess the cpui API well; the docs have a doctest on
   nearly every method.
3. **Frame timing** (30 min). No frame callback. `App::paint` looked right and produced 709
   samples for 237 frames; found by comparing with `CPUI_TRACE=1` ("frame drawn" lines).
   `renderer.rs:1018-1026` documents "paint runs once per damaged rectangle". Fixed with the
   frame start time from `Ui::elapsed()`.
4. **Tray** (10 min). It worked on the first run. `TrayIcon::rect()` read `(0, 2338, 76, 0)`
   right after creation, which looked like failure; five seconds later it was a real menu bar
   rectangle.
5. **Updater** (15 min). The manifest check does not verify signatures (only the download does),
   contrary to what the spec line "verifies the signature" suggests. I added a download step.
   The key format is "base64 of the whole `.pub` file". No `minisign` binary was installed, so
   `scripts/update-fixtures/` (a small Rust tool) generates keys and signatures.
6. **Testing** (45 min, most of it learning the host layer). Three first-run failures: labels of
   text widgets are in the accessibility `value`, not `label`; `Context::new` has an empty keymap so
   key actions did nothing and gave no error; actions listen to `input.shortcuts`. All three are
   learned by reading cpui's own tests. `AppControl` cannot be built outside cpui, which cost one
   test case and forced `update_core`.
7. **Fonts** (10 min). CFF `.otf` loaded without special handling. `TextInput` has no font option
   (gap). Medium weight needed no setup beyond listing the file.
8. **Window customization** (1 h). `integrated_title_bar` plus `title_bar_insets()` gives the custom
   bar in a few lines. Moving the traffic lights needs raw AppKit: cpui exposes no `NSWindow`, so
   the helper finds the window by title in `NSApplication.windows`. Minimize has no API either.
   First screenshot attempts captured other apps' windows (other agents run apps at the same
   time); the `WINDOW_ID` line and `screencapture -l` fix that.
9. **Immediate mode and borrows** (10 min). The list row closure borrows `self.source`, so row
   actions (copy, delete, select) are collected in locals and applied after `show`. Otherwise the
   style fits Rust well: state is a plain struct and there are no callbacks to box.
10. **Hot reload** (35 min incl. installing `dx`). Patches applied but nothing changed on screen
    until a `Waker` was wired to subsecond's patch handler. This is not in any cpui doc; it follows
    from "an idle window draws nothing". `dx serve` also refuses unknown arguments after the
    flags, so the app could not take `--db`.
11. **Menu and keys** (1 h). One `muda` event handler for the whole process forced a shared
    command channel. The Edit menu problem (responder selectors versus cpui's own key handling) is
    understood but unsolved; there is no way to press keys here.
12. **Stability**. No crash or panic in about 4,000 lines and a dozen full runs. cpui is five days
    old and its docs say 0.x minors can break; `main` and crates.io 0.1.3 differ, so the pin
    matters.
13. **Debugging tools**: `CPUI_TRACE=1` prints window, first frame and per-frame lines; there is no
    inspector or layout overlay that I found.
14. **Crash at exit** (about 3 h, no root cause). One run in about 500 died inside AppKit's frame
    view dealloc with nothing of ours on the stack. Reproduction attempts (zombies, `libgmalloc`,
    scribble, window churn, load) found nothing; the exit path was bypassed with `process::exit`.
    Debugging aids available for cpui: `CPUI_TRACE=1` only. No inspector.
15. **Show quit the app** (20 min, found by accident while reproducing item 14). `update` gets the
    window list from before its own commands, so the quit test saw "no main window, not hidden".
    A cpui doc example (`if app.windows().is_empty() { app.quit() }`) has the same shape, so the
    trap is easy to fall into. Never seen before because tray clicks had not been tried.
16. **Native pieces behind cpui** (Edit actions 1.5 h, tray-only 1 h, About 1.5 h, tray animation
    2 h): cpui exposes no `NSWindow`, activation policy, responder hooks or tray, so each of
    these is `objc2` or `tray-icon` code written by hand (about 400 lines of `platform.rs`,
    `tray.rs`, `tray_anim.rs`). `class_addMethod` on winit's view class (the trick cpui itself
    uses) fixed the Edit menu; a synthesized `NSEvent` delivered with `keyDown:` reuses cpui's
    own key handling. `objc2` calls compile without checking selectors or argument types in a
    release build: a wrong `msg_send!` fails at run time.
17. **Wakes redraw everything**: every `Waker::wake()` (tray ticks, worker results) runs `update`
    and then redraws every window. Fine for a few wakes, but the 10 fps tray animation costs
    7 % of a core. There is no "update without redraw".
18. **Data grid** (2 h including the sort thread): `Ui::table` gave sorting headers, resizing,
    selection and keyboard navigation in about 30 lines. It does not sort, stripe rows, expose its
    scroll area or attach a context menu to a row; each of those cost a workaround or a gap.
19. **Design spec pass** (3 h): fixed 12 px row gaps, a private 3 px focus ring and one
    `Theme` struct with public fields made the spec easy to follow where it matched cpui's own
    shapes and impossible to follow where it did not. Public `Theme` fields and `ui.empty`,
    `ui.alert`, `ui.progress` meant no custom widget was needed.
20. **AI-assistant fit**: wrong guesses this round: `Element<Text>::small()` (it is `text_sm()`),
    `Table` zebra stripes, a `scroll_to_row` for tables, an `Instant` field on cpui's
    `Report` types, and `muda` check items toggling themselves (they do; the app's own state must
    then be pushed back). The docs' doctests corrected most of them within one compile.
21. **Routing** (1.5 h). No router, so `Router` and `Route` were written (30 min). The real cost
    was Home's scroll position: cpui drops scroll state of undrawn widgets and `Table` exposes no
    offset (`error[E0616]`-style dead end: `ctx.scroll` is crate-private), so the app records the
    last built row and replays it through the selection (see Routing). Nested closures in `main_ui`
    capture `self` whole once one calls a `&mut self` method, so route views had to be methods
    called from inside the match arm with their borrows scoped to that arm. A sidebar item
    taking `&mut V` where `V: PartialEq` made the click handling a three-line compare.
22. **AI-assistant fit, routing**: guessed `IconName::Edit` for the editor and `Search` for data
    (fine, but `Code` and `Database` exist); assumed a `Table` scroll setter; nothing invented
    in the sidebar API.
23. **Themes** (1.5 h). `Theme` has public fields and three setters, so the token mapping and the
    four choices were quick. Two surprises: the 240 ms crossfade made the first `theme-switch` run
    read a constant 250 ms (checked in `settings.rs`), and the menu checkmark stayed on the old
    item until `update` was woken again. `NSColor` calls needed no `NSApplication` and worked in
    the tests too. An `objc2` out-pointer call (`getRed:green:blue:alpha:`) compiled without
    type checking of the selector; it worked first time.
24. **AI-assistant fit, themes**: guessed `Color::luma` (absent; `Theme::is_dark` exists) and a
    `Palette`-like struct in cpui (there is none, `set_themes(light, dark)` takes two themes).
25. **Editor** (5 h). `canvas().focusable().keys().ime()` plus `ui.input()` were enough for a code
    editor; the model and highlighter were plain Rust and passed their tests at once. Time went to
    three things. (a) The one-frame-late input described above; `Painter::ime()` and
    `Ui::input()` made the fix possible, and nothing in the docs says how a canvas editor should
    order input and drawing. (b) A test that failed because the click put the caret mid-file (my
    mistake). (c) Synthetic typing: `insertText:` does nothing without marked text, found by
    reading `winit-0.30.13/src/platform_impl/macos/view.rs:393-416`; `keyDown:` works.
26. **Borrow errors, editor**: `Ui::font_system()` borrows the whole `Ui`, so a measure closure
    cannot live across `ui.canvas(..)`; inside the paint closure `Painter::measure` does the same
    job. Worst message: `cannot borrow *ui as mutable because it is also borrowed as immutable`,
    clear and on the right line.
27. **AI-assistant fit, editor**: guessed `Key::Char` (keys are named; text comes separately),
    `Ime::commit()` (it is `text()`), and a `Response::dragged()` (none; `pressed()` plus
    `ui.pointer()` do it). Three corrections by compile.
28. **Layout** (1.5 h). `grid_cols` and `Grow` weights covered the fractional columns; no
    absolute positioning and no RTL mirroring, which the roadmap says. The stress tree needed a
    budget counter to land on exactly 5,000 nodes. A scenario to measure layout alone is not
    possible: only the whole frame is observable. The layout code compiled on the first try.
29. **Accessibility and IME** (2 h). The AccessKit tree needed two `aria_label` calls; the rest
    was a test that walks `Context::accessibility()`, which compiled and passed at once. Time
    went to the live check: the first System Events dump of a new process showed only the window
    buttons (the tree is created on the first AX query), which looked like "no accessibility"
    until a second dump. About 30 minutes went into injecting `setMarkedText:` for a live IME
    check, without result (focus never reached the search box in that run); dropped.
30. **AI-assistant fit, accessibility**: no wrong API guesses; `aria_label` and `TreeUpdate::focus`
    were found by reading `widget.rs` and `access.rs` before writing.
31. **Images** (1.5 h). `Bitmap::from_png`, `ui.image` and `ui.list` were the whole API, and the
    docs' doctests showed each. One compile error each for `IconName::Images` (it is `Image`) and
    `theme.radius_md` (it is `radius`). Clippy asked for an iterator instead of an index loop.
    The `png` feature on the cpui dependency is not on by default, which the crate docs do say.
32. **Clipboard and drop** (1.5 h). Text copy, JSON copy and file drop were one call each. The
    image paste was the one real gap: a first search for "image clipboard" in the crate found only
    the string type, so it became 30 lines of `objc2` plus `Bitmap::from_png`. Reading
    `app/view.rs` showed that Cmd+V always arrives as a shortcut, so the editor can see a paste
    with no text on the clipboard. A synthetic right click for the row menu needed two frames
    (press, then the menu), found by trying. The editor strip first sat flush against the window
    edge: a padding and height budget, fixed after the screenshot.
33. **Dialogs** (1.5 h). The file dialog and `alert_dialog` APIs matched their doctests. Two things
    cost time: menu commands have no `Ui`, so Export and Import go through a request flag
    that the next frame turns into `show_file_dialog`; and `alert_dialog` needs `open_dialog` once
    and a call every frame afterwards, so the "closed by Cancel or Escape" case is found by asking
    `is_dialog_open`. A test of the native panel is impossible (the panel is out of process): the
    tests feed `Input::file_dialog` instead. Worst error: none; `FileDialog::directory(&PathBuf)`
    compiled through `Into<PathBuf>` on the first try.
34. **Notifications** (1 h plus the live check). The API is five methods. `cpui` is a git
    dependency, so `cpui-notify` is a second git dependency on the same rev; adding it re-resolved
    three unrelated lockfile edges (`getrandom`, `windows-sys`, platform-only) and no crate version
    the other apps share. `Permission` is `non_exhaustive`, so the first `match` failed with
    `error[E0004]: non-exhaustive patterns: `_` not covered`. The spec's "Show" action does not
    exist; the live permission question could not be answered.
35. **Crash handling** (45 min). The hook, the queue and the scenario were plain Rust. The one
    cpui-specific point was the wake-up: a report that arrives while the window is idle shows
    nothing until something redraws, so the hook holds the `Waker`. The first banner layout put
    "Dismiss" off the right edge (the content column is as wide as the toolbar, KI-052), found
    in a headless snapshot; the button now sits next to the message.
36. **Collapsible sidebar** (1.5 h). `resizable` plus `animate_with` was the plan from the docs and
    it compiled on the first try after one borrow fix (`sidebar_drawn` is mutably borrowed by
    `resizable` until `.second` returns, so the image grid reads a copy). Two design points took
    thought: the tree must not change shape when collapsed (it would reset the table's scroll),
    which leaves the 5 px handle; and the scenario's first run read 0.27 ms because the command ran
    before the sidebar was built in the same frame, so it now sends the command like a menu item.
    The live check of the menu relabelling worked at once. I also ran "Insert 10k" against the
    shared `results/tmp/seed.db` during the notification check and had to delete the 10,000 rows
    (`id > 100000`) afterwards.
37. **Files window** (about 5 h). Three things shaped it. (a) cpui has no Markdown widget and its
    virtual list takes one row height, so the document became a pre-laid-out list of one-line rows
    (`markdown.rs`): wrapping from a table of glyph advances measured once, images cut into
    strips. It worked on the first full run, but only because `ui.rich_text` exists. Worst
    compile error: none; clippy asked for `as_chunks` over `chunks_exact(3)`. (b) The first CSV
    screenshot showed the toolbar missing: 12 columns made the table wider than the window and the
    parent column grew with it (no clipping). The fix was a horizontal `ui.scroll().flex_row()`
    around a column of the columns' total width, found by reading `container.rs` docs for
    `scroll`. (c) `notify` was `"8"` here and `"9"` in the other apps, so the Files commit also
    moves it to 9 (same lockfile version in all three). Time lost: about 20 min on (b).
38. **AI-assistant fit, Files**: no invented APIs. One wrong guess about `Waker` (assumed
    `Waker::inert()`; it is `Waker::new(|| {})`, found in `tests.rs`) and one borrow rework
    (`Table::sort` and `column_widths` borrow `csv.sort` while the row closure borrows `csv`:
    the fields are copied out and put back). Two corrections.
39. **Charts window** (about 6 h). The drawing API compiled on the first try (`Frame::stroke`,
    `custom_area`, `Painter::line`); the time went to speed. First run: 1 frame per second. The
    cause was not the 40,000 line segments but the 100,000 scatter dots redrawn every frame
    because a custom area repaints without `.revision(n)`; found by timing each area, about
    1 h. Second: moving the hover tooltip repainted the dots again (an area over the plot makes the
    whole plot damaged); moving it to `ui.overlay` fixed it. Lost about 1 h on a scenario that ran
    for 100 s and was killed by the 120 s guard. `Color::argb` is private (I wanted it for a
    revision hash). Worst compile message: clippy `wrong_self_convention` on `to_screen(&self)`
    for a `Copy` type.
40. **AI-assistant fit, Charts**: no invented APIs; one wrong assumption about where `App::paint`
    runs relative to the heartbeat: the first hover probe measured 0.2 ms because the stamp was
    taken one pass early. Moving the stamp into the paint of the tooltip itself fixed it.
41. **Terminal window** (about 5 h). `rio-vt` compiled on the first attempt from the research
    note's sketch. Time went to cpui, not the engine: (a) a revision per row was the only way
    to get "dirty rows only", and it works in a window but not in the headless host (it paints
    every area each frame), so the test checks the revisions instead; (b) a bug of mine
    (`palette.bg == 0xffffff` as "not set yet" matched the light theme and bumped every row every
    pass) showed up as every revision changing between two frames, found by that test, 20 min;
    (c) `Input` is not `Clone`, so `ui.input().clone()` silently cloned the reference and gave
    `cannot borrow *ui as mutable because it is also borrowed as immutable`, which points at the
    right line but not at the cause; (d) typed text and special keys of one frame have no order
    (text is handled first). The login-shell test needs the user's shell and `login`, and passed.
42. **AI-assistant fit, Terminal**: two wrong guesses: `Input::ctrl` and `Input::alt` (they do not
    exist; the keys come as `Shortcut`), and `Color::to_rgba8` (colors are `f32` fields).
43. **Web view** (about 2 h, the quickest item). The plan from the research ("find the NSView,
    give wry a handle") worked first time: `build_as_child` on the content view, bounds in
    logical pixels from the area's paint rectangle, WebGL on, messages both ways. One compile
    error: `PageLoadEvent` has no `PartialEq` (`matches!` instead). Surprises: WebKit's helper
    processes are XPC services, not children of the app, so "processes added" had to be counted by
    name across the machine; wry has no back or forward calls.
44. **AI-assistant fit, Web view**: no wrong APIs; I first assumed wry would hand back a history
    API. Checking `wry-0.58.2/src/lib.rs` showed `evaluate_script` and `reload` only.
45. **Single instance and deep links** (1.5 h). A socket was the least code; the live check found
    a bug in my own code (the filter returned the URL without its `open` prefix, so the first
    instance came forward but did not navigate), 10 min. `objc2` 0.6 needed `use
    objc2::AnyThread` for `alloc` on a `define_class!` type: `error[E0599]: no associated function
    or constant named alloc found for struct UrlHandler`, which does not mention the trait.
46. **Dock and autostart** (2 h). The badge was three lines. The Dock menu took most of the
    time: no delegate access, so `class_addMethod` on `NSApp.delegate`'s class. Wrong first
    attempts: passing `Some(imp)` (`expected fn pointer, found Option<..>`, the objc2 0.6 binding
    takes the function directly) and a manual C-string for the type encoding (clippy wants
    `c"@@:@"`). Checking it without clicking the Dock: call the method on the delegate and read the
    menu's titles (done in a trace line).
47. **Secure storage** (40 min). The crate's three functions mapped to the three buttons. The
    only design decision was the worker thread (a permission prompt would freeze the window). No
    compile errors; the tests use the real Keychain, so a machine with a locked Keychain would fail
    them with the system's error text.
48. **Animation** (2.5 h). The built-in widgets already animated, so the work was the tokens (one
    line in `theme.rs`), Reduce Motion (a poll and `motion = 0`) and five hand-built effects.
    Surprises: `animate_with` starts a new key at its target (no fade from 0 without a timer of
    my own), `Container::offset` and `opacity` are the whole transform story, and the retained
    `Theme::motion` is one number for colour and movement alike. A wrong guess: reading the
    theme's motion back from `Context` (there is no accessor), so the app records the value it
    handed over.
49. **Scrollbars** (3 h). cpui already drew bars for its containers, so the work was the views it
    does not scroll and the gaps (track paging, legacy style, hover widening). The Home grid cost
    the most: the page column was as wide as the toolbar (966 px), so nothing ever scrolled
    sideways and the window clipped it; fixing the width exposed that six columns at the design's
    widths do not fit 1024 px (a truncated `Jan 1, 2...` date showed it), found by screenshot.
    A test that dragged the thumb failed because it pressed where the thumb had been before the
    page click moved it (my test, not the bar).
50. **Install and relaunch** (1 h). `Update::install(bytes)` took the bytes `download` already
    returned, so keeping them in the report was the whole change; the scenario contract fitted a
    window-less path in `main`. The one trap was the relaunch: a child spawned while the first
    instance still held the single-instance socket exits at once ("asked it to come forward"), so
    the UI path waits for the parent PID in a shell. `make update-e2e` passed on the first run.
51. **Deep links and open-file from a bundle** (2 h). The URL handler from earlier worked cold and
    warm on the first try. Opening a `.csv` did nothing: no error, no stdout. Two wrong guesses
    (registering `odoc` before `cpui::run`, then in the first `update`) before the
    `NSApplicationWillFinishLaunching` observer. A first build also failed with
    `error[E0599]: no method named `path` found for enum \`Route\``: the method was `#[cfg(test)]`.
    Reading app output from `open` needed `--stdout`/`--stderr`, which `open` has but its man page
    barely mentions.
52. **Presented-frame audit** (3 h). The quick benchmark reported `routes` warm p50 0.33 ms; the
    reviewer's check was right, one 60 Hz frame is 16.7 ms. Reading `view.rs`, `context.rs` and
    `present/soft.rs` showed the mark sat in the title-bar heartbeat's `App::paint`, before the
    body is drawn and before `present`; cpui has no hook after the present, so the fix is the
    schema's "next frame callback after the draw". First try (next frame start) still read 1 ms
    for `routes` because the app's own wake-ups redraw at once; matching GPUI's display-link tick
    needed an own `CVDisplayLink` (about 60 lines of FFI, `CVDisplayLinkSetOutputCallback`) and a
    16-line restamp over every field the marks write. No compiler trouble; two slips of mine:
    `sed -i` without `''` on macOS left the wrong results directory in use, and a first
    `Scenario::Idle` match needed `crate::cli::Scenario`.
53. **Screenshot review fixes** (2.5 h). KI-052 had said cpui cannot wrap a row; the research
    section on layout already listed `flow()` (`ui/container.rs:782`, a row with `flex_wrap`), so
    the toolbar groups moved into `ui.flow().gap_x(16).gap_y(8)` and wrap at once (first try).
    The Trend column moved last: `TableColumn::w(120)` after the flexible Created column, and the
    sort column indices no longer need an offset. Child cascade: `Options::position` takes screen
    points, so the helper reads the main window's frame and screen from AppKit (`objc2`, checks
    `NSThread.isMainThread` because the unit tests call `child_options`). For `--state=context`
    a synthetic left click was easy (`NSEvent.mouseEventWithType:`) but the same call for a right
    button opened no menu and printed nothing: winit reads `buttonNumber`, which that
    constructor cannot set, so the click arrived as a left click (`CPUI_TRACE=1` showed
    `MouseInput` but no `secondary press`). cpui also takes the menu position from the last
    pointer motion, so the click needs a `mouseMoved:` first. Fix: build the three events as
    `CGEvent`s (`CGEventCreateMouseEvent`, about 25 lines of FFI) and `NSEvent.eventWithCGEvent:`,
    with screen coordinates aimed at the view. A slip of mine: staging hunks from a zero-context
    diff with a script put two hunks in the wrong commits, so two follow-up fix commits repair
    the history instead of an amend.
54. **App data and logs** (about 1.5 h). cpui has no folder API or logger, so the app adds
    `log` and the shared module (nothing to fight there). The one catch was the order in `main`:
    the logger must start after `crash::install_hook()`, and the default database needs the data
    folder before `Bench::new` takes the config. The log lines went into the places where worker
    messages are applied (`apply_db`, `apply_http`, `Files::apply`), so the durations come from the
    messages already there and the UI thread logs only once per operation.

**2026-12-30, checks with a real pointer.** `cpui-notify` 0.4.3 asks for notification permission
with alert and sound only. Once that is given, macOS hides the Dock badge although
`dockTile.badgeLabel` is set, and no call returns an error (KI-172). The app now calls
`requestAuthorizationWithOptions:` itself with the badge option (through `objc2` and `block2`)
before `cpui-notify` does. Increase contrast has no API in cpui; the app polls `NSWorkspace` every
30 frames and when a window becomes active.

## Next steps

Phase 2 batch C is built for cpui, with tests, scenarios and ledger cells: Files window (16),
Charts (18), Terminal (19), Web view (13), single instance and deep links (9), Dock badge, Dock
menu and launch at login (10), Keychain (11), animation (12), and scrollbars (1d). What needs a
person at the machine or the bundle, each with a KNOWN_ISSUES entry:

- real input: a Finder drop and the Open panel for the Files window (KI-096), typing into the real
  shell and IME in the terminal (KI-107), the Dock menu clicked and the badge seen (KI-115), a real
  mouse on the scrollbars and the "Always show scroll bars" setting (KI-125), shortcuts while the
  web view has focus (KI-110);
- the bundle: `battle-cpui://` links and open-file events through Launch Services were checked at
  the packaging stage (KI-114); a link clicked in a browser and the focus change on a second launch
  were not.

Known gaps recorded rather than faked: Markdown rows are wrapped by hand and cannot be selected
(KI-094), Table has no horizontal scroll (KI-095), the live chart runs at about 18 frames per
second on cpui's CPU rasterizer and there is no gradient or pinch (KI-102), the terminal draws no
IME preedit and no grapheme clusters (KI-106), the web view is a native view above cpui's layer
(KI-109), the motion layer has no transforms (KI-119), and cpui's own scrollbars lack a track and
an always-visible style (KI-123). The Home grid's Name, Category and Price columns are narrower
than the design to fit the 120 px Trend column (KI-124).

Not started: nothing from batch C. Batch D (packaging, screenshots, measurement) needs the user:
`make bundles`, the states in `docs/screenshots/`, and the sudo measurements.
