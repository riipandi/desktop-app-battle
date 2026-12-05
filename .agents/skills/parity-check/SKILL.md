---
name: parity-check
description: Check that the bench apps are still identical in behavior, look, and contract - shared crate versions, shared source copies, CLI flags, stdout markers, scenarios, labels, screenshots, ledger - and find what one app has that another lacks. Use after a feature lands in one app, before a benchmark run, before a report, or when asked whether the apps match.
argument-hint: "[static | full] [rune,cpui,gpui]"
---

# Parity check

The comparison is only fair while the apps do the same thing. This skill finds where they drifted
apart. The hint is `$ARGUMENTS`: `static` (default, a few seconds, no app launched) or `full`
(also runs the apps), and optionally a comma-separated key list.

The reference for what "the same" means is the parity checklist in
`.agents/skills/add-framework/references/checklist.md`, built from `docs/test-app.md`,
`docs/design.md`, and `docs/scenario-schema.md`. When the checklist and a spec disagree, the spec
wins.

## 1. Static check

```sh
make parity                       # all apps; or: python3 -I scripts/parity-check.py --keys=cpui,gpui
make check-shared                 # byte-equal copies of shared/*.rs
```

`scripts/parity-check.py` prints a Markdown report and exits 1 on a hard difference:

| Section          | Hard | What a finding means                                                   |
| ---------------- | ---- | ---------------------------------------------------------------------- |
| Shared crates    | yes  | Two apps resolve a crate to different versions: align the `Cargo.lock` |
| Shared sources   | yes  | A copy of `shared/*.rs` was edited in place: copy it again             |
| CLI flags        | yes  | A flag from `docs/test-app.md` is missing in an app                    |
| Stdout markers   | yes  | `PID=`, `WINDOW_ID=`, `FIRST_FRAME_MS=`, `STATE_READY` missing         |
| Scenarios        | yes  | A scenario in `docs/scenario-schema.md` is not implemented             |
| Labels           | no   | A label from `docs/design.md` "Labels" is not in the source verbatim   |
| Screenshots      | no   | A state has no light or dark screenshot                                |
| Ledger           | no   | Cells still `todo` or `wip`                                            |

A `-` in the crate table is not a difference: that app uses its framework's own feature instead
(Rune's built-in tray, menus, and highlighter). Text checks only prove a string exists; a label
"not found" may be built at runtime or use another apostrophe or ellipsis character. Open the
file before calling it a drift.

## 2. Full check (apps running)

Only when asked for `full`, and on a machine that may be used (see `AGENTS.md` "UI automation":
screen lock, frontmost check). Per app, release build first (`make build APP=<key>`):

1. Every scenario prints one valid line:
   `scripts/bench-scenario.sh --runs=1 --warmup=0 <key> <scenario>` for each name in
   `scripts/bench-scenario.sh --help`, then
   `scripts/check-schema.sh results/<date>/<key>-<scenario>.jsonl`. Use
   `RESULTS_DIR=results/tmp/parity` so these single runs never land in a dated results folder.
2. Every screenshot state opens: `--state=<name> --theme=light` prints `STATE_READY` within
   30 s. Take the screenshots with the `capture` skill and compare them side by side with the
   other apps and with `docs/design.md`.
3. Menus match: list the menu bar of each app by path with System Events
   (`menu bar items of menu bar 1 of process "<name>"`, then each menu's items) and diff the
   three lists against `docs/test-app.md` item 3.
4. Closing and quitting match the table in `docs/test-app.md` item 3 (regular, keep running,
   tray-only).

## 3. Report the result

- A table per finding type: what differs, in which app, and the spec line it breaks.
- For each finding, say whether it is a drift to fix (one app is wrong) or a framework limit (a
  KI entry exists or should be written). Check `KNOWN_ISSUES.md` first.
- Do not fix anything unless asked. If asked, fix one app per commit, and run `make parity`
  again afterwards.
- A hard difference blocks a benchmark run: say so plainly.
