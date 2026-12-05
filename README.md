# Desktop App Battle

The same desktop app, built three times in three Rust UI frameworks, measured the same way, to
decide which framework to build a real app with.

| Key    | Framework                                                           | Version used       | Rendering          |
| ------ | ------------------------------------------------------------------- | ------------------ | ------------------ |
| `rune` | [Rune](https://github.com/anomalyco/rune)                           | git `7b09698`      | GPU (wgpu / Metal) |
| `cpui` | [CPUI](https://github.com/DEEIX-AI/cpui)                            | git `f4a1586`      | CPU (softbuffer)   |
| `gpui` | [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) | crates.io `=0.2.2` | GPU (Metal)        |

## Where it stands

All three apps implement the full test app (phase 1 and phase 2) and package into a signed `.app`
and `.dmg` with a working auto-update. What is left: hands-on checks at the machine, the full
benchmark, and the final report.

| Stage                                 | State                                                                                |
| ------------------------------------- | ------------------------------------------------------------------------------------ |
| Research per framework                | Done ([research notes](docs/research/))                                              |
| Test app, phase 1 and phase 2         | Done ([ledger](docs/LEDGER.md))                                                      |
| Packaging and update                  | Done ([phase 3 report](docs/reports/2026-12-05-phase3.md))                           |
| Hands-on verification and screenshots | In progress ([VERIFY.md](docs/VERIFY.md), [screenshots](docs/screenshots/README.md)) |
| Full benchmark                        | Not started ([plan](docs/PLAN.md), phase 5)                                          |
| Final report (`docs/REPORT.md`)       | Not started                                                                          |

Results so far, none of them final:

- [Initial report](docs/reports/2026-12-04-initial.md): first numbers after phase 1.
- [Phase 3 report](docs/reports/2026-12-05-phase3.md): feature counts, sizes, packaging, update.
- [Quick benchmark](docs/reports/2026-12-05-quick-bench.md): a short run, with corrections.
- [DX scores](docs/dx-scores.md): developer experience, scored from the friction logs.

## What is compared

- **Performance**: cold start, memory, idle CPU, GPU and energy use, frame times while scrolling
  and resizing, input latency, layout cost, SQLite, HTTP, CSV and Markdown loading, route
  switching, web view load, and a soak test for leaks.
- **Size and time**: binary and `.dmg` size, dependency count, build and test times, and the
  edit-to-screen loop with and without hot reload.
- **Features**: windows, tray, menus, shortcuts, custom titlebar, fonts, text editing, layout,
  themes, routing, web view, charts, terminal, accessibility, IME, drag and drop, dialogs,
  packaging, auto-update, app data and logs, and testing support.
- **Developer experience**: API, docs, errors, debugging, and how often an AI agent guessed the
  API wrong, scored 1 to 5 from a friction log kept while building.
- **Quality and project health**: `cargo audit` and `deny`, unsafe code, notarization, bus
  factor, release cadence, issue response time.

Each item and how it is measured: [docs/criteria.md](docs/criteria.md). The app it runs on:
[docs/test-app.md](docs/test-app.md).

## How it is kept fair

- One spec, three apps. A feature a framework lacks is recorded as a gap, never faked.
- Each app is its own crate with the same release profile. The framework is pinned exactly, and
  every supporting crate (SQLite, HTTP, CSV, Markdown, terminal) resolves to the same version in
  every app.
- The same inputs for all: one SQLite seed database, a local HTTP fixture server, generated files,
  and the same embedded fonts ([Allo], [Obel Mono]).
- Apps report their own timings (first frame, frame times, latency) as one JSON line; scripts add
  outside measurements (`hyperfine`, RSS, `powermetrics`, `footprint`).
- macOS arm64, release builds, on AC power, 3 warm-up and at least 20 measured runs, median and
  p95. Raw results stay in `results/<date>/` and every reported number links to them.

```mermaid
flowchart LR
  spec["Spec<br/>docs/test-app.md, docs/design.md,<br/>docs/scenario-schema.md"] --> apps
  fixtures["Same inputs<br/>SQLite seed, HTTP fixtures,<br/>files, fonts, icons"] --> apps
  subgraph apps["Same test app in three frameworks"]
    rune["apps/rune-bench"]
    cpui["apps/cpui-bench"]
    gpui["apps/gpui-bench"]
  end
  apps -->|"one JSON line per scenario"| scripts["scripts/bench-*.sh<br/>hyperfine, time -l, powermetrics"]
  scripts --> results["results/&lt;date&gt;/"]
  apps -->|"gaps, friction log"| notes["docs/research/<br/>KNOWN_ISSUES.md"]
  results --> report["Report"]
  notes --> report
```

## Try it

Needs macOS on Apple silicon (macOS 26 or later for packaging), Rust, and Xcode.

```sh
make prepare                     # install hyperfine, rumdl, cargo-packager, audit tools
make seed fixtures               # SQLite seed DB and HTTP fixtures
make serve                       # local fixture server (separate terminal)
make run APP=gpui                # open one app with the seed data
make bench APP=gpui              # every benchmark for one app, into results/<date>/
make bundles                     # .app and .dmg for every app, into dist/
make help                        # everything else
```

To try an installed app: `make bundles`, copy the `.app` from `dist/` where you like, run
`make install-data` to give it the seed data, and open it. It logs to
`~/Library/Logs/dev.battle.<key>/`.

More commands and the measurement rules: [docs/workflow.md](docs/workflow.md).

## Where to read next

- [docs/README.md](docs/README.md): every document, by the question it answers.
- [AGENTS.md](AGENTS.md): rules for contributors and AI agents.
- If you use Claude Code or another agent, the `explain` skill answers questions about the project
  (`/explain`, or `/explain benchmark` for one topic).

[Allo]: https://allo.joshpuckett.me/
[Obel Mono]: https://typographic.systems/obel-mono
