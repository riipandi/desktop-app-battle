#!/usr/bin/env bash
# Run machine-info and every benchmark script for the given apps.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

SCRIPTS="$ROOT/scripts"
ALL_KEYS="rune cpui gpui gpui-fast"
ALL_SCENARIOS="idle scroll multiwindow db-load db-search db-write table-sort table-resize sidebar-toggle http-load http-concurrent http-slow update-check tray-anim"
PHASE2_SCENARIOS="routes theme-switch textarea-type editor-open editor-type editor-scroll input-latency layout-stress resize images panic-bg csv-load csv-sort md-load md-scroll file-watch chart-stream chart-interact term-flood term-echo term-resize webview"
SKIP_BUILD=0
WITH_SOAK=0
SOAK_DURATION="${SOAK_DURATION:-3600}"
SCENARIO_LIST="$ALL_SCENARIOS"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--skip-build] [--with-soak] [--scenarios=a,b,...] [key...]

Run, in order:
  machine-info.sh -> results/<date>/machine.txt
  fixtures: seed database, HTTP, editor, image, and file fixtures (only the ones missing
            under results/tmp/)
and then for each key (default: $ALL_KEYS):
  bench-audit.sh and project-health.sh (need no build; the latter needs gh login and network),
  bench-build.sh, bench-test.sh, bench-iterate.sh, bench-size.sh, bench-startup.sh, and bench-scenario.sh for
  each scenario (default: ${ALL_SCENARIOS// /, }), then with --with-soak bench-soak.sh

A key whose apps/<key>-bench directory is missing is skipped with a warning.
A failing step is recorded and the run continues; the exit status is non-zero
if any step failed. If bench-build fails, the remaining steps for that key are
skipped. All steps write into the same results/<date>/ directory.

bench-build.sh does a cargo clean first, which deletes the app's target
directory; it is rebuilt before the other steps run.

Options:
  --skip-build           Skip bench-build.sh (the release binary must exist)
  --with-soak            Also run bench-soak.sh per key; off by default because the full
                         test takes about one hour per key (duration: \$SOAK_DURATION, 3600 s)
  --scenarios=LIST       Comma-separated scenarios to run
  -h, --help             Show this help

Environment (forwarded to the individual scripts):
  RESULTS_DIR, SEED_DB, STARTUP_RUNS (20), STARTUP_WARMUP (3), SCENARIO_RUNS (20),
  SCENARIO_WARMUP (3), SCENARIO_TIMEOUT (300), INCR_RUNS (3), SOAK_DURATION (3600)

Requires hyperfine (brew install hyperfine), jq and sqlite3.
USAGE
}

KEYS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    --skip-build) SKIP_BUILD=1 ;;
    --with-soak) WITH_SOAK=1 ;;
    --scenarios=*) SCENARIO_LIST="$(printf '%s' "${arg#*=}" | tr ',' ' ')" ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *)
      validate_key "$arg"
      KEYS+=("$arg")
      ;;
  esac
done
if [[ ${#KEYS[@]} -eq 0 ]]; then
  # shellcheck disable=SC2206
  KEYS=($ALL_KEYS)
fi

# Fail early, before any long build.
require_hyperfine
require_jq
require_sqlite3
require_tool cargo "Install the Rust toolchain with rustup."
for sc in $SCENARIO_LIST; do
  case " $ALL_SCENARIOS $PHASE2_SCENARIOS " in
    *" $sc "*) ;;
    *) die "unknown scenario '$sc' (expected one of: ${ALL_SCENARIOS// /, }, ${PHASE2_SCENARIOS// /, })" ;;
  esac
done

export RESULTS_DIR
ensure_results_dir
info "results directory: $RESULTS_DIR"

FAILURES=()

# run_step <label> <script> [args...]
run_step() {
  local label="$1" script="$2"
  shift 2
  info "=== $label ==="
  if bash "$SCRIPTS/$script" "$@"; then
    return 0
  fi
  warn "step failed: $label"
  FAILURES+=("$label")
  return 1
}

run_step "machine-info" machine-info.sh "$RESULTS_DIR/machine.txt" || true

# Fixtures are deterministic; generate only what is missing so a running fixture
# server is not disturbed.
TMP="$ROOT/results/tmp"
[[ -f "$SEED_DB" ]] || run_step "fixtures/seed" seed-db.sh "$SEED_DB" || true
[[ -f "$TMP/http/items.json" ]] || run_step "fixtures/http" http-fixtures.sh "$TMP/http" || true
[[ -f "$TMP/editor/sample.rs" && -f "$TMP/editor/plain.txt" ]] ||
  run_step "fixtures/editor" editor-fixtures.sh "$TMP/editor" || true
[[ -f "$TMP/images/thumb_0999.png" ]] || run_step "fixtures/images" image-fixtures.sh "$TMP/images" || true
[[ -f "$TMP/files/doc.md" && -f "$TMP/files/data.csv" ]] ||
  run_step "fixtures/files" file-fixtures.sh "$TMP/files" || true

for key in "${KEYS[@]}"; do
  if [[ ! -d "$(app_dir "$key")" ]]; then
    warn "apps/$key-bench not found; skipping $key"
    continue
  fi

  run_step "$key/audit" bench-audit.sh "$key" || true
  run_step "$key/health" project-health.sh "$key" || true

  if [[ $SKIP_BUILD -eq 0 ]]; then
    if ! run_step "$key/build" bench-build.sh "$key"; then
      warn "build failed; skipping remaining steps for $key"
      continue
    fi
  fi

  run_step "$key/test" bench-test.sh "$key" || true
  run_step "$key/iterate" bench-iterate.sh "$key" || true
  run_step "$key/size" bench-size.sh "$key" || true
  run_step "$key/startup" bench-startup.sh "$key" || true
  for sc in $SCENARIO_LIST; do
    run_step "$key/$sc" bench-scenario.sh "$key" "$sc" || true
  done
  if [[ $WITH_SOAK -eq 1 ]]; then
    run_step "$key/soak" bench-soak.sh --duration="$SOAK_DURATION" "$key" || true
  fi
done

if [[ ${#FAILURES[@]} -gt 0 ]]; then
  warn "${#FAILURES[@]} step(s) failed:"
  for f in "${FAILURES[@]}"; do
    printf '  - %s\n' "$f" >&2
  done
  exit 1
fi
info "all steps finished; results in $RESULTS_DIR"
