#!/usr/bin/env bash
# Cold start: hyperfine over --exit-after-first-frame, plus the app's own
# FIRST_FRAME_MS values.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

RUNS="${STARTUP_RUNS:-20}"
WARMUP="${STARTUP_WARMUP:-3}"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--runs=N] [--warmup=N] <key>

Measure cold start of apps/<key>-bench/target/release/<key>-bench with
--exit-after-first-frame.

  1. hyperfine (--warmup, --runs) -> results/<date>/<key>-startup.json
     (process launch to exit, measured from outside)
  2. A second loop with the same warm-up and run counts collects the
     FIRST_FRAME_MS=<n> line the app prints
     -> results/<date>/<key>-startup.csv (columns: key,run,first_frame_ms)

Options:
  --runs=N     Measured runs (default: \$STARTUP_RUNS or 20)
  --warmup=N   Warm-up runs, not recorded (default: \$STARTUP_WARMUP or 3)
  -h, --help   Show this help

Environment:
  RESULTS_DIR  Output directory (default: results/<YYYY-MM-DD>)

Requires hyperfine (brew install hyperfine) and jq. The app needs a window
server, so run it from a logged-in desktop session.
USAGE
}

POS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    --runs=*) RUNS="${arg#*=}" ;;
    --warmup=*) WARMUP="${arg#*=}" ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) POS+=("$arg") ;;
  esac
done
if [[ ${#POS[@]} -ne 1 ]]; then
  usage >&2
  exit 2
fi
KEY="${POS[0]}"

require_hyperfine
require_jq
require_pos_int "--runs" "$RUNS"
require_uint "--warmup" "$WARMUP"
require_app_bin "$KEY"

BIN="$(app_bin "$KEY")"
ensure_results_dir
JSON="$RESULTS_DIR/$KEY-startup.json"
CSV="$RESULTS_DIR/$KEY-startup.csv"

info "hyperfine: $KEY, warmup=$WARMUP runs=$RUNS"
hyperfine \
  --warmup "$WARMUP" \
  --runs "$RUNS" \
  --shell=none \
  --command-name "$KEY" \
  --export-json "$JSON" \
  "'$BIN' --exit-after-first-frame"
info "wrote $JSON"

# first_frame_once: run the app once, print the FIRST_FRAME_MS value (or nothing).
first_frame_once() {
  local out
  out="$("$BIN" --exit-after-first-frame 2>/dev/null)" || return 1
  printf '%s\n' "$out" | grep -E '^FIRST_FRAME_MS=' | tail -n1 | cut -d= -f2 | tr -d '[:space:]'
}

info "FIRST_FRAME_MS: $KEY, warmup=$WARMUP runs=$RUNS"
i=0
while [[ $i -lt $WARMUP ]]; do
  first_frame_once >/dev/null || true
  i=$((i + 1))
done

echo "key,run,first_frame_ms" >"$CSV"
FAILED=0
i=1
while [[ $i -le $RUNS ]]; do
  value="$(first_frame_once || true)"
  if [[ "$value" =~ ^[0-9]+(\.[0-9]+)?$ ]]; then
    echo "$KEY,$i,$value" >>"$CSV"
  else
    warn "run $i: no valid FIRST_FRAME_MS in app output (got '${value}')"
    echo "$KEY,$i," >>"$CSV"
    FAILED=$((FAILED + 1))
  fi
  i=$((i + 1))
done
info "wrote $CSV"

[[ $FAILED -eq 0 ]] || die "$FAILED of $RUNS runs produced no FIRST_FRAME_MS"
