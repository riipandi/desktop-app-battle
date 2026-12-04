#!/usr/bin/env bash
# Soak test: sample RSS and open file count of one bench app over a long run.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

DURATION=3600
INTERVAL=10
MAX_WAIT=1800
FORCE_PLAIN=0

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--duration=SECONDS] [--interval=SECONDS] [--max-wait=SECONDS] [--plain] <key>

Launch apps/<key>-bench/target/release/<key>-bench and sample its memory and handles.

Mode (decided automatically, override with --plain):
  soak    the binary supports it: run with --scenario=soak --duration=<D>. The app opens
          and closes a child window 1,000 times, then idles for D seconds, then exits
          and prints its metrics as one JSON line. Sampling stops when the app exits.
  plain   no soak scenario (or --plain): start the app with no scenario flags and sample
          for D seconds, then stop it with SIGTERM. The 1,000 open/close cycles are not
          exercised; the record says so (mode = "plain").

Support is detected by looking for the string "soak" in the binary; if the app exits
within 3 seconds after being started with --scenario=soak, the script falls back to plain.

Every INTERVAL seconds (default 10) it records, for the PID from the app's PID=<pid> line:
  RSS in KiB (ps -o rss=) and the open file count (lsof -p <pid>, header excluded).

Output (RESULTS_DIR, default results/<date>/):
  <key>-soak.csv    timestamp,elapsed_s,rss_kb,open_files
  <key>-soak.json   mode, duration, samples, start/end/max RSS, growth (absolute and percent,
                    whole run and second half only), start/end/max open files, app exit
                    code, and the app's own JSON line when it printed one

Options:
  --duration=SEC    Idle time in seconds (default 3600; the full test is 1 hour)
  --interval=SEC    Sampling interval in seconds (default 10)
  --max-wait=SEC    Soak mode only: extra time allowed for the open/close phase before the
                    app is killed (default 1800; total limit is duration + max-wait)
  --plain           Do not use --scenario=soak even if the binary supports it
  -h, --help        Show this help

Run it alone, on AC power, never in parallel with builds or other measurements. A one-hour
run takes one hour; use --duration=60 for a smoke test.
USAGE
}

POS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    --duration=*) DURATION="${arg#*=}" ;;
    --interval=*) INTERVAL="${arg#*=}" ;;
    --max-wait=*) MAX_WAIT="${arg#*=}" ;;
    --plain) FORCE_PLAIN=1 ;;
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
require_tool ps
require_tool lsof "lsof ships with macOS; on Linux install it with your package manager."
require_pos_int "--duration" "$DURATION"
require_pos_int "--interval" "$INTERVAL"
require_pos_int "--max-wait" "$MAX_WAIT"
require_app_bin "$KEY"
BIN="$(app_bin "$KEY")"

