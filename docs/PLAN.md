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

## Where things stand (2026-12-05)

- Phases 1 and 2 of this plan are done: batch B and batch C are built in the Rune, CPUI, and GPUI
  apps, each cell
  `done`, `partial`, or `gap` in the ledger, with gaps in `KNOWN_ISSUES.md`.
- Before the full benchmark: keep the app window in front during scenarios (KI-074). KI-133 (Rune
  drawing while idle) is fixed in `5e0d9d4`.
- Phase 3 (packaging) is done: see [`reports/2026-12-05-phase3.md`](reports/2026-12-05-phase3.md).
- Next: phase 4 (verification and screenshots).
- Preliminary benchmark and initial report: `results/2026-12-04-prelim/`,
  [`reports/2026-12-04-initial.md`](reports/2026-12-04-initial.md).

## Update (2026-12-07)

- GPUI Fast (`gpui-fast`) joined as a variant of GPUI: research note
  [`research/gpui-fast.md`](research/gpui-fast.md), the app in `apps/gpui-fast-bench`, built and
  tested, with every scenario run once. It still needs the phases the others have passed: packaging
  and `make update-e2e` (phase 3), the `VERIFY.md` checks and screenshots (phase 4), and the full
  benchmark (phase 5).
- The full benchmark has not run for any app. A quick run on 2026-12-06
  (`results/2026-12-06-quick/`) covers CPUI fully and Rune partly (startup, idle, scroll); it
  stopped when Rune's scenarios timed out with its window covered (KI-074). GPUI's startup hung
  under `hyperfine` in the same session (likely cause found and launches
  time-limited on 2026-12-30, KI-154). Plan two
  hours or more per app for phase 5, with the screen left free.

## Update (2026-12-30)

- GPUI Fast is packaged and passes `make update-e2e` (phase 3), and its screenshots are taken.
- Order decided by the user: full parity of the four apps first, `VERIFY.md` once for all four apps,
  then the full benchmark.
- `VERIFY.md` is done as far as an agent can do it, with the demo clips; 13 rows need a person.
- The scenarios do the same work in every app since 2026-12-31 (KI-167). Next is the full benchmark.

## How to resume

1. `git pull`, then read `docs/LEDGER.md` (status), `KNOWN_ISSUES.md`, and the "Next steps"
   line at the end of each `docs/research/<key>.md`.
2. Run one `executor` agent per framework in parallel (separate folders), each with the phase's
   item list and the rules in `AGENTS.md`. Shared files (`docs/scenario-schema.md`,
   `scripts/bench-scenario.sh`, `scripts/check-schema.sh`) get small exact edits only.
3. The main session reviews, updates the ledger work log, and pushes.

## Phase 1: finish batch B

| Item (docs/test-app.md "Phase 2")               | Scenarios                                                                       |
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

| Item                                      | Needs first                                                                                      | Scenarios                                                    |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------ |
| 9 Single instance and deep link           | Bundled `.app` for URL scheme registration (phase 3)                                             | none                                                         |
| 10 Dock badge, Dock menu, launch at login |                                                                                                  | none                                                         |
| 11 Keychain                               |                                                                                                  | none                                                         |
| 12 Animation                              |                                                                                                  | none                                                         |
| 13 Web view (`browserleaks.com/webgl`)    | Internet                                                                                         | `webview`                                                    |
| 16 Files window (CSV, Markdown, watch)    | `scripts/file-fixtures.sh`                                                                       | `csv-load`, `csv-sort`, `md-load`, `md-scroll`, `file-watch` |
| 18 Charts window                          | Seed tables `metrics`, `points`                                                                  | `chart-stream`, `chart-interact`                             |
| 19 Terminal window                        | [`research/terminal-engine.md`](research/terminal-engine.md): `rio-vt` 0.6.0, shared key encoder | `term-flood`, `term-echo`, `term-resize`                     |

Item 19 uses the shared encoder in `shared/term_input.rs` (done, `c9f433c`): copy it unchanged into
each app's `src/`; `make check-shared` verifies the copies match.

Done when the same condition as phase 1 holds for these items.

## Phase 3: packaging (done 2026-12-05)

- `make bundles` for every app after phase 2.
- Done (shared scripts): `scripts/package-macos.sh` registers the `battle-<key>://` URL scheme
  (`battle://` until 2026-12-06) and the `.csv`, `.md`, `.json` file types (Viewer) in every bundle,
  takes `--out=<dir>`, `--version=<x.y.z>` and `--app-only`, and emits the signed updater artifact
  when `CARGO_PACKAGER_SIGN_PRIVATE_KEY` is set. Parallel per-app runs use separate `--out` dirs.
- Per app: handle `battle-<key>://row/<id>` and `battle-<key>://route/<path>` and open-file events
  (Apple Events, delivered to the installed `.app` only), single instance from the installed `.app`,
  and the `update-install` scenario (contract in `docs/scenario-schema.md`). Then
  `make update-e2e APP=<key>`: package 0.1.0 and a signed 0.2.0, install into a temp dir, download,
  verify, replace, relaunch, plus a tampered-manifest check. The script never touches
  `/Applications`.
- DMG: the volume icon is set (`.VolumeIcon.icns` and the custom-icon flag, checked on the Rune,
  CPUI, and GPUI DMGs). KI-031 (license page) stays a gap by decision; no custom `hdiutil` step. The
  layout is checked by screenshot (`docs/screenshots/<key>/*/dmg.png`).
- Measure `.app` and `.dmg` size and packaging time (already in `dist/bundles.json`).

## Phase 4: verification and screenshots

Needs the user at the machine for part of it.

The hands-on checks are listed per app in [`VERIFY.md`](VERIFY.md).

- Real-input checks that scripts could not do: KI-040 to KI-046 (tray menu clicks, menu bar, global
  hotkey, Show from tray in tray-only mode, About Opt+click, light/dark switch while running). The
  global hotkey is Ctrl+Opt+Cmd+; since 2026-12-06 (Ctrl+Opt+Cmd+B was held by another process).
- Static screenshots of every state in docs/test-app.md "Screenshots", light and dark, with
  `screencapture`, into `docs/screenshots/<key>/`.
- Interaction demos (tray animation, live resize, scrolling, theme switch): recorded on 2026-12-30.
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

Done when every metric in docs/criteria.md sections A and B has a raw file for each framework, or a
recorded reason it cannot be measured.

## Phase 6: final report

- `docs/REPORT.md`: numbers with links to raw files, Mermaid charts next to their tables, the time
  cost table, features matrix from the ledger, quality and project health, screenshots side by
  side, and the DX scores (one reviewer, from the friction logs).
- DX scores: [dx-scores.md](dx-scores.md)
- Update the initial report's status or mark it superseded.
- Run `make lint-md check-diagrams`, push.
