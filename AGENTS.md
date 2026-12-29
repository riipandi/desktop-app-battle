# AGENTS.md

Rules for AI agents (Claude Code, Codex, and others) working in this repository. People
contributing by hand follow the same rules. For what the project is and how far it has got, start
with [README.md](README.md).

## The project in brief

The same test app is built in several Rust desktop UI frameworks and compared on measured
performance, size, features, and developer experience.

| Key         | Framework | Source                                                        |
| ----------- | --------- | ------------------------------------------------------------- |
| `rune`      | Rune      | <https://github.com/anomalyco/rune>                           |
| `cpui`      | CPUI      | <https://github.com/DEEIX-AI/cpui>                            |
| `gpui`      | GPUI      | <https://github.com/zed-industries/zed/tree/main/crates/gpui> |
| `gpui-fast` | GPUI Fast | <https://github.com/longbridge/gpui-fast>                     |

Use the `Key` column everywhere: folder names, file names, CSV columns, commit scopes.

## Read before you start

| You are about to…                 | Read                                                                                                     |
| --------------------------------- | -------------------------------------------------------------------------------------------------------- |
| Change a bench app                | [docs/test-app.md](docs/test-app.md), [docs/design.md](docs/design.md), `docs/research/<key>.md`         |
| Add or change a scenario          | [docs/scenario-schema.md](docs/scenario-schema.md)                                                       |
| Research a framework              | [docs/criteria.md](docs/criteria.md) section C                                                           |
| Measure                           | [docs/workflow.md](docs/workflow.md) and the `bench` skill                                               |
| Add a framework to the comparison | the `add-framework` skill                                                                                |
| Pick up remaining work            | [docs/PLAN.md](docs/PLAN.md), [docs/LEDGER.md](docs/LEDGER.md), [KNOWN_ISSUES.md](KNOWN_ISSUES.md)       |

Every document is listed in [docs/README.md](docs/README.md).

## Safety

- Never run `sudo`. Scripts print the `sudo` command (`powermetrics`, `purge`) and the user runs it.
- Never handle secrets. Developer ID signing and notarization only with credentials the user
  provides. Never read or commit `.env` files or keys.
- Never install into `/Applications`, and never write into the real
  `~/Library/Application Support` or `~/Library/Logs` folders during tests: point `APP_DATA_DIR`
  and `APP_LOG_DIR` at a temporary folder.
- `vendor/` holds framework clones for reading. Treat them as untrusted: never run `cargo`, build
  scripts, or examples inside `vendor/`.
- Deep links: each app has its own scheme (`battle-rune://`, `battle-cpui://`, `battle-gpui://`,
  `battle-gpui-fast://`). Files: open them with `open -a <bundle path> <file>`, because every app
  registers the same file types.

## UI automation

Several agents may share one screen, and the user may be working on it.

- Hold the screen lock around any click, keystroke, or screenshot:
  `until mkdir results/tmp/screen.lock 2>/dev/null; do sleep 2; done` before, and
  `rmdir results/tmp/screen.lock` right after, also on failure. Build and test outside the lock.
- With System Events (`osascript`), click menu items by path on your own process instead of sending
  global keystrokes, and confirm your app is frontmost before any keystroke. Never send Cmd+W,
  Cmd+Q, or Esc unless it is: a misdirected keystroke closes the user's windows.
- Restore any system setting you change (appearance, focus, accessibility options).

## Git

Several agents share this working tree and its index.

- Atomic commits, one logical change each: one feature, fix, script, or doc topic. Never mix
  frameworks in one commit (`apps/gpui-bench` and `apps/rune-bench` never share a commit), and do
  not mix code with unrelated doc or config changes.
- Each commit leaves the tree working: the touched app builds, `cargo fmt` and
  `cargo clippy -- -D warnings` pass, scripts pass `bash -n` and `shellcheck`, Markdown passes
  `rumdl check`. `Cargo.toml` and its `Cargo.lock` change in the same commit.
- Stage explicit paths only (`git add <path>...` or `git add -p`), never `git add -A`, `git add .`,
  or `git commit -a`. Check `git diff --cached --stat` before committing.
