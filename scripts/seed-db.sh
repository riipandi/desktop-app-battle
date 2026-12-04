#!/usr/bin/env bash
# Deterministic seed database for the SQLite benchmarks.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

ROWS=100000

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME <out.db>

Create a deterministic SQLite database with the sqlite3 CLI:

  items(id INTEGER PRIMARY KEY, name TEXT, category TEXT, price REAL, created_at TEXT)

  - $ROWS rows from a recursive CTE; every column is a fixed formula of the
    row number, so there is no randomness and every run produces the same data
  - index idx_items_name on items(name)
  metrics(series, t, value)   4 series x 20,000 points for charts and sparklines
  points(id, x, y, category)  100,000 points for the scatter plot

An existing <out.db> is replaced. The file is built under a temporary name and
moved into place only after the row count and index are verified.

Options:
  -h, --help   Show this help
USAGE
}

POS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) POS+=("$arg") ;;
  esac
done
if [[ ${#POS[@]} -ne 1 ]]; then
  usage >&2
  exit 2
fi
OUT="${POS[0]}"

require_sqlite3

mkdir -p "$(dirname "$OUT")"
TMP="$(mktemp "$OUT.tmp.XXXXXX")"
trap 'rm -f "$TMP" "$TMP-journal"' EXIT

sqlite3 -bail "$TMP" <<SQL
PRAGMA page_size = 4096;
BEGIN;
CREATE TABLE items (
  id         INTEGER PRIMARY KEY,
  name       TEXT,
  category   TEXT,
  price      REAL,
  created_at TEXT
);
WITH RECURSIVE
  seq(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < $ROWS),
  words(i, w) AS (VALUES
    (0, 'alpha'), (1, 'bravo'), (2, 'charlie'), (3, 'delta'), (4, 'echo'),
    (5, 'foxtrot'), (6, 'golf'), (7, 'hotel'), (8, 'india'), (9, 'juliet')),
  cats(i, c) AS (VALUES
    (0, 'books'), (1, 'games'), (2, 'garden'), (3, 'groceries'),
    (4, 'music'), (5, 'office'), (6, 'sports'), (7, 'tools'))
INSERT INTO items (id, name, category, price, created_at)
SELECT
  n,
  w || '-' || printf('%06d', n),
  c,
  round(1 + ((n * 7919) % 99900) / 100.0, 2),
  datetime('2024-01-01 00:00:00', '+' || ((n * 7919) % 31536000) || ' seconds')
FROM seq
JOIN words ON words.i = n % 10
JOIN cats ON cats.i = (n / 10) % 8
ORDER BY n;
CREATE INDEX idx_items_name ON items(name);
-- Time series for the charts and sparklines: 4 series x 20,000 points. Apps read the first
-- 10,000 per series as history and stream the rest at 60 points/s to simulate live data.
CREATE TABLE metrics (
  series INTEGER NOT NULL,
  t      INTEGER NOT NULL,
  value  REAL NOT NULL,
  PRIMARY KEY (series, t)
) WITHOUT ROWID;
WITH RECURSIVE
  ts(t) AS (SELECT 0 UNION ALL SELECT t + 1 FROM ts WHERE t < 19999),
  ss(s) AS (VALUES (0), (1), (2), (3))
INSERT INTO metrics (series, t, value)
SELECT s, t,
  round(50 + 30 * sin(t / (50.0 + s * 13)) + 10 * sin(t / 7.0 + s)
        + ((t * 7919 + s * 104729) % 1000) / 100.0 - 5, 3)
FROM ss, ts
ORDER BY s, t;
-- Scatter plot data: 100,000 points in 8 categories.
CREATE TABLE points (
  id       INTEGER PRIMARY KEY,
  x        REAL NOT NULL,
  y        REAL NOT NULL,
  category TEXT NOT NULL
);
WITH RECURSIVE
  seq(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 100000),
  cats(i, c) AS (VALUES
    (0, 'books'), (1, 'games'), (2, 'garden'), (3, 'groceries'),
    (4, 'music'), (5, 'office'), (6, 'sports'), (7, 'tools'))
INSERT INTO points (id, x, y, category)
SELECT n,
  round(((n * 7919) % 100000) / 1000.0, 3),
  round(50 + 40 * sin(((n * 7919) % 100000) / 10000.0) + ((n * 104729) % 2000) / 100.0 - 10, 3),
  c
FROM seq JOIN cats ON cats.i = n % 8
ORDER BY n;
COMMIT;
SQL

COUNT="$(sqlite3 "$TMP" 'SELECT count(*) FROM items;')"
[[ "$COUNT" == "$ROWS" ]] || die "expected $ROWS rows, got $COUNT"
[[ "$(sqlite3 "$TMP" 'SELECT count(*) FROM metrics;')" == "80000" ]] || die "expected 80000 metrics rows"
[[ "$(sqlite3 "$TMP" 'SELECT count(*) FROM points;')" == "100000" ]] || die "expected 100000 points rows"
IDX="$(sqlite3 "$TMP" "SELECT count(*) FROM sqlite_master WHERE type='index' AND name='idx_items_name';")"
[[ "$IDX" == "1" ]] || die "index idx_items_name is missing"
CHECK="$(sqlite3 "$TMP" 'PRAGMA integrity_check;')"
[[ "$CHECK" == "ok" ]] || die "integrity_check failed: $CHECK"

rm -f "$OUT-journal"
chmod 644 "$TMP"
mv -f "$TMP" "$OUT"
trap - EXIT

if command -v shasum >/dev/null 2>&1; then
  SUM="$(shasum -a 256 "$OUT" | cut -d' ' -f1)"
elif command -v sha256sum >/dev/null 2>&1; then
  SUM="$(sha256sum "$OUT" | cut -d' ' -f1)"
else
  SUM="unavailable"
fi

echo "wrote $OUT"
echo "rows=$COUNT size_bytes=$(file_size "$OUT") sqlite=$(sqlite3 --version | cut -d' ' -f1) sha256=$SUM"
