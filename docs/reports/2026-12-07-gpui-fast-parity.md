# Parity: rune, cpui, gpui, gpui-fast, 2026-12-07, full

Result: no hard differences; 14 soft findings (2 drifts in GPUI Fast, both fixed; 1 drift in GPUI;
the rest are framework limits, spec gaps, false positives, or checks that could not run).

The subject of this run is `gpui-fast` (pinned `=0.1.22`, no patch). The other three apps are the
reference. `make parity` and `make check-shared` pass: shared crate versions, shared sources, 17 CLI
flags, 4 stdout markers, and all 38 scenario names match in every app. Raw output of the runs is in
`results/tmp/parity/` (not committed).

## What ran

| Check             | Scope                                                                         | Result                                                                                                |
| ----------------- | ----------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| Scenarios         | 36 scenarios (`update-install` has its own script), 1 run each, all 4 apps    | exit 0 and `schema_ok: true` everywhere, except Rune `md-scroll` (timed out after 300 s)              |
| Scenario names    | every backticked field of `docs/scenario-schema.md` against each JSON line    | all present in all apps; every `null` has a `notes` reason                                            |
| GPUI Fast vs GPUI | field names of every scenario                                                 | identical for all 36 scenarios                                                                        |
| States            | 17 `--state` values, 30 s limit, all 4 apps                                   | `STATE_READY` in 17 of 17 for every app (the `Terminated` lines in the log are the script's own kill) |
| Menus             | menu bar by System Events (names, order, shortcuts, marks, enabled), 4 apps   | see findings 1 to 7                                                                                   |
| Tray menu         | GPUI Fast, GPUI, CPUI by System Events                                        | same 7 entries as `docs/design.md` in all three; Rune not run                                         |
| Closing rules     | 9 combinations (3 modes, close, app-menu Quit, tray Quit), GPUI Fast and GPUI | same outcome in both, and the three rows of `docs/test-app.md` item 3 hold (finding 12)               |

GPUI Fast was rebuilt before the re-runs; its scenarios, states, Window menu and closing rules were
re-run after the fixes of `e078a3c` and `e2662ca`, and the menus again after the two fixes below.
The Rune, CPUI and GPUI binaries are newer than their last source commit, so their earlier runs
stand.

## Findings

| #   | Area           | Finding                                                                                                                                                                                                                                                                 | Apps                  | Kind                       | Spec line                                       | Action                                                                                                                                           |
| --- | -------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------- | -------------------------- | ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | Window menu    | An extra item "Item-0" after the window list: the tray icon's `NSStatusBarWindow` was added by `addWindowsItem`                                                                                                                                                         | gpui-fast             | Drift (fixed)              | test-app.md item 3, Window                      | Fixed in `2a64eab` (only windows that can become main are listed); verified with `main` and `about`                                              |
| 2   | File menu      | "Insert 10k" shown disabled at idle: it was enabled only while the main window's root element handled the action, so a menu opened with nothing focused had it off                                                                                                      | gpui-fast, gpui       | Drift (fixed in gpui-fast) | test-app.md item 3, dynamic state               | Fixed in `c47856b` (global handler, native `disabled` while writing, new test). GPUI not touched: same code pattern, `apps/gpui-bench/src/ui.rs` |
| 3   | View menu      | Theme radio items and Toggle Dark Mode use native checkmarks (`AXMenuItemMarkChar`), checked state follows `--theme=dark`; GPUI writes a text prefix ("✓ System") into the label                                                                                        | gpui-fast vs gpui     | Framework difference       | test-app.md items 3 and 17                      | None. KI-013 is the GPUI side; the GPUI Fast result is the better one                                                                            |
| 4   | Menus          | No context-menu widget, no per-window menus, no relabel in place in 0.1.22                                                                                                                                                                                              | gpui-fast             | Framework limit            | test-app.md item 3                              | KI-152 added; ledger 3d is `partial KI-152`                                                                                                      |
| 5   | Edit menu      | Undo, Redo, Cut, Copy, Paste, Select All and AutoFill items are disabled with nothing focused (CPUI and Rune: always enabled). Whether they enable with the search box focused was not verified: the synthetic click did not focus the box (no caret in the screenshot) | gpui-fast, gpui       | Not verified               | test-app.md item 3, Edit                        | Check by hand with a real click; no entry yet                                                                                                    |
| 6   | View menu      | "Actual Size" (Cmd+0) in Rune, GPUI, GPUI Fast; "Reset Zoom" in CPUI. The spec says "Zoom In/Out/Reset"                                                                                                                                                                 | cpui vs the rest      | Spec gap                   | test-app.md item 3, View                        | Propose "Reset Zoom" or "Actual Size" as the exact label, then align all apps                                                                    |
| 7   | View menu      | Two "Enter Full Screen" items (Cmd+Ctrl+F): the app's own and the one AppKit adds. CPUI shows one "Toggle Full Screen"                                                                                                                                                  | gpui-fast, gpui       | Spec gap                   | test-app.md item 3, View                        | None; same in GPUI. The spec could name the label and say to avoid the duplicate                                                                 |
| 8   | Labels         | `Check for Updates…`, `Loading 100,000 rows…`, `Fetching items…`, `Inserting 10,000 rows…` not found in GPUI and GPUI Fast; "You’re up to date." in none. The sources write them as `\u{2026}` and `\u{2019}`                                                           | gpui-fast, gpui, cpui | False positive             | design.md Labels                                | None. `parity-check.py` could decode `\u{...}` escapes before it searches                                                                        |
| 9   | Editor state   | `--state=editor` prints one `WINDOW_ID` (the editor is a tab of the main window, as the spec says); Rune and CPUI open a second window                                                                                                                                  | rune, cpui            | Drift (not fixed)          | test-app.md, states table                       | Report to the owner of Rune and CPUI                                                                                                             |
| 10  | App menu       | Rune's Hide and Quit items read "Hide rune-bench" and "Quit rune-bench"; the spec says "Hide <App>" and "Quit <App>" with the product name                                                                                                                              | rune                  | Drift (not fixed)          | test-app.md item 3, App menu                    | Report                                                                                                                                           |
| 11  | Scenarios      | Rune `md-scroll` timed out after 300 s (no JSON line). Known cause: the whole 815,317 px document is one element tree, about 9 frames per second                                                                                                                        | rune                  | Framework limit            | scenario-schema.md `md-scroll`                  | KI-111 covers it; the scenario needs a longer timeout or a shorter `--duration` for Rune                                                         |
| 12  | Closing rules  | Tray-only, Quit from the app menu: the log says "windows closed, tray stays" and the process lives, but System Events counted 1 window afterwards (0 after the close button). Same in GPUI                                                                              | gpui-fast, gpui       | Unexplained, no drift seen | test-app.md item 3, closing table               | None; look again when the tray-only keystrokes can be driven (KI-143, KI-144)                                                                    |
| 13  | Screenshots    | `docs/screenshots/gpui-fast/` has no image for any state                                                                                                                                                                                                                | gpui-fast             | Soft, open                 | test-app.md, Screenshots                        | Not part of this run; take them with the `capture` skill                                                                                         |
| 14  | Scenario names | Optional extra fields differ between apps (GPUI and GPUI Fast: `first_frame_origin`, `refresh_measured_hz`; CPUI: `start_basis`; Rune: `frames_drawn`, and others). Every field the schema lists is present                                                             | all                   | False positive             | scenario-schema.md ("extra fields are allowed") | None                                                                                                                                             |

## Test counts

`make test APP=gpui-fast`: 158 passed, 0 failed, 2 ignored (157 passed before this run; the new
test is `file_insert_10k_is_disabled_only_while_writing`). `cargo fmt` and
`cargo clippy --release -- -D warnings` pass in `apps/gpui-fast-bench`.

## Commits of this run

| Commit    | Subject                                                                        |
| --------- | ------------------------------------------------------------------------------ |
| `2a64eab` | fix(gpui-fast): keep the tray icon window out of the Window menu               |
| `c47856b` | fix(gpui-fast): File > Insert 10k is enabled when idle, whatever has the focus |

The two earlier fixes of this parity pass are `e078a3c` (child window number and origin reserved
before the window opens) and `e2662ca` (Window menu lists the open windows).

## Not run

| What                                                   | Why                                                                                                                                          |
| ------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Cmd+W and Cmd+Q in tray-only mode, File > Close Window | In Accessory mode the app never becomes frontmost under System Events (KI-143, KI-144); the close button and the menu item were used instead |
| Closing rules for Rune and CPUI                        | Only GPUI Fast and its sibling GPUI were compared; CPUI is covered by KI-143, Rune's tray cannot be scripted                                 |
| Rune tray menu                                         | System Events found no menu on Rune's status item (`Invalid index`); needs a manual look                                                     |
| Edit menu with the search box focused                  | The synthetic click did not focus the box (finding 5)                                                                                        |
| Look (screenshots side by side)                        | No GPUI Fast screenshots exist yet (finding 13)                                                                                              |
| Global hotkey, deep link, dark-mode follow of the OS   | Outside the parity list of the skill                                                                                                         |
