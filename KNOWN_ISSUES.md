# Known issues

Problems found while building and measuring the bench apps. Each entry says which framework it
affects, whether it blocks a fair benchmark, and where the evidence is. Agents add an entry when
they hit a problem they cannot fix in the same change, and mark it fixed (with the commit) instead
of deleting it.

Status: `open`, `workaround` (the app works around it; the gap still counts in the comparison),
`fixed`, or `wontfix` (a framework limit we only record).

## Benchmark validity

These must be resolved before the full benchmark run.

| ID     | Framework | Status | Issue                                                                                                                                                                                                                                                                                                                                                                                                   | Evidence                                                             |
| ------ | --------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| KI-001 | cpui      | open   | `--scenario=multiwindow` exited with a segmentation fault (status 139) in 1 of 3 runs.                                                                                                                                                                                                                                                                                                                  | `results/2026-12-04-prelim/cpui-multiwindow.jsonl` (2 runs recorded) |
| KI-002 | all       | open   | The scenario JSON differs between apps: field names (`open_ms` vs `open_ms_total`), when "first rows" is recorded (model change in cpui, presented frame in rune and gpui), and how idle CPU is sampled. Rune opens the 5 child windows in one batch, the others one by one. Rune is done (every phase-1 scenario follows the schema, children open one at a time, no debounce); cpui and gpui are not. | `results/2026-12-04-prelim/*.jsonl`                                  |
| KI-003 | gpui      | fixed  | The Metal toolchain was missing, so the app was built with `runtime_shaders`. Fixed in `ad8674a`: shaders compile at build time. First-frame change not yet measured on a quiet machine.                                                                                                                                                                                                                | `docs/research/gpui.md`, "Bench app implementation"                  |
| KI-004 | rune      | fixed  | No fixed delay and no debounce. A keystroke cost the query (8-17 ms), up to one frame of poll wait, and about 38 ms from encode to the presented callback: the per-frame heartbeat kept a frame in flight. db-search is now event driven (41-49 ms visible, about 10 ms done); the rest is Rune's pacing.                                                                                               | `rune-db-search.jsonl` (before), `bench.rs` `search_step`            |
| KI-005 | all       | open   | The preliminary run was on battery with 3 runs per scenario; HTTP, update-check, and tray-anim scenarios are now in `scripts/bench-scenario.sh` (script part done in `239b1f2`); the 20-run AC-power run is still to do.                                                                                                                                                                                | `results/2026-12-04-prelim/machine.txt`                              |

## Framework gaps

Limits of the framework at the pinned version. They count against the framework in the report.

