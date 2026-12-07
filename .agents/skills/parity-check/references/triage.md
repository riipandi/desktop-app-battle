# Triage of parity findings

Every difference between the apps is one of four kinds. Decide the kind before proposing anything.

| Kind            | Test                                                                                                                               | Action                                                                    |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| Drift           | One app does something the spec does not ask, or misses what it asks, and the framework could do it                                | Fix that app; one commit; update its ledger cell                          |
| Framework limit | The framework cannot do it at the pinned version (evidence in the research note)                                                   | Must have a KI entry and a `partial` or `gap` ledger cell; no code change |
| Spec gap        | The spec is silent or ambiguous, so the apps chose differently                                                                     | Ask the user or propose a spec line; then align all apps                  |
| False positive  | The check is wrong (text built at runtime, another quote or ellipsis character, a feature the framework ships under another crate) | Note it; improve the check if it recurs                                   |

## How to tell drift from a limit

1. Search `KNOWN_ISSUES.md` and the app's research note for the feature. An entry with evidence
   means a limit.
2. If there is none, look for the API in the framework (`vendor/<key>`, read-only) or in the other
   apps' approach (objc2 platform code counts as possible). Possible means drift.
3. If it is possible only with large platform code, it is still drift by the spec, but say the
   cost and let the user decide whether to accept it as a recorded gap.

## Examples from this project

| Finding                                                                         | Kind                      | Why                                                                             |
| ------------------------------------------------------------------------------- | ------------------------- | ------------------------------------------------------------------------------- |
| Rune has no `tray-icon` in `Cargo.lock`                                         | False positive            | Rune ships its own tray; the crate table shows `-`                              |
| CPUI uses `--editor-dir`, `--images-dir`, `--files-dir` instead of `--fixtures` | Spec gap (accepted)       | Both forms are documented in the checklist                                      |
| Rune opens 5 child windows one after another, not in one batch                  | Framework limit           | KI-139                                                                          |
| GPUI has no accessibility labels                                                | Framework limit           | 0.2.2 has no accessibility tree (KI-053)                                        |
| GPUI Fast labels cover the main window only                                     | Framework limit (for now) | KI-151; the tree exists, unlike GPUI 0.2.2, so KI-053 and KI-013 do not apply   |
| GPUI Fast builds from a patched `gpui-fast-apple`                               | Recorded deviation        | KI-150: the published 0.1.21 crate does not build with `font-kit`               |
| CPUI toolbar wrapped to two rows while the others had one                       | Drift (fixed)             | KI-052, fixed by changing the layout, not the framework                         |
| A label missing because the app wrote `...` instead of `…`                      | Drift                     | `docs/design.md` gives the exact label                                          |
| "You’re up to date." not found in any app                                       | False positive or drift   | Check the source: a straight apostrophe is drift, a runtime-built string is not |

## Severity

- Blocks the benchmark: a hard section of `make parity`, a scenario that fails or measures
  something else, a missing schema field without `notes`.
- Blocks the report: a missing screenshot without a placeholder reason, a ledger cell still
  `todo`.
- Cosmetic: a label character, spacing that `docs/design.md` does not pin down.
