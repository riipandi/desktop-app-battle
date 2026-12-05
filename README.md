# Desktop App Battle

The same desktop app, built three times in three Rust UI frameworks, measured the same way, to
decide which framework to build a real app with.

| Key    | Framework                                                           | Version used       | Rendering          |
| ------ | ------------------------------------------------------------------- | ------------------ | ------------------ |
| `rune` | [Rune](https://github.com/anomalyco/rune)                           | git `7b09698`      | GPU (wgpu / Metal) |
| `cpui` | [CPUI](https://github.com/DEEIX-AI/cpui)                            | git `f4a1586`      | CPU (softbuffer)   |
| `gpui` | [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) | crates.io `=0.2.2` | GPU (Metal)        |

## Why this exists

Choosing a desktop UI framework for a real product is a bet that is hard to undo, and the Rust
options are young: Rune is pre-release and git-only, CPUI's repository was created in late
November 2026, and GPUI's last crates.io release is from October 2025 while newer work lives only
in the Zed repository. A README or an example cannot show how a framework holds up once an app
needs a tray, native menus, packaging, or 100,000 rows. So this project does the work instead:
the same app, built to the same spec in each framework, measured with the same scripts, with
every gap written down with evidence. The result supports one decision: which framework to build
a real desktop app with, and what that choice will cost.

## Why a full app and not a simple one

A counter or a to-do list would pass in every framework and tell us nothing. The goal is to find
out everything that is and is not possible when building a desktop app, so the test app covers
what real apps need and where frameworks tend to fall short: several windows, a tray that works
without a Dock icon, the native menu bar, global shortcuts, a 100,000-row data grid, a code
editor, IME input, a web view, an embedded terminal, charts, packaging into a `.dmg`, a signed
auto-update, app data and logs, and accessibility. Each item ends up as done, partial (works with
a recorded gap), or impossible at the pinned version, and the partial and impossible ones are the
findings that matter: so far [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) records 135 of them, most of
which a simple app would never have hit.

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

## Prerequisites

| Need                                   | Why                                                                                                                    |
| -------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| A Mac with Apple silicon               | The measurements and packaging target macOS arm64                                                                      |
| macOS 26 or later                      | Packaging uses `diskutil image`; the apps themselves run on macOS 12 or 13 and later                                   |
| Xcode (full, not only the CLI tools)   | GPUI compiles Metal shaders with the Metal toolchain                                                                   |
| Homebrew                               | `make prepare` installs the command-line tools with it                                                                 |
| Rust via `rustup`                      | `rust-toolchain.toml` selects the stable toolchain                                                                     |
| `make prepare`                         | Installs `hyperfine`, `jq`, `gh`, `rumdl`, `shellcheck`, `cargo-packager`, `cargo-audit`, `cargo-deny`, `cargo-geiger` |
| `sqlite3`, `python3`                   | Seed database and fixture server (both ship with macOS)                                                                |
| `bun` (optional)                       | `make check-diagrams` parses the Mermaid diagrams                                                                      |
| `gh auth login` (optional)             | `make health` reads project data from GitHub                                                                           |
| Screen Recording and Automation access | Screenshots, and the Finder step that lays out the DMG window                                                          |
| Internet (once)                        | Crate downloads, and the web view test page                                                                            |
| AC power, `sudo` (full benchmark only) | Stable numbers; `powermetrics` and `purge` are run by you, never by a script                                           |

Screenshots and screencasts work with whatever capture tool you have: `make capture-tools` lists
what is installed and recommends one.

## Try it

```sh
make prepare                     # install the command-line tools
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

## License

No license has been chosen yet, so for now all rights are reserved by the author. Recommended:

| Part                                  | License                  | Why                                                                                                                                                                                                |
| ------------------------------------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Code (`apps/`, `scripts/`, `shared/`) | MIT OR Apache-2.0 (dual) | The Rust ecosystem default, and compatible with all three frameworks (Rune: MIT; CPUI and GPUI: Apache-2.0), so anyone can reuse the bench apps as starting points; Apache-2.0 adds a patent grant |
| Docs, reports, results, screenshots   | CC BY 4.0                | The comparison can be quoted and republished as long as it is credited                                                                                                                             |
| Fonts (`assets/fonts/`)               | SIL OFL 1.1, unchanged   | Allo and Obel Mono are already under it; see `OFL.txt` in each folder                                                                                                                              |

Each framework keeps its own license; `vendor/` is not part of this repository.

[Allo]: https://allo.joshpuckett.me/
[Obel Mono]: https://typographic.systems/obel-mono