| ID     | Framework | Status     | Issue                                                                                                                                                                                                                       | Evidence                                             |
| ------ | --------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| KI-010 | cpui      | wontfix    | `TextInput` hard-codes the UI font, so the search box cannot use Obel Mono.                                                                                                                                                 | `vendor/cpui` `text_input/editor.rs:67-69`           |
| KI-011 | cpui      | workaround | No native menu on Windows and Linux: `muda` needs an `HWND` or GTK window handle that cpui does not expose.                                                                                                                 | `docs/research/cpui.md`                              |
| KI-012 | cpui      | open       | Edit menu actions (Cut, Copy, Paste, Undo, Select All) do not reach the search box; cpui's view does not implement the responder selectors.                                                                                 | `docs/research/cpui.md`                              |
| KI-013 | gpui      | workaround | `0.2.2` menus have no checkmarks, no enabled flag, and no context-menu widget; the app builds these by hand.                                                                                                                | `docs/research/gpui.md`                              |
| KI-014 | gpui      | workaround | Hiding the native traffic lights on frameless windows needs about 30 lines of `objc2` code.                                                                                                                                 | `apps/gpui-bench/src/platform.rs`                    |
| KI-015 | gpui      | wontfix    | `0.2.2` depends on `gpui_http_client` but ships no concrete client; `cx.http_client()` fails with "No HttpClient available".                                                                                                | `docs/research/gpui.md`                              |
| KI-016 | gpui      | open       | Hot reload with `dx serve --hotpatch` fails at link time (missing IOSurface, then sqlite symbols).                                                                                                                          | `docs/research/gpui.md`, "Hot reload"                |
| KI-017 | rune      | open       | The `hot` feature does not compile at the pinned rev (`E0308` at `crates/rune/src/hot.rs:134` and `:332`).                                                                                                                  | `docs/research/rune.md`, "Hot reload"                |
| KI-018 | rune      | wontfix    | Parent/child, modal, and always-on-top-of-parent windows are Linux-only; macOS and Windows report `Unsupported`.                                                                                                            | `docs/research/rune.md`                              |
| KI-019 | rune      | wontfix    | No native menu on Linux, and no native menu bar on Windows windows with a custom titlebar.                                                                                                                                  | `docs/research/rune.md`                              |
| KI-020 | rune      | open       | Child-window vibrancy renders as a flat panel; blur over other content is not visible.                                                                                                                                      | `docs/research/rune.md`                              |
| KI-021 | rune      | workaround | The headless test runtime does not drain `AppHandle::update`, so load, insert, HTTP, and update flows are tested at the database layer only.                                                                                | `docs/research/rune.md`, "Testing"                   |
| KI-022 | rune      | workaround | The default minimum window size (420×400) is larger than the 400×300 child window; the app sets `min_size`.                                                                                                                 | `docs/research/rune.md`                              |
| KI-023 | rune      | open       | Tray template icons showed white on both light and dark menu bars in testing; black on a light menu bar was not observed.                                                                                                   | `docs/research/rune.md`                              |
| KI-024 | gpui      | wontfix    | `0.2.2` has no pinch or magnify event, so the 100,000-point scatter plot pans and zooms with wheel and drag only.                                                                                                           | `docs/research/terminal-engine.md`, "GPUI 0.2.2"     |
| KI-025 | cpui      | wontfix    | No pinch event and no gradients in the drawing API; `Frame::polygon` fills convex polygons only, so chart areas need hand-split pieces.                                                                                     | `docs/research/terminal-engine.md`, "CPUI"           |
| KI-026 | all       | workaround | `rio-vt` 0.5.32 has no key, mouse-report, or bracketed-paste encoder (they are in unpublished `librio`, and `paste` only at git HEAD). Each app carries the same small encoder for the embedded terminal.                   | `docs/research/terminal-engine.md`, "Gotchas"        |
| KI-027 | all       | open       | Terminal engine pin: `rio-vt =0.5.32` (crates.io) differs from git HEAD 0.6.0 (`TerminalLock`, split reader/writer threads). The decision is pending; `option-ext` 0.2.0 (MPL-2.0) is in the tree through `teletypewriter`. | `docs/research/terminal-engine.md`, "Open questions" |

## Tooling

| ID     | Area                   | Status     | Issue                                                                                                                                          | Evidence                                         |
| ------ | ---------------------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| KI-030 | cargo-packager 0.11.8  | workaround | `--config <file>` without a `name` field fails with "Not a directory": it tries to change directory into the config file path.                 | `scripts/package-macos.sh`                       |
| KI-031 | cargo-packager 0.11.8  | open       | No DMG license agreement page, which the packaging stage asks for.                                                                             | `scripts/package-macos.sh`                       |
| KI-032 | cargo-packager-updater | workaround | `Updater::check()` does not verify the manifest signature; only the download does, so apps download the 8 KiB fixture to verify it.            | `docs/research/cpui.md`, `docs/research/gpui.md` |
| KI-033 | macOS                  | fixed      | Ctrl+Opt+Space is reserved by input-source switching, so registering it as the global hotkey failed. Spec moved to Ctrl+Opt+Cmd+B (`bbb9718`). | `AGENTS.md`                                      |
| KI-034 | rustup                 | wontfix    | Running `rustc` or `cargo` inside `vendor/rune` installs Rune's pinned toolchain (1.99.1) through its `rust-toolchain.toml`.                   | `docs/research/rune.md`                          |

## Not yet verified

Wired in the apps but not exercised, because it needs a real click, key press, or display setting.

| ID     | Framework  | Item                                                                                                   |
| ------ | ---------- | ------------------------------------------------------------------------------------------------------ |
| KI-040 | cpui, gpui | Tray menu clicks, opening the menu bar, Services submenu, Help search, titlebar drag and double-click. |
| KI-041 | all        | Tray template icon on a light menu bar.                                                                |
| KI-042 | cpui, gpui | Pressing the global hotkey (registration succeeds; the toggle was not triggered).                      |
| KI-043 | rune       | A system light/dark switch while the app runs.                                                         |
| KI-044 | gpui       | Tray-only mode: scripted "Show" did not raise the window; hotkey held by another process.              |
