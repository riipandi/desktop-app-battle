# Test app

Every `apps/<key>-bench` implements the same app, so the frameworks are measured on the same work.
This page is the behavior spec. The look (layout, labels, colors, motion) is in
[design.md](design.md), the scenario JSON fields in [scenario-schema.md](scenario-schema.md), and
the status of each item per framework in [LEDGER.md](LEDGER.md).

Items are referred to by phase and number elsewhere: "item 3" is phase 1 item 3 (tray and menus),
"phase 2 item 13" is the web view.

The apps must look and read like a finished macOS app, even though they exist for measurement:
layout, labels, formatting, styling, and every state (empty, loading, error, disabled) follow
[`design.md`](design.md), identically in every app.

## Phase 1

1. Main window 1024×768 with a title, a button, and a virtual table (the data grid below). The main
   window
   uses a custom titlebar: native titlebar hidden, content drawn into the titlebar area (app
   title plus the search box), native macOS traffic lights kept and repositioned to fit a 40 px
   bar, the bar drags the window, and double-click zooms (follows the system setting).
   `--native-titlebar` switches back to the standard titlebar (for comparison).

   The data grid shows rows from SQLite or HTTP as a table, not a single-column list: columns
   `id` (Obel Mono, right-aligned), `name`, `category`, `price` (right-aligned, two decimals), and
   `created_at`; a sticky header; click a header to sort ascending, again for descending (sorting
   100,000 loaded rows runs off the UI thread); drag a column border to resize it; virtualized
   rows with alternating background; single-row selection. It starts with the first 10,000 rows
   and holds up to 100,000 after "Load".

2. "Open child" button opens a 400×300 child window. Repeatable up to 5 times. Children use a
   frameless window with fully custom close/minimize buttons, rounded corners, and a
   translucent (vibrancy/blur) background where supported. The UI follows the system light/dark
   appearance and switches live when it changes.

