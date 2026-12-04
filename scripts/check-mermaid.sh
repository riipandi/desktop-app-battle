#!/usr/bin/env bash
# Parse every ```mermaid block in the given Markdown files (default: all tracked *.md) with
# mermaid 11, so a broken diagram is caught before it reaches GitHub.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  echo "Usage: $SCRIPT_NAME [file.md...]   (default: every tracked .md file)"
  exit 0
fi

require_tool bun "Install it from https://bun.sh (or use node + npm with the same packages)."
require_tool python3

CACHE="$ROOT/results/tmp/mermaid-check"
mkdir -p "$CACHE"
if [[ ! -d "$CACHE/node_modules/mermaid" ]]; then
  info "installing mermaid and jsdom into $CACHE"
  (cd "$CACHE" && bun add mermaid@11 jsdom >/dev/null)
fi
cp "$ROOT/scripts/mermaid-check/check.mjs" "$CACHE/check.mjs"

FILES=("$@")
if [[ ${#FILES[@]} -eq 0 ]]; then
  while IFS= read -r f; do FILES+=("$ROOT/$f"); done < <(cd "$ROOT" && git ls-files '*.md')
fi

BLOCKS="$(mktemp -d)"
trap 'rm -rf "$BLOCKS"' EXIT
python3 -I - "$BLOCKS" "${FILES[@]}" <<'PY'
import re, sys, os
out = sys.argv[1]
n = 0
for path in sys.argv[2:]:
    for i, m in enumerate(re.finditer(r"```mermaid\n(.*?)```", open(path, encoding="utf-8").read(), re.S)):
        n += 1
        name = os.path.relpath(path).replace("/", "__") + f".{i + 1}.mmd"
        with open(os.path.join(out, name), "w", encoding="utf-8") as f:
            f.write(m.group(1))
print(f"{n} mermaid blocks", file=sys.stderr)
PY
shopt -s nullglob
blocks=("$BLOCKS"/*.mmd)
[[ ${#blocks[@]} -gt 0 ]] || { info "no mermaid blocks found"; exit 0; }
(cd "$CACHE" && bun check.mjs "${blocks[@]}")
