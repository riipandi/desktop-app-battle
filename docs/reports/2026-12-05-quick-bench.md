# Quick benchmark, 2026-12-05

A short run after phase 3, to see where the three apps stand before the full benchmark. It is not
the benchmark result: 10 startup runs and 3 runs per scenario (1 warm-up), 8 of the 36 scenarios,
one framework after the other in about 12 minutes. Use it to spot problems, not to rank.

Frameworks: Rune (git `7b09698`), CPUI (git `f4a1586`), GPUI (crates.io `0.2.2`). Machine: Apple
M2 Pro, 16 GB, macOS 27.2.1, rustc 1.100.1, on AC power
([`machine.txt`](../../results/2026-12-05-quick/machine.txt)). Raw files:
[`results/2026-12-05-quick/`](../../results/2026-12-05-quick/). Every recorded line passed the
schema check and exited 0.

## Results

Medians. Startup: 10 runs after 2 warm-up runs. Scenarios: 3 runs after 1 warm-up run.

```mermaid
xychart-beta
  title "First frame from process start (ms, lower is better)"
  x-axis [Rune, CPUI, GPUI]
  y-axis "ms" 0 --> 250
  bar [198, 113, 219]
```

| Metric                                      | Rune        | CPUI        | GPUI        |
| ------------------------------------------- | ----------- | ----------- | ----------- |
| First frame from process start (ms)         | 198         | 113         | 219         |
| Launch to exit, `hyperfine` (ms)            | 229         | 116         | 233         |
| Idle CPU over 10 s (%)                      | 13.1        | 0.0         | 0.6         |
| Frames presented while idle, 10 s           | 415         | 1           | 0           |
| Idle RSS (MB)                               | 121         | 119         | 113         |
| Scroll 10,000 rows: frame p50 (ms)          | 16.6        | 16.6        | 16.6        |
| Scroll: frame p95 / p99 (ms)                | 16.6 / 33.3 | 17.2 / 19.7 | 18.5 / 18.7 |
| Scroll: dropped frames                      | 0           | 0           | 0           |
| Open 5 child windows (ms)                   | 657         | 173         | 384         |
| SQLite 100,000 rows: query done (ms)        | 36          | 64          | 66          |
| SQLite 100,000 rows: rows visible (ms)      | 57          | 11          | 26          |
| Search, keystroke to visible p50 (ms)       | 74          | 6.5         | 30          |
| Sort 100,000 rows, sorted rows visible (ms) | 74          | 30          | 52          |
| HTTP 10,000 rows visible (ms)               | 57          | 21          | 50          |
| Route switch, warm p50 (ms)                 | 39          | 0.3         | 25          |
| Route switch, cold max (ms)                 | 40          | 4.6         | 33          |

```mermaid
xychart-beta
  title "Idle CPU over 10 s (%, lower is better)"
  x-axis [Rune, CPUI, GPUI]
  y-axis "%" 0 --> 15
  bar [13.1, 0.0, 0.6]
```

## What stands out

- Rune is not idle when idle: 415 frames in 10 s and 13% of a core (KI-133). It was 0.3% in the
  initial report, which probably ran with the window covered (KI-074). This needs a fix before the
  full benchmark.
- Rune opens 5 child windows in 657 ms, against 100 ms in the initial report. Its notes say each
  child adds a per-frame heartbeat; the slowdown since phase 1 is not explained yet.
- Rune's search still takes about 74 ms from keystroke to visible rows, about two and a half frames
  more than GPUI.
- CPUI's warm route switch (0.3 ms) is shorter than one frame at 60 Hz, so it cannot include a
  presented frame. The definition in `docs/scenario-schema.md` asks for the first presented frame;
  CPUI's measurement point needs a check before these numbers are compared.
- CPUI is fastest to first frame and on most data scenarios, as in the initial report. Rune's
  SQLite query itself is the fastest (36 ms); its time to visible rows is the slowest.
- All three scroll at 60 Hz with no dropped frames.

## Corrections after this run

Measurement bugs inflated or deflated numbers above. The raw files stay as recorded; the full
benchmark replaces them.

- Rune (KI-133, fixed in `5e0d9d4`): a measurement hook from the editor scenarios woke the app after
  every presented frame in every scenario, so it never went idle. With the fix, in 3 runs: idle 0
  frames and under 0.4% CPU, search keystroke to visible 46–56 ms, warm route switch 23–33 ms,
  query done 21 ms. The 657 ms for 5 child windows is not a regression: phase 1 opened them in one
  batch, now they open one after another at about 90–106 ms each (KI-139).
- CPUI (KI-140, fixed in `0aa2581` and `e4b7794`): the "visible" mark was stamped before the frame
  was drawn and presented. Stamped at the next display refresh, in 3 runs: warm route switch
  9.8 ms, rows visible 26 ms, search 16.5 ms, sort 42 ms, HTTP rows visible 34 ms. These are still
  lower bounds: CPUI does not tell the app when a frame reaches the screen.
- Rune and CPUI (KI-166, found on 2026-12-30): Rune's `scroll` did not move the grid, and CPUI ran
  every scenario with an empty grid, so its `scroll` measured an empty page. Do not use these two
  `scroll` rows; GPUI's scrolled 10,000 rows as intended.
- CPUI (KI-176, fixed in `0498f48`): frames were counted per draw, not per display refresh, so its
  frame counts can be too high and its frame times too low.

The "What stands out" points about Rune's idle CPU, its search time, CPUI's 0.3 ms route switch, and
scrolling at 60 Hz are superseded by these corrections.

## Limits

- 3 runs per scenario is too few for p95 and p99 to mean much.
- Not run: GPU and energy (`powermetrics` needs `sudo`), cold start after `purge`, soak, the 28
  phase 2 scenarios, and build and test times.
- The window was in front for each run, but nothing checked that it stayed there.
