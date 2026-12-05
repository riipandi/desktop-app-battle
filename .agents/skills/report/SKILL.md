---
name: report
description: Write a report for the Desktop App Battle from the raw results and the project records - a status report, a benchmark report for one results folder, or the final comparison in docs/REPORT.md - with every number linked to its raw file, Mermaid charts next to their tables, the limits stated, and the README overview updated. Use when asked to write, update, or draft a report, summarize a benchmark run, or produce the final comparison.
argument-hint: "[status | bench <results dir> | final]"
---

# Write a report

Reports turn raw files into a comparison a person can trust and check. The hint is `$ARGUMENTS`:
`status`, `bench <results dir>`, or `final`. With no hint, ask which.

## References

| File                                                   | Use it for                                                   |
| ------------------------------------------------------ | ------------------------------------------------------------ |
| [references/template.md](references/template.md)       | The section skeleton for each report type                    |
| [references/style.md](references/style.md)             | Numbers, units, links, charts, wording of caveats            |

Use the `clarity` skill for the prose if it is available. Read the newest report in
`docs/reports/` first; it is the house style.

## 1. Gather (read-only)

| Need                         | Source                                                                     |
| ---------------------------- | -------------------------------------------------------------------------- |
| Numbers                      | `make summary DIR=results/<date>` (median and p95 per field and app)       |
| Machine, toolchain, power    | `results/<date>/machine.txt`                                               |
| Pins                         | `README.md` framework table                                                |
| Feature status               | `docs/LEDGER.md` (count `done`, `partial`, `gap` per key)                  |
| Problems that affect numbers | `KNOWN_ISSUES.md` "Benchmark validity", plus any KI the numbers touch      |
| Sizes, packaging             | `dist/bundles.json`, `results/<date>/<key>-size.json`                      |
| Time costs                   | `results/<date>/<key>-build.json`, `<key>-test.json`, `<key>-iterate.json` |
| Quality and health           | `results/<date>/<key>-audit.json`, `<key>-health.json`                     |
| DX                           | `docs/dx-scores.md`                                                        |
| Screens                      | `docs/screenshots/<key>/<light|dark>/`                                     |
| What changed                 | `git log --oneline <commit of the previous report>..HEAD`                  |

Also run `make parity`. A hard difference means the apps did not do the same work: name it next
to every affected number.

## 2. Decide what the numbers can say

- Fewer than 20 measured runs per scenario: preliminary, no ranking.
- A metric with a known measurement problem (a KI in "Benchmark validity"): show it with the
  footnote, or leave it out and say why.
- Values that are lower bounds (CPUI presentation, KI-140) are marked as such.
- Differences smaller than the run-to-run spread are reported as ties.

## 3. Write

Follow [references/template.md](references/template.md) for the type, and
[references/style.md](references/style.md) for every number, link, and chart. Files:

| Type     | File                                   | Ranks frameworks                                    |
| -------- | -------------------------------------- | --------------------------------------------------- |
| `status` | `docs/reports/<YYYY-MM-DD>-<topic>.md` | no                                                  |
| `bench`  | `docs/reports/<YYYY-MM-DD>-<name>.md`  | no (unless 20+ runs and every validity KI resolved) |
| `final`  | `docs/REPORT.md`                       | yes, with trade-offs                                |

## 4. Update the overviews

- `README.md` "Results so far": the measures table, the "In short" bullets, and the "Which one
  for what" table, from the new report. Keep the preliminary wording until `final`.
- `docs/README.md` "Findings": a row for the new report.
- `final` only: one line at the top of each earlier report,
  `Superseded by [REPORT.md](../REPORT.md).`

## 5. Check and commit

- Every number in the report appears in the summary output or a raw file, and links to it.
- Every chart has its table next to it and says which direction is better.
- `make fmt-md lint-md check-diagrams` pass.
- Commit as `docs: <report name>`; the README overview may go in the same commit.
- Never edit raw files. A number found wrong is rerun, and the report gets a "Corrections"
  section rather than a silent change.

## Reporting back

The report path, its scope and run counts, the three or four findings that matter most, what
was left out and why, and the README sections updated.
