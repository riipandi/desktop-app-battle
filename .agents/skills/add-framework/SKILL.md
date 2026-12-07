---
name: add-framework
description: Add another Rust desktop UI framework (or another version or backend of an existing one) to the Desktop App Battle comparison - choose a key and pin, research it, wire it into the scripts and docs, build its bench app identical to the others, package it, verify parity, and measure it the same way. Use when asked to add, compare, try, or evaluate a new framework or framework variant.
argument-hint: "<key> <repository URL or crate[@version]>  e.g. iced https://github.com/iced-rs/iced"
---

# Add a framework

A new framework joins only on the same terms as the frameworks already in it: the same test app, the
same inputs, the same scripts, the same look, gaps recorded instead of faked. The hint is
`$ARGUMENTS`: the key and the source. Ask for whichever is missing, and ask whether it is a new
framework or a variant of an existing one.

## References

| File                                                               | Use it for                                                                                                                 |
| ------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------- |
| [references/checklist.md](references/checklist.md)                 | The parity checklist: every feature, behavior, flag, stdout line, scenario, label, and packaging detail the app must match |
| [references/app-skeleton.md](references/app-skeleton.md)           | Startup order, module responsibilities, background work, measurement hooks                                                 |
| [references/research-template.md](references/research-template.md) | The exact structure of `docs/research/<key>.md`                                                                            |

And the specs they point to: `docs/test-app.md`, `docs/design.md`, `docs/scenario-schema.md`,
`docs/criteria.md`, `AGENTS.md`. When a reference and a spec disagree, the spec wins; fix the
reference in the same change.

## Phases and gates

```mermaid
flowchart LR
  pin["1. Key and pin"] --> research["2. Research"]
  research -->|"can open a window with a list and a button"| wire["3. Wire in"]
  research -->|"cannot"| stop["Stop: report to the user"]
  wire --> build["4. Build the app"]
  build --> parity["5. Parity and packaging"]
  parity --> measure["6. Measure"]
  measure --> done["7. Done"]
```

Each phase ends with commits; do not start the next until its gate holds.

### 1. Key and pin

- Key: lowercase, `^[a-z0-9][a-z0-9_-]*$`, short (`iced`, `slint`, `gpui-git`). It names the
  folder, files, commit scope, and `results/` files.
- A variant of an existing framework (newer commit, other backend) gets its own key and folder.
  It never changes the existing app's pin in place, so earlier results stay reproducible.
- Pin exactly: `"=x.y.z"` from crates.io, or a full 40-character git `rev`. Never a branch.
  Check every crate the framework splits into (GPUI Fast needs `gpui-fast` and
  `gpui-fast-platform` at the same version).
- Gate: the user agreed on the key and pin.

### 2. Research (`researcher` agent, read-only)

- `git clone --depth 1 <url> vendor/<key>`, record `git -C vendor/<key> rev-parse HEAD`. Never run
  `cargo`, build scripts, or examples inside `vendor/`.
- Write `docs/research/<key>.md` from
  [references/research-template.md](references/research-template.md), answering every
  `docs/criteria.md` section C feature with evidence.
- Gate: the framework can open a native window with a scrolling list and a button on macOS. If it
  cannot, stop and tell the user; there is nothing to compare. Commit the note either way.

### 3. Wire it in

Every place that lists the frameworks (`grep -rn "rune.*cpui.*gpui" scripts Makefile` finds them,
in spaced, comma, and quoted lists; also check `case` arms such as `gpui)`):

| File                                           | Change                                                         |
| ---------------------------------------------- | -------------------------------------------------------------- |
| `Makefile`                                     | add the key to `KEYS`                                          |
| `scripts/bench-all.sh`                         | add the key to `ALL_KEYS`                                      |
| `scripts/package-macos.sh`                     | key list, product name `Battle <Name>`, minimum macOS          |
| `scripts/update-e2e.sh`                        | product name                                                   |
| `scripts/project-health.sh`                    | repository, crate, and issue labels                            |
| `scripts/lib.sh`                               | the key list in `validate_key`'s message                       |
| `scripts/check-schema.sh`                      | the `key` enum of the schema                                   |
| `scripts/parity-check.py`                      | the default key list and its usage line                        |
| `scripts/summarize-results.py`                 | the default `--keys` and its usage line                        |
| `README.md`, `AGENTS.md`                       | the framework table (key, framework, pin, rendering)           |
| `docs/LEDGER.md`                               | a column for the key, every cell `todo`                        |
| `docs/VERIFY.md`, `docs/screenshots/README.md` | a column for the key                                           |