3. Tray icon with a menu: Show, Hide, Open child, Quit. The icon comes from `assets/tray/` (see its
   README): on macOS the 18/36 px template image marked as a template so the system tints it;
   `tray.ico` on Windows; the color PNGs on Linux. Never use the app icon or an ad-hoc image in the
   tray. The icon switches to the `busy` variant while a DB write or HTTP fetch runs. A "Hide from
   Dock" checkbox (tray menu "Options" submenu and View menu) switches the app between a regular app
   and a tray-only app at runtime (no Dock icon, not in Cmd+Tab); `--tray-only` starts in that mode,
   and windows stay reachable from the tray and the global hotkey. On macOS an app without a Dock
   icon has no menu bar, so in tray-only mode the app switches to a regular app while any of its
   windows is open (menu bar, Dock icon, and Cmd+Tab entry appear) and back to tray-only when the
   last window closes; the "Hide from Dock" checkmark stays on throughout. While a DB write, HTTP
   fetch, or file load runs, the tray plays the animation from `assets/tray/*/anim/` at 10 fps and
   shows the progress as tray title text on macOS (e.g. `42%`) and in the tooltip; it ends on the
   busy badge for 2 s, then idle. Application menu bar, same structure everywhere (shortcuts shown
   for macOS; use Ctrl instead of Cmd on Windows/Linux):
   - **App menu (macOS only, titled with the app name)**: About <App> (opens the custom About
     window; Opt+click opens the standard macOS About panel), Check for Updates…, Settings… (Cmd+,),
     Services submenu (system-provided), Hide <App> (Cmd+H), Hide Others (Opt+Cmd+H), Show All, Quit
     <App> (Cmd+Q). On Windows/Linux, About and Check for Updates move to Help, Settings to File (or
     Edit → Preferences on Linux), and Quit/Exit to File.

   - **File**: New Window (Cmd+N), Open Editor (Cmd+E), Open File… (Opt+Cmd+O), Load from DB
     (Cmd+O), Fetch from HTTP (Shift+Cmd+O), Insert 10k, Import…, Export…; separator; Recent submenu
     (last 3 actions, updated at runtime; choosing one runs it again); separator; Close Window
     (Cmd+W).

   - **Edit**: Undo, Redo, Cut, Copy, Paste, Select All, Find (Cmd+F, focuses search). On macOS
     these must work in the search box through the standard responder actions, including
     system-added items (AutoFill, Emoji & Symbols, Start Dictation) when the system adds them.

   - **View**: Toggle Dark Mode (checkmark item), Show Fonts Window, Zoom In, Zoom Out, Actual Size
     (Cmd+=, Cmd+-, Cmd+0, scales UI text), and exactly one Enter Full Screen (Ctrl+Cmd+F on macOS,
     F11 elsewhere). On macOS AppKit adds its own Enter Full Screen to a View menu unless the menu
     already has a native full screen item; an app whose item AppKit does not recognize leaves
     it out so the menu does not show two.

   - **Window**: Minimize (Cmd+M), Zoom, Bring All to Front, and the list of open windows
     (macOS adds this automatically when the menu is registered as the Windows menu).

   - **Help**: Documentation (opens a URL), Show Log Folder (opens the log folder in Finder), and
     on macOS the system Help search field.

   - Dynamic state: "Insert 10k" is disabled while a DB write runs; the dark-mode checkmark
     follows the current appearance.

   - Context menu (right-click) on a list row: Copy Name, Copy as JSON, Delete Row.

   - **Closing and quitting.** A "Keep Running When Closed" checkbox (tray menu "Options" submenu
     and Settings, off by default, `--keep-running` turns it on at start, saved as `keep_running` in
     `<data>/settings.json`) decides what closing the main window does:

     | Mode                          | Close main (button, Cmd+W)         | Quit from the app menu (Cmd+Q) | Tray Quit |
     | ----------------------------- | ---------------------------------- | ------------------------------ | --------- |
     | Regular, keep running off     | Quits                              | Quits                          | Quits     |
     | Regular, keep running on      | Closes windows; Dock and tray stay | Quits                          | Quits     |
     | Tray-only (Hide from Dock on) | Closes windows; tray stays         | Closes windows; tray stays     | Quits     |

     Tray-only always keeps running, whatever the checkbox says. Children close with the main
     window. With no window open, tray Show, the global hotkey, a click on the Dock icon (regular
     mode), and a deep link open the main window again.

   - **Keyboard shortcuts** (in addition to the menu accelerators above):
     - List: Up/Down, PageUp/PageDown, Home/End move the selection; Enter opens the row in a
       child window; Cmd+C copies the selected row.
     - Escape closes the focused child window; Tab/Shift+Tab cycles focus (search box, buttons,
       list).
     - Chord: Cmd+K then Cmd+T toggles dark mode.
     - Global hotkey Ctrl+Opt+Cmd+; (semicolon) shows/hides the main window even when the app is in
       the background. (Ctrl+Opt+Space is taken by macOS input-source switching.)
     - `--keymap=<file.json>` overrides bindings at startup (format: `{"action": "shortcut"}`),
       and the menu shows the overridden shortcut.
     - When the search box is focused, text editing keys (Cmd+A, Cmd+Z, arrows) go to the text
       field, not to list or app bindings.

4. SQLite panel: "Load" button fills the list from `items` table (100,000
   rows), a search box filters with `LIKE`, and an "Insert 10k" button writes
   rows in one transaction. All database calls run off the UI thread.
   Database path is given with `--db=<path>`.

5. Fonts: UI text uses embedded Allo; the list rows' id column and the search box use embedded Obel
   Mono. A "Fonts" child window shows sample text in Allo, Obel Mono, and two system fonts
   (`Helvetica Neue`, `Menlo`), each in Regular/Medium/Bold. `--no-embedded-fonts` uses system
   fonts only (to measure the cost of embedding at startup).

6. HTTP panel: "Fetch" loads `items.json` into the list; "Fetch 100" runs the 100 small requests
   and shows a progress count. Requests run off the UI thread and are cancelled when their window
   closes. The base URL is given with `--http-base=<url>`.

7. Update: "Check for updates" in the main window and tray menu reads the manifest at
   `--update-url=<url>` (served by the local fixture server), verifies the signature, and shows
   "up to date" or "update available". Download, install, and relaunch are verified later at the
   packaging stage using a signed bundle; the app only needs the code path wired.

