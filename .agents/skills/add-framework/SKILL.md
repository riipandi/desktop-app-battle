---
name: add-framework
description: Add another Rust desktop UI framework (or another version of an existing one) to the Desktop App Battle comparison - pick a key, research it, build its bench app to the same spec, wire it into the scripts, package it, and measure it like the others. Use when asked to add, compare, or try a new framework or framework variant.
argument-hint: "<key> <repository URL or crate[@version]>  e.g. iced https://github.com/iced-rs/iced"
---

# Add a framework

A new framework joins the comparison only on the same terms as the existing three: the same test
app, the same inputs, the same scripts, gaps recorded instead of faked. The hint is
`$ARGUMENTS`: the key and the source. Ask for whichever is missing.

Read first: `AGENTS.md`, `docs/criteria.md`, `docs/test-app.md`, `docs/design.md`, and one
existing app's research note (`docs/research/gpui.md` is the shortest) to see the expected depth.

The parity checklist, [references/checklist.md](references/checklist.md), lists every feature,
behavior, flag, stdout line, scenario, label, and packaging detail the new app must match, each
with the spec section that defines it. Work from it from step 4 on; nothing outside it is optional.

## 1. Choose the key and the pin

- Key: short, lowercase, no spaces (`iced`, `slint`, `gpui-git`). It is used in folder names,
  file names, commit scopes, and `results/` file names, and must match `^[a-z0-9][a-z0-9_-]*$`.
- A variant of an existing framework (a newer commit, a different backend) gets its own key, for
  example `gpui-git`, and its own app folder. It never replaces the existing app's pin in place.
- Pin exactly: a crates.io version with `=` (`"=0.13.1"`) or a full git `rev`, never a branch.
  Record the pin in the README table.

## 2. Research (researcher agent)

Clone into `vendor/<key>` (`git clone --depth 1`), record the commit, and fill
`docs/research/<key>.md` against `docs/criteria.md` section C: windows, tray, menus, packaging,
platform support, maturity, and notes for the bench app. Every claim cites
`vendor/<key>/path:line`, a doc URL, or an example; otherwise "unverified". Never build or run
anything inside `vendor/`.

Stop and tell the user if the framework cannot open a window with a list and a button on macOS:
there is nothing to compare.

## 3. Wire it into the repository

Every place that lists the frameworks today (check with
`grep -rn "rune cpui gpui\|gpui)" scripts Makefile`):

| File                                           | Change                                                   |
| ---------------------------------------------- | -------------------------------------------------------- |
| `Makefile`                                     | add the key to `KEYS`                                    |
| `scripts/bench-all.sh`                         | add the key to `ALL_KEYS`                                |
| `scripts/package-macos.sh`                     | key list, product name (`Battle <Name>`), minimum macOS  |
| `scripts/update-e2e.sh`                        | product name                                             |
| `scripts/project-health.sh`                    | repository, crate, and issue labels for the key          |
| `scripts/lib.sh`                               | the key list in the error message                        |
| `README.md`, `AGENTS.md`                       | the framework table (key, framework, version, rendering) |
| `docs/LEDGER.md`                               | a new column for the key, every cell `todo`              |
| `docs/VERIFY.md`, `docs/screenshots/README.md` | a column for the key                                     |

Commit this wiring as one `chore` or `docs` commit, separate from the app.

## 4. Build the app (executor agent)

Create `apps/<key>-bench` as a standalone crate (not a workspace member):

- The shared release profile from `docs/workflow.md`, `rust-toolchain.toml` stable, and a
  committed `Cargo.lock`.
- Supporting crates at the same versions as the other apps. Check each with
  `cargo tree -i <crate>` in every app: `rusqlite` (bundled), `ureq`, `tray-icon`, `csv`,
  `pulldown-cmark`, `rio-vt`, `wry`, `notify`, `syntect`, `log`, and the rest in the other apps'
  `Cargo.toml`.
- Copy `shared/*.rs` unchanged into `src/` and run `make check-shared`.
- Bundle id `dev.battle.<key>`, display name `Battle <Name>`.

Copy `references/checklist.md` into the research note as "Parity checklist" and tick items as
they land. Build in the same order the others were built, and update the ledger cells as each
item lands:

1. Phase 1 of `docs/test-app.md`, items 1 to 10, starting with item 8 (CLI flags,
   `--exit-after-first-frame`, `--scenario=`, `PID=`, `WINDOW_ID=`, `STATE_READY`): without them
   no script can measure the app.
2. Phase 2, items 1 to 21.
3. Every scenario prints one JSON line that passes `scripts/check-schema.sh`.
4. The tests in phase 1 item 9.

Keep the DX friction log in `docs/research/<key>.md` under "DX notes" from the first hour: what
was tried, the error, the time lost. The DX score in `docs/dx-scores.md` is assigned from it.

A feature the framework lacks is left out, the app keeps working without it, and the gap goes to
`KNOWN_ISSUES.md` and the ledger as `gap` with the KI number.

## 5. Package and verify

- `make bundles APP=<key>`, then `make update-e2e APP=<key>`.
- Screenshots of every state in `docs/test-app.md` "Screenshots", light and dark, into
  `docs/screenshots/<key>/`, and a review against `docs/design.md`.
- Add the key's column to `docs/VERIFY.md` for the user's hands-on checks.

## 6. Measure

Use the `bench` skill, `full` mode, on the same machine as the other frameworks and in the same
session if possible. Numbers from a different machine, macOS version, or `rustc` are not
comparable: if those changed, rerun the existing frameworks too.

## Done when

- Every line of the parity checklist is ticked, or points to a KI entry that records the gap.
- Every ledger row has a value for the key (`done`, `partial`, or `gap` with a KI number).
- `make lint test check-shared` passes, and `make bundles` and `make update-e2e` pass for the key.
- The research note, the DX log, the screenshots, and a full benchmark run are committed.
- The README and `docs/PLAN.md` mention the new framework.
