#!/usr/bin/env bash
# Generate deterministic JSON fixtures for the fetch benchmarks from the seed DB.
#
# Usage: scripts/http-fixtures.sh [out-dir]   (default: results/tmp/http)
#
# Output:
#   items.json          first 10,000 rows of `items` as a JSON array (~1 MB)
#   items/<n>.json      100 small objects, rows 1..100 (for concurrent fetches)
#
# Serve with: scripts/http-server.py <out-dir> --port 8787
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

require_sqlite3
require_jq

OUT="${1:-$ROOT/results/tmp/http}"
[[ -f "$SEED_DB" ]] || "$ROOT/scripts/seed-db.sh" "$SEED_DB"

rm -rf "$OUT"
mkdir -p "$OUT/items"

sqlite3 -json "$SEED_DB" \
  "SELECT id, name, category, price, created_at FROM items ORDER BY id LIMIT 10000;" \
  | jq -c '.' > "$OUT/items.json"

sqlite3 -json "$SEED_DB" \
  "SELECT id, name, category, price, created_at FROM items ORDER BY id LIMIT 100;" \
  | jq -c '.[]' | {
    n=1
    while IFS= read -r row; do
      printf '%s\n' "$row" > "$OUT/items/$n.json"
      n=$((n + 1))
    done
  }

count="$(jq 'length' "$OUT/items.json")"
[[ "$count" == "10000" ]] || die "expected 10000 rows in items.json, got $count"
info "wrote $OUT (items.json: $(wc -c < "$OUT/items.json" | tr -d ' ') bytes, 100 small files)"
