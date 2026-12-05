# AGENTS.md

Guide for AI agents (Claude Code, Codex, etc.) working in this repository.

## Goal

Compare three Rust desktop UI frameworks on performance and practical criteria,
using the same test app and the same measurement method for each.

| Key    | Framework | Source                                                        |
| ------ | --------- | ------------------------------------------------------------- |
| `rune` | Rune      | <https://github.com/anomalyco/rune>                           |
| `cpui` | CPUI      | <https://github.com/DEEIX-AI/cpui>                            |
| `gpui` | GPUI      | <https://github.com/zed-industries/zed/tree/main/crates/gpui> |

Use the `Key` column everywhere: folder names, file names, CSV columns.

## Evaluation criteria

### A. Performance (measured, numbers)

| Metric                | How                                                                                                                                                                                                                           |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Cold start            | Time from process launch to first frame drawn (`hyperfine`, ≥ 20 runs)                                                                                                                                                        |
| Idle memory           | RSS 5 s after first frame, single window                                                                                                                                                                                      |
| Peak memory           | `/usr/bin/time -l` over the full stress scenario                                                                                                                                                                              |
| Idle CPU              | Average CPU % over 10 s with no input                                                                                                                                                                                         |
| GPU usage             | Per-process GPU time (ms/s) and GPU power (mW), idle and during scroll: `sudo powermetrics --samplers gpu_power,tasks --show-process-gpu`                                                                                     |
| Graphics memory       | `footprint -p <pid>` categories IOAccelerator / IOSurface / graphics, idle and with 5 child windows                                                                                                                           |
| Energy                | Combined CPU+GPU power (mW) from `powermetrics` over the same scenario. CPU-rendered and GPU-rendered frameworks are compared on total cost, not GPU alone                                                                    |
| Render stress         | Scroll a 10,000-row list; frame time p50/p95/p99, dropped frames                                                                                                                                                              |
| Table sort            | Click a column header with 100,000 rows loaded: sort done and sorted rows visible (`--scenario=table-sort`)                                                                                                                   |
| Table column resize   | Frame time p50/p95/p99 while one column is resized programmatically over 1 s (`--scenario=table-resize`)                                                                                                                      |
| Multi-window overhead | RSS and open time for 1 main + 5 child windows                                                                                                                                                                                |
| Build time            | Clean release build and incremental build after a 1-line change                                                                                                                                                               |
| Test time             | `cargo test --release`: test build time and run time (median of 5); passed/failed/ignored (`scripts/bench-test.sh`)                                                                                                           |
| Total build + test    | Clean release build + test build + test run, from scratch (`total_ms` in `<key>-test.json`)                                                                                                                                   |
| Edit-to-screen        | Debug loop without hot reload: incremental build + launch to first frame (`scripts/bench-iterate.sh`); with hot reload: time from save to visible change, timed by hand                                                       |
| SQLite load           | Query 100,000 rows on a background thread → first rows visible in list                                                                                                                                                        |
| SQLite responsiveness | Frame time p50/p95/p99 while a long query runs (UI must not freeze)                                                                                                                                                           |
| SQLite write          | Insert 10,000 rows in one transaction triggered from the UI; time and frame time                                                                                                                                              |
| SQLite search         | Type-to-filter (`LIKE`) over 100,000 rows; time from keystroke to list update                                                                                                                                                 |
| HTTP load             | Fetch `items.json` (10,000 rows, ~1 MB), parse, show in list; time to first visible row                                                                                                                                       |
| HTTP concurrent       | 100 parallel small requests (`items/<n>.json`); total time, peak RSS                                                                                                                                                          |
| HTTP responsiveness   | Frame time p50/p95/p99 during a slow fetch (`?delay_ms=2000`)                                                                                                                                                                 |
| Update check          | Time to fetch and verify the update manifest; binary size added by the updater                                                                                                                                                |
| Input latency         | Click/keystroke → next presented frame, p50/p95/p99, measured in-app with synthetic events (`--scenario=input-latency`)                                                                                                       |
| Text input            | Typing into a 10,000-line plain textarea at 30 keys/s: keystroke-to-frame p50/p95/p99, dropped frames, CPU (`--scenario=textarea-type`)                                                                                       |
| Code editor           | 10,000-line syntax-highlighted Rust file: open time, typing latency, scroll frame time, select-all + delete + undo time (`--scenario=editor-open,editor-type,editor-scroll`)                                                  |
| Layout                | Relayout cost for 5,000 nested flex/grid nodes: first layout, relayout after a window resize, and after changing one leaf (`--scenario=layout-stress`)                                                                        |
| Live resize           | Frame time and visual artifacts (blank/stretched frames) while the window is resized programmatically from 800×600 to 1600×1000 and back (`--scenario=resize`)                                                                |
| Soak / leaks          | Open and close a child window 1,000 times, then 1 h idle: RSS growth and handle count (`scripts/bench-soak.sh`)                                                                                                               |
| Occluded / hidden     | CPU and GPU while the window is minimized or fully covered; should drop to near zero                                                                                                                                          |
| High refresh rate     | Achieved frame rate on a 120 Hz (ProMotion) display during scroll and animation                                                                                                                                               |
| Heavy text            | Render a 1 MB text block and a 100,000-character label; mixed scripts (Latin, CJK, Arabic, emoji) shaping time                                                                                                                |
| Images                | Show 1,000 thumbnails in a scrolling grid: decode time, memory, scroll frame time (`--scenario=images`)                                                                                                                       |
| Warm vs cold start    | Cold start after `sudo purge` (run by the user) vs warm start                                                                                                                                                                 |
| DPI change            | Time and frame drops when a window moves between displays with different scale factors (manual)                                                                                                                               |
| CSV load              | Open a 100,000-row × 12-column CSV (~20 MB): time to first visible rows, total parse time, peak RSS, frame time during load; sort by a column (`--scenario=csv-load,csv-sort`)                                                |
| Markdown load         | Open a 1 MB Markdown document (headings, lists, tables, code blocks, links, images): parse + first render time, scroll frame time, memory (`--scenario=md-load,md-scroll`)                                                    |
| File watch            | Time from an external write to the file until the view shows the change (`--scenario=file-watch`)                                                                                                                             |
| Route switch          | Time from navigation (click or shortcut) to the new screen's first frame, cold (first visit) and warm (revisit); memory after visiting all routes 100 times (`--scenario=routes`)                                             |
| Theme switch          | Time from a theme change to the repainted frame in all open windows (main + 5 children), and the cost of loading a theme file (`--scenario=theme-switch`)                                                                     |
| Web view load         | Open the web view on `https://browserleaks.com/webgl`: time to the page `load` event, RSS and process count added (WebKit helper processes included), frame time of the native UI while the page loads (`--scenario=webview`) |
| Tray animation        | CPU % and RSS growth while the tray icon animates at 10 fps for 60 s (`--scenario=tray-anim`)                                                                                                                                 |
| Live chart            | 4 line series × 10,000 points, appending 60 points/s per series and redrawing every frame: frame time p50/p95/p99, dropped frames, CPU, RSS over 60 s (`--scenario=chart-stream`)                                             |
| Chart interaction     | Hover tooltip latency and pan/zoom frame time on a 100,000-point scatter plot (`--scenario=chart-interact`)                                                                                                                   |
| Terminal throughput   | Time to drain 10 MB of output (`cat` of a fixture file) through the embedded terminal, and frame time while it scrolls (`--scenario=term-flood`)                                                                              |
| Terminal latency      | Keystroke to echoed glyph on screen, p50/p95/p99, in a shell inside the embedded terminal (`--scenario=term-echo`)                                                                                                            |
| Terminal resize       | Time to reflow 10,000 scrollback lines after a window resize; RSS with full scrollback (`--scenario=term-resize`)                                                                                                             |
| Packaging time        | Time to produce `.app` and `.dmg` from a release build (`scripts/package-macos.sh`)                                                                                                                                           |

