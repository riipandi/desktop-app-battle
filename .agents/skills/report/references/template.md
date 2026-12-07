# Report templates

Section skeletons. Keep the order; drop a section only when it would be empty, and say so in the
scope paragraph.

## status

```markdown
# Status report: <topic>, <YYYY-MM-DD>

<One paragraph: what this covers, what changed since the previous report (link it), and that it
has no performance ranking.>

Frameworks: Rune (git `<rev>`), CPUI (git `<rev>`), GPUI (crates.io `<version>`), GPUI Fast
(crates.io `<version>`).

## Summary

<Four to six bullets: the state of the work and the findings that matter.>

## Feature status

<xychart of `done` per framework, then the done / partial / gap table from the ledger.>

## <Topic sections: packaging, sizes, update, screenshots…>

<A table per topic, raw source under each table.>

## Findings worth knowing

<KI entries found or fixed since the last report, one line each with the number.>

## Not verified yet

<What still needs a person or a missing step.>

## Next steps

<Numbered, in the order they will be done.>
```

## bench

```markdown
# <Quick|Full> benchmark, <YYYY-MM-DD>

<One paragraph: run counts (warm-up and measured), scenarios run out of the total, duration,
and "use to spot problems, not to rank" when preliminary.>

Frameworks: <pins>. Machine: <chip, RAM, macOS, rustc, power> ([`machine.txt`](<path>)). Raw
files: [`results/<dir>/`](<path>). <Schema check result.>

## Results

<For each group (startup and idle, rendering, data, windows, files, terminal, web view):
a chart where it helps, then a table of median (p95) per framework, raw files under it.>

## What stands out

<Each point: the numbers, then the explanation or the KI entry.>

## Corrections

<Only if a number was found wrong after the run: what, why, the corrected value, the fix commit.>

## Limits

<Run counts, scenarios not run, sudo steps not run, validity KIs, anything not comparable.>
```

## final (`docs/REPORT.md`)

```markdown
# Desktop App Battle: final report

<Scope: date, pins, machine, run counts, what was measured and what could not be.>

## Verdict

<Three to five sentences: which framework fits which kind of app, and the main trade-off of each.
No single winner unless the data supports it on every axis.>

## Performance
<Tables and charts by group, linked to raw files.>

## Size and time cost
<Binary, .app, .dmg, crates; the time cost table: clean release build, incremental build,
test build, test run, total build + test, edit-to-screen with and without hot reload.>

## Features
<The ledger matrix; every partial and gap with its KI number.>

## Developer experience
<The DX table with one line of justification per framework.>

## Quality, security, and release
<Audit, deny, unsafe, notarization, universal binary, license.>

## Project health
<Bus factor, backing, release cadence, issue response, roadmap.>

## Screenshots
<Side by side per state, light and dark, placeholders with reasons.>

## Recommendation
<Per framework: fits, think twice when, what would change the verdict (a release, a fixed KI).>

## Method and limits
<The measurement rules, validity KIs, what was not measured.>
```