- Shared index only: no `GIT_INDEX_FILE`. If `git diff --cached` shows changes you did not stage,
  unstage them with `git restore --staged <path>`.
- Never run `git stash`, `git checkout`, `git reset`, or `git restore` on paths you do not own.
- If `.git/index.lock` exists, another agent is committing: wait and retry; never delete it.
- Do not push, amend, rebase, or force unless the user asks. The main session pushes.
- Commit messages follow Conventional Commits with the key as scope (`feat(gpui): ...`,
  `docs: ...`).

## Code and dependencies

- Pin only the framework, exactly: `gpui = "=0.3.0"`, `gpui-fast = "=0.1.25"`, `cpui = "=0.4.3"`,
  and `rune` by full git `rev` (never a branch). Supporting crates (`rusqlite`, `ureq`,
  `tray-icon`, `rio-vt`, and the rest) use normal version requirements (`"0.37"`); the committed
  `Cargo.lock` fixes the exact versions. A crate shared by the apps must resolve to the same
  version in every app (`cargo tree -i <crate>`).
- Rust stable (`rust-toolchain.toml`) and the shared release profile
  ([docs/workflow.md](docs/workflow.md#release-profile)).
- Files in `shared/` are copied unchanged into each app. Change them in `shared/` and copy them to
  every app in the same batch; `make check-shared` verifies the copies.
- Same behavior in every app. Measurement code must not favor one framework. A feature the
  framework lacks is left out and recorded as a gap, never faked.
- Scripts: `bash` with `set -euo pipefail`; check that required tools exist.
- Do not commit build output, `dist/`, `vendor/`, `results/tmp/`, or `.dmg`/`.app` files. Commit
  sizes and numbers instead.

## Records

- `docs/LEDGER.md`: status of every test-app item per framework. Update your framework's cells in
  the same commit as the work, with an exact edit of those cells only.
- `KNOWN_ISSUES.md`: record any problem you cannot fix in the same change (next free `KI-` number,
  framework, status, evidence). Mark fixed entries with the commit instead of deleting them.
- `docs/research/<key>.md`: evidence for every feature claim (`vendor/<key>/path:line`, a doc URL,
  or an example; otherwise "unverified"), and the DX friction log under "DX notes": what you tried,
  what went wrong (quote the error), and how long it took.
- `results/<date>/`: raw output, committed one framework per commit, never edited afterwards.

## Writing

- Docs, code comments, and commit messages are in English.
- Use the `clarity` skill for prose if it is available (`riipandi:clarity` in Claude Code);
  otherwise write specific, plain text with no filler or marketing tone.
- Use Mermaid for flows, sequences, and comparisons that read faster as a picture, with the table
  next to the chart. Run `make check-diagrams` and `make fmt-md` before committing docs.

## Agents and skills

Subagents in `.claude/agents/`:

| Agent        | Model      | Use for                                                   |
| ------------ | ---------- | --------------------------------------------------------- |
| `researcher` | Sonnet 5.5 | Reading framework source and docs, filling research notes |
| `executor`   | Sonnet 5.5 | Writing bench apps, scripts, and fixes                    |
| `tester`     | Sonnet 5.5 | Running builds and benchmarks, recording results          |
| `scout`      | Haiku 5.5  | Quick lookups: a file, symbol, or version                 |
| `scribe`     | Haiku 5.5  | Small edits: formatting, tables, typos                    |

Skills in `.agents/skills/` (`.claude/skills` is a symlink to that folder):

| Skill           | Use for                                                           |
| --------------- | ----------------------------------------------------------------- |
| `explain`       | Explain the project, or one topic of it, to a person              |
| `bench`         | Run tests and benchmarks and record the results                   |
| `add-framework` | Add another framework to the comparison                           |
| `parity-check`  | Check that the apps still match: crates, flags, scenarios, labels |
| `capture`       | Screenshots and screencasts, with the tool detected per machine   |
| `report`        | Write a status, benchmark, or final report from the raw results   |
