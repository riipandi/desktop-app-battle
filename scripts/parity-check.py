#!/usr/bin/env python3
"""Static parity check across the bench apps.

Usage: scripts/parity-check.py [--keys=rune,cpui,gpui,gpui-fast] [--strict]

Prints a Markdown report to stdout. Hard checks (exit 1 on a difference):
  shared crates   the same resolved version in every app that uses the crate ("-": not used,
                  e.g. the framework ships its own)
  shared sources  apps/<key>-bench/src/<file> equals shared/<file>
  CLI flags       every required flag appears in the app's source
  scenarios       every scenario in docs/scenario-schema.md appears in the app's source
Soft checks (reported; with --strict they fail too):
  labels          backticked labels from docs/design.md "Labels" found verbatim in the source
  screenshots     docs/screenshots/<key>/<light|dark>/<state>.png for every state
  ledger          ledger cells still `todo` or `wip`

The source checks are text searches: a hit means the string exists, not that the behavior is
right. A label built at runtime (with a number or name in it) is skipped. Behavior is checked by
the tests, the scenarios, and docs/VERIFY.md.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SHARED_CRATES = [
    "rusqlite", "ureq", "tray-icon", "global-hotkey", "csv", "pulldown-cmark", "syntect",
    "notify", "rio-vt", "wry", "log", "serde_json", "cargo-packager-updater", "muda",
]
SHARED_SOURCES = ["term_input.rs", "app_log.rs"]
FLAGS = [
    "--exit-after-first-frame", "--scenario", "--duration", "--db", "--http-base",
    "--update-url", "--update-pubkey", "--state", "--theme", "--native-titlebar",
    "--no-embedded-fonts", "--tray-only", "--keep-running", "--keymap", "--route",
    "--sidebar", "--theme-file",
]
STDOUT_MARKERS = ["PID=", "WINDOW_ID=", "FIRST_FRAME_MS=", "STATE_READY"]
STATES = [
    "main", "main-native", "children", "fonts", "menu-app", "menu-file", "tray", "tray-only",
    "context", "about", "editor", "layout", "files-csv", "files-md", "webview", "charts",
    "terminal", "dmg",
]


def lock_versions(lock: pathlib.Path) -> dict:
    out: dict = {}
    name = None
    for line in lock.read_text().splitlines():
        if line.startswith("name = "):
            name = line.split('"')[1]
        elif line.startswith("version = ") and name:
            out.setdefault(name, set()).add(line.split('"')[1])
            name = None
    return out


def source_text(key: str) -> str:
    src = ROOT / f"apps/{key}-bench/src"
    return "\n".join(p.read_text(errors="replace") for p in sorted(src.rglob("*.rs")))


def scenarios() -> list:
    text = (ROOT / "docs/scenario-schema.md").read_text()
    section = text.split("## Scenario fields", 1)[-1]
    return re.findall(r"^\| `([a-z0-9-]+)`", section, re.M)


def labels() -> list:
    text = (ROOT / "docs/design.md").read_text()
    section = text.split("## Labels", 1)[-1].split("\n## ", 1)[0]
    found = re.findall(r"`([^`]+)`", section)
    keep = []
    for label in found:
        if "<" in label or "…" == label.strip() or label.startswith("…") or label in keep:
            continue
        keep.append(label)
    return keep


def ledger_open(keys: list) -> dict:
    text = (ROOT / "docs/LEDGER.md").read_text().split("## Decisions", 1)[0]
    open_items = {k: [] for k in keys}
    header = None
    for line in text.splitlines():
        if not line.startswith("|"):
            continue
        cells = [c.strip() for c in line.strip("|").split("|")]
        if cells and cells[0] in ("#", "Item") and set(keys) & set(cells):
            header = cells
            continue
        if header is None or set(cells[0]) <= set("-: "):
            continue
        for k in keys:
            if k in header and header.index(k) < len(cells):
                value = cells[header.index(k)]
                if value.split(" ")[0] in ("todo", "wip", ""):
                    open_items[k].append(" ".join(cells[:2] if header[0] == "#" else cells[:1]))
    return open_items


def table(rows: list, keys: list) -> str:
    head = "| Check | " + " | ".join(keys) + " |\n|---|" + "---|" * len(keys) + "\n"
    return head + "\n".join("| " + " | ".join(r) + " |" for r in rows) + "\n"


def main() -> int:
    keys = ["rune", "cpui", "gpui", "gpui-fast"]
    strict = False
    for arg in sys.argv[1:]:
        if arg.startswith("--keys="):
            keys = [k for k in arg.split("=", 1)[1].split(",") if k]
        elif arg == "--strict":
            strict = True
        elif arg in ("-h", "--help"):
            print(__doc__)
            return 0
        else:
            print(f"unknown argument: {arg}", file=sys.stderr)
            return 2
    keys = [k for k in keys if (ROOT / f"apps/{k}-bench/Cargo.toml").exists()]
    if len(keys) < 2:
        print("need at least two apps to compare", file=sys.stderr)
        return 2

    hard_fail = soft_fail = False
    src = {k: source_text(k) for k in keys}
    print(f"# Parity check: {', '.join(keys)}\n")

    locks = {k: lock_versions(ROOT / f"apps/{k}-bench/Cargo.lock") for k in keys}
    rows = []
    for crate in SHARED_CRATES:
        vers = {k: ",".join(sorted(locks[k].get(crate, []))) or "-" for k in keys}
        present = {v for v in vers.values() if v != "-"}
        if not present:
            continue
        # An app that ships its own (Rune's tray, menus, highlighter) has none: not a difference.
        ok = len(present) == 1
        hard_fail |= not ok
        rows.append([("" if ok else "**DIFF** ") + f"`{crate}`"] + [vers[k] for k in keys])
    print("## Shared crates (resolved versions)\n")
    print(table(rows, keys))

    rows = []
    for name in SHARED_SOURCES:
        want = (ROOT / "shared" / name).read_bytes()
        cells = []
        for k in keys:
            copy = ROOT / f"apps/{k}-bench/src/{name}"
            ok = copy.exists() and copy.read_bytes() == want
            hard_fail |= not ok
            cells.append("ok" if ok else "**missing or differs**")
        rows.append([f"`shared/{name}`"] + cells)
    print("## Shared sources\n")
    print(table(rows, keys))

    def presence(title: str, items: list, hard: bool, quote: bool = True) -> None:
        nonlocal hard_fail, soft_fail
        rows = []
        for item in items:
            needle = f'"{item}' if quote else item
            hits = {k: needle in src[k] for k in keys}
            if all(hits.values()):
                continue
            rows.append([f"`{item}`"] + ["yes" if hits[k] else "**no**" for k in keys])
        print(f"## {title}\n")
        if rows:
            print(table(rows, keys))
            if hard:
                hard_fail = True
            else:
                soft_fail = True
        else:
            print(f"All {len(items)} found in every app.\n")

    presence("CLI flags", FLAGS, hard=True)
    presence("Stdout markers", STDOUT_MARKERS, hard=True, quote=False)
    presence("Scenarios", scenarios(), hard=True)
    presence("Labels (docs/design.md)", labels(), hard=False, quote=False)

    rows = []
    for state in STATES:
        cells = []
        for k in keys:
            have = [t for t in ("light", "dark")
                    if (ROOT / f"docs/screenshots/{k}/{t}/{state}.png").exists()]
            cells.append("both" if len(have) == 2 else (have[0] if have else "**none**"))
        if any(c != "both" for c in cells):
            rows.append([f"`{state}`"] + cells)
    print("## Screenshots\n")
    if rows:
        print(table(rows, keys))
        soft_fail = True
    else:
        print("Every state has a light and a dark screenshot in every app.\n")

    print("## Ledger cells still open\n")
    opened = ledger_open(keys)
    if any(opened.values()):
        for k in keys:
            if opened[k]:
                print(f"- {k}: " + "; ".join(opened[k]))
        print()
        soft_fail = True
    else:
        print("None.\n")

    verdict = "differences found" if hard_fail else "no hard differences"
    print(f"Result: {verdict}" + ("; soft findings above" if soft_fail else "") + ".")
    return 1 if hard_fail or (strict and soft_fail) else 0


if __name__ == "__main__":
    sys.exit(main())