HTTP rules: requests go only to the local fixture server
(`scripts/http-fixtures.sh` then `scripts/http-server.py <dir> --port 8787`),
never the internet, so network noise does not enter the numbers. Every app uses
the same HTTP client crate and version (`ureq` with default rustls TLS, pinned;
concurrency via a fixed pool of 8 threads) unless the framework ships its own
HTTP client, in which case measure both and record which is which. The base URL
is given with `--http-base=<url>`.

SQLite rules: every app uses the same crate and version (`rusqlite` with the
`bundled` feature, pinned) and the same seed database from
`scripts/seed-db.sh` (deterministic, generated with the `sqlite3` CLI). The
database work is identical; what differs is how each framework runs background
work and pushes results back to the UI. Record that pattern (thread + channel,
framework executor, async runtime) in `docs/research/<key>.md`.

Shared parsers: CSV with the `csv` crate, Markdown with `pulldown-cmark` (unless the framework
ships its own Markdown widget), terminal state with `rio-vt`, all at the same version in every
app, so file and terminal scenarios measure the framework rather than the parser.

Simulated data: every data set an app shows comes from a table in the seed database, never from an
in-app generator: `items` for the data grid and category counts, `metrics` (4 series × 20,000
points) for line charts and sparklines, and `points` (100,000 rows) for the scatter plot. "Live"
data is simulated by reading the next rows of `metrics` at a fixed rate.

### B. Size (measured, bytes)

