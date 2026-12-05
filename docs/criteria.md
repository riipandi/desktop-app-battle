# Evaluation criteria

What the three frameworks are compared on, and how each item is measured or judged. The test app
that the measurements run on is specified in [test-app.md](test-app.md); the rules for running
measurements are in [workflow.md](workflow.md#measurement-rules).

| Group                                                                                  | Kind of result                     |
| -------------------------------------------------------------------------------------- | ---------------------------------- |
| [A. Performance](#a-performance-measured-numbers)                                      | Numbers from scripts and scenarios |
| [B. Size](#b-size-measured-bytes)                                                      | Bytes and crate counts             |
| [C. Features](#c-features-yes--partial--no-with-evidence)                              | yes / partial / no, with evidence  |
| [D. Developer experience](#d-developer-experience-subjective-scored-1-to-5)            | Scores 1 to 5 from a friction log  |
| [E. Quality, security, and release](#e-quality-security-and-release-measured-or-yesno) | Tool output and yes/no checks      |
| [F. Project health](#f-project-health-data-from-github-and-cratesio)                   | GitHub and crates.io data          |

## A. Performance (measured, numbers)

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

## B. Size (measured, bytes)

| Metric       | How                                                                                    |
| ------------ | -------------------------------------------------------------------------------------- |
| Binary size  | Release binary built with the shared release profile (see "Release profile"), stripped |
| Bundle size  | Final distributable: `.app` folder and `.dmg` (macOS); note others if built            |
| Dependencies | Number of crates in `cargo tree --prefix none -e normal \| sort -u \| wc -l`           |

## C. Features (yes / partial / no, with evidence)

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
- **Single instance and deep links**: second launch focuses the first instance, `battle-<key>://`
  URL scheme, file associations, opening files dropped on the Dock icon.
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
  route (`battle-<key>://route/...`), per-route state kept or rebuilt on return, lazy loading of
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

## D. Developer experience (subjective, scored 1 to 5)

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

## E. Quality, security, and release (measured or yes/no)

| Aspect           | How                                                                                                                          |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Supply chain     | `cargo audit` advisories, `cargo deny check` (licenses, bans, sources, unmaintained), crate count (`scripts/bench-audit.sh`) |
| Unsafe code      | `cargo geiger` unsafe usage in the framework and its dependencies                                                            |
| Hardened runtime | App signs with hardened runtime and passes notarization                                                                      |
| Mac App Store    | App runs with App Sandbox entitlements (files, network) without crashing                                                     |
| Crash handling   | A panic on a background thread does not kill the UI; a crash-report hook is possible                                         |
| Universal binary | arm64 + x86_64 build works; size of the universal binary                                                                     |
| License          | Framework and full dependency tree are compatible with a commercial closed-source app                                        |

## F. Project health (data from GitHub and crates.io)

| Aspect          | How                                                                               |
| --------------- | --------------------------------------------------------------------------------- |
| Bus factor      | Contributors with ≥ 10 commits in the last 6 months; share of the top contributor |
| Backing         | Company or individual; funding; who uses it in production                         |
| Release cadence | Releases and tags in the last 12 months; semver policy                            |
| Issue response  | Median time to first response on issues opened in the last 90 days                |
| Roadmap         | Public roadmap; are the gaps found here (tray, menus, etc.) planned               |

Collected by `scripts/project-health.sh` (uses `gh` and the crates.io API) into
`results/<date>/<key>-health.json`.
