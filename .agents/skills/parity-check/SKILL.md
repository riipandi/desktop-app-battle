---
name: parity-check
description: Check that the bench apps are still identical in behavior, look, and contract - shared crate versions, shared source copies, CLI flags, stdout markers, scenarios, labels, menus, screenshots, closing rules, ledger - and classify every difference as a drift to fix or a recorded framework limit. Use after a feature lands in one app, before a benchmark run, before a report, or when asked whether the apps match.
argument-hint: "[static | full] [rune,cpui,gpui,gpui-fast]"
---

# Parity check

The comparison is only fair while the apps do the same work. This skill finds where they drifted
apart and says what each difference means. The hint is `$ARGUMENTS`: `static` (default, seconds,
no app launched) or `full` (launches the apps), and optionally a comma-separated key list.

What "the same" means is defined by `docs/test-app.md`, `docs/design.md`, and
`docs/scenario-schema.md`; the line-by-line list is
`.agents/skills/add-framework/references/checklist.md`. How to classify a finding is in
[references/triage.md](references/triage.md).

## 1. Static check (always)

```sh
make parity                     # or: python3 -I scripts/parity-check.py --keys=rune,cpui,gpui,gpui-fast
make check-shared
```

`scripts/parity-check.py` exits 1 on a hard difference.

| Section        | Hard | Checks                                                                 |
| -------------- | ---- | ---------------------------------------------------------------------- |
| Shared crates  | yes  | Same resolved version in every app that uses the crate (`-`: not used) |
| Shared sources | yes  | `apps/<key>-bench/src/<file>` byte-equal to `shared/<file>`            |
| CLI flags      | yes  | Every flag of the command-line contract appears in the source          |
| Stdout markers | yes  | `PID=`, `WINDOW_ID=`, `FIRST_FRAME_MS=`, `STATE_READY`                 |
| Scenarios      | yes  | Every scenario in `docs/scenario-schema.md` appears in the source      |
| Labels         | no   | Backticked labels from `docs/design.md` "Labels" found verbatim        |
| Screenshots    | no   | `docs/screenshots/<key>/<light|dark>/<state>.png` for every state      |
| Ledger         | no   | Cells still `todo` or `wip`                                            |

These are text searches: a hit proves a string exists, not that the behavior is right. A label
"not found" may be built at runtime or use another character (`'` vs `’`, `...` vs `…`): open the
file before calling it a drift.

## 2. Full check (only when asked, on a machine that may be used)

Follow `AGENTS.md` "UI automation" (screen lock, target processes by unix id, frontmost check).
Build release binaries first. Use `RESULTS_DIR=results/tmp/parity` so nothing lands in a dated
results folder.

| Check           | How                                                                                            | Pass when                                                               |
| --------------- | ---------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| Scenarios run   | `scripts/bench-scenario.sh --runs=1 --warmup=0 <key> <name>` for every scenario                | exit 0 and `schema_ok: true` for every app                              |
| Scenario fields | compare the field names of every app's JSON line per scenario (`jq -r '.app \| keys[]'`)       | same names; a `null` has a `notes` reason                               |
| States open     | `--state=<name>` for every state                                                               | `STATE_READY` within 30 s in every app                                  |
| Menus           | list each menu's items by path with System Events (`name of every menu item of menu "<menu>"`) | identical item names, order, and shortcuts to `docs/test-app.md` item 3 |
| Tray menu       | the tray item labels (CPUI, GPUI, GPUI Fast by System Events; Rune by hand)                    | the `docs/design.md` "Tray menu" list                                   |
| Closing rules   | the three rows of `docs/test-app.md` item 3 "Closing and quitting"                             | same outcome in every app                                               |
| Look            | screenshots side by side (`capture` skill)                                                     | differences are framework limits with a KI entry                        |

## 3. Classify and report

For every finding, decide with [references/triage.md](references/triage.md): drift (fix it), a
framework limit (needs or has a KI entry), a spec gap (the spec is ambiguous), or a false positive.

Report in this shape:

```markdown
## Parity: <keys>, <date>, <static|full>

Result: <no hard differences | N hard differences>; <N> soft findings.

| # | Area | Finding | Apps | Kind | Spec line | Action |
| - | ---- | ------- | ---- | ---- | --------- | ------ |
| 1 | Labels | "You’re up to date." not found | all | false positive | design.md Labels | none (apostrophe) |
```

Then:

- A hard difference blocks a benchmark run: say so in the first line.
- Do not fix anything unless asked. When asked, fix one app per commit, update its ledger cell,
  and run `make parity` again.
- A framework limit without a KI entry gets one (next free number) in the same change.