8. CLI flags for automation:
   - `--exit-after-first-frame`: print `FIRST_FRAME_MS=<n>` to stdout, then exit.
   - `--scenario=<name>`: run the scenario, print metrics as one JSON line to stdout, then exit.
     Field names and definitions are fixed in `docs/scenario-schema.md`.
     Names: `idle`, `scroll`, `multiwindow`, `db-load`, `db-search`, `db-write`, `table-sort`,
     `table-resize`, `http-load`,
     `http-concurrent`, `http-slow`, `update-check`.
   - `--duration=<seconds>`: how long `idle` and `scroll` run (default 10), so external samplers
     (`powermetrics`, `footprint`) get stable readings.
   - On start, print `PID=<pid>` to stdout so scripts can attach samplers.
   - Each time a window opens, print `WINDOW_ID=<CGWindowID> NAME=<main|child-N|fonts|...>`
     (on macOS the `NSWindow.windowNumber`), so scripts can capture that window.
   - `--state=<name>` opens the app in a fixed UI state for screenshots (see "Screenshots"):
     loads data, opens the named window, applies the theme from `--theme=light|dark`, then
     prints `STATE_READY` and keeps running.

9. Tests (`cargo test`), using the framework's own test tooling where it exists, same cases in
   every app:
   - state logic: filter results for a query, insert updates the count;
   - UI: click "Open child" opens a window; closing main closes children;
   - UI: typing in the search box filters the list (with async DB work awaited);
   - UI: scrolling the list to row 9,999 renders that row;
   - headless: whether the UI tests run without a visible window or display.

   Tests that the framework cannot support are marked `#[ignore]` with a reason, not deleted.

10. If the framework lacks a feature, keep the app working without it and record the gap in
    `docs/research/<key>.md`. Do not fake it.

## Phase 2

Built after phase 1 (items 1 to 10) works and is verified. Same rules: identical behavior in every
app, gaps recorded instead of faked.

1. **Editor window** (File → Open Editor, Cmd+E): two tabs.
   - Plain textarea loaded with `results/tmp/editor/plain.txt` (10,000 lines), Obel Mono.
   - Code editor loaded with `results/tmp/editor/sample.rs` (10,000 lines): line numbers,
     syntax highlighting with `syntect` (pinned, pure-Rust regex feature) unless the framework
     ships its own highlighter, selection, undo/redo, current-line highlight.
   - Fixtures from `scripts/editor-fixtures.sh` (deterministic).
2. **Layout window** (View → Layout Demo): nested flex rows/columns, a grid with fractional
   columns, wrapping text, min/max constraints, an absolutely positioned overlay, and an RTL
   toggle that mirrors the layout. `--scenario=layout-stress` builds 5,000 nodes.
3. **Images window**: 1,000 thumbnails generated from `scripts/image-fixtures.sh` in a scrolling
   grid (`--scenario=images`).
4. **Accessibility**: every control has a role and label; the list exposes rows; focus order is
   logical. Verify with Accessibility Inspector and VoiceOver.
5. **IME and i18n**: the search box and editor accept Japanese/Chinese composition and Arabic;
   the Fonts window adds a mixed-script line (Latin, CJK, Arabic, Devanagari, Thai, emoji ZWJ).
6. **Clipboard and drag and drop**: copy a row as text and as JSON; paste an image into the
   editor window (shown, not saved); drop a `.json` file on the list to import rows; drag a row
   out as a file.
7. **Dialogs**: File → Export (save dialog, JSON), File → Import (open dialog), confirm dialog
   before Delete Row, folder picker in Settings.
8. **Notifications**: notify when "Insert 10k" finishes, with a "Show" action.
9. **Single instance and deep link**: second launch focuses the first window;
   `battle-<key>://row/<id>` (for example `battle-cpui://row/12`; each app has its own scheme) opens
   that row; registering requires the bundled `.app`, so verify at packaging time.
10. **Dock and autostart**: Dock badge with the number of open child windows, Dock menu with
    "Open child", "Launch at login" toggle in Settings.
11. **Secure storage**: Settings stores a dummy API token in the Keychain and reads it back.
12. **Animation**: every micro-animation in `docs/design.md` "Motion", plus child windows fading in;
    all respect Reduce Motion.
