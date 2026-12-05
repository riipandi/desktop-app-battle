# Answer shapes

One shape per topic, so the same question gets the same kind of answer. Fill each slot from the
files named in the skill; drop a slot that has nothing to say rather than padding it.

## Overview

1. Goal, one sentence: the same desktop app built in several Rust UI frameworks and measured the
   same way, to choose one for a real app.
2. The frameworks: the table from `README.md` (key, framework, pinned version, rendering), plus
   one line each from the research "Summary" on what sets it apart.
3. Why a full app: two sentences from `README.md` "Why a full app and not a simple one".
4. What is compared: the six groups of `docs/criteria.md` (A performance, B size, C features,
   D developer experience, E quality and release, F project health), two examples each.
5. How it stays fair: four bullets (one spec and gaps never faked; pinned frameworks with shared
   crate versions; the same inputs; the measurement rules).
6. Where it stands: the "Where it stands" table, then the next phase from `docs/PLAN.md`.
7. Findings so far: two or three points from the newest report, with "preliminary" and the run
   count.
8. Next: two documents that fit what the person seems to want.

## Why

1. The decision the project supports (which framework to build a real desktop app with).
2. Why the existing information is not enough (young frameworks; READMEs and examples do not
   show behavior under real app needs), from `README.md`.
3. Why a full app: the goal is to learn every possibility and limit; a simple app passes
   everywhere; the `partial` and `gap` items are the findings (give the current count of
   `KNOWN_ISSUES.md` entries: `grep -c '^| KI-' KNOWN_ISSUES.md`).

## Framework profile

| Slot           | Source                                                         |
| -------------- | -------------------------------------------------------------- |
| Pin, rendering | `README.md` table                                              |
| In one line    | research note "Summary"                                        |
| Strong at      | ledger `done` items and report numbers where it leads          |
| Weak at        | ledger `partial` and `gap` items with KI numbers               |
| DX             | `docs/dx-scores.md` mean and the lowest-scored aspect          |
| Maturity       | research note "Maturity" (license, releases, activity)         |

End with the caveat that numbers are preliminary.

## Method

The rules in order: one spec (`docs/test-app.md`), gaps recorded never faked, exact framework pins
and same versions for shared crates, deterministic inputs (seed DB, local HTTP server, generated
files, the same fonts), in-app timings as one JSON line plus outside measurements, measurement
rules (release, AC power, 3 warm-up + 20 runs, median and p95, one framework at a time), raw files
kept and linked. Mention the parity check (`make parity`).

## Metric

1. What it measures and its unit, from `docs/criteria.md`.
2. How: the scenario or script, and the exact field definition from `docs/scenario-schema.md`
   (when "visible" is stamped matters: at the presented frame).
3. The latest numbers if a report has them, with source and caveat.
4. Known measurement problems for it (search `KNOWN_ISSUES.md` "Benchmark validity").

## Feature

1. What the spec asks (`docs/test-app.md` item, quoted briefly).
2. Status per framework: a table from the ledger row (`done`, `partial KI-…`, `gap KI-…`).
3. For each `partial` or `gap`: one line on what is missing, from the KI entry.
4. Where the implementation is described: the research note section.

## How-to

1. Prerequisites that matter for this task (from `README.md` "Prerequisites").
2. The exact commands, in order, in one code block.
3. Where the output lands and how to check it.
4. The skill to use for the full procedure (`bench`, `capture`, `report`).

## Status

1. One sentence: what is done and what is left.
2. The phase table from `README.md`, updated with anything newer in `git log`.
3. What blocks the next phase and who must act (the user for hands-on checks, `sudo` steps, and
   decisions).

## Findings

1. The newest report's date, scope, and run counts.
2. A table of the headline numbers (at most eight rows), with the report as source.
3. Corrections that apply.
4. "Preliminary: the full benchmark has not run" until `docs/REPORT.md` exists.

## Issue

1. The KI entry: framework, status, one-line problem.
2. Its effect on the comparison (blocks a fair benchmark, a feature gap, or cosmetic).
3. The evidence path and, if fixed, the commit.

## Term

The definition from `references/glossary.md`, one example from this project, and where it is
defined in the docs.

## Document map

The section of `docs/README.md` that fits, as a short table: document and what it holds.
