#!/usr/bin/env bash
# Binary, bundle and dependency size for one app.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME <key>

Record size metrics for apps/<key>-bench into results/<date>/<key>-size.json:

  binary_bytes       release binary (stat); built with the shared profile
                     (strip = true), no extra strip is applied
  app_size_kib       .app folder size, du -sk (null if no .app is found)
  dmg_bytes          .dmg file size (null if no .dmg is found)
  crate_count        cargo tree --prefix none -e normal | sort -u | wc -l

The .app and .dmg are searched under apps/<key>-bench (depth <= 6, build
internals skipped) and under dist/ (names containing the key). Override with
APP_BUNDLE=<path> and DMG_FILE=<path>.

Options:
  -h, --help   Show this help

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
require_app_bin "$KEY"

DIR="$(app_dir "$KEY")"
BIN="$(app_bin "$KEY")"
ensure_results_dir
OUT="$RESULTS_DIR/$KEY-size.json"

# find_artifact <extension without dot> <type: d|f>
find_artifact() {
  local ext="$1" type="$2" found=""
  found="$(find "$DIR" -maxdepth 6 -type "$type" -name "*.$ext" \
    -not -path '*/deps/*' -not -path '*/build/*' -not -path '*/.fingerprint/*' \
    -not -path '*/incremental/*' 2>/dev/null | LC_ALL=C sort | head -n1 || true)"
  if [[ -z "$found" && -d "$ROOT/dist" ]]; then
    found="$(find "$ROOT/dist" -maxdepth 3 -type "$type" -iname "*$KEY*.$ext" 2>/dev/null |
      LC_ALL=C sort | head -n1 || true)"
  fi
  printf '%s' "$found"
}

APP="${APP_BUNDLE:-$(find_artifact app d)}"
DMG="${DMG_FILE:-$(find_artifact dmg f)}"

BINARY_BYTES="$(file_size "$BIN")"

APP_KIB="null"
if [[ -n "$APP" ]]; then
  [[ -d "$APP" ]] || die "APP_BUNDLE is not a directory: $APP"
  APP_KIB="$(du -sk "$APP" | awk '{print $1}')"
else
  warn "no .app bundle found for $KEY; app_size_kib will be null"
fi

DMG_BYTES="null"
if [[ -n "$DMG" ]]; then
  [[ -f "$DMG" ]] || die "DMG_FILE is not a file: $DMG"
  DMG_BYTES="$(file_size "$DMG")"
else
  warn "no .dmg found for $KEY; dmg_bytes will be null"
fi

CRATE_COUNT="$(cd "$DIR" && cargo tree --prefix none -e normal | sort -u | wc -l | tr -d '[:space:]')"
[[ "$CRATE_COUNT" =~ ^[0-9]+$ && "$CRATE_COUNT" -gt 0 ]] || die "could not count crates with cargo tree"

rel() { [[ -n "$1" ]] && printf '%s' "${1#"$ROOT"/}" || true; }

jq -n \
  --arg key "$KEY" \
  --arg timestamp "$(iso_now)" \
  --arg binary_path "$(rel "$BIN")" \
  --argjson binary_bytes "$BINARY_BYTES" \
  --arg app_path "$(rel "$APP")" \
  --argjson app_size_kib "$APP_KIB" \
  --arg dmg_path "$(rel "$DMG")" \
  --argjson dmg_bytes "$DMG_BYTES" \
  --argjson crate_count "$CRATE_COUNT" \
  '{key: $key, timestamp: $timestamp,
    binary_path: $binary_path, binary_bytes: $binary_bytes,
    app_path: (if $app_path == "" then null else $app_path end),
    app_size_kib: $app_size_kib,
    app_size_method: "du -sk",
    dmg_path: (if $dmg_path == "" then null else $dmg_path end),
    dmg_bytes: $dmg_bytes,
    crate_count: $crate_count,
    crate_count_command: "cargo tree --prefix none -e normal | sort -u | wc -l"}' >"$OUT"

info "wrote $OUT"