ensure_results_dir
CSV="$RESULTS_DIR/$KEY-soak.csv"
SUMMARY="$RESULTS_DIR/$KEY-soak.json"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/bench-soak.XXXXXX")"
APP_PID=""
cleanup() {
  if [[ -n "$APP_PID" ]] && kill -0 "$APP_PID" 2>/dev/null; then
    kill -TERM "$APP_PID" 2>/dev/null || true
  fi
  rm -rf "$WORK"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

MODE="plain"
if [[ $FORCE_PLAIN -eq 0 ]]; then
  if grep -qa 'soak' "$BIN"; then
    MODE="soak"
  else
    warn "$KEY-bench has no soak scenario; running in plain mode (no open/close cycles)"
  fi
fi

# launch <mode>: start the app in the background; sets APP_PID.
launch() {
  local args=()
  [[ "$1" == "soak" ]] && args=("--scenario=soak" "--duration=$DURATION")
  : >"$WORK/stdout"
  : >"$WORK/stderr"
  "$BIN" ${args[@]+"${args[@]}"} >"$WORK/stdout" 2>"$WORK/stderr" &
  APP_PID=$!
}

# find_pid: wait up to 30 s for the PID=<pid> line; falls back to the launched PID.
find_pid() {
  local i line
  for ((i = 0; i < 60; i++)); do
    line="$(grep -m1 '^PID=' "$WORK/stdout" 2>/dev/null || true)"
    if [[ -n "$line" ]]; then
      printf '%s' "${line#PID=}"
      return 0
    fi
    kill -0 "$APP_PID" 2>/dev/null || break
    sleep 0.5
  done
  return 1
}

info "$KEY: starting in $MODE mode (duration=${DURATION}s, interval=${INTERVAL}s)"
launch "$MODE"
if [[ "$MODE" == "soak" ]]; then
  sleep 3
  if ! kill -0 "$APP_PID" 2>/dev/null; then
    { wait "$APP_PID"; } 2>/dev/null || true
    warn "app exited right after --scenario=soak ($(tail -n 2 "$WORK/stderr" | tr '\n' ' ')); falling back to plain mode"
    MODE="plain"
    launch plain
  fi
fi

PID=""
if PID="$(find_pid)"; then
  [[ "$PID" == "$APP_PID" ]] || warn "PID line ($PID) differs from the launched process ($APP_PID); sampling $PID"
else
  warn "no PID= line on stdout; sampling the launched process ($APP_PID)"
  PID="$APP_PID"
fi
kill -0 "$PID" 2>/dev/null || die "app is not running (stderr: $(tail -n 5 "$WORK/stderr" | tr '\n' ' '))"
info "$KEY: sampling PID $PID -> $CSV"

printf 'timestamp,elapsed_s,rss_kb,open_files\n' >"$CSV"

# sample: append one CSV row; returns non-zero when the process is gone.
sample() {
  local rss files
  rss="$(ps -o rss= -p "$PID" 2>/dev/null | tr -d ' ' || true)"
  [[ -n "$rss" ]] || return 1
  files="$(lsof -p "$PID" 2>/dev/null | wc -l | tr -d ' ')"
  # lsof prints a header line; an unreadable process prints nothing.
  [[ "$files" -gt 0 ]] && files=$((files - 1))
  printf '%s,%s,%s,%s\n' "$(iso_now)" "$SECONDS" "$rss" "$files" >>"$CSV"
}

if [[ "$MODE" == "soak" ]]; then
  LIMIT=$((DURATION + MAX_WAIT))
else
  LIMIT=$DURATION
fi

SECONDS=0
TIMED_OUT=0
while :; do
  sample || break
  next=$((SECONDS + INTERVAL))
  # Wait in 1 s slices so an app exit is noticed quickly.
  while [[ $SECONDS -lt $next ]]; do
    kill -0 "$PID" 2>/dev/null || break
    [[ $SECONDS -lt $LIMIT ]] || break
    sleep 1
  done
  kill -0 "$PID" 2>/dev/null || break
  if [[ $SECONDS -ge $LIMIT ]]; then
    sample || true
    TIMED_OUT=1
    break
  fi
done
ELAPSED=$SECONDS

APP_RC="null"
if kill -0 "$APP_PID" 2>/dev/null; then
  # Plain mode ends here by design; in soak mode this is a timeout.
  kill -TERM "$APP_PID" 2>/dev/null || true
  { wait "$APP_PID"; } 2>/dev/null || true
  if [[ "$MODE" == "soak" ]]; then
    warn "soak scenario did not finish within ${LIMIT}s; app was stopped"
  fi
else
  rc=0
  { wait "$APP_PID"; } 2>/dev/null || rc=$?
  APP_RC="$rc"
  [[ "$rc" -eq 0 ]] || warn "app exited with status $rc: $(tail -n 3 "$WORK/stderr" | tr '\n' ' ')"
fi
APP_PID=""

SAMPLES="$(($(wc -l <"$CSV") - 1))"
[[ "$SAMPLES" -ge 1 ]] || die "no samples recorded (see $CSV)"

APP_JSON="$(grep '^{' "$WORK/stdout" | tail -n1 || true)"
if [[ -z "$APP_JSON" ]] || ! printf '%s' "$APP_JSON" | jq -e 'type == "object"' >/dev/null 2>&1; then
  APP_JSON="null"
fi

# Aggregate the CSV: start/end/max for both columns, and the value at the midpoint sample.
STATS="$(awk -F, '
  NR == 1 { next }
  {
    n++
    rss[n] = $3 + 0; files[n] = $4 + 0
    if (n == 1 || rss[n] > maxr) maxr = rss[n]
    if (n == 1 || files[n] > maxf) maxf = files[n]
  }
  END {
    mid = int(n / 2) + 1
    printf "%d %d %d %d %d %d %d %d\n", rss[1], rss[n], maxr, rss[mid], files[1], files[n], maxf, n
  }' "$CSV")"
read -r START_RSS END_RSS MAX_RSS MID_RSS START_FILES END_FILES MAX_FILES _ <<<"$STATS"

jq -n \
  --arg key "$KEY" \
  --arg mode "$MODE" \
  --arg timestamp "$(iso_now)" \
  --arg csv "${CSV#"$ROOT"/}" \
  --argjson duration "$DURATION" \
  --argjson interval "$INTERVAL" \
  --argjson elapsed "$ELAPSED" \
  --argjson samples "$SAMPLES" \
  --argjson timed_out "$TIMED_OUT" \
  --argjson start_rss "$START_RSS" \
  --argjson end_rss "$END_RSS" \
  --argjson max_rss "$MAX_RSS" \
  --argjson mid_rss "$MID_RSS" \
  --argjson start_files "$START_FILES" \
  --argjson end_files "$END_FILES" \
  --argjson max_files "$MAX_FILES" \
  --argjson app_rc "$APP_RC" \
  --argjson app "$APP_JSON" \
  '{
    key: $key,
    mode: $mode,
    cycles_exercised: ($mode == "soak"),
    timestamp: $timestamp,
    duration_s: $duration,
    interval_s: $interval,
    elapsed_s: $elapsed,
    samples: $samples,
    timed_out: ($timed_out == 1 and $mode == "soak"),
    start_rss_kb: $start_rss,
    end_rss_kb: $end_rss,
    max_rss_kb: $max_rss,
    rss_growth_kb: ($end_rss - $start_rss),
    rss_growth_pct: (if $start_rss > 0 then ((($end_rss - $start_rss) * 10000 / $start_rss | round) / 100) else null end),
    second_half_rss_growth_kb: ($end_rss - $mid_rss),
    start_open_files: $start_files,
    end_open_files: $end_files,
    max_open_files: $max_files,
    open_files_growth: ($end_files - $start_files),
    app_exit_code: $app_rc,
    app: $app,
    csv: $csv,
    notes: [
      "start values are the first sample, taken right after launch (before any open/close cycles in soak mode)",
      "second_half_rss_growth_kb is the end RSS minus the RSS at the midpoint sample; a steady climb there indicates a leak"
    ]
  }' >"$SUMMARY"

info "$KEY: $SAMPLES samples over ${ELAPSED}s; RSS $START_RSS -> $END_RSS KiB (max $MAX_RSS), open files $START_FILES -> $END_FILES"
info "wrote $CSV and $SUMMARY"
