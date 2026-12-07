#!/usr/bin/env python3
"""Summarize one results/<date>/ folder as Markdown tables, for writing a report.

Usage: scripts/summarize-results.py <results dir> [--keys=rune,cpui,gpui,gpui-fast] [--fields=a,b]

For every scenario (<key>-<scenario>.jsonl) it prints one table: a row per numeric field the app
reported, a column per framework, each cell "median (p95)" over the recorded runs, plus the run
count and the peak RSS measured outside the app. Startup gets its own table from
<key>-startup.json (hyperfine) and <key>-startup.csv (first frame). Arrays and strings are
skipped. --fields keeps only the named fields. Each table names its raw files, so a report can
link every number.

Percentiles use the nearest-rank method on the run values. With fewer than 5 runs the p95 is
left out, because it would only repeat the maximum.
"""

import json
import math
import pathlib
import statistics
import sys


def pct(values: list, p: float) -> float:
    ordered = sorted(values)
    rank = max(1, math.ceil(p / 100 * len(ordered)))
    return ordered[rank - 1]


def fmt(value: float) -> str:
    if abs(value) >= 1e6:
        return f"{value / 1e6:.1f} M"
    if abs(value) >= 100:
        return f"{value:.0f}"
    return f"{value:.2f}".rstrip("0").rstrip(".")


def cell(values: list) -> str:
    if not values:
        return "-"
    out = fmt(statistics.median(values))
    if len(values) >= 5:
        out += f" ({fmt(pct(values, 95))})"
    return out


def main() -> int:
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    opts = dict(a[2:].split("=", 1) for a in sys.argv[1:] if a.startswith("--") and "=" in a)
    if any(a in ("-h", "--help") for a in sys.argv[1:]) or len(args) != 1:
        print(__doc__)
        return 0 if args else 2
    root = pathlib.Path(args[0])
    if not root.is_dir():
        print(f"not a directory: {root}", file=sys.stderr)
        return 2
    keys = opts.get("keys", "rune,cpui,gpui,gpui-fast").split(",")
    only = set(opts["fields"].split(",")) if "fields" in opts else None

    print(f"# Summary of `{root}`\n")
    print("Cells: median (p95) over the recorded runs; p95 only with 5 or more runs.\n")

    rows = []
    sources = []
    for k in keys:
        hf = root / f"{k}-startup.json"
        csv = root / f"{k}-startup.csv"
        wall = first = None
        if hf.exists():
            result = json.loads(hf.read_text())["results"][0]
            if "times" in result:  # hyperfine 1.x
                wall = [t * 1000 for t in result["times"]]
            else:  # hyperfine 2.x: one object per run
                wall = [m["time_wall_clock"]["value"] * 1000 for m in result["measurements"]]
            sources.append(hf.name)
        if csv.exists():
            lines = csv.read_text().splitlines()[1:]
            first = [float(line.split(",")[2]) for line in lines if line.count(",") >= 2]
            sources.append(csv.name)
        rows.append((k, first, wall))
    if sources:
        print("## Startup\n")
        print("| Metric | " + " | ".join(keys) + " |")
        print("|---|" + "---|" * len(keys))
        print("| First frame from process start (ms) | "
              + " | ".join(cell(r[1] or []) for r in rows) + " |")
        print("| Launch to exit, hyperfine (ms) | "
              + " | ".join(cell(r[2] or []) for r in rows) + " |")
        print(f"\nRaw: {', '.join(f'`{s}`' for s in sources)}\n")

    scenarios = sorted({p.name.split("-", 1)[1][: -len(".jsonl")]
                        for k in keys for p in root.glob(f"{k}-*.jsonl")})
    for scenario in scenarios:
        runs = {}
        for k in keys:
            path = root / f"{k}-{scenario}.jsonl"
            if path.exists():
                runs[k] = [json.loads(line) for line in path.read_text().splitlines() if line.strip()]
        fields: list = []
        for lines in runs.values():
            for line in lines:
                for name, value in line.get("app", {}).items():
                    if isinstance(value, (int, float)) and not isinstance(value, bool):
                        if name not in fields and name != "schema" and (only is None or name in only):
                            fields.append(name)
        print(f"## `{scenario}`\n")
        print("| Field | " + " | ".join(keys) + " |")
        print("|---|" + "---|" * len(keys))
        print("| runs | " + " | ".join(str(len(runs.get(k, []))) for k in keys) + " |")
        for name in fields:
            vals = []
            for k in keys:
                vs = [line["app"][name] for line in runs.get(k, [])
                      if isinstance(line.get("app", {}).get(name), (int, float))]
                vals.append(cell(vs))
            print(f"| `{name}` | " + " | ".join(vals) + " |")
        rss = [cell([line["peak_rss_bytes"] for line in runs.get(k, [])
                     if isinstance(line.get("peak_rss_bytes"), (int, float))]) for k in keys]
        print("| peak RSS, outside (bytes) | " + " | ".join(rss) + " |")
        files = ", ".join(f"`{k}-{scenario}.jsonl`" for k in keys if k in runs)
        print(f"\nRaw: {files}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
