#!/usr/bin/env bash
# Run one scenario repeatedly under /usr/bin/time to capture peak RSS.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

RUNS="${SCENARIO_RUNS:-20}"
WARMUP="${SCENARIO_WARMUP:-3}"
TIMEOUT="${SCENARIO_TIMEOUT:-300}"
SCENARIOS="idle scroll multiwindow db-load db-search db-write table-sort table-resize sidebar-toggle http-load http-concurrent http-slow update-check tray-anim routes theme-switch textarea-type editor-open editor-type editor-scroll input-latency layout-stress resize images panic-bg csv-load csv-sort md-load md-scroll file-watch chart-stream chart-interact term-flood term-echo term-resize webview"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--runs=N] [--warmup=N] [--timeout=SECONDS] <key> <scenario>

Run apps/<key>-bench/target/release/<key>-bench --scenario=<scenario> N times.
Scenarios: ${SCENARIOS// /, }

Each run is wrapped with /usr/bin/time -l (macOS) to capture peak RSS. For
every scenario, every run (including warm-up) gets a fresh copy of the seed
database via --db=<copy>; the copy is deleted afterwards.

http-* and update-check start scripts/http-server.py on a free port for the
duration of the script (stopped on exit) and pass --http-base=<url>. The HTTP
fixtures (results/tmp/http) are generated when missing. update-check serves a
fresh signed manifest set from scripts/update-fixtures.sh (random key pair per
invocation) and passes --update-url and --update-pubkey; UPDATE_MANIFEST picks
latest (update available, default) or current (up to date). tray-anim runs
with --duration=\$TRAY_ANIM_DURATION (default 60).
chart-stream runs with --duration=\$CHART_STREAM_DURATION (default 60).

Every recorded app line is checked with scripts/check-schema.sh. A line that
fails is still recorded (with "schema_ok": false) and its problems go to the
errors log; the script then exits non-zero.

Output: results/<date>/<key>-<scenario>.jsonl, one line appended per measured run:

  {"key":..., "scenario":..., "run":N, "timestamp":..., "exit_code":0,
   "peak_rss_bytes":..., "peak_footprint_bytes":..., "wall_seconds":...,
   "schema_ok": true, "app": <JSON line printed by the app, unmodified>}

Runs that fail (non-zero exit, timeout, no JSON line) are not appended; their
stderr goes to results/<date>/<key>-<scenario>.errors.log and the script exits
non-zero. Warm-up runs are never recorded.

Options:
  --runs=N          Measured runs (default: \$SCENARIO_RUNS or 20)
  --warmup=N        Warm-up runs (default: \$SCENARIO_WARMUP or 3)
  --timeout=SEC     Kill a run after SEC seconds (default: \$SCENARIO_TIMEOUT or 300)
  -h, --help        Show this help

Environment:
  RESULTS_DIR       Output directory (default: results/<YYYY-MM-DD>)
  SEED_DB           Seed database (default: results/tmp/seed.db, generated
                    with scripts/seed-db.sh when missing)
  UPDATE_MANIFEST   latest or current (update-check only, default: latest)
  TRAY_ANIM_DURATION  Seconds for tray-anim (default: 60)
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
    --timeout=*) TIMEOUT="${arg#*=}" ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) POS+=("$arg") ;;
  esac
