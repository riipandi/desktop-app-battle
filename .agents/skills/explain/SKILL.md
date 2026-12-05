---
name: explain
description: Explain the Desktop App Battle project to a person - its goal, the frameworks, how the comparison is kept fair, the test app, how to run it, where it stands, and the findings so far. Use when someone asks what this project is, why it exists, how something in it works, or what has been found. Takes an optional topic or question as a hint.
argument-hint: "[topic or question, e.g. overview | frameworks | fairness | test-app | benchmark | status | findings | rune | 'why is CPUI fast?']"
---

# Explain the project

Answer a person's question about this repository from its own documents, in the language they
write in. The documents are the source of truth; this skill tells you where to look and how to
answer.

## 1. Read the hint

The hint is `$ARGUMENTS`. It may be empty, a topic word, a framework key, or a free question.

| Hint                                   | Answer with                                                         |
| -------------------------------------- | ------------------------------------------------------------------- |
| empty, `overview`, `what`, `why`       | The overview below (section 3)                                      |
| `frameworks`, `rune`, `cpui`, `gpui`   | The framework table, then that framework's research summary         |
| `fairness`, `method`, `methodology`    | How the comparison is kept fair                                     |
| `criteria`, `metrics`                  | The criteria groups A to F and how a metric is measured             |
| `test-app`, `app`, `spec`              | What the test app does, phase 1 and phase 2                         |
| `benchmark`, `bench`, `run`, `how`     | How to run it (point to the `bench` skill for a real run)           |
| `status`, `progress`, `next`           | Where it stands and what is left                                    |
| `findings`, `results`, `numbers`       | The latest reports, with their caveats                              |
| `issues`, a `KI-` number               | The entry in `KNOWN_ISSUES.md`                                      |
| `add`, `new framework`                 | How a framework is added (point to the `add-framework` skill)       |
| `docs`, `where`                        | The document map in `docs/README.md`                                |
| anything else                          | Search the documents for it (section 2) and answer the question     |

## 2. Where the answers are

Read only what the question needs. Start from the top of this list.

| Question                       | Source                                                              |
| ------------------------------ | ------------------------------------------------------------------- |
| What and why, status           | `README.md`                                                         |
| Which document holds what      | `docs/README.md`                                                    |
| What is measured, and how      | `docs/criteria.md`                                                  |
| What the app does              | `docs/test-app.md`, `docs/design.md`                                |
| Scenario fields and units      | `docs/scenario-schema.md`                                           |
| How it is run, rules, commands | `docs/workflow.md`, `Makefile` (`make help`)                        |
| Status per item, decisions     | `docs/LEDGER.md`, `docs/PLAN.md`                                    |
| Problems found                 | `KNOWN_ISSUES.md`                                                   |
| Numbers                        | `docs/reports/*.md` (newest first), `results/<date>/` raw files     |
| One framework in depth         | `docs/research/<key>.md` ("Summary" first, then search)             |
| Developer experience           | `docs/dx-scores.md`                                                 |
| What the apps look like        | `docs/screenshots/README.md`                                        |

The research notes are over 1,500 lines each: read the "Summary" section and search for the
term you need instead of reading them whole. For a question about current state, check
`git log --oneline -15` too, because the documents may lag the last commits.

## 3. The overview

When the hint is empty or asks for the big picture, cover these, in this order, briefly:

1. **The goal**: one sentence from `README.md`. The project exists to pick a Rust desktop UI
   framework for a real app, by building the same app in each and measuring them the same way.
2. **The frameworks**: the table from `README.md` (key, version, rendering), and one line each
   from the research summaries on what sets it apart.
3. **What is compared**: the six groups in `docs/criteria.md` (performance, size, features,
   developer experience, quality, project health), with two or three examples each.
4. **How it is kept fair**: one spec, gaps recorded not faked, pinned frameworks with shared
   crate versions, the same inputs, the measurement rules.
5. **The test app**: what a person sees (main window with data grid, child windows, tray, menus,
   editor, charts, terminal, web view) and that every state has a scenario that prints JSON.
6. **Where it stands**: the status table in `README.md`, the next phase in `docs/PLAN.md`.
7. **Findings so far**: the headline points from the newest report, with its caveat (not the full
   benchmark yet).
8. **Where to go next**: two or three documents that match what the person seems to want.

## 4. How to answer

- Lead with the direct answer. Add background only as far as the question needs.
- Every number comes from a file in the repository. Name the file (and the date of the report),
  and say when a number is preliminary or was corrected later (the quick benchmark has a
  "Corrections" section).
- Never present a preliminary result as the final ranking. Until `docs/REPORT.md` exists, say
  that the full benchmark has not run.
- Explain a term the first time it appears if the person may not know it (first frame, p95, RSS,
  tray-only mode, scenario).
- Use a table or a small Mermaid diagram when a comparison or a flow reads faster that way.
- Point to the file and section for anything the person may want to read in full.
- If the documents do not answer the question, say so and say where you looked. Do not fill the
  gap from general knowledge about the frameworks without marking it as such.
- This skill only explains. Do not change files, run benchmarks, or start builds unless the person
  asks for that separately.
