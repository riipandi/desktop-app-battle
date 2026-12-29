# Ledger

The single place to see where the project stands. Three parts: the status of every test-app item
per framework, the decisions made along the way, and a log of each work batch. Details live in the
linked files; this page only points to them.

Agents update the rows they touch in the same commit as the work (use an exact edit of your own
row; several agents share this file). The main session updates the work log.

## Status

Values: `done` (built and verified), `partial` (built with a recorded gap), `gap` (the framework
cannot do it; see the KI entry), `todo`, `wip` (in progress), `n/a`. A KI number points to
[`KNOWN_ISSUES.md`](../KNOWN_ISSUES.md).

### Phase 1

| #   | Item (docs/test-app.md)                         | rune           | cpui                  | gpui           | gpui-fast      |
| --- | ----------------------------------------------- | -------------- | --------------------- | -------------- | -------------- |
| 1   | Main window, custom titlebar, 10,000-row list   | done           | done                  | done           | done           |
| 1b  | Data grid (sortable, resizable columns)         | done           | done                  | done           | done           |
| 1c  | Design spec applied (`docs/design.md`)          | partial KI-063 | partial KI-050 KI-051 | partial KI-053 | partial KI-151 |
| 1d  | Scrollbars on every scrollable area             | partial KI-103 | partial KI-123        | partial KI-101 | partial KI-101 |
| 2   | Child windows (frameless, vibrancy), live theme | partial KI-020 | done                  | done           | done           |
| 3a  | Tray with template icons                        | done           | partial KI-153        | done           | done           |
| 3b  | Dynamic tray icon (animation, title, tooltip)   | done           | done                  | done           | done           |
| 3c  | Tray-only mode (hidden from Dock and Cmd+Tab)   | partial KI-045 | done                  | done           | done           |
| 3d  | Application menu and context menu               | partial KI-019 | partial KI-011 KI-012 | partial KI-013 | partial KI-152 |
| 3e  | Keyboard shortcuts and global hotkey            | done           | done                  | done           | done           |
| 3f  | About window (custom and standard)              | partial KI-046 | done                  | done           | done           |
| 4   | SQLite panel                                    | done           | done                  | done           | done           |
| 5   | Fonts (embedded and system)                     | done           | partial KI-010        | done           | done           |
| 6   | HTTP panel                                      | done           | done                  | partial KI-015 | partial KI-015 |
| 7   | Update check                                    | done           | done                  | done           | done           |
| 8   | CLI flags and scenarios on the shared schema    | done KI-002    | done KI-002           | done           | done           |
| 9   | Tests                                           | partial KI-021 | done                  | done           | done           |
| —   | Hot reload                                      | gap KI-017     | done                  | gap KI-016     | done           |

### Phase 2

| #   | Item (docs/test-app.md "Phase 2")     | rune           | cpui           | gpui           | gpui-fast      |
| --- | ------------------------------------- | -------------- | -------------- | -------------- | -------------- |
| 1   | Editor window (textarea, code editor) | partial KI-083 | partial KI-010 | partial KI-066 | partial KI-066 |
| 2   | Layout window                         | partial KI-090 | partial KI-067 | partial KI-068 | partial KI-068 |
| 3   | Images window                         | done           | done           | done           | done           |
| 4   | Accessibility                         | partial KI-093 | partial KI-070 | partial KI-053 | partial KI-151 |
| 5   | IME and i18n                          | partial KI-093 | partial KI-071 | partial KI-072 | partial KI-072 |
| 6   | Clipboard and drag and drop           | partial KI-097 | partial KI-075 | partial KI-077 | partial KI-077 |
| 7   | Dialogs                               | partial KI-098 | partial KI-078 | partial KI-082 | partial KI-082 |
| 8   | Notifications                         | partial KI-097 | partial KI-080 | partial KI-089 | partial KI-089 |
| 9   | Single instance and deep link         | done KI-130    | done KI-114    | done KI-116    | done           |
| 10  | Dock and autostart                    | partial KI-131 | partial KI-115 | partial KI-117 | partial KI-117 |
| 11  | Secure storage                        | partial KI-132 | done           | done           | wip            |
| 12  | Animation                             | partial KI-134 | partial KI-119 | partial KI-118 | partial KI-118 |
| 13  | Web view                              | partial KI-128 | partial KI-109 | partial KI-113 | partial KI-113 |
| 14  | Crash handling                        | done KI-100    | done           | done           | done           |
| 15  | Routing                               | done           | done           | done KI-058    | done           |
| 16  | Files window (CSV, Markdown, watch)   | partial KI-111 | partial KI-094 | partial KI-099 | partial KI-099 |
| 15b | Collapsible sidebar                   | partial KI-120 | partial KI-086 | partial KI-092 | partial KI-092 |
| 17  | Themes                                | partial KI-073 | partial KI-059 | partial KI-060 | partial KI-060 |
| 18  | Charts window                         | partial KI-121 | partial KI-102 | partial KI-105 | partial KI-105 |
| 19  | Terminal window                       | partial KI-126 | partial KI-106 | partial KI-108 | partial KI-108 |
| 20  | App data and logs                     | done           | done           | done           | done           |

