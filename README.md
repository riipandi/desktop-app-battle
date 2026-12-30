# Desktop App Battle

The same desktop app, built in several Rust UI frameworks (and one variant of GPUI), measured the
same way, to decide which framework to build a real app with.

| Key         | Framework                                                           | Version used        | Rendering                  |
| ----------- | ------------------------------------------------------------------- | ------------------- | -------------------------- |
| `rune`      | [Rune](https://github.com/anomalyco/rune)                           | git `7db41ec`       | GPU (wgpu / Metal)         |
| `cpui`      | [CPUI](https://github.com/DEEIX-AI/cpui)                            | crates.io `=0.4.3`  | CPU (softbuffer)           |
| `gpui`      | [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) | crates.io `=0.3.0`  | GPU (Metal)                |
| `gpui-fast` | [GPUI Fast](https://github.com/longbridge/gpui-fast)                | crates.io `=0.1.25` | GPU (Metal), retained mode |

## Why this exists

Choosing a desktop UI framework for a real product is a bet that is hard to undo, and the Rust
options are young: Rune is pre-release and git-only, CPUI's repository was created in late
November 2026, and GPUI went more than a year between crates.io releases (0.2.2 to 0.3.0). A
README or an example cannot show how a framework holds up once an app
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
findings that matter: so far [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) records 142 of them, most of
which a simple app would never have hit.

## Where it stands

The Rune, CPUI, and GPUI apps implement the full test app (phase 1 and phase 2) and package into a
signed `.app` and `.dmg` with a working auto-update. The GPUI Fast app, added on 2026-12-07, is a
port of the GPUI app: it builds, passes its tests, runs every scenario once, and is packaged with a
working auto-update, but is not checked by hand or measured yet. What is left: hands-on checks at
the machine, the full benchmark, and the final report.

| Stage                                 | State                                                                                |
| ------------------------------------- | ------------------------------------------------------------------------------------ |
| Research per framework                | Done ([research notes](docs/research/))                                              |
| Test app, phase 1 and phase 2         | Done ([ledger](docs/LEDGER.md))                                                      |
| Packaging and update                  | Done ([phase 3 report](docs/reports/2026-12-05-phase3.md))                           |
| Hands-on verification and screenshots | In progress ([VERIFY.md](docs/VERIFY.md), [screenshots](docs/screenshots/README.md)) |
| Full benchmark                        | Not started ([plan](docs/PLAN.md), phase 5)                                          |
| Final report (`docs/REPORT.md`)       | Not started                                                                          |

## Results so far

Preliminary. The full benchmark (20 runs per scenario, GPU and energy, cold start) has not run;
these numbers come from a 3-run [quick benchmark](docs/reports/2026-12-05-quick-bench.md) on an
Apple M2 Pro, with the corrections that report lists applied, and from the
[phase 3 report](docs/reports/2026-12-05-phase3.md). They were measured on the pins of that date
(Rune `7b09698`, CPUI `f4a1586`, GPUI 0.2.2), not on the ones in the table at the top; the apps
moved to those on 2026-12-30 and have not been measured since. Use them to see the shape of the
differences, not to rank.

```mermaid
xychart-beta
  title "First frame from process start (ms, lower is better)"
  x-axis [Rune, CPUI, GPUI]
  y-axis "ms" 0 --> 250
  bar [198, 113, 219]
```

| Measure                                     | Rune        | CPUI        | GPUI        |
| ------------------------------------------- | ----------- | ----------- | ----------- |
| First frame from process start (ms)         | 198         | **113**     | 219         |
| Idle CPU over 10 s (%)                      | < 0.4 ¹     | **0.0**     | 0.6         |
| Idle memory, RSS (MB)                       | 121         | 119         | **113**     |
| Scroll 10,000 rows: frame p95 / p99 (ms)    | 16.6 / 33.3 | 17.2 / 19.7 | 18.5 / 18.7 |
| Search: keystroke to visible rows (ms)      | 46–56 ¹     | 16.5 ²      | 30          |
| Sort 100,000 rows: sorted rows visible (ms) | 74          | 42 ²        | 52          |
| Route switch, warm (ms)                     | 23–33 ¹     | 9.8 ²       | 25          |
| Open 5 child windows (ms)                   | 657 ³       | **173**     | 384         |
| `.dmg` size (MB)                            | 18.8        | **7.9**     | 9.8         |
| Update download, install, relaunch (s)      | 1.8         | **1.2**     | 1.4         |
| Test app items `done` of 38                 | 14          | **18**      | 17          |
| Items the framework cannot do (`gap`)       | 1           | **0**       | 2           |
| Developer experience, mean of 13 (1–5)      | **3.23**    | 3.15        | 2.77        |

¹ After the KI-133 fix, 3 runs. ² After the KI-140 fix; still lower bounds, because CPUI cannot
report when a frame reaches the screen. ³ Rune opens child windows one after another (KI-139).

**In short:**

- **CPUI** is the fastest to start and on most data paths, and ships the smallest app. Its CPU
  renderer is the cost: the live chart runs at about 18 frames per second on a full core (KI-102).
- **GPUI** scrolls the grid at 60 Hz (p99 18.7 ms; the scroll runs of Rune and CPUI were invalid,
  KI-166) and has the most stable API and async model, but it has no tray and no bundler, and pulled
  the most crates (626 at 0.2.2). 0.3.0 added an accessibility tree; the app labels its main window
  only (KI-053).
- **Rune** has the most built in (tray, menus, app folders, panels) and ties CPUI on developer
  experience, but it is pre-release, has the largest app (37.5 MB), and is the slowest
  from data to visible rows.

### Which one for what (provisional)

| Framework | Fits                                                                                                                              | Think twice when                                                                                                                     |
| --------- | --------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Rune      | An app that wants tray, menus, panels, and app folders without platform code, from a team that can follow a moving git dependency | You need a stable release, small downloads, or heavy documents and plots (Markdown on the UI thread, KI-111; 400 MB scatter, KI-121) |
| CPUI      | Data, forms, and tools: fast start, small bundle, working hot reload, good docs                                                   | The UI is graphics-heavy or animated (CPU rasterizing, KI-102), or you need presentation timing; the project is weeks old            |
| GPUI      | GPU-heavy UIs and teams that value a production-proven core (Zed) and strong async                                                | You need a tray or packaging out of the box, or frequent crates.io releases (0.2.2 in October 2025, 0.3.0 in December 2026)          |

GPUI Fast has no numbers here yet: it is built and smoke-tested, not measured.

No framework is recommended outright until `docs/REPORT.md` exists. All reports:
[initial](docs/reports/2026-12-04-initial.md), [phase 3](docs/reports/2026-12-05-phase3.md),
[quick benchmark](docs/reports/2026-12-05-quick-bench.md), [DX scores](docs/dx-scores.md).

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

- One spec, one app per framework. A feature a framework lacks is recorded as a gap, never faked.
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
  subgraph apps["Same test app in every framework"]
    rune["apps/rune-bench"]
    cpui["apps/cpui-bench"]
    gpui["apps/gpui-bench"]
    gpuifast["apps/gpui-fast-bench"]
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
- [docs/gotchas.md](docs/gotchas.md): which features each framework lacks, and what it took to
  add them anyway.
- [AGENTS.md](AGENTS.md): rules for contributors and AI agents.
- If you use Claude Code or another agent, the `explain` skill answers questions about the project
  (`/explain`, or `/explain benchmark` for one topic).

## License

| Part                                                                                                   | License                                                            |
| ------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------ |
| Code and everything else not listed below (`apps/`, `scripts/`, `shared/`, `assets/`)                  | [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option |
| Documentation and data: `docs/` (reports, screenshots), `results/`, and the Markdown files at the root | [CC BY 4.0](LICENSE-CC-BY-4.0)                                     |
| Fonts in `assets/fonts/` (Allo, Obel Mono)                                                             | SIL Open Font License 1.1, see `OFL.txt` in each font folder       |

The code license is the Rust ecosystem default and matches the frameworks (Rune is MIT, CPUI and
GPUI are Apache-2.0), so the bench apps can be reused as starting points. Each framework keeps its
own license, and `vendor/` is not part of this repository.

Unless you state otherwise, any contribution you submit for inclusion is licensed as above
(code under MIT or Apache-2.0, documentation under CC BY 4.0), without additional terms.

[Allo]: https://allo.joshpuckett.me/
[Obel Mono]: https://typographic.systems/obel-mono
