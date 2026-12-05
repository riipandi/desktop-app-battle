# Desktop App Battle

This project builds the same test app in three Rust desktop UI frameworks and compares them on
measured performance, size, features, and developer experience, to decide which one to build a
real app with.

| Key    | Framework                                                           | Version used       | Rendering          |
| ------ | ------------------------------------------------------------------- | ------------------ | ------------------ |
| `rune` | [Rune](https://github.com/anomalyco/rune)                           | git `7b09698`      | GPU (wgpu / Metal) |
| `cpui` | [CPUI](https://github.com/DEEIX-AI/cpui)                            | git `f4a1586`      | CPU (softbuffer)   |
| `gpui` | [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) | crates.io `=0.2.2` | GPU (Metal)        |

## What is compared

- **Performance**: cold start, memory, idle CPU, GPU and energy use, frame times while scrolling
  and resizing, input latency (textarea, code editor), layout cost, SQLite, HTTP, file
  loading (CSV, Markdown), route switching, web view load, soak test for leaks.
- **Size and time**: binary and `.dmg` size, dependency count, clean/incremental build, test
  build and run, edit-to-screen loop with and without hot reload.
- **Features**: multi-window, tray, application menu (including the macOS app menu), keyboard
  shortcuts, custom titlebar and window styling, fonts (system and embedded), text editing, layout
  system, themes, screen routing, web view (WebGL test page), accessibility, IME and i18n, clipboard
  and drag and drop, dialogs, packaging with custom icon and DMG, auto-update, testing support.
- **Developer experience**: API ergonomics, docs, compiler and runtime errors, debugging, how
  often an AI agent guessed the API wrong; scored 1 to 5 from a friction log kept while building.
- **Quality and project health**: `cargo audit`/`deny`, unsafe code, notarization, bus factor,
  release cadence, issue response time.

The full list with how each item is measured is in [AGENTS.md](AGENTS.md#evaluation-criteria).

## Methodology

- One spec, three apps: `apps/<key>-bench` implement the same windows, menus, data panels, and
  CLI scenarios. A missing feature is recorded as a gap, never faked.
- Each app is a standalone crate (no shared workspace) with the same release profile. The
  framework is pinned exactly (`gpui =0.2.2`, `rune` and `cpui` by git commit) and every app
  commits its `Cargo.lock`.
- Shared, deterministic inputs: one SQLite seed DB, local HTTP fixture server, generated CSV,
  Markdown, editor, and image fixtures, the same embedded fonts ([Allo], [Obel Mono]).
- Apps report their own metrics (first frame, frame times, latency) as JSON; scripts add
  external ones (`hyperfine`, RSS, `powermetrics`, `footprint`).
- macOS arm64, release builds, on AC power; 3 warm-up and ≥ 20 measured runs; median and p95.
- Raw results are kept in `results/<date>/` and every number in the report links to them.
- Every feature claim cites a source line, a doc link, or a working example.

How the pieces fit:

```mermaid
flowchart LR
  spec["Spec<br/>AGENTS.md, docs/design.md,<br/>docs/scenario-schema.md"] --> apps
  fixtures["Deterministic inputs<br/>SQLite seed, HTTP fixtures,<br/>files, fonts, icons"] --> apps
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

## Status

| Stage                               | State       |
| ----------------------------------- | ----------- |
| Research (`docs/research/<key>.md`) | Done        |
| Measurement scripts and fixtures    | Done        |
| Bench apps, phase 1                 | Done        |
| Bench apps, phase 2 and packaging   | Planned     |
| Benchmarks and report               | Planned     |

Early findings from the research, before any measurement:

- **GPUI** is the most mature, but the last crates.io release is from October 2025 and newer
  work lives only in the Zed repo. Tray and global hotkeys need external crates.
- **Rune** is the only one with a built-in tray; it is pre-release and git-only.
- **CPUI** renders on the CPU, is immediate-mode, and its repository was created on
  2026-11-28. It has no tray or built-in executor, and its docs point to `cargo-packager` for
  bundling.

Remaining work: [plan](docs/PLAN.md); status per item: [ledger](docs/LEDGER.md). Preliminary numbers
and findings: [initial report](docs/reports/2026-12-04-initial.md); status after packaging:
[phase 3 report](docs/reports/2026-12-05-phase3.md);
[quick benchmark](docs/reports/2026-12-05-quick-bench.md). Final results will be published in
`docs/REPORT.md`.

## Running it

```sh
make prepare            # install hyperfine, rumdl, cargo-packager, audit tools
make build APP=gpui     # or APP=all
make seed fixtures      # SQLite seed DB and HTTP fixtures
make serve              # local fixture server (separate terminal)
make bench APP=gpui     # all benchmarks for one app; results/<date>/
make help               # everything else
```

## Layout

```text
apps/<key>-bench/   bench app per framework
scripts/            measurement, fixture, and asset scripts
assets/             embedded fonts, themes, app icon, DMG background
docs/research/      per-framework research and DX notes
results/            raw benchmark output
```

Contributors and AI agents: read [AGENTS.md](AGENTS.md) first.

[Allo]: https://allo.joshpuckett.me/
[Obel Mono]: https://typographic.systems/obel-mono