### Packaging, screenshots, and measurement

| Item                                       | rune       | cpui       | gpui       | gpui-fast  | Where                                                           |
| ------------------------------------------ | ---------- | ---------- | ---------- | ---------- | --------------------------------------------------------------- |
| `.app` and `.dmg` (`make bundles`)         | done       | done       | done       | done       | `dist/bundles.json` (not committed)                             |
| DMG license page                           | gap KI-031 | gap KI-031 | gap KI-031 | gap KI-031 | `scripts/package-macos.sh`                                      |
| URL scheme and file associations in bundle | done       | done       | done       | done       | bundle side done in `scripts/package-macos.sh`                  |
| Update flow end to end                     | done       | done       | done       | done       | `scripts/update-e2e.sh`, scenario `update-install`              |
| DMG volume icon                            | done       | done       | done       | done       | `scripts/package-macos.sh` (`.VolumeIcon.icns`)                 |
| DMG background and icon positions          | done       | done       | done       | done       | `scripts/dmg-ds-store.py` (KI-138)                              |
| Screenshots                                | partial    | partial    | partial    | partial    | `docs/screenshots/<key>/`; gaps in `docs/screenshots/README.md` |
| Preliminary benchmark                      | done       | done       | done       | todo       | `results/2026-12-04-prelim/`                                    |
| Full benchmark (AC power, 20 runs)         | todo       | todo       | todo       | todo       | `results/<date>/`                                               |
| Audit and project health                   | done       | done       | done       | done       | `results/2026-12-04/`, `results/2026-12-30/`                    |

## Decisions

