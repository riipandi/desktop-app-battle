# Report style

Rules that make every report read and check the same way.

## Numbers

| Rule                                                                                         | Example                        |
| -------------------------------------------------------------------------------------------- | ------------------------------ |
| Median is the headline; p95 in brackets when there are 5 or more runs                        | `52 (61)`                      |
| Milliseconds: integers from 100 up, one decimal below                                        | `657`, `16.6`, `0.3`           |
| Sizes in MB = 10^6 bytes, one decimal                                                        | `18.8 MB`                      |
| Percent with one decimal below 10                                                            | `0.6%`, `13%`                  |
| A range when runs disagree and the run count is small                                        | `46–56 ms (3 runs)`            |
| Thousands with a comma                                                                       | `100,000 rows`                 |
| A lower bound says so                                                                        | `9.8 ms (lower bound, KI-140)` |
| Bold marks the best value in a row only when the difference is clear and the runs are enough |                                |

Never round across a boundary that changes the reading (do not turn 16.9 ms into "under 17 ms" if
the point is a 16.7 ms frame).

## Links

- Each table has a "Raw files:" line under it, or each number links to its file.
- Paths are relative from the report: `../../results/<dir>/<key>-<scenario>.jsonl`.
- A KI is written `KI-074` and, the first time, linked:
  `[KI-074](../../KNOWN_ISSUES.md)`.
- A commit is written as its short hash in backticks: `5e0d9d4`.

## Charts

Mermaid `xychart-beta` bar charts, one metric each, next to (before) the table they summarise:

```mermaid
xychart-beta
  title "First frame from process start (ms, lower is better)"
  x-axis [Rune, CPUI, GPUI]
  y-axis "ms" 0 --> 250
  bar [198, 113, 219]
```

- The title names the metric, the unit, and the better direction.
- The y-axis starts at 0 and ends just above the largest value.
- Frameworks always in the order Rune, CPUI, GPUI, GPUI Fast (then any key added later).
- `make check-diagrams` must pass.

## Wording

- Say what was measured, then what it means: "CPUI shows rows 11 ms after the query (lower bound,
  KI-140); GPUI 26 ms."
- Preliminary results say "preliminary" and the run count in the first paragraph and in any
  README summary.
- Name a cause only with evidence (a KI, a profile, a source line); otherwise "not explained yet".
- No marketing words ("blazing", "lightweight"). No "winner" outside the final report's verdict.
- Corrections are visible: a "Corrections" section with the old value, the new value, the cause,
  and the fix commit.
