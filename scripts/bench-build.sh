#!/usr/bin/env bash
# Clean and incremental release build time for one app.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

INCR_RUNS="${INCR_RUNS:-3}"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--incremental-runs=N] <key>

Measure build time of apps/<key>-bench:

  1. cargo fetch (not timed, so downloads do not count)
  2. cargo clean, then cargo build --release  -> clean_build_ms
  3. touch src/main.rs, then cargo build --release, N times
                                              -> incremental_build_ms[]

WARNING: step 2 deletes apps/<key>-bench/target (including any .app built
there). The release binary is rebuilt, so it exists again afterwards.

Output: results/<date>/<key>-build.json (times in milliseconds) and the full
cargo output in results/<date>/<key>-build.log.

Options:
  --incremental-runs=N   Incremental builds to time (default: \$INCR_RUNS or 3)
  -h, --help             Show this help

Environment:
  RESULTS_DIR  Output directory (default: results/<YYYY-MM-DD>)
USAGE
}

POS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    --incremental-runs=*) INCR_RUNS="${arg#*=}" ;;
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
require_tool rustc "Install the Rust toolchain with rustup."
require_tool perl
require_pos_int "--incremental-runs" "$INCR_RUNS"
require_app_dir "$KEY"

DIR="$(app_dir "$KEY")"
[[ -f "$DIR/Cargo.toml" ]] || die "$DIR/Cargo.toml not found"
[[ -f "$DIR/src/main.rs" ]] || die "$DIR/src/main.rs not found"

ensure_results_dir
OUT="$RESULTS_DIR/$KEY-build.json"
LOG="$RESULTS_DIR/$KEY-build.log"
: >"$LOG"

# timed_build <label>: run cargo build --release, print elapsed ms on stdout.
timed_build() {
  local label="$1" start end
  {
    printf '\n===== %s =====\n' "$label"
  } >>"$LOG"
  start="$(now_ms)"
  if ! (cd "$DIR" && cargo build --release) >>"$LOG" 2>&1; then
    tail -n 30 "$LOG" >&2
    die "cargo build failed during '$label' (full log: $LOG)"
  fi
  end="$(now_ms)"
  echo $((end - start))
}

info "$KEY: cargo fetch"
(cd "$DIR" && cargo fetch) >>"$LOG" 2>&1 || die "cargo fetch failed (see $LOG)"

info "$KEY: cargo clean"
(cd "$DIR" && cargo clean) >>"$LOG" 2>&1 || die "cargo clean failed (see $LOG)"

info "$KEY: clean release build"
CLEAN_MS="$(timed_build "clean release build")"
info "clean build: ${CLEAN_MS} ms"

INCR_LIST=""
i=1
while [[ $i -le $INCR_RUNS ]]; do
  touch "$DIR/src/main.rs"
  ms="$(timed_build "incremental build $i (touch src/main.rs)")"
  info "incremental build $i/$INCR_RUNS: ${ms} ms"
  INCR_LIST="${INCR_LIST:+$INCR_LIST,}$ms"
  i=$((i + 1))
done

jq -n \
  --arg key "$KEY" \
  --arg timestamp "$(iso_now)" \
  --arg rustc "$(cd "$ROOT" && rustc -V)" \
  --arg cargo "$(cd "$ROOT" && cargo -V)" \
  --argjson clean_build_ms "$CLEAN_MS" \
  --argjson incremental_build_ms "[$INCR_LIST]" \
  '{key: $key, timestamp: $timestamp, rustc: $rustc, cargo: $cargo,
    command: "cargo build --release",
    clean_build_ms: $clean_build_ms,
    incremental_change: "touch src/main.rs",
    incremental_build_ms: $incremental_build_ms,
    incremental_median_ms: ($incremental_build_ms | sort
      | if length % 2 == 1 then .[length / 2 | floor]
        else (.[length / 2 - 1] + .[length / 2]) / 2 end)}' >"$OUT"

info "wrote $OUT"