done
if [[ ${#POS[@]} -ne 2 ]]; then
  usage >&2
  exit 2
fi
KEY="${POS[0]}"
SCENARIO="${POS[1]}"

require_jq
require_tool perl
[[ -x /usr/bin/time ]] || die "/usr/bin/time not found"
require_pos_int "--runs" "$RUNS"
require_uint "--warmup" "$WARMUP"
require_pos_int "--timeout" "$TIMEOUT"
case " $SCENARIOS " in
  *" $SCENARIO "*) ;;
  *) die "unknown scenario '$SCENARIO' (expected one of: ${SCENARIOS// /, })" ;;
esac
require_app_bin "$KEY"

BIN="$(app_bin "$KEY")"
# Every scenario gets a fresh copy of the seed database: the data grid, sparklines, and charts
# all read from it, and db-write modifies it.
USE_DB=1
require_sqlite3
ensure_seed_db

ensure_results_dir
OUT="$RESULTS_DIR/$KEY-$SCENARIO.jsonl"
ERRLOG="$RESULTS_DIR/$KEY-$SCENARIO.errors.log"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/bench-scenario.XXXXXX")"
SERVER_PID=""
cleanup() {
  if [[ -n "$SERVER_PID" ]]; then
    kill "$SERVER_PID" 2>/dev/null || true
    { wait "$SERVER_PID"; } 2>/dev/null || true
  fi
  rm -rf "$WORK"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# start_server <dir>: serve <dir> on a free local port; sets BASE_URL.
start_server() {
  local dir="$1" port i
  port="$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
  python3 "$ROOT/scripts/http-server.py" "$dir" --port "$port" >"$WORK/server.log" 2>&1 &
  SERVER_PID=$!
  BASE_URL="http://127.0.0.1:$port"
  for ((i = 0; i < 50; i++)); do
    curl -fsS -o /dev/null "$BASE_URL/items.json" 2>/dev/null && return 0
    kill -0 "$SERVER_PID" 2>/dev/null || die "fixture server exited: $(cat "$WORK/server.log")"
    sleep 0.1
  done
  die "fixture server did not answer on $BASE_URL"
}

EXTRA_ARGS=()
case "$SCENARIO" in
  http-* | update-check)
    require_tool python3
    require_tool curl
    HTTP_DIR="$ROOT/results/tmp/http"
    if [[ ! -f "$HTTP_DIR/items.json" || ! -f "$HTTP_DIR/items/100.json" ]]; then
      info "HTTP fixtures missing, generating $HTTP_DIR"
      bash "$ROOT/scripts/http-fixtures.sh" "$HTTP_DIR" >&2
    fi
    if [[ "$SCENARIO" == "update-check" ]]; then
      case "${UPDATE_MANIFEST:-latest}" in
        latest | current) ;;
        *) die "UPDATE_MANIFEST must be latest or current (got '$UPDATE_MANIFEST')" ;;
      esac
      # The manifests embed the server URL, so pick the port first, then generate.
      mkdir -p "$WORK/serve"
      ln -s "$HTTP_DIR/items.json" "$WORK/serve/items.json"
      start_server "$WORK/serve" # serves items.json only until the manifests exist
      fixture_out="$(bash "$ROOT/scripts/update-fixtures.sh" --base-url="$BASE_URL/update" "$WORK/serve/update")" ||
        die "update-fixtures.sh failed"
      pubkey="$(printf '%s\n' "$fixture_out" | sed -n 's/^pubkey=//p' | head -n1)"
      [[ -n "$pubkey" ]] || die "update-fixtures.sh printed no pubkey"
      EXTRA_ARGS+=("--update-url=$BASE_URL/update/${UPDATE_MANIFEST:-latest}.json" "--update-pubkey=$pubkey")
    else
      start_server "$HTTP_DIR"
    fi
    EXTRA_ARGS+=("--http-base=$BASE_URL")
    info "fixture server: $BASE_URL"
    ;;
  tray-anim) EXTRA_ARGS+=("--duration=${TRAY_ANIM_DURATION:-60}") ;;
  chart-stream) EXTRA_ARGS+=("--duration=${CHART_STREAM_DURATION:-60}") ;;
esac

if is_darwin; then
  TIME_FLAG="-l"
else
  TIME_FLAG="-v"
fi

# Results of the last run_once call.
R_EXIT=0
R_RSS="null"
R_FOOTPRINT="null"
R_WALL="null"
R_APP=""
R_ERR=""