| Metric       | How                                                                                    |
| ------------ | -------------------------------------------------------------------------------------- |
| Binary size  | Release binary built with the shared release profile (see "Release profile"), stripped |
| Bundle size  | Final distributable: `.app` folder and `.dmg` (macOS); note others if built            |
| Dependencies | Number of crates in `cargo tree --prefix none -e normal \| sort -u \| wc -l`           |

### C. Features (yes / partial / no, with evidence)

Every feature claim needs evidence: a file path and line in the framework repo, a documentation
link, or a working example in `apps/`. Write "unverified" when there is no evidence.

- **Multi-window**: open child windows from the main window, parent/child
  relationship (modal, always on top of parent, closes with parent), passing
  state between windows.
- **System tray**: tray icon, tray menu, click events, dynamic icon/menu update,
  show/hide the window from the tray. Note whether it is built in or needs an
  external crate (for example `tray-icon`).
- **Dynamic tray icon**: change the icon at runtime (idle → busy badge), play an animation from a
  frame sequence, show text next to the icon (macOS tray title, e.g. a progress percentage),
  update the tooltip and tray menu items live, and keep the template flag after each change.
  Measure the cost: CPU while animating at 10 fps, and whether updates flicker or leak memory.
- **Hidden from Dock and app switcher (tray-only mode)**: on macOS, run as an agent app with no
  Dock icon and no entry in Cmd+Tab, either from the bundle (`LSUIElement`) or at runtime
  (`NSApplication` activation policy Accessory vs Regular), and switch between the two while
  running without losing windows, tray, or global hotkey. Check what happens to the menu bar,
  window focus, and keyboard input in Accessory mode. On Windows, hide from the taskbar and
  Alt+Tab (tool window / skip taskbar); on Linux, the skip-taskbar hint. Record whether the
  framework exposes this or it needs platform code (`objc2`).
- **Packaging and distribution**: official bundler or CLI tool, `.app`/`.dmg`,
  `.msi`/`.exe`, `.deb`/`.AppImage`/Flatpak, code signing and notarization,
  auto-update, icon and metadata support.
- **Background work and data**: built-in executor or async support, how to
  update UI state from another thread, ease of integrating SQLite (or any
  blocking I/O) without freezing the UI.
- **Fonts**: (1) use a font installed on the system by family name (test with
  `Menlo` and `Helvetica Neue` on macOS); (2) embed fonts in the binary and use
  them: Allo for sans, Obel Mono for monospace (files in `assets/fonts/`).
  Check weights (Regular/Medium/Bold), fallback for missing glyphs, and
  whether CFF `.otf` or variable fonts load. Measure the binary size and
  startup cost added by the embedded fonts.
- **HTTP fetch**: built-in HTTP client or not, how async requests integrate
  with the UI loop, cancellation when a window closes, progress reporting.
- **Application update**: built-in or recommended updater, manifest format,
  signature verification, download with progress, replacing the installed
  `.app`/`.exe` and relaunching, update channels, rollback. Default updater
  for all apps: `cargo-packager-updater` (pinned) unless the framework has its
  own; record the reason if it does not fit a framework.
- **Application menu**: native menu bar support; on macOS the app-name menu with the standard
  items (About, Settings, Services, Hide, Hide Others, Show All, Quit) and system behavior
  (Services, Window menu window list, Help search, Edit menu items added by the system); keyboard
  accelerators; standard Edit actions reaching text fields; checkmark/radio items, submenus,
  enable/disable and relabel at runtime; per-window menus vs one app-wide menu; context menus.
  On Windows/Linux: native in-window menu bar or a custom-drawn one, and how it coexists with a
  custom titlebar. Record what is built in, what needs an external crate (e.g. `muda`) or
  platform code, and what is impossible.
- **Keyboard shortcuts**: binding scopes (app-wide, per window, per focused element), key
  chords/sequences, how bindings interact with focused text input (which one wins), runtime
  rebinding from a config file, shortcuts shown in menus from the same source, global hotkeys
  while the app is not focused (built in or via `global-hotkey`), layout independence (shortcuts
  on non-QWERTY layouts such as AZERTY/Dvorak), focus traversal with Tab/Shift+Tab, and list
  keyboard navigation.
- **Hot reload**: whether the framework (or a tool it supports, e.g. `subsecond`/`dx` hot
  patching, live style/layout reload, a scripting or markup layer) can apply code or UI changes
  to a running app without restart. Record what kinds of change it handles (styles, layout,
  logic, new widgets), whether app state survives, setup cost, platform limits, and the
  edit-to-screen time measured against the rebuild-and-restart baseline. Try it on the bench
  app: change a label and a color in the main window and record what happens.
- **Window customization**: custom titlebar (hide native titlebar, draw into the titlebar area,
  keep and reposition native window controls, drag region, double-click to zoom), frameless
  windows with custom controls, transparency and vibrancy/blur, rounded corners, window shadow,
  min/max size, always on top, fullscreen, light/dark appearance following the system, theming
  (colors, styles), and custom cursors. Record per platform (macOS / Windows / Linux) what is
  built in, what needs platform-specific code (e.g. `objc2` calls), and what is impossible.