Gate: `make help` lists nothing broken, `bash -n scripts/*.sh` and `shellcheck` pass. One
`chore: wire <key> into scripts and docs` commit, separate from the app.

### 4. Build the app (`executor` agent)

- `apps/<key>-bench`: standalone crate, release profile from `docs/workflow.md`,
  `license = "MIT OR Apache-2.0"`, committed `Cargo.lock`, binary `<key>-bench` (the scripts run
  `apps/<key>-bench/target/release/<key>-bench`), bundle id `dev.battle.<key>`, display name
  `Battle <Name>`, URL scheme `battle-<key>://`, log file `<key>-bench.log`.
- A variant of an existing framework is a port: copy the existing app and change only what the
  new API forces, plus the identity above. Same modules, same tests, same behavior. Take a new
  built-in only when it is a direct swap for our own code (GPUI Fast's menu checkmarks replaced
  nothing else). Never edit the original app.
- Check the platform features the framework needs before judging it. GPUI Fast draws no text on
  macOS unless `gpui_platform` has `features = ["font-kit"]`, and its README does not say so.
- A published framework crate that does not build: keep the agreed pin, copy only the broken
  crate to `apps/<key>-bench/patches/<crate>`, wire it with `[patch.crates-io]`, make the smallest
  fix, and record a KI (GPUI Fast 0.1.21, KI-150). Offer the user the previous release as the
  alternative; do not switch pins without asking.
- Shared crates at the versions the other apps resolve (`make parity` shows them). A crate the
  framework replaces with its own feature (as Rune replaces `tray-icon`) is left out, and the
  research note says so.
- `shared/*.rs` copied unchanged; `make check-shared` passes. Exclude these copies from any global
  search and replace (a rename once rewrote `app_log.rs`; `make check-shared` caught it).
- Follow [references/app-skeleton.md](references/app-skeleton.md) for the startup order and the
  module split.
- Build in this order, ticking the parity checklist (copied into the research note) and updating
  the ledger cells as items land:
  1. The command line and stdout contract (phase 1 item 8), so scripts can drive the app from
     day one.
  2. Phase 1, items 1 to 10, including the tests of item 9.
  3. Phase 2, items 1 to 21.
  4. Every scenario printing a line that passes `scripts/check-schema.sh`. Smoke them with one run
     each into a scratch folder, never a dated one:
     `RESULTS_DIR=results/tmp/<key>-smoke scripts/bench-scenario.sh --runs=1 --warmup=0 <key> <name>`.
- Update the key's ledger cells in the same commit as each feature, not in one commit at the end.
- Keep the DX friction log from the first hour; `docs/dx-scores.md` is scored from it.
- A feature the framework lacks: the app keeps working without it, the gap goes to
  `KNOWN_ISSUES.md` (next free KI) and the ledger as `gap KI-…`. Never fake it.
- Gate: `make test lint APP=<key>` passes.

### 5. Parity and packaging

- `make parity` shows no hard difference for the new key against the others (the `parity-check`
  skill, `full` mode, for the behavior checks).
- `make bundles APP=<key>` and `make update-e2e APP=<key>` pass.
- Screenshots of every state, light and dark (`capture` skill), reviewed against
  `docs/design.md` and the other apps.
- Gate: every checklist line is ticked or points to a KI entry.

### 6. Measure

The `bench` skill, `full` mode, on the same machine, macOS, and `rustc` as the other frameworks'
latest run. If any of those changed, rerun the existing frameworks too; numbers from different
setups are not compared.

### 7. Done

- Ledger column complete; research note, DX log, screenshots, and full run committed.
- `README.md` (table and results), `docs/PLAN.md`, and the next report (`report` skill) mention
  the new framework.

## Commit plan

| Commit                                    | Content                                             |
| ----------------------------------------- | --------------------------------------------------- |
| `docs(<key>): research notes`             | `docs/research/<key>.md`                            |
| `chore: wire <key> into scripts and docs` | the wiring table                                    |
| `feat(<key>): <item>` (many)              | one test-app item per commit, with its ledger cells |
| `docs(<key>): screenshots of <states>`    | `docs/screenshots/<key>/`                           |
| `bench(<key>): full run <date>`           | `results/<date>/<key>-*`                            |

## Reporting back

After each phase: what was done, the commits, the gate result, open gaps with KI numbers, and the
next phase. At the end: the ledger column for the key and a short comparison with the other
frameworks, marked preliminary until the report is written.