# run_once: one execution of the app. Sets the R_* variables; returns non-zero
# if the run is unusable.
run_once() {
  local args=("--scenario=$SCENARIO" ${EXTRA_ARGS[@]+"${EXTRA_ARGS[@]}"})
  local out="$WORK/stdout" err="$WORK/stderr" tfile="$WORK/time" flag="$WORK/timed-out"
  rm -f "$out" "$err" "$tfile" "$flag"
  R_EXIT=0 R_RSS="null" R_FOOTPRINT="null" R_WALL="null" R_APP="" R_ERR=""

  if [[ $USE_DB -eq 1 ]]; then
    cp "$SEED_DB" "$WORK/bench.db"
    args+=("--db=$WORK/bench.db")
  fi

  /usr/bin/time "$TIME_FLAG" -o "$tfile" "$BIN" "${args[@]}" >"$out" 2>"$err" &
  local pid=$!
  (
    sleep "$TIMEOUT"
    # Only act if the run is still going (the parent kills this subshell's
    # sleep on normal exit, which would otherwise look like a timeout).
    kill -0 "$pid" 2>/dev/null || exit 0
    : >"$flag"
    pkill -TERM -P "$pid" 2>/dev/null || true
    kill -TERM "$pid" 2>/dev/null || true
  ) >/dev/null 2>&1 &
  local watchdog=$!

  local rc=0
  # The braces silence bash's "Terminated" job notice after a watchdog kill.
  { wait "$pid"; } 2>/dev/null || rc=$?
  pkill -P "$watchdog" 2>/dev/null || true
  kill "$watchdog" 2>/dev/null || true
  { wait "$watchdog"; } 2>/dev/null || true
  R_EXIT=$rc

  rm -f "$WORK/bench.db" "$WORK/bench.db-wal" "$WORK/bench.db-shm" "$WORK/bench.db-journal"

  if [[ -f "$flag" ]]; then
    R_ERR="timed out after ${TIMEOUT}s"
    return 1
  fi
  if [[ $rc -ne 0 ]]; then
    R_ERR="app exited with status $rc: $(tail -n 5 "$err" | tr '\n' ' ')"
    return 1
  fi

  if is_darwin; then
    R_RSS="$(awk '/maximum resident set size/ {print $1; exit}' "$tfile")"
    R_FOOTPRINT="$(awk '/peak memory footprint/ {print $1; exit}' "$tfile")"
    R_WALL="$(awk '$2 == "real" {print $1; exit}' "$tfile")"
  else
    local kb
    kb="$(awk -F': ' '/Maximum resident set size/ {print $2; exit}' "$tfile")"
    [[ -n "$kb" ]] && R_RSS=$((kb * 1024))
  fi
  R_RSS="${R_RSS:-null}"
  R_FOOTPRINT="${R_FOOTPRINT:-null}"
  R_WALL="${R_WALL:-null}"
  if [[ "$R_RSS" == "null" ]]; then
    R_ERR="could not parse peak RSS from /usr/bin/time output"
    return 1
  fi

  # The metrics are the last stdout line that looks like a JSON object.
  R_APP="$(grep '^{' "$out" | tail -n1 || true)"
  if [[ -z "$R_APP" ]] || ! printf '%s' "$R_APP" | jq -e 'type == "object"' >/dev/null 2>&1; then
    R_ERR="no JSON object line on stdout"
    return 1
  fi
  return 0
}

keep_display_awake
info "$KEY / $SCENARIO: warmup=$WARMUP runs=$RUNS timeout=${TIMEOUT}s -> $OUT"

i=1
while [[ $i -le $WARMUP ]]; do
  info "warm-up $i/$WARMUP"
  run_once || warn "warm-up $i failed: $R_ERR"
  i=$((i + 1))
done

FAILED=0
SCHEMA_BAD=0
i=1
while [[ $i -le $RUNS ]]; do
  info "run $i/$RUNS"
  if run_once; then
    SCHEMA_OK=true
    if ! schema_msgs="$(printf '%s\n' "$R_APP" | bash "$ROOT/scripts/check-schema.sh" - "$SCENARIO" 2>&1)"; then
      SCHEMA_OK=false
      SCHEMA_BAD=$((SCHEMA_BAD + 1))
      warn "run $i: schema check failed (see $ERRLOG)"
      {
        printf '%s run %s: schema check failed\n' "$(iso_now)" "$i"
        printf '%s\n' "$schema_msgs"
      } >>"$ERRLOG"
    fi
    jq -cn \
      --argjson schema_ok "$SCHEMA_OK" \
      --arg key "$KEY" \
      --arg scenario "$SCENARIO" \
      --argjson run "$i" \
      --arg timestamp "$(iso_now)" \
      --argjson exit_code "$R_EXIT" \
      --argjson peak_rss_bytes "$R_RSS" \
      --argjson peak_footprint_bytes "$R_FOOTPRINT" \
      --argjson wall_seconds "$R_WALL" \
      --argjson app "$R_APP" \
      '{key: $key, scenario: $scenario, run: $run, timestamp: $timestamp,
        exit_code: $exit_code, peak_rss_bytes: $peak_rss_bytes,
        peak_footprint_bytes: $peak_footprint_bytes, wall_seconds: $wall_seconds,
        schema_ok: $schema_ok, app: $app}' >>"$OUT"
  else
    warn "run $i failed: $R_ERR"
    {
      printf '%s run %s: %s\n' "$(iso_now)" "$i" "$R_ERR"
      cat "$WORK/stderr" 2>/dev/null || true
    } >>"$ERRLOG"
    FAILED=$((FAILED + 1))
  fi
  i=$((i + 1))
done

[[ $FAILED -eq 0 ]] || die "$FAILED of $RUNS runs failed (see $ERRLOG)"
[[ $SCHEMA_BAD -eq 0 ]] || die "$SCHEMA_BAD of $RUNS runs recorded with invalid schema (see $ERRLOG)"
info "done: $OUT"
