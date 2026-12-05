---
name: bench
description: Run the tests and benchmarks of the Desktop App Battle bench apps and record the results - unit tests, a quick benchmark, one scenario, the full benchmark per framework, packaging and the update flow, and the steps the user must run with sudo. Use when asked to test, benchmark, measure, re-run a scenario, or check that an app still works.
argument-hint: "[tests | quick | scenario <name> | full | package | update | soak] [rune|cpui|gpui|all]"
---

# Test and benchmark

How to run every kind of check on the bench apps and keep the results trustworthy. The hint is
`$ARGUMENTS`: a mode and optionally a framework key. With no hint, ask which mode, or default to
`tests` for all apps when the request is "check that it works".

Read first: the rules in `AGENTS.md` (safety, UI automation, git), the measurement rules in
`docs/workflow.md`, and the field definitions in `docs/scenario-schema.md`.

## Modes

| Mode       | What it gives                                   | Time per app   | Needs a quiet machine |
| ---------- | ----------------------------------------------- | -------------- | --------------------- |
| `tests`    | Unit and UI tests, lint, shared-copy check      | 2–5 min        | No                    |
| `scenario` | One scenario, 20 runs                           | 1–10 min       | Yes                   |
| `quick`    | Startup + a few scenarios, 3 runs each          | about 4 min    | Yes                   |
| `full`     | Every metric in `docs/criteria.md` A and B      | 1–2 h          | Yes                   |
| `package`  | `.app`, `.dmg`, sizes, packaging time           | about 40 s     | No                    |
| `update`   | Install 0.1.0, update to signed 0.2.0, relaunch | about 1 min    | No                    |
| `soak`     | 1,000 window open/close, then 1 h idle          | about 1 h      | Yes                   |

## Before any measurement

1. The machine: on AC power (`pmset -g batt`), display awake, other heavy apps closed, no build
   running. Measurements never run in parallel with builds or with each other: one framework at
   a time.
2. Inputs, generated only when missing:
   `make seed fixtures fixtures-editor fixtures-images fixtures-files`.
3. `make machine-info` writes `results/<date>/machine.txt`.
4. Release binaries up to date: `make build APP=<key>`.
5. Rune draws nothing while its window is covered (KI-074): keep the app window uncovered and
   in front for the whole run.

## tests

```sh
make test APP=<key>          # cargo test --release
make lint                    # clippy -D warnings, rumdl, shellcheck
make check-shared            # copies of shared/ files match
scripts/check-schema.sh --self-test
```

A failing test is reported with its name and output. Tests a framework cannot support are
`#[ignore]` with a reason; count them, do not "fix" them by deleting.

## scenario

```sh
make bench-scenario APP=<key> SCENARIO=<name>
# or with options:
scripts/bench-scenario.sh --runs=20 --warmup=3 <key> <name>
```

Scenario names are listed by `scripts/bench-scenario.sh --help`. The HTTP and update scenarios
start their own fixture server. Output: `results/<date>/<key>-<scenario>.jsonl` (one line per
run) and `<key>-<scenario>.errors.log` for failed runs. Every line is checked against the schema;
`"schema_ok": false` or a non-zero exit is a failure to report, not to hide.

## quick

A short run to spot regressions, never to rank. Use its own folder so it does not mix with a
full run:

```sh
export RESULTS_DIR=results/$(date +%F)-quick
make machine-info   # then move machine.txt into $RESULTS_DIR if it went to results/<date>
for k in rune cpui gpui; do
  STARTUP_RUNS=10 STARTUP_WARMUP=2 scripts/bench-startup.sh "$k"
  for s in idle scroll multiwindow db-load db-search table-sort http-load routes; do
    scripts/bench-scenario.sh --runs=3 --warmup=1 "$k" "$s"
  done
done
```

Medians from hyperfine JSON are at `.results[0].summary.time_wall_clock.median`. Write the
summary as `docs/reports/<date>-quick-bench.md` with its limits stated (run counts, scenarios
left out).

## full

Per framework, one after the other:

```sh
make bench APP=<key>                                   # build, test, iterate, size, startup, scenarios, audit, health
scripts/bench-all.sh --skip-build --scenarios=<list> <key>   # phase 2 scenarios (the default list is phase 1 only)
```

`scripts/bench-all.sh --help` lists the steps and environment variables (`STARTUP_RUNS`,
`SCENARIO_RUNS`, `RESULTS_DIR`, …). `bench-build` runs `cargo clean` first.

Then the steps that need `sudo`, which the user runs (never run `sudo` yourself; print the exact
command and wait for the user):

- GPU and energy: `sudo powermetrics --samplers gpu_power,tasks --show-process-gpu` during the
  idle and scroll scenarios (run them with `--duration=` long enough to sample).
- Cold start: `sudo purge` before a startup run.

Done when every metric in `docs/criteria.md` A and B has a raw file per framework, or a recorded
reason it cannot be measured.

## package

```sh
make bundles                 # all apps into dist/, sizes in dist/bundles.json
```

Needs macOS 26 or later and Finder automation permission for the terminal. One "Finder view not
saved (attempt 1)" warning per app is expected (KI-138). Never copy the result into
`/Applications`.

## update

```sh
make update-e2e APP=<key>    # builds first; SKIP_BUILD=1 reuses the binaries
```

Packages 0.1.0 and a signed 0.2.0 into `results/tmp/update-e2e/<key>/`, serves them locally, and
checks install, relaunch, and that a tampered update is rejected.

## soak

```sh
make bench-soak APP=<key>    # SOAK_DURATION=3600 by default
```

## Recording results

- Raw files go to `results/<date>/` and are committed one framework per commit
  (`bench(gpui): full run 2026-12-07`), never edited afterwards. A bad run is rerun and the reason
  noted in the report, not deleted silently.
- `results/tmp/` is scratch space and never committed.
- A problem found while measuring goes to `KNOWN_ISSUES.md` (next free KI number) before the
  report mentions it.
- A report under `docs/reports/` states the date, the framework versions, the machine, run
  counts, and links every number to its raw file. Use Mermaid bar charts next to the tables
  (`make check-diagrams`).

## Reporting back

Give a short table of median and p95 per metric and framework, the paths of the raw files, and
every failed or skipped step with its error. Say plainly when a number is not comparable (fewer
runs, window covered, a known measurement issue).
