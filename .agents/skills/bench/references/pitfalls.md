# Pitfalls

Problems that already cost time in this project, how to recognise them, and what to do. Check this
list before trusting a surprising number.

## Measurement validity

| Symptom                                                    | Cause                                                                                                                                                                                                      | Do                                                                                                                             |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| A Rune scenario stalls or hits the timeout                 | Rune draws nothing while its window is covered (KI-074)                                                                                                                                                    | Keep the window uncovered and in front; rerun                                                                                  |
| Idle shows hundreds of frames and 10%+ CPU                 | A wake loop (KI-133 was one, fixed in `5e0d9d4`)                                                                                                                                                           | Treat as a bug, not a result; find the cause before measuring                                                                  |
| A "visible" time shorter than one frame (under 16.7 ms)    | The mark was stamped before present (KI-140 in CPUI)                                                                                                                                                       | Check the schema definition; CPUI's values are lower bounds, say so in the report                                              |
| Frame times differ by a factor of two between runs         | Different refresh rate (60 vs 120 Hz) or a display change                                                                                                                                                  | Compare `refresh_hz`; use the same display for every app                                                                       |
| Numbers drift during a run                                 | A build, Spotlight indexing, or another agent's UI automation running                                                                                                                                      | Preflight again; rerun the framework                                                                                           |
| hyperfine median is `null` in jq                           | hyperfine 2 writes `.results[0].summary.time_wall_clock.median`, not `.results[0].median`                                                                                                                  | Use `make summary` or the right path                                                                                           |
| `make update-e2e` shows old behavior                       | A stale release binary                                                                                                                                                                                     | It builds by default; `SKIP_BUILD=1` only when the binary is current                                                           |
| The same scenario file has more lines than runs            | `bench-scenario.sh` appends                                                                                                                                                                                | Move the old file aside before a clean rerun                                                                                   |
| Rune `multiwindow` and `db-load` time out on every run     | The user worked over Rune's window during the run (KI-074; seen 2026-12-06)                                                                                                                                | Stop, move the failed files aside, run the other keys first and Rune last with the screen free                                 |
| A startup run never ends (`hyperfine` waits on one launch) | A GPUI `--exit-after-first-frame` launch hung for 50 min on 2026-12-06, most likely because the screen was locked: a locked screen presents no frames, so the first frame never comes (not yet reproduced) | Keep the screen unlocked and awake (`caffeinate -d` for the run); check `ps -o etime`; kill the launch and rerun startup alone |
| `make summary` fails with `JSONDecodeError`                | An empty `<key>-startup.json` left by a killed `hyperfine`                                                                                                                                                 | Move the empty file aside (under `results/tmp/`); rerun startup                                                                |
| Rune launch to exit 1,227 ms where it was 229 ms           | Unexplained (2026-12-06 quick run, first frame unchanged at 178 ms)                                                                                                                                        | Check before citing; do not compare it with earlier runs until explained                                                       |
| GPUI Fast `idle` shows 0 frames                            | Retained Mode skips unchanged views; the counter only counts `MainView` renders                                                                                                                            | Expected; a nested view that re-renders alone is not counted                                                                   |
| GPUI Fast numbers differ with retention off                | `GPUI_VIEW_RETENTION=0` and `GPUI_SCROLL_LAYERS=0` turn its two optimizations off                                                                                                                          | Headline runs use the defaults; a run with either set is an extra, labelled run                                                |

## Machine and permissions

| Symptom                                                  | Cause                                                                                         | Do                                                                                  |
| -------------------------------------------------------- | --------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| Global hotkey test fails: "already registered"           | Another process holds the hotkey (Ctrl+Opt+Cmd+B was taken here, KI-042; now Ctrl+Opt+Cmd+;)  | Ask the user to free it; record the check as not run                                |
| `make bundles` warns "Finder view not saved (attempt 1)" | The first Finder pass on a fresh volume never saves (KI-138)                                  | Expected once per app; a second warning is a problem                                |
| `make bundles` fails with an automation error            | The terminal lacks Finder automation permission                                               | Ask the user to allow it in System Settings → Privacy & Security → Automation       |
| `screencapture` writes a black or empty image            | No Screen Recording permission for the terminal                                               | Ask the user to grant it                                                            |
| System Events clicks hit the wrong app                   | An installed copy (`/Applications/Battle X.app`) has the same process name as the test binary | Target the process by unix id, or run the test binary under a unique name           |
| Cmd+W or Cmd+Q cannot be sent in tray-only mode          | An Accessory app never becomes frontmost under System Events (KI-143, KI-144)                 | Use the window's close button or menu path; leave the key check to `docs/VERIFY.md` |
| `rm` of a temporary folder is denied                     | The permission system blocks some deletions                                                   | Put scratch files under `results/tmp/`; ask the user to delete anything else        |
| A file opens in the wrong app                            | All apps register `.csv`, `.md`, `.json`                                                      | `open -a <bundle path> <file>`; deep links use `battle-<key>://` per app            |

## sudo steps

Agents never run these. Print them for the user, with the app already running its scenario, and
record in the report which were run.

```sh
# GPU time and power per process, and package power, during a scenario (Ctrl+C after ~60 s):
sudo powermetrics --samplers gpu_power,tasks,cpu_power --show-process-gpu -i 1000 \
  -o results/<date>/<key>-<scenario>-powermetrics.txt

# Cold start: empty the file cache, then run the startup benchmark once:
sudo purge && scripts/bench-startup.sh --runs=1 --warmup=0 <key>
```

For `idle` and `scroll`, `scripts/bench-scenario.sh` passes no duration, so run the app directly
while sampling, with a stable minute for `powermetrics`:

```sh
apps/<key>-bench/target/release/<key>-bench --scenario=idle --duration=70 --db=results/tmp/seed.db
```
