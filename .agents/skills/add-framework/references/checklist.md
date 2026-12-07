# Parity checklist

Everything a new bench app must match so it is identical to the apps already in the comparison. Each
line points to the authoritative spec; when this list and a spec disagree, the spec wins and this
list gets fixed. Copy this file into the new app's research note ("Parity checklist") and tick items
as they land; the ledger cell for the item changes in the same commit.

Every existing app is a working reference for every line: `apps/gpui-bench`, `apps/cpui-bench`,
`apps/rune-bench`, `apps/gpui-fast-bench`. When behavior is unclear, run one of them
(`make run APP=gpui`) and match what it does, then check the spec.

## Sources of truth

| Spec                      | Defines                                                              |
| ------------------------- | -------------------------------------------------------------------- |
| `docs/test-app.md`        | Behavior: windows, menus, shortcuts, panels, CLI, phase 1 and 2      |
| `docs/design.md`          | Look: layout, sizes, labels, formatting, colors, motion, states      |
| `docs/scenario-schema.md` | Every scenario's JSON fields, units, and definitions                 |
| `docs/criteria.md`        | What is measured and how, and what each research section must answer |
| `assets/`                 | Fonts, themes, app icon, tray icons, DMG background (use as is)      |
| `shared/`                 | Source copied unchanged (`term_input.rs`, `app_log.rs`)              |
| `docs/LEDGER.md`          | The item list every app is tracked against                           |

## Identity and build

- [ ] Folder `apps/<key>-bench`, standalone crate, binary `<key>-bench`, crate `<key>_bench`
- [ ] Framework pinned exactly (`=x.y.z` or full git `rev`); `Cargo.lock` committed
- [ ] Shared release profile (`docs/workflow.md` "Release profile"), Rust stable
- [ ] Supporting crates at the same resolved versions as the other apps (`cargo tree -i <crate>`
      in every app): `rusqlite` (bundled), `ureq`, `tray-icon`, `global-hotkey` (if used),
      `csv`, `pulldown-cmark`, `syntect`, `notify`, `rio-vt`, `wry`, `log`, updater crate
- [ ] `shared/term_input.rs` and `shared/app_log.rs` copied unchanged; `make check-shared` passes
- [ ] Bundle id `dev.battle.<key>`, display name `Battle <Name>`, version `0.1.0`
- [ ] Embedded fonts Allo and Obel Mono from `assets/fonts/`; themes from `assets/themes/`

## Command line contract (test-app.md phase 1 item 8, phase 2 items 15 and 17)

Flags, same names and meaning as the other apps:

- [ ] `--exit-after-first-frame` prints `FIRST_FRAME_MS=<n>` and exits
- [ ] `--scenario=<name>` runs the scenario, prints one JSON line, exits
- [ ] `--duration=<seconds>` for `idle`, `scroll`, `tray-anim`, `chart-stream`
- [ ] `--db=<path>`, `--http-base=<url>`, `--update-url=<url>`, `--update-pubkey=<key>`
- [ ] `--state=<name>` and `--theme=light|dark` (screenshot states, then `STATE_READY`)
- [ ] `--native-titlebar`, `--no-embedded-fonts`, `--tray-only`, `--keep-running`,
      `--keymap=<file.json>`
- [ ] `--route=<path>`, `--sidebar=collapsed`, `--theme-file=<file.json>`
- [ ] Fixture folder flag: `--fixtures=<dir>` (as Rune and GPUI; CPUI splits it into
      `--editor-dir`, `--images-dir`, `--files-dir`)

Stdout lines scripts parse (exact spelling):

- [ ] `PID=<pid>` at start
- [ ] `WINDOW_ID=<CGWindowID> NAME=<main|child-N|fonts|about|editor|...>` for every window
- [ ] `FIRST_FRAME_MS=<n>`, `STATE_READY`, and the scenario JSON line, nothing else on stdout
      during a scenario

Environment and folders (phase 2 item 21):

- [ ] `APP_DATA_DIR`, `APP_LOG_DIR`, `RUST_LOG` honored through `app_log.rs`
- [ ] Without `--db`, `<data>/battle.db` is used if present
- [ ] Fixture lookup: flag, then `<data>/<name>`, then `results/tmp` above the cwd or executable
- [ ] Log file `<logs>/<key>-bench.log` with the startup line and the events in item 21

## Phase 1 (test-app.md "Phase 1")

- [ ] 1 Main window 1024×768, custom titlebar 40 px (title + search box, traffic lights kept and
      repositioned, drag, double-click zoom), `--native-titlebar` fallback
- [ ] 1 Data grid: columns id (Obel Mono, right), name, category, price (right, 2 decimals),
      created_at, Trend sparkline (design.md); sticky header; sort asc/desc off the UI thread;
      column resize; virtual rows, alternating background; single selection; 10,000 rows at
      start, up to 100,000 after Load
- [ ] 1 Design applied (design.md layout, labels, empty/loading/error/disabled states)
- [ ] 1 Scrollbars on every scrollable area
- [ ] 2 Child window 400×300, up to 5, frameless, custom close/minimize, rounded, translucent;
      live light/dark switch
- [ ] 3 Tray: template icons from `assets/tray/`, menu (Show/Hide, Open Window, Check for Updates…,
      Options submenu with Hide from Dock and Keep Running When Closed, Quit) with design.md labels;
      busy icon; 10 fps animation with progress title and tooltip; ends on busy badge for 2 s
- [ ] 3 Tray-only mode at runtime and with `--tray-only`; regular (menu bar, Dock icon) while a
      window is open, tray-only again when the last window closes
