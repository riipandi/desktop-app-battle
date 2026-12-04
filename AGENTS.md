# AGENTS.md

Guide for AI agents (Claude Code, Codex, etc.) working in this repository.

## Goal

Compare three Rust desktop UI frameworks on performance and practical criteria,
using the same test app and the same measurement method for each.

| Key     | Framework | Source                                                      |
|---------|-----------|-------------------------------------------------------------|
| `rune`  | Rune      | https://github.com/anomalyco/rune                           |
| `cpui`  | CPUI      | https://github.com/DEEIX-AI/cpui                            |
| `gpui`  | GPUI      | https://github.com/zed-industries/zed/tree/main/crates/gpui |

Use the `Key` column everywhere: folder names, file names, CSV columns.

## Evaluation criteria

### A. Performance (measured, numbers)

| Metric                | How                                                                    |
|-----------------------|------------------------------------------------------------------------|
| Cold start            | Time from process launch to first frame drawn (`hyperfine`, ≥ 20 runs) |
| Idle memory           | RSS 5 s after first frame, single window                               |
| Peak memory           | `/usr/bin/time -l` over the full stress scenario                       |
| Idle CPU              | Average CPU % over 10 s with no input                                  |
| Render stress         | Scroll a 10,000-row list; frame time p50/p95/p99, dropped frames       |
| Multi-window overhead | RSS and open time for 1 main + 5 child windows                         |
| Build time            | Clean release build and incremental build after a 1-line change        |
| SQLite load           | Query 100,000 rows on a background thread → first rows visible in list |
| SQLite responsiveness | Frame time p50/p95/p99 while a long query runs (UI must not freeze)     |
| SQLite write          | Insert 10,000 rows in one transaction triggered from the UI; time and frame time |
| SQLite search         | Type-to-filter (`LIKE`) over 100,000 rows; time from keystroke to list update |

SQLite rules: every app uses the same crate and version (`rusqlite` with the
`bundled` feature, pinned) and the same seed database from
`scripts/seed-db.sh` (deterministic, generated with the `sqlite3` CLI). The
database work is identical; what differs is how each framework runs background
work and pushes results back to the UI. Record that pattern (thread + channel,
framework executor, async runtime) in `docs/research/<key>.md`.

### B. Size (measured, bytes)

| Metric       | How                                                                         |
|--------------|-----------------------------------------------------------------------------|
| Binary size  | Release binary with the shared release profile below, after `strip`         |
| Bundle size  | Final distributable: `.app` folder and `.dmg` (macOS); note others if built |
| Dependencies | Number of crates in `cargo tree --prefix none -e normal \| sort -u \| wc -l`  |

### C. Features (yes / partial / no, with evidence)

- **Multi-window**: open child windows from the main window, parent/child
  relationship (modal, always on top of parent, closes with parent), passing
  state between windows.
- **System tray**: tray icon, tray menu, click events, dynamic icon/menu update,
  show/hide the window from the tray. Note whether it is built in or needs an
  external crate (for example `tray-icon`).
- **Packaging and distribution**: official bundler or CLI tool, `.app`/`.dmg`,
  `.msi`/`.exe`, `.deb`/`.AppImage`/Flatpak, code signing and notarization,
  auto-update, icon and metadata support.
- **Background work and data**: built-in executor or async support, how to
  update UI state from another thread, ease of integrating SQLite (or any
  blocking I/O) without freezing the UI.
- **Platform support**: macOS, Windows, Linux (X11/Wayland). Primary test
  machine is macOS arm64; for other platforms, cite documentation or source code.
- **Maturity**: license, latest release, commit activity, documentation,
  examples, crates.io availability.

Every feature claim needs evidence: a file path and line in the framework repo,
a documentation link, or a working example in `apps/`. Write "unverified"
when there is no evidence. Do not guess.

## Repository layout

