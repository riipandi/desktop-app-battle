# Scenario output schema

Every `--scenario=<name>` run prints exactly one JSON object on one stdout line. All three apps use
the same field names, units, and definitions, so `scripts/` and the report can compare them
without per-app mapping. Fields an app cannot measure are present with the value `null`, plus a
`notes` string that says why. Extra fields are allowed but must not replace a listed one.

Times are milliseconds (float, two decimals), memory is bytes (integer), CPU is percent of one
core (float).

## Common fields (every scenario)

| Field                                                          | Definition                                                                                   |
| -------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| `key`                                                          | `rune`, `cpui`, or `gpui`                                                                    |
| `scenario`                                                     | The scenario name                                                                            |
| `schema`                                                       | `1` (this document's version)                                                                |
| `first_frame_ms`                                               | Process start (kernel start time via `proc_pidinfo`) to the first frame presented on screen  |
| `rss_bytes`                                                    | Resident set size when the scenario finishes                                                 |
| `cpu_percent`                                                  | Process CPU time over the measured window divided by wall time, times 100                    |
| `window_ms`                                                    | Length of the measured window (from the scenario's trigger to its end)                       |
| `frames`                                                       | Frames presented during the window (count distinct presentation timestamps, not paint calls) |
| `frame_ms_p50`, `frame_ms_p95`, `frame_ms_p99`, `frame_ms_max` | Intervals between consecutive presented frames in the window                                 |
| `dropped_frames`                                               | Intervals longer than 2× the display refresh interval                                        |
| `refresh_hz`                                                   | Display refresh rate, read from the system (CoreVideo / `NSScreen`)                          |
| `notes`                                                        | Free text for anything that deviates from this document; `null` when nothing does            |

"Presented" means the frame reached the screen: the framework's present or frame-presented
callback, or the next frame callback after the draw when the framework has no present hook. Say
which one in `docs/research/<key>.md`.

## Trigger-to-visible times

A `*_visible_ms` field runs from the trigger (the synthetic click, keystroke, or call that starts
the work) to the first presented frame that shows the result. A `*_done_ms` field runs from the
trigger until the work finishes off the UI thread, before any frame. Report both where the
scenario lists both; the difference is the framework's cost to get a result on screen.

```mermaid
sequenceDiagram
  participant S as Scenario driver
  participant UI as UI thread
  participant W as Worker thread
  participant D as Display
  S->>UI: trigger (t0)
  UI->>W: start the work
  W-->>UI: result ready, t0 + *_done_ms
  UI->>D: draw a frame with the result
  D-->>S: frame presented, t0 + *_visible_ms
```

## Scenario fields

| Scenario          | Fields                                                                                                                                                                                            |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `idle`            | Common fields only. The window starts 5 s after the first frame and lasts `--duration` seconds.                                                                                                   |
| `scroll`          | `rows`, `rows_per_s` (2,000, scrolled programmatically at a fixed rate)                                                                                                                           |
| `multiwindow`     | `children` (5), `open_ms_each` (array, one per window, opened one after another, each measured from request to its first presented frame), `open_ms_total`, `rss_before_bytes`, `rss_after_bytes` |
| `db-load`         | `rows`, `query_done_ms`, `rows_visible_ms`                                                                                                                                                        |
| `db-search`       | `keystrokes` (8), `query`, `key_to_visible_ms_p50`, `key_to_visible_ms_max`, `key_to_done_ms_p50`, `final_rows`. No debounce.                                                                     |
| `db-write`        | `rows_inserted` (10,000), `write_done_ms`, `rows_visible_ms`                                                                                                                                      |
| `table-sort`      | `rows` (100,000), `column` (`price`), `sort_done_ms`, `rows_visible_ms`                                                                                                                           |
| `table-resize`    | `column` (`name`), `from_px`, `to_px`; frame fields cover the 1 s resize                                                                                                                          |
| `http-load`       | `rows`, `fetch_done_ms`, `rows_visible_ms`, `client` (`ureq` or `native`)                                                                                                                         |
| `http-concurrent` | `requests` (100), `concurrency` (8), `all_done_ms`, `client`                                                                                                                                      |
| `http-slow`       | `delay_ms` (2,000), `fetch_done_ms`; frame fields cover the wait                                                                                                                                  |
| `update-check`    | `check_ms`, `verify_ms`, `result` (`up_to_date` or `update_available`), `signature_valid`                                                                                                         |
| `tray-anim`       | `duration_s` (60), `animation_fps_target` (10), `animation_fps` (icon updates / `duration_s`), `tray_updates`, `rss_start_bytes`, `rss_growth_bytes`. Frames may be null.                         |

Phase 2 scenarios follow the same pattern: name the trigger, report `*_done_ms` and
`*_visible_ms`, and add their fields to this table before implementing them.

## Rules

- Open windows, run queries, and send input one at a time unless the scenario says otherwise.
- Do not debounce or throttle input inside a scenario. If the app debounces in normal use, turn
  it off for the scenario and say so in `notes`.
- Warm caches the same way in every app: the scenario starts after the first frame and a 1 s
  settle, except `idle` (5 s).