- [ ] 3 Closing and quitting per the table in item 3: "Keep Running When Closed" (tray menu and
      Settings, `--keep-running`, saved as `keep_running` in `<data>/settings.json`); tray-only
      always keeps running; only tray Quit exits in tray-only mode; tray Show, the hotkey, a Dock
      icon click, and a deep link reopen main
- [ ] 3 Application menu exactly as listed (App, File with Recent, Edit, View, Window, Help with
      Documentation and Show Log Folder); dynamic state (Insert 10k disabled while writing,
      dark-mode checkmark)
- [ ] 3 Context menu on a row: Copy Name, Copy as JSON, Delete Row
- [ ] 3 Shortcuts: list navigation, Enter, Cmd+C, Esc, Tab order, chord Cmd+K Cmd+T, global hotkey
      Ctrl+Opt+Cmd+;, `--keymap` overrides shown in menus, text field wins when focused
- [ ] 3 About window (custom, Opt+click for the standard panel)
- [ ] 4 SQLite panel: Load, `LIKE` search, Insert 10k in one transaction, all off the UI thread
- [ ] 5 Fonts window: Allo, Obel Mono, Helvetica Neue, Menlo × Regular/Medium/Bold, mixed-script
      line
- [ ] 6 HTTP panel: Fetch, Fetch 100 with progress, cancelled on window close
- [ ] 7 Update check from main window and tray (verify signature, up to date / available)
- [ ] 8 CLI and scenarios (above)
- [ ] 9 Tests: filter, insert count, open child, closing main closes children, search filters,
      scroll to row 9,999, headless note; unsupported ones `#[ignore]` with a reason
- [ ] 10 Gaps recorded, never faked
- [ ] Hot reload tried (criteria.md "Hot reload"), result recorded

## Phase 2 (test-app.md "Phase 2")

- [ ] 1 Editor window, two tabs (plain textarea, code editor with `syntect`, line numbers,
      current line, undo/redo)
- [ ] 2 Layout window with RTL toggle; 3 Images window, 1,000 thumbnails
- [ ] 4 Accessibility roles and labels; 5 IME and mixed scripts
- [ ] 6 Clipboard and drag and drop; 7 Dialogs; 8 Notifications with Show action
- [ ] 9 Single instance and `battle-<key>://row/<id>`, `battle-<key>://route/<path>`, file open
      events
- [ ] 10 Dock badge, Dock menu, Launch at Login; 11 Keychain token
- [ ] 12 Every design.md "Motion" animation, Reduce Motion respected
- [ ] 13 Web view on browserleaks WebGL with both messages
- [ ] 14 `panic-bg` survives with an error banner
- [ ] 15 Sidebar routes (Home, Data, Files, Editor, Settings, About, `/item/<id>`), history,
      collapse rules (toggle, View menu, Ctrl+Cmd+S, drag below 120 px)
- [ ] 16 Files window: CSV table, Markdown, Watch, progress and Cancel
- [ ] 17 Themes: System, Light, Dark, High Contrast, accent, `--theme-file` reload
- [ ] 18 Charts window: live line chart, bar chart, 100,000-point scatter, grid sparkline
- [ ] 19 Terminal window with `rio-vt`, Obel Mono 13 px, 10,000 lines scrollback
- [ ] 21 App data and logs (above)

## Scenarios (docs/scenario-schema.md)

Every name below prints one JSON line that passes `scripts/check-schema.sh`, with `null` plus a
`notes` string for a field the framework cannot measure:

- [ ] Phase 1: `idle`, `scroll`, `multiwindow`, `db-load`, `db-search`, `db-write`, `table-sort`,
      `table-resize`, `sidebar-toggle`, `http-load`, `http-concurrent`, `http-slow`,
      `update-check`, `tray-anim` (`soak` is optional: `bench-soak.sh` falls back to plain mode)
- [ ] Phase 2: `routes`, `theme-switch`, `textarea-type`, `editor-open`, `editor-type`,
      `editor-scroll`, `input-latency`, `layout-stress`, `resize`, `images`, `panic-bg`,
      `csv-load`, `csv-sort`, `md-load`, `md-scroll`, `file-watch`, `chart-stream`,
      `chart-interact`, `term-flood`, `term-echo`, `term-resize`, `webview`
- [ ] Packaging: `update-install` (driven by `scripts/update-e2e.sh`)
- [ ] "Visible" and frame times are stamped at the presented frame, as schema.md defines; if the
      framework cannot report presentation, say so in `notes` (see KI-140)

## Packaging (test-app.md "Packaging stage")

- [ ] `make bundles APP=<key>`: `.app` and `.dmg`, ad-hoc signature valid, DMG layout correct
- [ ] `battle-<key>://` scheme and `.csv`, `.md`, `.json` file types registered
- [ ] `make update-e2e APP=<key>` passes, tampered update rejected

## Screenshots (test-app.md "Screenshots")

- [ ] Every `--state` name in the table, light and dark, in `docs/screenshots/<key>/<light|dark>/`
- [ ] Reviewed against design.md and the other apps; differences caused by the framework recorded
      in `KNOWN_ISSUES.md`

## Records

- [ ] `docs/research/<key>.md`: every criteria.md section C feature with evidence, "DX notes"
      friction log, "App folders and logging", "Next steps"
- [ ] `docs/LEDGER.md` column complete; `KNOWN_ISSUES.md` entries for every gap
- [ ] `docs/VERIFY.md` column for the hands-on checks
