# Documentation

Every document in the repository, grouped by the question it answers. If you are new, read the
[README](../README.md) first, then [criteria.md](criteria.md) and [test-app.md](test-app.md).

## What is compared, and on what app

| Document                                 | What it holds                                                          |
| ---------------------------------------- | ---------------------------------------------------------------------- |
| [criteria.md](criteria.md)               | The evaluation criteria (A to F) and how each one is measured          |
| [test-app.md](test-app.md)               | The test app spec: phase 1, phase 2, packaging, screenshots            |
| [design.md](design.md)                   | How the app looks: layout, labels, colors, motion, states              |
| [scenario-schema.md](scenario-schema.md) | The JSON line each `--scenario=<name>` run prints, field by field      |

## How the work is done

| Document                                   | What it holds                                                         |
| ------------------------------------------ | --------------------------------------------------------------------- |
| [workflow.md](workflow.md)                 | Stages, measurement rules, `make` commands, layout, tools             |
| [../AGENTS.md](../AGENTS.md)               | Rules for agents and contributors: safety, git, code, records         |
| [VERIFY.md](VERIFY.md)                     | Checks that need a person at the machine (clicks, gestures, settings) |
| [../shared/README.md](../shared/README.md) | Source files copied unchanged into every app                          |

## Where things stand

| Document                                 | What it holds                                                          |
| ---------------------------------------- | ---------------------------------------------------------------------- |
| [PLAN.md](PLAN.md)                       | Remaining work in phases, with entry and exit conditions               |
| [LEDGER.md](LEDGER.md)                   | Status of every item per framework, decisions, work log                |
| [../KNOWN_ISSUES.md](../KNOWN_ISSUES.md) | Problems found, per framework, with status and evidence                |

## Findings

| Document                                                                         | What it holds                                                                              |
| -------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| [reports/2026-12-04-initial.md](reports/2026-12-04-initial.md)                   | First numbers, after phase 1 of the test app                                               |
| [reports/2026-12-05-phase3.md](reports/2026-12-05-phase3.md)                     | Feature status, sizes, packaging and update after phase 3                                  |
| [reports/2026-12-05-quick-bench.md](reports/2026-12-05-quick-bench.md)           | A short benchmark run, with later corrections                                              |
| [reports/2026-12-07-gpui-fast-parity.md](reports/2026-12-07-gpui-fast-parity.md) | Full parity check of GPUI Fast against the other three apps, with fixes                    |
| [dx-scores.md](dx-scores.md)                                                     | Developer experience scores with their justification                                       |
| [gotchas.md](gotchas.md)                                                         | What each framework gives you built in, through a crate, with your own code, or not at all |
| [screenshots/README.md](screenshots/README.md)                                   | Every app state side by side, light and dark                                               |
| `REPORT.md` (not written yet)                                                    | The final comparison, after the full benchmark                                             |

## Per framework

| Document                                                   | What it holds                                                                                                    |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| [research/rune.md](research/rune.md)                       | Rune: features with evidence, implementation notes, DX log                                                       |
| [research/cpui.md](research/cpui.md)                       | CPUI: the same                                                                                                   |
| [research/gpui.md](research/gpui.md)                       | GPUI: the same                                                                                                   |
| [research/gpui-fast.md](research/gpui-fast.md)             | GPUI Fast: the same, plus the port from GPUI 0.2.2 and its API changes                                           |
| [research/terminal-engine.md](research/terminal-engine.md) | Why the embedded terminal uses `rio-vt`, and how it is shared                                                    |
| [research/custom-tray.md](research/custom-tray.md)         | Custom tray popups (menu with custom rows, popover panel): what each framework would need; documented, not built |

The research notes are long working logs. Each starts with a "Summary" section; search them for
the KI number or feature name you need.