```
apps/<key>-bench/         Standalone Cargo crate per framework (no shared workspace)
scripts/                  Measurement and packaging scripts (bash, POSIX tools + jq)
results/<date>/           Raw output per run: CSV/JSON + machine.txt
docs/research/<key>.md    Research notes per framework
docs/REPORT.md            Final comparison report
vendor/                   Framework clones for source reading (gitignored)
```

Each app is a **separate crate**, not a workspace member. The three frameworks
pull large and possibly conflicting dependency trees; a shared workspace would
mix their builds and distort build-time and dependency numbers.

## Test app (same for every framework)

Every `apps/<key>-bench` implements the same behavior:

1. Main window 1024×768 with a title, a button, and a 10,000-row virtual list.
2. "Open child" button opens a 400×300 child window. Repeatable up to 5 times.
3. Tray icon with a menu: Show, Hide, Open child, Quit.
4. SQLite panel: "Load" button fills the list from `items` table (100,000
   rows), a search box filters with `LIKE`, and an "Insert 10k" button writes
   rows in one transaction. All database calls run off the UI thread.
   Database path is given with `--db=<path>`.
5. CLI flags for automation:
   - `--exit-after-first-frame`: print `FIRST_FRAME_MS=<n>` to stdout, then exit.
   - `--scenario=<idle|scroll|multiwindow|db-load|db-search|db-write>`: run the
     scenario, print metrics as one JSON line to stdout, then exit.
6. If the framework lacks a feature, keep the app working without it and record
   the gap in `docs/research/<key>.md`. Do not fake it.

Shared release profile (copy into each `Cargo.toml`):

```toml
[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
strip = true
debug = false
```

## Workflow

1. **Research** (`researcher` agent): read the source and docs of each framework,
   fill `docs/research/<key>.md` with the criteria in section C.
2. **Build** (`executor` agent): implement `apps/<key>-bench` per the test app spec.
3. **Measure** (`tester` agent): run `scripts/`, store raw output in
   `results/<date>/`, record machine info (`sw_vers`, `uname -m`, `rustc -V`,
   CPU, RAM, power source).
4. **Report**: write `docs/REPORT.md` from the raw results. Each number must
   link to its raw file.

Work one framework at a time per step. Finish and verify before moving on.

## Measurement rules

- Release build only. Same `rustc` version for all three (recorded in results).
- Laptop on AC power, other heavy apps closed, display not sleeping.
- Warm-up 3 runs, then at least 20 measured runs. Report median and p95, not
  only the mean.
- Never edit raw results by hand. If a run is bad, rerun it and note why.
- Pin each framework to a specific git commit or version in `Cargo.toml` and
  record it in the report.

## Conventions

- Rust stable (see `rust-toolchain.toml`). Run `cargo fmt` and
  `cargo clippy -- -D warnings` in each app before committing.
- Scripts: `bash` with `set -euo pipefail`; check that required tools exist.
- Docs and code comments in English.
- Commit messages: Conventional Commits (`feat(gpui): ...`, `docs: ...`).
- Do not commit build output, `vendor/`, or `.dmg`/`.app` files. Commit sizes
  and numbers instead.

## Required tools

`rustup`, `cargo`, `hyperfine`, `jq`, `gh`, `sqlite3`. macOS: Xcode Command Line Tools.
Install missing ones with `brew install hyperfine`.

## Claude Code agents

Defined in `.claude/agents/`:

| Agent        | Model      | Use for                                               |
|--------------|------------|-------------------------------------------------------|
| `researcher` | Sonnet 5.5 | Reading framework source/docs, filling research notes |
| `executor`   | Sonnet 5.5 | Writing bench apps, scripts, and fixes                |
| `tester`     | Sonnet 5.5 | Running builds, benchmarks, and recording results     |
| `scout`      | Haiku 5.5  | Quick lookups: find a file, symbol, or version        |
| `scribe`     | Haiku 5.5  | Small edits: formatting, tables, typo, changelog      |