- **Testing**: what the framework offers for automated tests: a test harness or
  test context, headless runs (no display, usable in CI), simulated input
  (click, key, scroll), driving windows and state, waiting for async tasks,
  snapshot/visual tests, and accessibility tree access for end-to-end tools.
  Each app must have tests (see "Test app" item 9), and we record how much code
  they needed, which ones were impossible, and `cargo test --release` run time.
- **Scrollbars**: built-in scrollbars for scroll containers (vertical and horizontal), overlay
  versus legacy style following the macOS "Show scroll bars" setting, auto-hide, thumb drag,
  click on the track to page, proportional thumb size, styling, and whether every scrollable
  widget (lists, tables, text areas, custom canvases) gets one without extra code.
- **Table / data grid**: built-in table or data-grid widget, or one built from the list and layout
  primitives; sticky header, sort indicators, column resize and reorder, cell alignment, virtualized
  rows and columns, keyboard navigation, selection, and how much code the grid needed.
- **Text input and editing**: built-in single-line and multi-line text widgets, selection,
  undo/redo, IME composition, caret movement by word/line, large-document performance, and
  whether a code-editor component exists (line numbers, syntax highlighting, multiple cursors).
- **Layout system**: model (flexbox, grid, stack, absolute, constraints), scroll containers,
  text wrapping and intrinsic sizing, min/max constraints, percentage and fractional sizes,
  alignment and gaps, responsive layout on resize, RTL mirroring, and layout debugging tools.
- **Accessibility**: accessibility tree (e.g. AccessKit), VoiceOver/Narrator/Orca support,
  roles and labels, focus order, keyboard-only use, reduce-motion and increased-contrast settings.
- **IME and internationalization**: CJK input methods with composition, RTL text (Arabic,
  Hebrew), complex scripts (Devanagari, Thai), emoji including ZWJ sequences, bidi in one line.
- **Clipboard and drag and drop**: text, images, and files; drag files from Finder/Explorer into
  the app and out of the app.
- **Native dialogs**: open/save file, folder picker, alert/confirm, color/font pickers.
- **About window**: the standard macOS About panel (`orderFrontStandardAboutPanel` with name,
  version, build, copyright, credits, and icon from the bundle) and a fully custom About window
  (own layout, app icon, version and build, framework name and pinned version, links that open in
  the browser, a scrollable credits/licenses list, a "Copy version info" button). Check that it
  opens once (a second click focuses it), is not resizable, closes with Esc and Cmd+W, and appears
  from the app menu on macOS and Help on Windows/Linux. Record what is built in.
- **Notifications**: system notifications with actions; permission flow on macOS.
- **Single instance and deep links**: second launch focuses the first instance, `battle://` URL
  scheme, file associations, opening files dropped on the Dock icon.
- **Autostart, Dock, and taskbar**: login item, Dock badge, taskbar progress, Dock menu.
- **Secure storage**: Keychain / Credential Manager / Secret Service.
- **App folders and logging**: an API for the per-user data, config, cache, and log folders
  (`~/Library/Application Support`, `~/Library/Logs` on macOS), and a built-in logger or log file
  with levels and rotation. Record what is built in and what the app had to write.
- **Animation and micro-interactions**: animation/transition API, springs, interruptible
  animations, Reduce Motion, and how much code the micro-animations in `docs/design.md` "Motion"
  need (hover, press, focus, toggles, row selection, tooltips, banners, progress).
- **Widget breadth**: ready widgets (button, input, textarea, select, checkbox, radio, slider,
  table, tree, tabs, date picker, tooltip, popover, rich text); count those written by hand.
- **Theme support**: theme system and design tokens (colors, typography, spacing, radii,
  shadows), light/dark following the system and switching live, user-selected themes at runtime,
  high-contrast theme and the system "increase contrast" setting, system accent color, themes
  loaded from a file and reloaded on change, per-widget style overrides, and whether built-in
  widgets follow the theme without extra code. Record what the framework ships vs what was built.
- **Screen and page routing**: navigation model (router, stack, tabs, sidebar), route parameters,
  back/forward history with Cmd+[ / Cmd+] and mouse/trackpad back gestures, deep links into a
  route (`battle://route/...`), per-route state kept or rebuilt on return, lazy loading of
  routes, transitions, and nested routes (a route inside a child window). Record whether the
  framework ships a router or it was hand-built.
- **Web view embedding**: built-in web view or an external crate (e.g. `wry`), embedding inside a
  native layout vs a separate window, JS ↔ Rust messaging, navigation events, WebGL/GPU support
  inside the web view, cookies/storage isolation, and how it coexists with the custom titlebar,
  menus, and keyboard shortcuts. Test page: `https://browserleaks.com/webgl`.
