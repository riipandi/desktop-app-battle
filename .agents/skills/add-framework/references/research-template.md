# Research note template

The skeleton of `docs/research/<key>.md`. The notes for Rune, CPUI, and GPUI follow it loosely; a
new note follows it exactly, so findings can be compared section by section. Every claim cites
`vendor/<key>/path:line`, a documentation URL, or an example; anything else is marked "unverified".

```markdown
# <Framework> (`<key>`)

One paragraph: what the framework is, who makes it, how it renders.

## Summary

Five to ten bullets: the verdict on the items that decide the comparison (multi-window, tray,
menus, packaging, background work, virtual lists, accessibility, maturity), each with evidence.

## Version/commit

The pin (crates.io version or full git rev), the date, how to depend on it, and any patch blocks.

## Multi-window
## System tray
## Packaging & distribution
## Platform support
## Maturity

License, releases and tags, commit activity, contributors, docs and examples, crates.io status.

## Notes for the bench app

Which APIs to use for each test-app item, first-frame and present-time hooks, known pitfalls.

## Bench app implementation

How the app is built: structure, background work pattern, what needed platform code.

## <one section per criteria.md section C feature>

For each: what the framework ships, what the app built by hand, what is impossible, with the KI
number of every gap. Use the feature names from docs/criteria.md section C, in its order.

## App folders and logging

What the framework offers for data, config, cache, and log folders, and for logging.

## Parity checklist

A copy of .agents/skills/add-framework/references/checklist.md with the boxes ticked.

## DX notes

The friction log, newest last. One entry per problem:

- **<date> <what was attempted>.** What went wrong (quote the error), what fixed it, time lost,
  whether an AI assistant guessed the API wrong.

## Next steps

What is left for this framework, in order.
```