| Date       | Decision                                                                                                                                                   | Why                                                                                                                         |
| ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| 2026-12-04 | Each app is a standalone crate, not a workspace member                                                                                                     | The frameworks' dependency trees would mix and distort build-time and crate-count numbers                                   |
| 2026-12-04 | GPUI from crates.io `=0.2.2`, not the Zed git repo                                                                                                         | Chosen by the user: the version most users can depend on; newer APIs are recorded as gaps                                   |
| 2026-12-04 | Rune and CPUI as git dependencies pinned to a commit                                                                                                       | Rune is not on crates.io; CPUI's crates.io 0.1.3 lacks the APIs the app needs                                               |
| 2026-12-30 | Terminal engine: stay on `rio-vt` 0.6.0 from crates.io in every app (replaces the 0.5.32 decision below)                                                   | Chosen by the user; 0.6.0 is released and every app already builds on it (KI-027)                                           |
| 2026-12-30 | Full benchmark only after full parity of the four apps; `VERIFY.md` filled once, for all four apps                                                         | Chosen by the user                                                                                                          |
| 2026-12-30 | CPUI from crates.io `=0.4.3`; GPUI `=0.3.0`; GPUI Fast `=0.1.25`; Rune git `7db41ec`                                                                       | User asked to upgrade every app and to take CPUI from crates.io when that release has the APIs the app needs                |
| 2026-12-04 | Exact versions (`=x.y.z`) for every dependency (superseded below)                                                                                          | Requested by the user; keeps builds reproducible                                                                            |
| 2026-12-04 | Same `rusqlite`, `ureq`, `cargo-packager-updater`, `syntect`, `pulldown-cmark` in every app                                                                | The comparison measures the framework, not the library choice                                                               |
| 2026-12-04 | HTTP benchmarks hit a local fixture server only                                                                                                            | Removes network noise; the web view test is the one exception                                                               |
| 2026-12-04 | Global hotkey Ctrl+Opt+Cmd+B instead of Ctrl+Opt+Space                                                                                                     | macOS reserves Ctrl+Opt+Space (KI-033)                                                                                      |
| 2026-12-04 | Charts drawn with each framework's own drawing API                                                                                                         | A chart library would measure the library, not the framework                                                                |
| 2026-12-04 | Embedded terminal uses Rio-VT by default, libghostty-vt as fallback                                                                                        | Rio-VT is Rust and includes a PTY; libghostty-vt needs a Zig/C build and a separate PTY                                     |
| 2026-12-04 | One scenario JSON schema (`docs/scenario-schema.md`)                                                                                                       | The preliminary run showed the apps defined the same metrics differently (KI-002)                                           |
| 2026-12-04 | Screenshots with `screencapture`; interaction demos from Screendrop recordings                                                                             | Chosen by the user: Screendrop's MCP server reads recordings but cannot capture                                             |
| 2026-12-04 | Terminal engine: `rio-vt` 0.5.32 from crates.io, not git HEAD                                                                                              | Released version with the APIs needed; HEAD's split reader/writer is tracked as KI-027                                      |
| 2026-12-04 | One key and mouse encoder file, copied unchanged into each app                                                                                             | `rio-vt` has no key or mouse encoders (KI-026); identical code keeps the comparison fair                                    |
| 2026-12-04 | Exact pins only for the frameworks (`gpui =0.2.2`, `rune` and `cpui` by git rev); supporting crates use normal requirements and the committed `Cargo.lock` | Requested by the user; same shared-crate versions across apps are kept through the lockfiles                                |
| 2026-12-04 | Data shown as a table (data grid), and all simulated data read from seed tables (`items`, `metrics`, `points`)                                             | Chosen by the user; the same data in every app, no per-app generators                                                       |
| 2026-12-04 | One shared design spec (`docs/design.md`) for layout, labels, formatting, and states                                                                       | Requested by the user: the apps should be professional, and identical design keeps screenshots comparable                   |
| 2026-12-04 | The routing sidebar expands and collapses (button, menu, Ctrl+Cmd+S, drag)                                                                                 | Requested by the user; standard macOS sidebar behavior                                                                      |
| 2026-12-04 | Every scrollable area has a macOS-style scrollbar that follows the system "Show scroll bars" setting                                                       | Requested by the user                                                                                                       |
| 2026-12-04 | Micro-animations for hover, press, focus, toggles, selection, tooltips, banners, progress, with `motion` theme tokens                                      | Requested by the user; consistent motion across the three apps                                                              |
| 2026-12-05 | CSV parsed with the `csv` crate in every app                                                                                                               | gpui had its own parser; the same parser keeps `csv-load` about the framework                                               |
| 2026-12-05 | DMG license page stays a gap (KI-031); no `hdiutil` step for it                                                                                            | Chosen by the user. Note: `cargo-packager` 0.11.8 has a top-level `licenseFile` (passed to create-dmg as `--eula`), untried |
| 2026-12-06 | Custom tray popup (menu with custom rows, or a popover panel) documented in `docs/research/custom-tray.md`, not built                                      | Chosen by the user after the research                                                                                       |
| 2026-12-06 | Global hotkey Ctrl+Opt+Cmd+; instead of Ctrl+Opt+Cmd+B                                                                                                     | Chosen by the user: Ctrl+Opt+Cmd+B was held by another process on the test machine (KI-042)                                 |

## Work log

