#!/usr/bin/env bash
# Test build time and test run time (release) for one app.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

RUNS="${TEST_RUNS:-5}"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--runs=N] <key>

Measure tests of apps/<key>-bench (release profile):

  1. cargo build --release (not timed; makes sure the app itself is built)
  2. cargo test --release --no-run                  -> test_build_ms
  3. cargo test --release, N times                  -> test_run_ms[]
     plus passed / failed / ignored counts from the last run

If results/<date>/<key>-build.json exists, total_ms = clean_build_ms +
test_build_ms + median test_run_ms is added ("build + test from scratch").

Output: results/<date>/<key>-test.json and results/<date>/<key>-test.log.

Options:
  --runs=N     Test runs to time (default: \$TEST_RUNS or 5)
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
    --runs=*) RUNS="${arg#*=}" ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) POS+=("$arg") ;;
  esac
done
if [[ ${#POS[@]} -ne 1 ]]; then
  usage >&2
  exit 2
fi
KEY="${POS[0]}"

require_jq
require_tool cargo "Install the Rust toolchain with rustup."
require_pos_int "--runs" "$RUNS"
require_app_dir "$KEY"

DIR="$(app_dir "$KEY")"
[[ -f "$DIR/Cargo.toml" ]] || die "$DIR/Cargo.toml not found"

ensure_results_dir
OUT="$RESULTS_DIR/$KEY-test.json"
LOG="$RESULTS_DIR/$KEY-test.log"
: >"$LOG"

info "$KEY: cargo build --release (untimed)"
(cd "$DIR" && cargo build --release) >>"$LOG" 2>&1 || die "build failed (see $LOG)"

info "$KEY: cargo test --release --no-run"
printf '\n===== test build =====\n' >>"$LOG"
start="$(now_ms)"
(cd "$DIR" && cargo test --release --no-run) >>"$LOG" 2>&1 || die "test build failed (see $LOG)"
TEST_BUILD_MS=$(($(now_ms) - start))
info "test build: ${TEST_BUILD_MS} ms"

RUN_LIST=""
LAST_RUN="$(mktemp)"
trap 'rm -f "$LAST_RUN"' EXIT
STATUS=0
i=1
while [[ $i -le $RUNS ]]; do
  printf '\n===== test run %d =====\n' "$i" >>"$LOG"
  start="$(now_ms)"
  if (cd "$DIR" && cargo test --release) >"$LAST_RUN" 2>&1; then :; else STATUS=$?; fi
  ms=$(($(now_ms) - start))
  cat "$LAST_RUN" >>"$LOG"
  info "test run $i/$RUNS: ${ms} ms (exit $STATUS)"
  RUN_LIST="${RUN_LIST:+$RUN_LIST,}$ms"
  i=$((i + 1))
done

# Sum the "test result:" lines of every test binary in the last run.
sum_field() {
  grep -Eo "[0-9]+ $1" "$LAST_RUN" | awk '{s += $1} END {print s + 0}'
}
PASSED="$(sum_field passed)"
FAILED="$(sum_field failed)"
IGNORED="$(sum_field ignored)"

BUILD_JSON="$RESULTS_DIR/$KEY-build.json"
CLEAN_MS="null"
[[ -f "$BUILD_JSON" ]] && CLEAN_MS="$(jq '.clean_build_ms' "$BUILD_JSON")"

jq -n \
  --arg key "$KEY" \
  --arg timestamp "$(iso_now)" \
  --argjson test_build_ms "$TEST_BUILD_MS" \
  --argjson test_run_ms "[$RUN_LIST]" \
  --argjson passed "$PASSED" --argjson failed "$FAILED" --argjson ignored "$IGNORED" \
  --argjson exit_status "$STATUS" \
  --argjson clean_build_ms "$CLEAN_MS" \
  'def median: sort | if length % 2 == 1 then .[length / 2 | floor]
      else (.[length / 2 - 1] + .[length / 2]) / 2 end;
   {key: $key, timestamp: $timestamp, command: "cargo test --release",
    test_build_ms: $test_build_ms, test_run_ms: $test_run_ms,
    test_run_median_ms: ($test_run_ms | median),
    passed: $passed, failed: $failed, ignored: $ignored, exit_status: $exit_status,
    clean_build_ms: $clean_build_ms,
    total_ms: (if $clean_build_ms == null then null
      else $clean_build_ms + $test_build_ms + ($test_run_ms | median) end)}' >"$OUT"

info "wrote $OUT"
[[ $STATUS -eq 0 ]] || die "cargo test exited with $STATUS (see $LOG)"
