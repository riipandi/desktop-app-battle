---
name: bench
description: Run the tests and benchmarks of the Desktop App Battle bench apps and record the results - unit tests, one scenario, a quick benchmark, the full benchmark per framework, packaging, the update flow, and the soak test - including the steps the user must run with sudo. Use when asked to test, benchmark, measure, re-run a scenario, check that an app still works, or prepare numbers for a report.
argument-hint: "[tests | scenario <name> | quick | full | package | update | soak] [rune|cpui|gpui|gpui-fast|all]"
---

# Test and benchmark

How to run every kind of check on the bench apps so that results are comparable across
frameworks and across runs. The hint is `$ARGUMENTS`: a mode and optionally a key. With no mode,
use `tests` when the request is "does it still work", and ask when it is "measure".

Read once per session: `AGENTS.md` (safety, UI automation, git), `docs/workflow.md`
"Measurement rules", and [references/pitfalls.md](references/pitfalls.md). Look up any scenario
in [references/scenarios.md](references/scenarios.md) before running it.

## Modes

| Mode       | Gives                                             | Time per app | Quiet machine | Commits results           |
| ---------- | ------------------------------------------------- | ------------ | ------------- | ------------------------- |
| `tests`    | Unit and UI tests, lint, shared copies, parity    | 2–5 min      | no            | no                        |
| `scenario` | One scenario, 3 warm-up + 20 runs                 | 1–25 min     | yes           | only as part of a run     |
| `quick`    | Startup + 8 scenarios, 1 warm-up + 3 runs         | 4–8 min      | yes           | yes, own folder           |
| `full`     | Every metric in `docs/criteria.md` A and B        | 2 h or more  | yes           | yes                       |
| `package`  | `.app`, `.dmg`, sizes, packaging time             | about 40 s   | no            | no (numbers in `dist/`)   |
| `update`   | 0.1.0 → signed 0.2.0, install, relaunch, tamper   | about 1 min  | no            | no                        |
| `soak`     | 1,000 window open/close, then 1 h idle            | about 1 h    | yes           | yes                       |

## Step 0: preflight (every measuring mode)

Run and check each line; stop and tell the user if one fails.

```sh
pmset -g batt | head -1                  # "AC Power"
git status --short                        # clean, or only your own files
pgrep -fl 'cargo|rustc' || true          # no build running
pgrep -fl -- '-bench' || true            # no bench app left running (yours or installed copies)
ls results/tmp/screen.lock 2>/dev/null   # no other agent driving the screen
make seed fixtures fixtures-editor fixtures-images fixtures-files   # only creates what is missing
make build APP=<key>                      # release binary matches HEAD
```

Then `make machine-info` (writes `results/<date>/machine.txt`). Close other heavy apps, keep the
display awake, and keep each app's window uncovered for the whole run (KI-074). Measure one
framework at a time; never in parallel with a build, another measurement, or UI automation.

Tell the user before a run that the screen must stay free: a person working over Rune's window
makes its scenarios time out (KI-074). If they need the machine, run Rune last.

While a run goes, watch for the end and for failures, not for every scenario line (a monitor on
per-scenario output floods the chat). Check now and then that no single launch has run far past
its scenario's time (`ps -o etime -p <pid>`): one hung launch stalls the whole run.

## tests

```sh
make test APP=<key>                       # cargo test --release
make lint                                 # clippy -D warnings, rumdl, shellcheck
make check-shared                         # shared/*.rs copies are byte-equal
make parity                               # crates, flags, scenarios, labels across apps
scripts/check-schema.sh --self-test
```

Report passed, failed, and ignored counts per app. A failing test is reported with its name and
output, never deleted or newly ignored to make the run green. `#[ignore]` tests with a reason are
expected (the framework cannot support them).

## scenario

```sh
make bench-scenario APP=<key> SCENARIO=<name>                     # 3 warm-up + 20 runs
scripts/bench-scenario.sh --runs=N --warmup=N --timeout=S <key> <name>   # explicit counts
```

The HTTP and update scenarios start their own fixture server; the others need the fixtures listed
in `references/scenarios.md`. Output, appended per run:

