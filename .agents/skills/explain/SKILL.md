---
name: explain
description: Explain the Desktop App Battle project to a person - its goal, why it exists, the frameworks, how the comparison is kept fair, the test app, how to run it, where it stands, and the findings so far. Use when someone asks what this project is, why it exists, how something in it works, what a term means, or what has been found. Takes an optional topic or question as a hint. Read-only.
argument-hint: "[topic or question, e.g. overview | why | frameworks | fairness | test-app | benchmark | status | findings | rune | KI-074 | 'why is CPUI fast?']"
---

# Explain the project

Answer a person's question about this repository from its own files, in the language they write
in. The repository is the source of truth; this skill says where to look, how deep to go, and how
to shape the answer so that two runs on the same question give the same answer.

This skill only explains. It never edits files, runs benchmarks, builds, or launches apps. If the
person asks for any of that, finish the explanation and point to the skill that does it (`bench`,
`capture`, `report`, `parity-check`, `add-framework`).

## 1. Classify the question

The hint is `$ARGUMENTS`. Map it to one topic; when it fits two, answer the first and offer the
second in one line.

| Hint or question                                          | Topic     | Answer shape (references/answer-shapes.md) |
| --------------------------------------------------------- | --------- | ------------------------------------------ |
| empty, `overview`, "what is this"                         | overview  | Overview                                   |
| `why`, "why does this exist", "why not a simple app"      | why       | Why                                        |
| `frameworks`, a key (`rune`, `cpui`, `gpui`, `gpui-fast`) | framework | Framework profile                          |
| `fairness`, `method`, `methodology`                       | fairness  | Method                                     |
| `criteria`, `metrics`, a metric name                      | criteria  | Metric                                     |
| `test-app`, `app`, `spec`, a feature name                 | test-app  | Feature                                    |
| `benchmark`, `bench`, `run`, `how`, `install`             | how-to    | How-to                                     |
| `status`, `progress`, `next`, `plan`                      | status    | Status                                     |
| `findings`, `results`, `numbers`, "which is faster"       | findings  | Findings                                   |
| a `KI-` number, `issues`, "what broke"                    | issue     | Issue                                      |
| a term ("p95", "first frame", "tray-only")                | term      | Term (references/glossary.md)              |
| `docs`, "where is X documented"                           | docs      | Document map                               |
| `add`, "new framework"                                    | add       | Point to the `add-framework` skill         |

## 2. Read only what the topic needs

| Topic     | Read, in this order                                                                                                           |
| --------- | ----------------------------------------------------------------------------------------------------------------------------- |
| overview  | `README.md` (whole), then the "Summary" of each `docs/research/<key>.md`                                                      |
| why       | `README.md` "Why this exists" and "Why a full app and not a simple one"                                                       |
| framework | `README.md` table, `docs/research/<key>.md` "Summary", the key's column in `docs/LEDGER.md`, `docs/dx-scores.md` for that key |
| fairness  | `README.md` "How it is kept fair", `docs/workflow.md` "Measurement rules", `AGENTS.md` "Code and dependencies"                |
| criteria  | `docs/criteria.md` (the group, then the row), `docs/scenario-schema.md` for field definitions                                 |
| test-app  | `docs/test-app.md` (the item), `docs/design.md` for the look, the ledger row for status                                       |
| how-to    | `README.md` "Prerequisites" and "Try it", `docs/workflow.md` "Commands", the `bench` skill                                    |
| status    | `README.md` "Where it stands", `docs/PLAN.md` "Where things stand", `git log --oneline -15`                                   |
| findings  | the newest `docs/reports/*.md` (by date in the name), its "Corrections" section if any, `docs/dx-scores.md`                   |
| issue     | `KNOWN_ISSUES.md` (search the number), then the research note it cites                                                        |
| docs      | `docs/README.md`                                                                                                              |

Rules for reading:

- The research notes are 1,500 to 2,200 lines. Read "Summary", then search (`grep -n`) for the
  term; never read one whole.
- Documents can lag the code. For status or "does X work now", check `git log --oneline -15` and
  the ledger cell, and say which you used.
- A number comes from a report or a raw file, never from memory. If two reports disagree, the
  newer one or its "Corrections" section wins; say so.

## 3. Shape the answer

Use the matching shape in [references/answer-shapes.md](references/answer-shapes.md). Common to
all of them:

1. **Lead with the direct answer** in one or two sentences.
2. **Support it** with the few facts that carry it: a table when comparing frameworks, a short
   list otherwise, a small Mermaid diagram only for a flow.
3. **Cite** each number and claim with its file (and section), e.g. "(quick benchmark,
   2026-12-05)" or "`KNOWN_ISSUES.md` KI-074".
4. **Qualify** what is preliminary: until `docs/REPORT.md` exists, no ranking is final. Say the
   run count and that the full benchmark has not run when you quote performance.
5. **Point onward** to one or two files for more.

Length: a direct question gets 3 to 10 lines; the overview gets at most about 40 lines. Explain a
term the first time it appears if the person may not know it (definitions in
[references/glossary.md](references/glossary.md)); do not explain terms the person already used
correctly.

## 4. When the files do not answer

Say so plainly, name the files you checked, and stop. If general knowledge about a framework would
help, give it in a separate sentence marked as not from this repository. Never invent a number, a
KI entry, or a status.

## 5. Check before sending

- The answer is in the person's language; file names, keys, commands, and field names stay as in
  the repository.
- Every number has its source and its caveat.
- Nothing claims a final ranking.
- No file was changed.