| Date       | Batch                                    | Result                                                                                                                                                                                                                                                          | Commits / files                                     |
| ---------- | ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------- |
| 2026-12-04 | Setup                                    | Agent workflow, conventions, tooling config                                                                                                                                                                                                                     | `2cc77a0`                                           |
| 2026-12-04 | Research                                 | One research note per framework                                                                                                                                                                                                                                 | `docs/research/`                                    |
| 2026-12-04 | Scripts and assets                       | Measurement scripts, deterministic fixtures, fonts, icons, tray icons, themes                                                                                                                                                                                   | `scripts/`, `assets/`                               |
| 2026-12-04 | Phase 1 apps                             | All three apps built with tests; gaps recorded                                                                                                                                                                                                                  | `apps/*-bench`                                      |
| 2026-12-04 | Packaging                                | `make bundles` builds `.app` and `.dmg` for each app                                                                                                                                                                                                            | `9f2e1e9`                                           |
| 2026-12-04 | Preliminary benchmark and initial report | Size, startup, six scenarios; report written                                                                                                                                                                                                                    | `results/2026-12-04-prelim/`, `docs/reports/`       |
| 2026-12-04 | Batch A                                  | Shared schema, Metal shaders, tray-only mode, About window, dynamic tray icon, data grid, design spec: done for gpui and cpui, rune in progress                                                                                                                 | `ad8674a`..`2b7e761`                                |
| 2026-12-04 | Docs                                     | Mermaid diagrams and charts, `make check-diagrams`                                                                                                                                                                                                              | `0b24d65`, `797cc1c`                                |
| 2026-12-04 | Phase 2, batch B (paused)                | gpui: routing, themes, editor, layout, crash handling; cpui: routing, themes, editor, layout; rune: routing. Resume points in each research note's "Next steps"                                                                                                 | `bab170a`..`b4c6c44`                                |
| 2026-12-04 | Shared terminal encoder                  | `shared/term_input.rs`: keys, paste, and mouse (SGR and X10) encoder with 26 tests, `make check-shared` for the copies; apps copy it in batch C                                                                                                                 | `c9f433c`..`18b36ac`                                |
| 2026-12-05 | Packaging: DMG view                      | DMG background and icon positions needed a custom step (reopen read-write, Finder AppleScript, recompress); the rest of the DMG comes from cargo-packager. Screenshots `docs/screenshots/<key>/light/dmg.png`                                                   | `f1a7023`                                           |
| 2026-12-30 | GPUI Fast packaging                      | `.app` and `.dmg` built, `make update-e2e` passes (tampered update rejected), links, files, and a second launch checked from the bundle with `open -a`; likely cause of the 2026-12-06 startup hang found, launches time-limited (KI-154)                       | `dist/bundles.json`, `KNOWN_ISSUES.md`              |
| 2026-12-30 | Parity: GPUI and GPUI Fast               | GPUI drew no text since `29b0f85` (KI-156), Insert 10k in GPUI, the editor state and window of both; hotkey, tray menu, tray-only, and animated tray checked with System Events; GPUI Fast screenshots                                                          | `326002e`..`7bdbf78`, `docs/screenshots/gpui-fast/` |
| 2026-12-30 | Window sizes and screenshots             | One size per window in the design spec and the four apps (KI-157); Rune's blank Web View fixed (KI-158); every screenshot retaken; content differences recorded (KI-159)                                                                                        | `6d9dd90`..`d380676`, `docs/screenshots/`           |
| 2026-12-30 | Window contents                          | One content spec per window and state, followed by the four apps (KI-159); sorts show the first row in Rune and CPUI; CPUI reports top-level Markdown blocks; every screenshot retaken; what still differs is in KI-160                                         | `083bb75`..`df86f4f`, `docs/screenshots/`           |
| 2026-12-30 | Last parity leftovers                    | File > Recent runs the action again in GPUI and GPUI Fast (KI-161); CPUI scatter in data order measured and not kept, GPUI italics explained (KI-160)                                                                                                           | `c047273`, `7ab54dc`, `KNOWN_ISSUES.md`             |
| 2026-12-30 | Verification, part an agent can do       | 9 rows of `docs/VERIFY.md` checked on the four bundles; found and fixed window actions in the GPUI pair (KI-162), Rune's tray-only menus and second launch (KI-163), the item page (KI-165); link lost with two copies recorded (KI-164); 31 rows need a person | `docs/VERIFY.md`, `KNOWN_ISSUES.md`                 |
| 2026-12-30 | Links with two copies of an app          | A second process passes its link or file to the running app (KI-164), checked in all four with a copied bundle                                                                                                                                                  | `shared/launch_events.rs`, `KNOWN_ISSUES.md`        |