- **File processing**: open/parse/display local files off the UI thread with progress and
  cancellation: CSV in a sortable table view, Markdown rendered as rich text (headings, lists,
  tables, code blocks with highlighting, links, images), large files streamed, file watching and
  reload on external change, encoding handling (UTF-8 with BOM, invalid bytes). Record whether
  the framework ships table or Markdown widgets or they had to be built by hand.
- **App customization and installer**: app icon (macOS `.icns` with all sizes, light/dark/tinted
  variants where the OS supports them; Windows `.ico`; Linux icon theme sizes), runtime Dock or
  taskbar icon change, bundle metadata (name, bundle id, version, category, copyright, minimum
  OS, usage descriptions in `Info.plist`), and the installer: macOS DMG with custom background,
  icon positions, `Applications` shortcut, window size, volume icon, and optional license
  agreement; Windows MSI/NSIS branding; Linux `.desktop` file. Record what the framework's or
  recommended bundler supports declaratively vs what needs a custom script.
- **Charts and dynamic visualization**: a drawing API for paths, polylines, fills, gradients, and
  clipping (canvas or custom element), how many primitives it handles per frame, built-in or
  ecosystem chart widgets, real-time updates without rebuilding the whole tree, hover hit-testing,
  tooltips, trackpad pan and pinch zoom, animated transitions between data sets, and charts that
  follow the theme. Charts are drawn with the framework's own drawing API so the comparison
  measures the framework, not a chart library; record whether a chart widget exists anyway.
