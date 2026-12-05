---
name: report
description: Write a report for the Desktop App Battle from the raw results and the project records - a status report, a quick benchmark report, or the final comparison in docs/REPORT.md - with every number linked to its raw file, Mermaid charts next to the tables, and the limits stated. Use when asked to write, update, or draft a report, a summary of a benchmark run, or the final comparison.
argument-hint: "[status | bench <results dir> | final]"
---

# Write a report

Reports turn raw files into a comparison a person can trust. The hint is `$ARGUMENTS`:
`status` (where the project stands), `bench <results dir>` (one benchmark run), or `final`
(`docs/REPORT.md`). Use the `clarity` skill for the prose if it is available.

Existing reports are the house style: read the newest one in `docs/reports/` before writing.

## 1. Gather

| Need                               | Source                                                          |
| ---------------------------------- | --------------------------------------------------------------- |
| Numbers                            | `make summary DIR=results/<date>` (medians and p95 per field)   |
| Machine and versions               | `results/<date>/machine.txt`, the pins in `README.md`           |
| Feature status                     | `docs/LEDGER.md` (count `done`, `partial`, `gap` per framework) |
| Problems and their effect          | `KNOWN_ISSUES.md`, section "Benchmark validity" first           |
| Sizes and packaging                | `dist/bundles.json`, `results/<date>/<key>-size.json`           |
| DX                                 | `docs/dx-scores.md`                                             |
| Screens                            | `docs/screenshots/<key>/`                                       |
| What changed since the last report | `git log --oneline <last report commit>..HEAD`                  |

Run `make parity` too: a hard parity difference means the apps did not do the same work, and the
report must say so next to the affected numbers.

## 2. What every report contains

1. Title with the date, and one paragraph: what this report covers and what it does not.
2. The frameworks with their exact pins, the machine (from `machine.txt`), and the run counts.
3. The results: a table per topic, each number linked to its raw file
   (`[198](../../results/2026-12-05-quick/rune-startup.csv)` or a "Raw files" line under the
   table), and a Mermaid `xychart-beta` bar chart next to a table where a comparison reads faster
   as a picture. Say "lower is better" or "higher is better" in the chart title.
4. What stands out: a few points, each backed by a number in the tables and, for a surprise, the
   explanation or the KI entry.
5. Limits: run counts, scenarios not run, steps that need `sudo` and were skipped, known
   measurement problems (KI numbers), anything that makes a number not comparable.
6. Next steps, if the report is not final.

A report never ranks frameworks on fewer than 20 measured runs per scenario; call such numbers
preliminary.

## 3. Per type

- `status`: `docs/reports/<date>-<topic>.md`. Feature counts from the ledger with a chart,
  sizes, what changed, open problems, next steps. No performance ranking.

- `bench <dir>`: `docs/reports/<date>-<name>.md`. The summary tables trimmed to the metrics in
  `docs/criteria.md` A and B that were run, in reading order: startup, idle, rendering, data,
  windows, then the rest.

- `final`: `docs/REPORT.md`, after the full benchmark. Everything above plus:
  - the time cost table per framework (clean release build, incremental build, test build, test
    run, total build + test, edit-to-screen with and without hot reload), from
    `<key>-build.json`, `<key>-test.json`, `<key>-iterate.json`;
  - the features matrix from the ledger, every `partial` and `gap` with its KI number;
  - quality and project health (`<key>-audit.json`, `<key>-health.json`);
  - the DX scores with one line of justification each;
  - the screenshots side by side per state, with a placeholder for a state an app cannot show;
  - a recommendation section that names the trade-offs, not only a winner.

  Then mark the earlier reports as superseded with one line at their top.

## 4. Rules

- Never edit raw files. A wrong number is rerun, and the report says why the run was repeated.
- Never round a number into a different conclusion; keep units and significant digits as in the
  summary.
- A corrected number stays visible: add a "Corrections" section rather than rewriting history
  (see `docs/reports/2026-12-05-quick-bench.md`).
- Link `README.md` and `docs/README.md` to a new report.
- `make fmt-md lint-md check-diagrams` pass before the commit; commit as
  `docs: <report name>`.