- `results/<date>/<key>-<scenario>.jsonl`: one wrapper line per measured run (`exit_code`,
  `peak_rss_bytes`, `schema_ok`, and the app's own JSON under `app`).
- `results/<date>/<key>-<scenario>.errors.log`: stderr of failed runs.

A run with `"schema_ok": false`, a non-zero exit, or a timeout is a failure to report. Rerunning
appends to the same file: for a clean rerun, move the old file aside first (do not delete raw
results that were committed).

## quick

Spots regressions; never used to rank. Uses its own folder so it never mixes with a full run.

```sh
export RESULTS_DIR="$PWD/results/$(date +%F)-quick"
mkdir -p "$RESULTS_DIR" && scripts/machine-info.sh "$RESULTS_DIR/machine.txt"
for k in cpui gpui gpui-fast rune; do   # every key in KEYS (Makefile); Rune last, see pitfalls
  STARTUP_RUNS=10 STARTUP_WARMUP=2 scripts/bench-startup.sh "$k"
  for s in idle scroll multiwindow db-load db-search table-sort http-load routes; do
    scripts/bench-scenario.sh --runs=3 --warmup=1 "$k" "$s"
  done
done
make summary DIR="$RESULTS_DIR"
```

Commit the raw files one framework per commit, then write the report with the `report` skill
(`bench <dir>`), stating the run counts and that it is not a ranking.

## full

Per framework, one after the other, same machine and session for every key:

```sh
make bench APP=<key>      # audit, health, clean build, tests, iterate, size, startup, phase 1 scenarios
scripts/bench-all.sh --skip-build --scenarios=<phase 2 list, comma-separated> <key>
```

The phase 2 list is in `references/scenarios.md`. `bench-all.sh --scenarios=` accepts phase 1 and
phase 2 names (since `f1c6d65`; before that it rejected phase 2), so both lists can go in one call.
`bench-build` runs `cargo clean` first, so the first command takes the longest.
`scripts/bench-all.sh --help` lists the environment variables (`STARTUP_RUNS`, `SCENARIO_RUNS`,
`SCENARIO_TIMEOUT`, `RESULTS_DIR`).

Plan the time before starting. Each scenario launches the app 23 times (3 warm-up and 20
measured), and the 36 scenarios plus build, tests, and startup take two hours or more per app.
`tray-anim` and `chart-stream` alone run 60 s per launch. When the user has less time, say so
and offer a time-boxed run instead: the `quick` mode, or fewer scenarios with `--runs=5`, in its
own `<date>-quick` folder.

Then the `sudo` steps, which the user runs. Print the exact commands from
`references/pitfalls.md` "sudo steps", wait for the user to say they ran them, and record which
were run in the report.

Done when every metric in `docs/criteria.md` A and B has a raw file per framework, or a written
reason it cannot be measured.

## package

```sh
make bundles                    # or APP=<key>; SKIP_BUILD=1 reuses binaries
cat dist/bundles.json           # sizes, packaging time, signature and checksum flags
```

Needs macOS 26 or later and `uv`. The DMG is built with `diskutil image` and a headless
`.DS_Store`: no Finder window opens and no automation permission is needed (KI-138). Never copy
bundles into `/Applications`.

## update

```sh
make update-e2e APP=<key>       # builds first; SKIP_BUILD=1 reuses binaries
```

Checks: version in `Info.plist` after install, signature, relaunch first frame, and that a
tampered update is rejected. Work files stay in `results/tmp/update-e2e/<key>/`.

## soak

```sh
make bench-soak APP=<key>       # SOAK_DURATION=3600 by default; about 1 h per app
```

The apps have no `soak` scenario, so the script runs in `plain` mode (samples RSS and open files
of an idle app) and says so in `<key>-soak.json`. Report it as idle growth, not as the 1,000-cycle
test.

## Recording results

- Raw files: `results/<date>/` (or `<date>-quick/`), committed one framework per commit, message
  `bench(<key>): <mode> run <date>`, never edited afterwards. `results/tmp/` is never committed.
- A bad run is rerun, and the reason goes in the report; the bad file is kept or moved aside
  under a clear name, not silently removed.
- A problem found while measuring gets a `KNOWN_ISSUES.md` entry (next free KI number, in the
  "Benchmark validity" section if it affects numbers) before any report cites it.

## Reporting back

| Part          | Content                                                                       |
| ------------- | ----------------------------------------------------------------------------- |
| Scope         | Mode, keys, run counts, results folder, machine (from `machine.txt`)          |
| Numbers       | `make summary DIR=...` output trimmed to the metrics asked for                |
| Failures      | Every failed or skipped step with its command and error                       |
| Comparability | Anything that makes a number not comparable (run count, window covered, a KI) |
| Next          | `sudo` steps left for the user, files to commit, the report to write          |
