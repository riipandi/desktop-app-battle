# Workflow

How the work is split, the rules every measurement follows, the commands that run it, and what a
machine needs. Rules for agents (git, safety, UI automation) are in [AGENTS.md](../AGENTS.md).

## Stages

1. **Research** (`researcher` agent): read the source and docs of each framework, fill
   `docs/research/<key>.md` with the criteria in [criteria.md](criteria.md) section C.
2. **Build** (`executor` agent): implement `apps/<key>-bench` per [test-app.md](test-app.md).
3. **Measure** (`tester` agent): run `scripts/`, store raw output in `results/<date>/`, record
   machine info (`sw_vers`, `uname -m`, `rustc -V`, CPU, RAM, power source).
4. **Report**: write `docs/REPORT.md` from the raw results. Each number links to its raw file. The
   report always includes a time cost table per framework (clean release build, incremental
   build, test build, test run, total build + test, and edit-to-screen with and without hot
   reload) and the screenshots per state side by side (see
   [test-app.md](test-app.md#screenshots)).

```mermaid
flowchart LR
  research["researcher<br/>docs/research/"] --> build["executor<br/>apps/, scripts/"]
  build --> measure["tester<br/>results/, screenshots"]
  measure --> report["report<br/>docs/REPORT.md"]
  build -. "status" .-> ledger["docs/LEDGER.md"]
  build -. "problems" .-> issues["KNOWN_ISSUES.md"]
  measure -. "problems" .-> issues
  issues --> report
```

Research and app building may run in parallel across frameworks (separate folders). Measurement
runs one framework at a time, never in parallel with builds or other measurements.

## Measurement rules

- Release build only. Same `rustc` version for every app (recorded in results).
- Laptop on AC power, other heavy apps closed, display not sleeping.
- Warm-up 3 runs, then at least 20 measured runs. Report median and p95, not only the mean.
- `powermetrics` and `purge` need `sudo`, and agents never run `sudo`. The script prints the exact
  command and the user runs the GPU, energy, and cold-start measurements. Scripts run every other
  metric without `sudo`.
- Never edit raw results by hand. If a run is bad, rerun it and note why.
- Record each framework's pinned version or git commit in the report (pinning rules are in
  [AGENTS.md](../AGENTS.md#code-and-dependencies)).

## Commands

`make help` lists every target. The ones used most:

| Task                          | Command                                                                     |
| ----------------------------- | --------------------------------------------------------------------------- |
| Install the tools             | `make prepare`                                                              |
| Build, run, test one app      | `make build APP=gpui`, `make run APP=gpui ARGS="..."`, `make test APP=gpui` |
| Build all apps side by side   | `make build` (`JOBS=4` by default, `JOBS=1` one after another)              |
| Lint and format everything    | `make lint`, `make fmt`                                                     |
| Generate inputs               | `make seed fixtures fixtures-editor fixtures-images fixtures-files`         |
| Serve the HTTP fixtures       | `make serve` (separate terminal)                                            |
| Full benchmark for one app    | `make machine-info`, then `make bench APP=gpui`                             |
| One scenario                  | `make bench-scenario APP=gpui SCENARIO=scroll`                              |
| Package `.app` and `.dmg`     | `make bundles` (into `dist/`; builds first unless `SKIP_BUILD=1`)           |
| Update flow end to end        | `make update-e2e APP=gpui`                                                  |
| Data for an installed app     | `make install-data APP=gpui`                                                |
| Fast static checks            | `make check-static` (no cargo; also the Stop hook and CI)                   |
| Check shared source copies    | `make check-shared`                                                         |
| Check Mermaid diagrams        | `make check-diagrams`                                                       |
| Parity across the apps        | `make parity`                                                               |
| Capture tools on this machine | `make capture-tools`                                                        |
| Summarize a results folder    | `make summary DIR=results/<date>`                                           |

`APP=all` (the default) loops over every app. The [`bench` skill](../.agents/skills/bench/SKILL.md)
walks through a full run step by step.

## Repository layout

```text
apps/<key>-bench/         Standalone Cargo crate per framework (no shared workspace)
scripts/                  Measurement, fixture, and packaging scripts (bash, POSIX tools + jq)
shared/                   Framework-independent source copied unchanged into each app
results/<date>/           Raw output per run: CSV/JSON + machine.txt
docs/                     Specs, status, research, reports (index: docs/README.md)
KNOWN_ISSUES.md           Issues found, with status and evidence
assets/fonts/             Embedded fonts (Allo, Obel Mono), shared by all apps
assets/themes/            Shared theme tokens (light, dark, high-contrast)
assets/icon/, assets/dmg/ App icon (.icns + PNG sizes) and DMG background (`make icon`)
assets/tray/              Tray icons: macOS template images, Windows .ico, Linux PNGs (`make icon`)
.agents/skills/           Agent skills; .claude/skills is a symlink to this folder
.claude/agents/           Claude Code subagent definitions
vendor/                   Framework clones for source reading (gitignored)
```

Each app is a separate crate, not a workspace member. The frameworks pull large and possibly
conflicting dependency trees; a shared workspace would mix their builds and distort build-time and
dependency numbers.

## Release profile

Copy into each app's `Cargo.toml`:

```toml
[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
strip = true
debug = false
```

## Required tools

`rustup`, `cargo`, `hyperfine`, `jq`, `gh`, `sqlite3`, `python3` (fixture server and asset
generators), `rumdl` (Markdown lint and format), `shellcheck`, `cargo-packager`, `uv` (runs the
`ds_store` and `mac_alias` Python packages that write the DMG's `.DS_Store`), `cargo-audit`,
`cargo-deny`, and `cargo-geiger`. On macOS: Xcode Command Line Tools, plus full Xcode for the Metal
shader compiler that GPUI needs. Packaging needs macOS 26 or later: `scripts/package-macos.sh`
builds the DMG with `diskutil image` and never opens Finder, so it needs no automation permission.
Screenshots need the Screendrop app and its MCP server. Run `make prepare` to install the missing
command-line tools.
