#!/usr/bin/env bash
# Shared helpers for the benchmark scripts. Source it; do not execute it.
# shellcheck shell=bash

if [[ -z "${BASH_VERSION:-}" ]]; then
  echo "lib.sh must be sourced from bash" >&2
  exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCRIPT_NAME="$(basename "${0:-script}")"

# One results directory per day; bench-all.sh exports RESULTS_DIR so every
# step of a run lands in the same directory even if it crosses midnight.
RESULTS_DIR="${RESULTS_DIR:-$ROOT/results/$(date +%F)}"
SEED_DB="${SEED_DB:-$ROOT/results/tmp/seed.db}"

die() {
  printf '%s: error: %s\n' "$SCRIPT_NAME" "$*" >&2
  exit 1
}

warn() {
  printf '%s: warning: %s\n' "$SCRIPT_NAME" "$*" >&2
}

info() {
  printf '[%s] %s\n' "$SCRIPT_NAME" "$*"
}

# require_tool <tool> [install hint]
require_tool() {
  command -v "$1" >/dev/null 2>&1 || die "'$1' is required but not installed.${2:+ $2}"
}

require_hyperfine() {
  require_tool hyperfine "Install it with: brew install hyperfine"
}

require_jq() {
  require_tool jq "Install it with: brew install jq"
}

require_sqlite3() {
  require_tool sqlite3 "It ships with macOS; on other systems install the sqlite3 CLI."
}

# require_pos_int <name> <value>
require_pos_int() {
  [[ "$2" =~ ^[1-9][0-9]*$ ]] || die "$1 must be a positive integer (got '$2')"
}

# require_uint <name> <value>  (zero allowed)
require_uint() {
  [[ "$2" =~ ^[0-9]+$ ]] || die "$1 must be a non-negative integer (got '$2')"
}

validate_key() {
  [[ "$1" =~ ^[a-z0-9][a-z0-9_-]*$ ]] || die "invalid key '$1' (expected one of: rune, cpui, gpui, gpui-fast)"
}

app_dir() {
  printf '%s/apps/%s-bench' "$ROOT" "$1"
}

# Binary name convention: <key>-bench
app_bin() {
  printf '%s/target/release/%s-bench' "$(app_dir "$1")" "$1"
}

require_app_dir() {
  validate_key "$1"
  [[ -d "$(app_dir "$1")" ]] || die "apps/$1-bench does not exist"
}

require_app_bin() {
  require_app_dir "$1"
  [[ -x "$(app_bin "$1")" ]] || die "release binary not found: $(app_bin "$1") (build it with scripts/bench-build.sh $1 or: cd apps/$1-bench && cargo build --release)"
}

ensure_results_dir() {
  mkdir -p "$RESULTS_DIR"
}

# Milliseconds since the epoch. macOS bash 3.2 has no EPOCHREALTIME.
now_ms() {
  perl -MTime::HiRes=time -e 'printf "%d\n", time() * 1000'
}

iso_now() {
  date -u +%Y-%m-%dT%H:%M:%SZ
}

is_darwin() {
  [[ "$(uname -s)" == "Darwin" ]]
}

# file_size <path>  -> size in bytes
file_size() {
  if is_darwin; then
    stat -f%z "$1"
  else
    stat -c%s "$1"
  fi
}

# Keep the display on until this script exits: macOS marks every window as not visible while the
# display sleeps, and GPUI and Rune then draw no frames (KI-074, KI-154).
keep_display_awake() {
  if is_darwin; then
    caffeinate -d -w $$ >/dev/null 2>&1 &
  fi
}

# with_timeout <seconds> <command...>: run the command, and stop it and its children after the
# limit. Returns the command's status, or 124 on a timeout.
with_timeout() {
  local limit="$1" flag rc=0
  shift
  flag="$(mktemp "${TMPDIR:-/tmp}/with-timeout.XXXXXX")"
  "$@" &
  local pid=$!
  (
    sleep "$limit"
    kill -0 "$pid" 2>/dev/null || exit 0
    echo timeout >"$flag"
    pkill -TERM -P "$pid" || true
    kill -TERM "$pid" || true
  ) >/dev/null 2>&1 &
  local watchdog=$!
  { wait "$pid"; } 2>/dev/null || rc=$?
  pkill -P "$watchdog" 2>/dev/null || true
  kill "$watchdog" 2>/dev/null || true
  { wait "$watchdog"; } 2>/dev/null || true
  [[ -s "$flag" ]] && rc=124
  rm -f "$flag"
  return "$rc"
}

# Generate the shared seed database on first use.
ensure_seed_db() {
  if [[ ! -f "$SEED_DB" ]]; then
    info "seed database missing, generating $SEED_DB"
    bash "$ROOT/scripts/seed-db.sh" "$SEED_DB" >&2
  fi
}