13. **Web view**: View → Web View (Cmd+Shift+W) opens `https://browserleaks.com/webgl` in an
    in-app web view embedded in a native layout (toolbar with Back, Forward, Reload, URL label
    above it). Use the framework's web view if it has one, otherwise `wry` (pinned). Send one
    message each way (Rust → JS sets a banner; JS → Rust reports `navigator.userAgent` and the
    WebGL renderer string, shown in the toolbar). If embedding is impossible, open a separate
    `wry` window; record which. This test needs internet, unlike the HTTP benchmarks.
14. **Crash handling**: `--scenario=panic-bg` panics on a background thread; the UI must survive
    and show an error.
15. **Routing**: the main window has a sidebar with routes Home (list), Data (SQLite + HTTP), Files,
    Editor, Settings, and About, plus a detail route `/item/<id>` opened from the list. Back/forward
    with Cmd+[ / Cmd+] and trackpad swipe; `--route=<path>` sets the start route;
    `battle-<key>://route/<path>` navigates there (verified at packaging). Home keeps its scroll
    position and search text when returning; Settings is rebuilt each visit. The sidebar expands and
    collapses (toggle button, View menu, Ctrl+Cmd+S, drag below 120 px) as specified in
    `docs/design.md`; `--sidebar=collapsed` starts collapsed. Scenario `sidebar-toggle`.
16. **Files window** (File → Open File…, Opt+Cmd+O; dropping a file on the window also opens it):
    CSV opens in a sortable table (click header to sort, virtualized rows); Markdown renders as rich
    text with syntax-highlighted code blocks (`pulldown-cmark` pinned, unless the framework ships a
    Markdown widget) and local images; a "Watch" toggle reloads on external change (`notify`
    pinned). Parsing runs off the UI thread with a progress bar and a Cancel button. Fixtures from
    `scripts/file-fixtures.sh` (deterministic CSV and Markdown, plus a UTF-8 BOM CSV and one with
    invalid bytes).
17. **Themes**: View → Theme submenu with radio items System, Light, Dark, High Contrast; the
    accent color follows the macOS accent setting; `--theme-file=<file.json>` loads design tokens
    (colors, font sizes, spacing, radius) from `assets/themes/*.json` and reloads them when the
    file changes; all open windows switch together.
18. **Charts window** (View → Charts): a live line chart (4 series from `metrics`: the first 10,000
    points per series as history, then the following rows read at 60 points/s), a bar chart of item
    counts per category from `items` that animates when the data reloads, a 100,000-point scatter
    plot from `points` with hover tooltip and pan/zoom, and a sparkline column in the data grid (32
    points of series `id % 4` from `metrics`, starting at `t = id % 19968`). All drawn with the
    framework's drawing API, using the theme's colors.
19. **Terminal window** (View → Terminal, Ctrl+Backquote): an embedded terminal running the user's
    login shell through the engine above, Obel Mono at 13 px, 10,000 lines of scrollback, selection
    with copy, and resize reflow. The `term-*` scenarios run fixed commands (`cat` of
    `results/tmp/files/term-10mb.txt`, an echo loop) instead of an interactive shell.
20. **App data and logs**: the installed app keeps its files where macOS expects them. Data folder:
    `APP_DATA_DIR`, else the framework's own app-folder API if it has one, else
    `~/Library/Application Support/dev.battle.<key>`. Log folder: `APP_LOG_DIR`, else the
    framework's API, else `~/Library/Logs/dev.battle.<key>` (Console.app lists it). Use
    `shared/app_log.rs` (copied unchanged) for the lookup and the log file `<key>-bench.log`.
    - The data folder holds `battle.db` and the fixture folders `editor/`, `images/`, `files/`
      (`make install-data APP=<key>` copies them from `results/tmp`). Lookup order for each: the
      CLI flag (`--db`, `--fixtures`, and the rest), then the data folder, then `results/tmp`
      found above the working directory or the executable. Without `battle.db`, the grid shows
      its empty state.
    - Log, at `info`: one startup line (version, framework and pinned revision, PID, arguments,
      both folders), window open and close, each DB, HTTP, file, and update operation with its
      duration and any error, deep links and opened files, tray-only switches, the quit reason,
      and panics (through the shared panic hook). No per-frame or per-row records; `RUST_LOG`
      raises the app's level for debugging.
    - Scenarios and benchmarks keep passing explicit flags, so their numbers do not depend on the
      folders.
