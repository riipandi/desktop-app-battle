#!/usr/bin/env bash
# Edit-to-screen time without hot reload: debug incremental build + launch to first frame.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

RUNS="${ITERATE_RUNS:-5}"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--runs=N] <key>

Simulates the developer loop for apps/<key>-bench in the debug profile:

  touch src/main.rs -> cargo build -> launch with --exit-after-first-frame

and records, per run, build_ms, launch_ms (wall time of the launch) and
first_frame_ms (from the app), plus loop_ms = build_ms + launch_ms.
This is the baseline to compare against the framework's hot reload, which
is timed by hand and recorded in docs/research/<key>.md (see docs/criteria.md).

Output: results/<date>/<key>-iterate.json and results/<date>/<key>-iterate.log.

Options:
  --runs=N     Loops to time (default: \$ITERATE_RUNS or 5)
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
BIN="$DIR/target/debug/$KEY-bench"
[[ -f "$DIR/src/main.rs" ]] || die "$DIR/src/main.rs not found"

ensure_results_dir
OUT="$RESULTS_DIR/$KEY-iterate.json"
LOG="$RESULTS_DIR/$KEY-iterate.log"
: >"$LOG"

info "$KEY: warm debug build (untimed)"
(cd "$DIR" && cargo build) >>"$LOG" 2>&1 || die "debug build failed (see $LOG)"

ROWS=""
i=1
while [[ $i -le $RUNS ]]; do
  touch "$DIR/src/main.rs"
  printf '\n===== loop %d =====\n' "$i" >>"$LOG"
  start="$(now_ms)"
  (cd "$DIR" && cargo build) >>"$LOG" 2>&1 || die "debug build failed (see $LOG)"
  mid="$(now_ms)"
  out="$(with_timeout 60 "$BIN" --exit-after-first-frame 2>>"$LOG")" ||
    die "app failed to launch or drew no frame within 60 s (KI-154; see $LOG)"
  end="$(now_ms)"
  ff="$(printf '%s\n' "$out" | sed -n 's/^FIRST_FRAME_MS=\([0-9.]*\).*/\1/p' | head -n1)"
  [[ -n "$ff" ]] || ff="null"
  row="$(jq -n --argjson run "$i" --argjson b $((mid - start)) --argjson l $((end - mid)) \
    --argjson ff "$ff" '{run: $run, build_ms: $b, launch_ms: $l, first_frame_ms: $ff,
      loop_ms: ($b + $l)}')"
  info "loop $i/$RUNS: build $((mid - start)) ms, launch $((end - mid)) ms"
  ROWS="${ROWS:+$ROWS,}$row"
  i=$((i + 1))
done

jq -n --arg key "$KEY" --arg timestamp "$(iso_now)" --argjson runs "[$ROWS]" \
  'def median: sort | if length % 2 == 1 then .[length / 2 | floor]
      else (.[length / 2 - 1] + .[length / 2]) / 2 end;
   {key: $key, timestamp: $timestamp, profile: "debug",
    change: "touch src/main.rs", runs: $runs,
    loop_median_ms: ([$runs[].loop_ms] | median),
    build_median_ms: ([$runs[].build_ms] | median)}' >"$OUT"

info "wrote $OUT"