- **Embedded terminal**: render a terminal grid inside a native layout from a terminal engine that
  supplies state but no renderer: Rio-VT, the engine behind
  [librio](https://rioterm.com/docs/librio) (Rust, includes the PTY), or
  [libghostty-vt](https://github.com/ghostty-org/ghostty) (Zig/C API, no PTY). All three apps use
  the same engine at the same pinned revision; default to Rio-VT through its Rust crate, and use
  libghostty-vt only if Rio-VT cannot be built. Judge: drawing a monospace cell grid fast (dirty
  rows only), true color and text attributes, cursor styles, selection and copy, scrollback, mouse
  reporting, IME input, resize and reflow, and the Obel Mono font in the grid.
- **Platform support**: macOS, Windows, Linux (X11/Wayland). Primary test
  machine is macOS arm64; for other platforms, cite documentation or source code.
- **Maturity**: license, latest release, commit activity, documentation,
  examples, crates.io availability.

### D. Developer experience (subjective, scored 1 to 5)

Scored per framework after its bench app is built. Each score needs a short justification with
concrete examples (code snippets, error messages, time lost). Objective proxies are recorded next to
the score where they exist.

| Aspect           | What to judge                                                                | Proxy                                               |
| ---------------- | ---------------------------------------------------------------------------- | --------------------------------------------------- |
| API ergonomics   | How natural state, layout, events, and windows feel to write                 | Lines of app code (`tokei apps/<key>-bench/src`)    |
| Documentation    | Docs, examples, and API reference cover what the bench app needed            | Count of things found only by reading source        |
| Learning curve   | Time from zero to a working window with a list and a button                  | Minutes, from the friction log                      |
| Compiler errors  | Type and macro errors are understandable and point to the cause              | Worst error message, quoted                         |
| Iteration speed  | Edit → see result loop; hot reload or not                                    | Edit-to-screen time (criteria A)                    |
| Debugging        | Inspector, layout debug overlay, logging                                     | Tools available                                     |
| Async and state  | Background work and shared state across windows without fighting it          | Workarounds needed                                  |
| Stability        | Crashes, API churn, breaking changes between commits                         | Crashes hit while building                          |
| Ecosystem        | Ready widgets (text input, list, menu), third-party crates, community        | Widgets that had to be written by hand              |
| AI-assistant fit | How often an AI coding agent wrote wrong/invented APIs and needed correction | Count from the friction log                         |
| Runtime errors   | Panics and runtime errors point to the cause                                 | Examples quoted                                     |
| Architecture fit | State and logic can live outside the UI and be tested without it             | Lines of logic testable without the framework       |
| Upgrade cost     | Effort to move to a newer framework version                                  | Lines changed in an upgrade (e.g. gpui git → 0.2.2) |

The executor keeps a friction log in `docs/research/<key>.md` under "DX notes" while building:
each entry is what was attempted, what went wrong, and how long it took. Scores are assigned from
that log at report time, by one reviewer for all three frameworks so the scale is consistent.

### E. Quality, security, and release (measured or yes/no)

| Aspect           | How                                                                                                                          |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Supply chain     | `cargo audit` advisories, `cargo deny check` (licenses, bans, sources, unmaintained), crate count (`scripts/bench-audit.sh`) |
| Unsafe code      | `cargo geiger` unsafe usage in the framework and its dependencies                                                            |
| Hardened runtime | App signs with hardened runtime and passes notarization                                                                      |
| Mac App Store    | App runs with App Sandbox entitlements (files, network) without crashing                                                     |
| Crash handling   | A panic on a background thread does not kill the UI; a crash-report hook is possible                                         |
| Universal binary | arm64 + x86_64 build works; size of the universal binary                                                                     |
| License          | Framework and full dependency tree are compatible with a commercial closed-source app                                        |

### F. Project health (data from GitHub and crates.io)

| Aspect          | How                                                                               |
| --------------- | --------------------------------------------------------------------------------- |
| Bus factor      | Contributors with ≥ 10 commits in the last 6 months; share of the top contributor |
| Backing         | Company or individual; funding; who uses it in production                         |
| Release cadence | Releases and tags in the last 12 months; semver policy                            |
| Issue response  | Median time to first response on issues opened in the last 90 days                |
| Roadmap         | Public roadmap; are the gaps found here (tray, menus, etc.) planned               |

Collected by `scripts/project-health.sh` (uses `gh` and the crates.io API) into
`results/<date>/<key>-health.json`.

## Repository layout

```text
apps/<key>-bench/         Standalone Cargo crate per framework (no shared workspace)
scripts/                  Measurement and packaging scripts (bash, POSIX tools + jq)
shared/                   Framework-independent source copied unchanged into each app (`term_input.rs`, `make check-shared`)
results/<date>/           Raw output per run: CSV/JSON + machine.txt
docs/research/<key>.md    Research notes per framework
docs/REPORT.md            Final comparison report
docs/PLAN.md              Remaining work in phases, with entry and exit conditions
docs/LEDGER.md            Status per item and framework, decisions, work log
docs/scenario-schema.md   Scenario JSON fields and definitions
docs/design.md            Shared UI design: layout, labels, formatting, styling
KNOWN_ISSUES.md           Issues found, with status and evidence
assets/fonts/             Embedded fonts (Allo, Obel Mono), shared by all apps
assets/themes/            Shared theme tokens (light, dark, high-contrast)
assets/icon/, assets/dmg/ App icon (.icns + PNG sizes) and DMG background/license (`make icon`)
assets/tray/              Tray icons: macOS template images, Windows .ico, Linux PNGs (`make icon`)
vendor/                   Framework clones for source reading (gitignored)
```

Each app is a separate crate, not a workspace member. The three frameworks
pull large and possibly conflicting dependency trees; a shared workspace would
mix their builds and distort build-time and dependency numbers.

## Test app (same for every framework)

Every `apps/<key>-bench` implements the same behavior:

The apps must look and read like a finished macOS app, even though they exist for measurement:
layout, labels, formatting, styling, and every state (empty, loading, error, disabled) follow
[`docs/design.md`](docs/design.md), identically in all three apps.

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
   Dock" checkbox (tray menu and View menu) switches the app between a regular app and a tray-only
   app at runtime (no Dock icon, not in Cmd+Tab); `--tray-only` starts in that mode, and windows
   stay reachable from the tray and the global hotkey. In tray-only mode, closing the main window
   (close button, Cmd+W) or quitting from the app menu (Cmd+Q) closes the windows but keeps the
   process and the tray icon running; only "Quit" in the tray menu exits. In regular mode, closing
   the main window quits the app as before. While a DB write, HTTP fetch, or file load
   runs, the tray plays the animation from `assets/tray/*/anim/` at 10 fps and shows the progress as
   tray title text on macOS (e.g. `42%`) and in the tooltip; it ends on the busy badge for 2 s, then
   idle. Application menu bar, same structure everywhere (shortcuts shown for macOS; use Ctrl
   instead of Cmd on Windows/Linux):
   - **App menu (macOS only, titled with the app name)**: About <App> (opens the custom About
     window; Opt+click opens the standard macOS About panel), Check for Updates…, Settings… (Cmd+,),
     Services submenu (system-provided), Hide <App> (Cmd+H), Hide Others (Opt+Cmd+H), Show All, Quit
     <App> (Cmd+Q). On Windows/Linux, About and Check for Updates move to Help, Settings to File (or
     Edit → Preferences on Linux), and Quit/Exit to File.
   - **File**: New Window / Open child (Cmd+N), Load from DB (Cmd+O), Fetch from HTTP
     (Shift+Cmd+O), Recent submenu (last 3 actions, updated at runtime), Close Window (Cmd+W).
   - **Edit**: Undo, Redo, Cut, Copy, Paste, Select All, Find (Cmd+F, focuses search). On macOS
     these must work in the search box through the standard responder actions, including
     system-added items (AutoFill, Emoji & Symbols, Start Dictation) when the system adds them.
   - **View**: Toggle Dark Mode (checkmark item), Show Fonts Window, Zoom In/Out/Reset (Cmd+=,
     Cmd+-, Cmd+0, scales UI text), Enter Full Screen (Ctrl+Cmd+F on macOS, F11 elsewhere).
   - **Window**: Minimize (Cmd+M), Zoom, Bring All to Front, and the list of open windows
     (macOS adds this automatically when the menu is registered as the Windows menu).
   - **Help**: Documentation (opens a URL), Show Log Folder (opens the log folder in Finder), and
     on macOS the system Help search field.
   - Dynamic state: "Insert 10k" is disabled while a DB write runs; the dark-mode checkmark
     follows the current appearance.
   - Context menu (right-click) on a list row: Copy Name, Copy as JSON, Delete Row.
   - **Keyboard shortcuts** (in addition to the menu accelerators above):
     - List: Up/Down, PageUp/PageDown, Home/End move the selection; Enter opens the row in a
       child window; Cmd+C copies the selected row.
     - Escape closes the focused child window; Tab/Shift+Tab cycles focus (search box, buttons,
       list).
     - Chord: Cmd+K then Cmd+T toggles dark mode.
     - Global hotkey Ctrl+Opt+Cmd+B shows/hides the main window even when the app is in the
       background. (Ctrl+Opt+Space is taken by macOS input-source switching.)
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

### Test app, phase 2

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
9. **Single instance and deep link**: second launch focuses the first window; `battle://row/<id>`
   opens that row; registering requires the bundled `.app`, so verify at packaging time.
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
    `battle://route/<path>` navigates there (verified at packaging). Home keeps its scroll position
    and search text when returning; Settings is rebuilt each visit. The sidebar expands and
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

### Packaging stage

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

### Screenshots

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
| `layout`         | Layout demo, LTR and RTL (phase 2)                                   |
| `files-csv`      | CSV table sorted by a column (phase 2)                               |
| `files-md`       | Markdown document rendered (phase 2)                                 |
| `webview`        | Web view on `https://browserleaks.com/webgl` (phase 2)               |
| `charts`         | Charts window with the live chart running (phase 2)                  |
| `terminal`       | Terminal window after `ls -la` with colored output (phase 2)         |
| `dmg`            | Mounted DMG window (packaging stage)                                 |

Output: `docs/screenshots/<key>/<state>-<light|dark>.png`, committed (PNG, lossless). States a
framework cannot show get a placeholder entry in the report, not a fake image. The report places the
three apps side by side per state.

## Workflow

1. **Research** (`researcher` agent): read the source and docs of each framework,
   fill `docs/research/<key>.md` with the criteria in section C.
2. **Build** (`executor` agent): implement `apps/<key>-bench` per the test app spec.
3. **Measure** (`tester` agent): run `scripts/`, store raw output in
   `results/<date>/`, record machine info (`sw_vers`, `uname -m`, `rustc -V`,
   CPU, RAM, power source).
4. **Report**: write `docs/REPORT.md` from the raw results. Each number must link to its raw
   file. The report always includes a time cost table per framework: clean release build,
   incremental build, test build, test run, total build + test, and edit-to-screen (with and
   without hot reload), and the screenshots per state side by side (see "Screenshots").

```mermaid
flowchart LR
  research["researcher<br/>docs/research/"] --> build["executor<br/>apps/, scripts/"]
  build --> measure["tester<br/>results/, screenshots"]
  measure --> report["report<br/>docs/REPORT.md"]
  build -. "status" .-> ledger["docs/LEDGER.md"]
  build -. "problems" .-> issues["KNOWN_ISSUES.md"]
  measure -. "problems" .-> issues
  issues --> report
```

Research and app building may run in parallel across frameworks (separate
folders). Measurement must run one framework at a time, never in parallel with
builds or other measurements.

## Measurement rules

- Release build only. Same `rustc` version for all three (recorded in results).
- Laptop on AC power, other heavy apps closed, display not sleeping.
- Warm-up 3 runs, then at least 20 measured runs. Report median and p95, not
  only the mean.
- `powermetrics` and `purge` need `sudo`, and agents never run `sudo`. The script prints the
  exact command and the user runs the GPU, energy, and cold-start measurements. Scripts run every
  other metric without `sudo`.
- Never edit raw results by hand. If a run is bad, rerun it and note why.
- Record each framework's pinned version or git commit in the report (pinning rules are in
  "Conventions").

## Conventions

- Dependencies: pin only the framework itself to an exact version: `gpui = "=0.2.2"`, and `rune`
  and `cpui` by full git `rev` (never a branch). Supporting crates (`rusqlite`, `ureq`,
  `tray-icon`, `rio-vt`, and the rest) use normal version requirements (`"0.37"`); the committed
  `Cargo.lock` fixes the exact versions. A supporting crate shared by the apps must resolve to the
  same version in every app's `Cargo.lock` (check with `cargo tree -i <crate>`). Commit each app's
  `Cargo.lock`.
- Rust stable (see `rust-toolchain.toml`). Run `cargo fmt` and
  `cargo clippy -- -D warnings` in each app before committing.
- Scripts: `bash` with `set -euo pipefail`; check that required tools exist.
- Copywriting: when writing or rewriting prose (README, `docs/`, report, research notes, UI
  text in the apps, commit and PR messages), use the `clarity` skill if it is available
  (`riipandi:clarity` in Claude Code). If it is not available, follow the same intent: specific,
  plain, no filler or marketing tone.
- Diagrams and charts: use Mermaid blocks in docs and reports where a flow, sequence, or comparison
  reads faster as a picture (keep the table next to a chart). Run `make check-diagrams` before
  committing them.
- Docs and code comments in English. Markdown is checked with `rumdl` (`.rumdl.toml`): run
  `make fmt-md` before committing docs.
- Commit messages: Conventional Commits (`feat(gpui): ...`, `docs: ...`).
- Atomic commits: every agent commits its own work as it goes, one logical change per
  commit:
  - One concern per commit: one feature, fix, script, or doc topic. Do not mix frameworks
    (`apps/gpui-bench` and `apps/rune-bench` never share a commit), and do not mix code with
    unrelated doc or config changes.
  - Each commit leaves the tree working: the touched app builds, `cargo fmt`/`clippy` pass,
    scripts pass `bash -n`, Markdown passes `rumdl check`.
  - `Cargo.toml` and its `Cargo.lock` change in the same commit.
  - Stage explicit paths only (`git add <path>...`, or `git add -p`), never `git add -A`,
    `git add .`, or `git commit -a`: several agents share this working tree, and you must not
    commit someone else's half-done files. Check `git diff --cached --stat` before committing.
  - Use the shared index only: no `GIT_INDEX_FILE`, no private index. A commit made through a
    private index leaves the shared index holding old file versions, and the next agent's commit
    can silently revert that work. If `git diff --cached` shows changes you did not stage,
    unstage them with `git restore --staged <path>` before committing.
  - Never run `git stash`, `git checkout`, `git reset`, or `git restore` on paths you do not own:
    they change other agents' files in the shared working tree.
  - If `.git/index.lock` exists, another agent is committing: wait a few seconds and retry; never
    delete the lock.
  - Do not push, amend, rebase, or force anything unless the user asks. The main session pushes.
  - Raw results are committed per run (`results/<date>/` for one framework in one commit), and
    never edited afterwards.
- Ledger: `docs/LEDGER.md` tracks the status of every test-app item per framework. Update your
  framework's cells in the same commit as the work, with an exact edit of those cells only.
- UI automation: when driving apps with System Events (`osascript`), click menu items by path on
  your own process instead of sending global keystrokes, and before any keystroke confirm your
  app is frontmost. Never send Cmd+W, Cmd+Q, or Esc unless it is: a misdirected keystroke closes
  the user's windows. Restore any system setting you change (appearance, focus).
- Known issues: record any problem you cannot fix in the same change in `KNOWN_ISSUES.md`
  (next free `KI-` number, framework, status, evidence). Mark fixed entries with the commit
  instead of deleting them.
- Do not commit build output, `vendor/`, or `.dmg`/`.app` files. Commit sizes
  and numbers instead.

### Release profile

Copy into each app's `Cargo.toml`:

```toml
[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
strip = true
debug = false
```

## Required tools

`rustup`, `cargo`, `hyperfine`, `jq`, `gh`, `sqlite3`, `python3` (fixture server and asset
generators), `rumdl` (Markdown lint and format), `shellcheck`, `cargo-packager`, `cargo-audit`,
`cargo-deny`, and `cargo-geiger`. On macOS: Xcode Command Line Tools, plus full Xcode for the Metal
shader compiler that GPUI needs. Packaging needs macOS 26 or later: `scripts/package-macos.sh` uses
`diskutil image` for the DMG step. Screenshots need the Screendrop app and its MCP server. Run
`make prepare` to install the missing command-line tools.

## Claude Code agents

Defined in `.claude/agents/`:

| Agent        | Model      | Use for                                               |
| ------------ | ---------- | ----------------------------------------------------- |
| `researcher` | Sonnet 5.5 | Reading framework source/docs, filling research notes |
| `executor`   | Sonnet 5.5 | Writing bench apps, scripts, and fixes                |
| `tester`     | Sonnet 5.5 | Running builds, benchmarks, and recording results     |
| `scout`      | Haiku 5.5  | Quick lookups: find a file, symbol, or version        |
| `scribe`     | Haiku 5.5  | Small edits: formatting, tables, typo, changelog      |