21. **New scenarios**: `input-latency`, `textarea-type`, `editor-open`, `editor-type`,
    `editor-scroll`, `layout-stress`, `resize`, `images`, `panic-bg`, `csv-load`, `csv-sort`,
    `md-load`, `md-scroll`, `file-watch`, `routes`, `webview`, `theme-switch`, `chart-stream`,
    `chart-interact`, `term-flood`, `term-echo`, `term-resize`, with the same JSON output and
    frame-time definitions as phase 1.

## Packaging stage

After phase 2, each app is packaged for macOS with the same branding:

- App icon from `assets/icon/` (1024 px master → `.icns` via `iconutil`, plus dark and tinted
  variants where supported), display name "Battle <Framework>", bundle id
  `dev.battle.<key>`, version `0.1.0`, category Developer Tools, minimum macOS from the
  framework's requirement.
- DMG with the background from `assets/dmg/background.png` (and `@2x`), app icon on the left,
  `Applications` shortcut on the right, fixed window size, custom volume icon, and a license
  agreement page.
- Tool: the framework's own bundler if it has one, otherwise `cargo-packager` (pinned); a custom
  script only where neither supports a feature (record which features needed it).
- Signing: ad-hoc by default. Developer ID signing and notarization only when the user provides
  credentials; agents never handle secrets.
- Verify: `codesign -dv`, `spctl -a -vv` (expected to fail without Developer ID), mount the DMG
  and check layout by screenshot, install, launch, then run the update flow end to end (item 7).
- Measure: `.app` and `.dmg` size, packaging time.

## Screenshots

The report shows the same screens for every app, light and dark. Two tools, by job:

- Static screenshots per state: `screencapture` (built into macOS). The `tester` agent starts the
  app with `--state=<name> --theme=<light|dark>`, waits for `STATE_READY`, and captures the window
  named by `WINDOW_ID` with `screencapture -o -x -l <id>` (window only, PNG, 2×, same display for
  all apps). Menus, the tray menu, and the mounted DMG are captured as a screen region
  (`screencapture -x -R x,y,w,h`).
- Interaction demos (tray animation, live resize, scrolling, theme switch): the user records the
  app with Screendrop; agents read the recording through the Screendrop MCP server
  (`get_recording`, `get_frame`) and export short clips with `export_video`. The MCP server reads
  and edits recordings only; it cannot start a capture.

Both need Screen Recording permission for the app that captures (granted by the user once).

States that show the main window load 100,000 rows. The `terminal` state runs `ls -laG /usr` and
prints a line of text styles and a line of ANSI colors, then a prompt, so it does not depend on the
user's shell. The windows' contents are in [design.md](design.md#window-contents).

| State            | What is on screen                                                    |
| ---------------- | -------------------------------------------------------------------- |
| `main`           | Main window with custom titlebar, list loaded from SQLite            |
| `main-native`    | Same with `--native-titlebar`                                        |
| `children`       | Main window plus 3 child windows (frameless, translucent)            |
| `fonts`          | Fonts window                                                         |
| `menu-app`       | macOS app-name menu open                                             |
| `menu-file`      | File menu open, Recent submenu expanded                              |
| `tray`           | Tray menu open                                                       |
| `tray-only`      | Cmd+Tab switcher and Dock with the app in tray-only mode (absent)    |
| `context`        | Context menu on a list row                                           |
| `about`          | Custom About window                                                  |
| `editor`         | Code editor tab with `sample.rs` (phase 2)                           |
| `layout`         | Layout demo (phase 2)                                                |
| `layout-rtl`     | Layout demo, right to left (phase 2)                                 |
| `files-csv`      | CSV table sorted by `name`, ascending (phase 2)                      |
| `files-md`       | Markdown document rendered (phase 2)                                 |
| `webview`        | Web view on `https://browserleaks.com/webgl` (phase 2)               |
| `charts`         | Charts window with the live chart running (phase 2)                  |
| `terminal`       | Terminal window after `ls -la` with colored output (phase 2)         |
| `dmg`            | Mounted DMG window (packaging stage)                                 |

Output: `docs/screenshots/<key>/<light|dark>/<state>.png`, committed (PNG, lossless). States a
framework cannot show get a placeholder entry in the report, not a fake image. The report places the
apps side by side per state.
