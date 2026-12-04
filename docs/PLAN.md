# Plan

The remaining work, split into phases that can be picked up one at a time. Each phase lists what
it needs first, who does it, and when it counts as done. Item status per framework lives in
[`LEDGER.md`](LEDGER.md); open problems in [`KNOWN_ISSUES.md`](../KNOWN_ISSUES.md).

```mermaid
flowchart LR
  p1["1. Finish batch B"] --> p2["2. Batch C"]
  p2 --> p3["3. Packaging"]
  p2 --> p4["4. Verification and screenshots"]
  p3 --> p4
  p4 --> p5["5. Full benchmark"]
  p5 --> p6["6. Final report"]
```

## Where things stand (2026-12-04)

- Phase 1 of the test app is built in all three apps, on the shared scenario schema and design
  spec, with gaps recorded.
- Phase 2 batch B (routing, themes, editor, layout, images, accessibility, IME, clipboard and drag
  and drop, dialogs, notifications, crash handling) was started in all three apps and stopped part
  way: gpui has routing, themes, editor, layout, and crash handling; cpui has routing, themes,
  editor, and layout; rune has routing. The ledger shows each cell. Each app's research note has a
  "Next steps" line where the agent stopped.
- Preliminary benchmark and initial report: `results/2026-12-04-prelim/`,
  [`reports/2026-12-04-initial.md`](reports/2026-12-04-initial.md).

## How to resume

1. `git pull`, then read `docs/LEDGER.md` (status), `KNOWN_ISSUES.md`, and the "Next steps"
   line at the end of each `docs/research/<key>.md`.
2. Run one `executor` agent per framework in parallel (separate folders), each with the phase's
   item list and the rules in `AGENTS.md`. Shared files (`docs/scenario-schema.md`,
   `scripts/bench-scenario.sh`, `scripts/check-schema.sh`) get small exact edits only.
3. The main session reviews, updates the ledger work log, and pushes.

## Phase 1: finish batch B

| Item (AGENTS.md "Test app, phase 2")            | Scenarios                                                                       |
| ----------------------------------------------- | ------------------------------------------------------------------------------- |
| 15 Routing                                      | `routes`                                                                        |
| 17 Themes                                       | `theme-switch`                                                                  |
| 1 Editor window                                 | `textarea-type`, `editor-open`, `editor-type`, `editor-scroll`, `input-latency` |
| 2 Layout window, live resize                    | `layout-stress`, `resize`                                                       |
| 3 Images window                                 | `images`                                                                        |
| 4 Accessibility, 5 IME and i18n                 | none (manual checks)                                                            |
| 6 Clipboard and DnD, 7 Dialogs, 8 Notifications | none                                                                            |
| 14 Crash handling                               | `panic-bg`                                                                      |

Done when every row above is `done`, `partial`, or `gap` in the ledger for all three apps, and
each new scenario passes `scripts/check-schema.sh`.

## Phase 2: batch C

| Item                                      | Needs first                                                                                       | Scenarios                                                    |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| 9 Single instance and deep link           | Bundled `.app` for URL scheme registration (phase 3)                                              | none                                                         |
| 10 Dock badge, Dock menu, launch at login |                                                                                                   | none                                                         |
| 11 Keychain                               |                                                                                                   | none                                                         |
| 12 Animation                              |                                                                                                   | none                                                         |
| 13 Web view (`browserleaks.com/webgl`)    | Internet                                                                                          | `webview`                                                    |
| 16 Files window (CSV, Markdown, watch)    | `scripts/file-fixtures.sh`                                                                        | `csv-load`, `csv-sort`, `md-load`, `md-scroll`, `file-watch` |
| 18 Charts window                          | Seed tables `metrics`, `points`                                                                   | `chart-stream`, `chart-interact`                             |
| 19 Terminal window                        | [`research/terminal-engine.md`](research/terminal-engine.md): `rio-vt` 0.5.32, shared key encoder | `term-flood`, `term-echo`, `term-resize`                     |

Item 19 uses the shared encoder in `shared/term_input.rs` (done, `c9f433c`): copy it unchanged into
each app's `src/`; `make check-shared` verifies the copies match.

Done when the same condition as phase 1 holds for these items.

## Phase 3: packaging

- `make bundles` for all three apps after phase 2.
- Register the `battle://` URL scheme and file associations in the bundle; verify deep links and
  single instance from the installed `.app`.
- Run the update flow end to end: signed bundle, manifest, download, verify, replace, relaunch.
- DMG: check the layout with a screenshot of the mounted volume; KI-031 (no license page in
  `cargo-packager`) needs a decision: a custom `hdiutil` step or record it as a gap.
- Measure `.app` and `.dmg` size and packaging time (already in `dist/bundles.json`).

## Phase 4: verification and screenshots

Needs the user at the machine for part of it.

- Real-input checks that scripts could not do: KI-040 to KI-046 (tray menu clicks, menu bar,
  global hotkey, Show from tray in tray-only mode, About Opt+click, light/dark switch while
  running). Free Ctrl+Opt+Cmd+B first (another process holds it on the test machine).
- Static screenshots of every state in AGENTS.md "Screenshots", light and dark, with
  `screencapture`, into `docs/screenshots/<key>/`.
- Interaction demos recorded by the user with Screendrop (tray animation, live resize, scrolling,
  theme switch); agents cut clips through the Screendrop MCP server.
- VoiceOver and IME checks by hand (accessibility and input items).

## Phase 5: full benchmark

Needs AC power, other apps closed, display awake, and no builds running.

1. `make seed fixtures fixtures-editor fixtures-images fixtures-files`, then
   `make machine-info`.
2. Per framework, one at a time: `make bench APP=<key>` (3 warm-up and 20 measured runs per
   scenario), `bench-test`, `bench-iterate`, `bench-audit`, `health`.
3. User-run steps that need `sudo`: `powermetrics` for GPU and energy, `purge` for cold start.
4. Soak: `scripts/bench-all.sh --with-soak` per app (about 1 hour each).
5. Commit raw results per framework (`results/<date>/`).

Done when every metric in AGENTS.md criteria A and B has a raw file for each framework, or a
recorded reason it cannot be measured.

## Phase 6: final report

- `docs/REPORT.md`: numbers with links to raw files, Mermaid charts next to their tables, the time
  cost table, features matrix from the ledger, quality and project health, screenshots side by
  side, and the DX scores (one reviewer, from the friction logs).
- Update the initial report's status or mark it superseded.
- Run `make lint-md check-diagrams`, push.
