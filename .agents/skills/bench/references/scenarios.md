# Scenarios

What each scenario needs and how long one run takes, so a run can be planned and its failures
recognised. Field definitions are in `docs/scenario-schema.md`; this table does not repeat them.
Run any of them with `scripts/bench-scenario.sh <key> <name>`.

Durations are for one measured run on the test machine (Apple M2 Pro), excluding launch.

## Phase 1 (the default list of `scripts/bench-all.sh`)

| Scenario          | Needs                                     | One run | Watch for                                                |
| ----------------- | ----------------------------------------- | ------- | -------------------------------------------------------- |
| `idle`            | seed DB                                   | 15 s    | `frames` near 0 and CPU under 1%; more means a wake loop |
| `scroll`          | seed DB                                   | 10 s    | `refresh_hz` (60 or 120) before comparing frame times    |
| `multiwindow`     | seed DB                                   | 1–3 s   | windows open one after another (KI-139 for Rune)         |
| `db-load`         | seed DB                                   | < 1 s   | `rows_visible_ms` stamped at the presented frame         |
| `db-search`       | seed DB                                   | 2–3 s   | 8 keystrokes; compare `key_to_visible_ms_p50`            |
| `db-write`        | seed DB (a fresh copy per run, automatic) | 1–2 s   | the copy is modified; never point it at the shared seed  |
| `table-sort`      | seed DB                                   | 1 s     | 100,000 rows loaded first                                |
| `table-resize`    | seed DB                                   | 1 s     | frame fields cover the resize                            |
| `sidebar-toggle`  | seed DB                                   | 3 s     | 10 toggles, 200 ms animations                            |
| `http-load`       | HTTP fixtures (server started for you)    | < 1 s   | `client` field: `ureq` or `native`                       |
| `http-concurrent` | HTTP fixtures                             | 1 s     | 100 requests, 8 threads                                  |
| `http-slow`       | HTTP fixtures                             | 2 s     | UI frame times during a 2 s wait                         |
| `update-check`    | signed manifest (generated for you)       | < 1 s   | `result` must match `UPDATE_MANIFEST` (default `latest`) |
| `tray-anim`       | nothing                                   | 60 s    | `TRAY_ANIM_DURATION` shortens it for a smoke test        |

## Phase 2 (pass with `--scenarios=` to `scripts/bench-all.sh`)

```text
routes,theme-switch,textarea-type,editor-open,editor-type,editor-scroll,input-latency,layout-stress,resize,images,panic-bg,csv-load,csv-sort,md-load,md-scroll,file-watch,chart-stream,chart-interact,term-flood,term-echo,term-resize,webview
```

| Scenario         | Needs                                    | One run | Watch for                                                             |
| ---------------- | ---------------------------------------- | ------- | --------------------------------------------------------------------- |
| `routes`         | seed DB                                  | 5–10 s  | warm switch under one frame means "visible" is not presented (KI-140) |
| `theme-switch`   | seed DB                                  | 3–5 s   | 6 windows; Rune stalls if a window is covered (KI-074)                |
| `textarea-type`  | editor fixtures (`make fixtures-editor`) | 10 s    | 300 keys at 30/s                                                      |
| `editor-open`    | editor fixtures                          | < 1 s   | highlight of the first screen included                                |
| `editor-type`    | editor fixtures                          | 10 s    |                                                                       |
| `editor-scroll`  | editor fixtures                          | 5 s     |                                                                       |
| `input-latency`  | nothing                                  | 20 s    | synthetic clicks and keys inside the app                              |
| `layout-stress`  | nothing                                  | 1–2 s   | 5,000 nodes                                                           |
| `resize`         | nothing                                  | 2–4 s   | `artifacts` may be `null` with a `notes` reason                       |
| `images`         | image fixtures (`make fixtures-images`)  | 2–5 s   |                                                                       |
| `panic-bg`       | nothing                                  | 1–2 s   | `ui_alive` and `error_shown` must be true                             |
| `csv-load`       | file fixtures (`make fixtures-files`)    | 1–3 s   | 100,000 × 12, about 20 MB                                             |
| `csv-sort`       | file fixtures                            | 1 s     |                                                                       |
| `md-load`        | file fixtures                            | 1–2 s   | Rune parses on the UI thread (KI-111)                                 |
| `md-scroll`      | file fixtures                            | 5 s     |                                                                       |
| `file-watch`     | file fixtures                            | 5 s     | 20 rewrites, 250 ms apart                                             |
| `chart-stream`   | seed DB (`metrics`)                      | 60 s    | `CHART_STREAM_DURATION` shortens it                                   |
| `chart-interact` | seed DB (`points`)                       | 10–20 s | 100,000 points; memory heavy in Rune (KI-121)                         |
| `term-flood`     | file fixtures (`term-10mb.txt`)          | 2–10 s  |                                                                       |
| `term-echo`      | a shell (`/bin/sh`)                      | 10 s    |                                                                       |
| `term-resize`    | a shell                                  | 2–5 s   |                                                                       |
| `webview`        | internet (`browserleaks.com/webgl`)      | 2–10 s  | the only scenario that needs the network; note the connection         |

## Not run by `bench-scenario.sh`

| Scenario         | Run with                       | Notes                                              |
| ---------------- | ------------------------------ | -------------------------------------------------- |
| `update-install` | `make update-e2e APP=<key>`    | Needs a packaged bundle; see the schema contract   |
| `soak`           | `make bench-soak APP=<key>`    | No app implements it; the script runs plain mode   |
