#!/usr/bin/env bash
# Run the real update flow for one app, end to end, without touching /Applications:
# package 0.1.0 and a signed 0.2.0 payload, serve the payload locally, launch the installed
# 0.1.0 app with --scenario=update-install, and check that the bundle became 0.2.0.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--build] [--timeout=SECONDS] <key>

Steps (everything lands in results/tmp/update-e2e/<key>/, nothing in /Applications):
  1. Generate a fresh minisign key pair (cargo packager signer generate).
  2. Package version 0.1.0 (the "installed" app) and a signed 0.2.0 (the update payload).
  3. Write latest.json (valid) and tampered.json (signature of other bytes) manifests and serve
     them with scripts/http-server.py on a free 127.0.0.1 port.
  4. Positive case: launch the installed 0.1.0 app with
       --update-url=<latest.json> --update-pubkey=<base64> --scenario=update-install
     with BATTLE_RELAUNCH_LOG=<file> in the environment. The app must download, verify, install
     over its own bundle, print one JSON line, and relaunch itself (docs/scenario-schema.md,
     scenario update-install). Check: Info.plist version is 0.2.0, codesign verifies, and the
     relaunched process printed FIRST_FRAME_MS.
  5. Negative case: the same with tampered.json. The bundle must stay at 0.1.0.

Writes one JSON line to results/tmp/update-e2e/<key>.json (not committed). Exit status is 0
only when both cases behave as expected.

Options:
  --build            Run cargo build --release first (default: only when the binary is missing)
  --timeout=SECONDS  Per-case limit for the app (default: 90)
  -h, --help         Show this help

Requires cargo-packager, jq, python3, curl, codesign, plutil (macOS).
USAGE
}

BUILD=0
TIMEOUT=90
KEY=""
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    --build) BUILD=1 ;;
    --timeout=*) TIMEOUT="${arg#*=}" ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) [[ -z "$KEY" ]] || die "one key only (got '$KEY' and '$arg')"
      KEY="$arg" ;;
  esac
done
[[ -n "$KEY" ]] || {
  usage >&2
  exit 2
}
require_pos_int --timeout "$TIMEOUT"
require_app_dir "$KEY"
is_darwin || die "the update flow is only wired for macOS"
require_jq
require_tool cargo-packager "Install it with: make prepare (or cargo install cargo-packager --locked)"
require_tool python3
require_tool curl
require_tool codesign
require_tool plutil

case "$KEY" in
  rune) PRODUCT="Battle Rune" ;;
  cpui) PRODUCT="Battle CPUI" ;;
  gpui) PRODUCT="Battle GPUI" ;;
  gpui-fast) PRODUCT="Battle GPUI Fast" ;;
  *) die "unknown key '$KEY'" ;;
esac
FROM_VERSION="0.1.0"
TO_VERSION="0.2.0"

OUT_ROOT="$ROOT/results/tmp/update-e2e"
WORK="$OUT_ROOT/$KEY"
RESULT="$OUT_ROOT/$KEY.json"
rm -rf "$WORK"
mkdir -p "$WORK/serve/update" "$OUT_ROOT"

SERVER_PID=""
cleanup() {
  if [[ -n "$SERVER_PID" ]]; then
    kill "$SERVER_PID" 2>/dev/null || true
    { wait "$SERVER_PID"; } 2>/dev/null || true
  fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

uname_arch="$(uname -m)"
[[ "$uname_arch" == "arm64" ]] && uname_arch="aarch64"
TARGET="macos-$uname_arch"

# --- 1. keys ---------------------------------------------------------------------------------
info "$KEY: generating a key pair"
cargo packager signer generate --path "$WORK/key" --ci --force --quite >/dev/null 2>&1 ||
  die "cargo packager signer generate failed"
PUBKEY="$(cat "$WORK/key.pub")" # already base64: the value --update-pubkey takes
export CARGO_PACKAGER_SIGN_PRIVATE_KEY="$WORK/key"
export CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD=""

# --- 2. packages -----------------------------------------------------------------------------
build_flag=(--skip-build)
if [[ $BUILD -eq 1 || ! -x "$(app_bin "$KEY")" ]]; then
  build_flag=()
fi
info "$KEY: packaging $FROM_VERSION (installed app) and $TO_VERSION (signed payload)"
# The unsigned 0.1.0 run must not pick up the key, so it does not emit an artifact.
env -u CARGO_PACKAGER_SIGN_PRIVATE_KEY -u CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD \
  bash "$ROOT/scripts/package-macos.sh" ${build_flag[@]+"${build_flag[@]}"} --app-only \
  --out="$WORK/v1" --version="$FROM_VERSION" "$KEY" >"$WORK/package-v1.log" 2>&1 ||
  {
    tail -n 20 "$WORK/package-v1.log" >&2
    die "packaging $FROM_VERSION failed (log: $WORK/package-v1.log)"
  }
bash "$ROOT/scripts/package-macos.sh" --skip-build --app-only \
  --out="$WORK/v2" --version="$TO_VERSION" "$KEY" >"$WORK/package-v2.log" 2>&1 ||
  {
    tail -n 20 "$WORK/package-v2.log" >&2
    die "packaging $TO_VERSION failed (log: $WORK/package-v2.log)"
  }
PAYLOAD="$WORK/v2/$PRODUCT.app.tar.gz"
[[ -f "$PAYLOAD" && -f "$PAYLOAD.sig" ]] || die "signed updater artifact missing in $WORK/v2"

# --- 3. manifests and server -------------------------------------------------------------------
cp "$PAYLOAD" "$WORK/serve/update/payload.app.tar.gz" # no spaces in the URL
printf 'other bytes\n' >"$WORK/other.bin"
cargo packager signer sign "$WORK/other.bin" --quite >/dev/null 2>&1 ||
  die "cargo packager signer sign failed"
# A real signature, but for other bytes: verification of the payload must fail.
cp "$WORK/other.bin.sig" "$WORK/tampered.sig"
# items.json only satisfies http-server.py's sanity check.
printf '[]\n' >"$WORK/serve/items.json"

PORT="$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
BASE_URL="http://127.0.0.1:$PORT"
python3 -I "$ROOT/scripts/http-server.py" "$WORK/serve" --port "$PORT" >"$WORK/server.log" 2>&1 &
SERVER_PID=$!
for ((i = 0; i < 50; i++)); do
  curl -fsS -o /dev/null "$BASE_URL/items.json" 2>/dev/null && break
  kill -0 "$SERVER_PID" 2>/dev/null || die "fixture server exited: $(cat "$WORK/server.log")"
  sleep 0.1
done
curl -fsS -o /dev/null "$BASE_URL/items.json" || die "fixture server did not answer on $BASE_URL"

write_manifest() { # <file> <signature file>
  jq -n --arg v "$TO_VERSION" --arg target "$TARGET" --arg url "$BASE_URL/update/payload.app.tar.gz" \
    --arg sig "$(cat "$2")" --arg date "$(iso_now)" \
    '{version: $v, notes: "update-e2e payload", pub_date: $date,
      platforms: {($target): {format: "app", signature: $sig, url: $url}}}' >"$1"
}
write_manifest "$WORK/serve/update/latest.json" "$PAYLOAD.sig"
write_manifest "$WORK/serve/update/tampered.json" "$WORK/tampered.sig"

# --- 4 and 5. run the installed app ------------------------------------------------------------
plist_version() { # <app>
  plutil -extract CFBundleShortVersionString raw -o - "$1/Contents/Info.plist" 2>/dev/null || echo "?"
}

# run_case <name> <manifest>: sets C_* variables.
run_case() {
  local name="$1" manifest="$2" install pid exe i=0
  install="$WORK/install-$name"
  rm -rf "$install"
  mkdir -p "$install"
  ditto "$WORK/v1/$PRODUCT.app" "$install/$PRODUCT.app"
  exe="$install/$PRODUCT.app/Contents/MacOS/$KEY-bench"
  [[ -x "$exe" ]] || die "installed binary missing: $exe"
  C_DIR="$WORK/$name"
  mkdir -p "$C_DIR"
  : >"$C_DIR/relaunch.log"

  info "$KEY: $name case: launching the installed $FROM_VERSION app"
  local start
  start="$(now_ms)"
  BATTLE_RELAUNCH_LOG="$C_DIR/relaunch.log" "$exe" \
    "--update-url=$BASE_URL/update/$manifest" "--update-pubkey=$PUBKEY" \
    --scenario=update-install >"$C_DIR/first.out" 2>"$C_DIR/first.err" &
  pid=$!
  C_TIMED_OUT=false
  while kill -0 "$pid" 2>/dev/null; do
    if ((i >= TIMEOUT * 10)); then
      C_TIMED_OUT=true
      kill "$pid" 2>/dev/null || true
      break
    fi
    sleep 0.1
    i=$((i + 1))
  done
  C_EXIT=0
  wait "$pid" 2>/dev/null || C_EXIT=$?

  # The relaunched instance runs detached: wait for it to print FIRST_FRAME_MS.
  C_RELAUNCH_OK=false
  for ((i = 0; i < 300; i++)); do
    if grep -q '^FIRST_FRAME_MS=' "$C_DIR/relaunch.log"; then
      C_RELAUNCH_OK=true
      break
    fi
    # The negative case must not relaunch: do not wait the full 30 s for nothing.
    if [[ "$name" != "positive" && $i -ge 20 ]]; then break; fi
    sleep 0.1
  done
  C_TOTAL_MS=$(($(now_ms) - start))
  pkill -f -- "$install/$PRODUCT.app/" 2>/dev/null || true # a relaunched instance that hangs

  C_BUNDLE_VERSION="$(plist_version "$install/$PRODUCT.app")"
  codesign --verify --deep --strict "$install/$PRODUCT.app" 2>"$C_DIR/codesign.log" &&
    C_CODESIGN=true || C_CODESIGN=false

  # Last JSON line on stdout. A missing line means the app lacks the scenario.
  C_JSON="$(grep '^{' "$C_DIR/first.out" | tail -n1 || true)"
  if [[ -z "$C_JSON" ]] || ! printf '%s' "$C_JSON" | jq -e 'type == "object"' >/dev/null 2>&1; then
    {
      echo "--- stdout"
      cat "$C_DIR/first.out"
      echo "--- stderr"
      cat "$C_DIR/first.err"
    } >&2
    die "$KEY did not print a JSON line for --scenario=update-install (exit $C_EXIT$([[ $C_TIMED_OUT == true ]] && echo ", timed out after ${TIMEOUT}s")). The app side is not wired yet: see docs/scenario-schema.md, scenario update-install."
  fi
}

run_case negative tampered.json
N_VERSION="$C_BUNDLE_VERSION"
N_CODESIGN="$C_CODESIGN"
N_RELAUNCHED="$C_RELAUNCH_OK"
N_JSON="$C_JSON"
N_INSTALLED="$(printf '%s' "$N_JSON" | jq -r '.installed')"
N_SIG_VALID="$(printf '%s' "$N_JSON" | jq -r '.signature_valid')"
tamper_rejected=false
[[ "$N_VERSION" == "$FROM_VERSION" && "$N_CODESIGN" == true && "$N_INSTALLED" == false &&
  "$N_SIG_VALID" == false && "$N_RELAUNCHED" == false ]] && tamper_rejected=true
info "$KEY: negative case: bundle $N_VERSION, installed=$N_INSTALLED, signature_valid=$N_SIG_VALID, tamper_rejected=$tamper_rejected"

run_case positive latest.json
P_JSON="$C_JSON"
notes=""
add_note() { notes="${notes:+$notes; }$1"; }
[[ $C_TIMED_OUT == true ]] && add_note "first instance timed out after ${TIMEOUT}s"
[[ $C_EXIT -ne 0 && $C_TIMED_OUT == false ]] && add_note "first instance exit status $C_EXIT"
[[ $tamper_rejected == false ]] &&
  add_note "tampered manifest not rejected (version $N_VERSION, installed=$N_INSTALLED, signature_valid=$N_SIG_VALID, relaunched=$N_RELAUNCHED)"
[[ $C_CODESIGN == false ]] && add_note "codesign: $(head -n1 "$C_DIR/codesign.log")"
[[ $C_RELAUNCH_OK == false ]] && add_note "relaunched instance printed no FIRST_FRAME_MS within 30 s"
P_INSTALLED="$(printf '%s' "$P_JSON" | jq -r '.installed')"
P_SIG_VALID="$(printf '%s' "$P_JSON" | jq -r '.signature_valid')"
[[ "$P_INSTALLED" == true ]] || add_note "app reported installed=$P_INSTALLED"
RELAUNCH_FIRST_FRAME="$(sed -n 's/^FIRST_FRAME_MS=//p' "$C_DIR/relaunch.log" | head -n1)"

jq -cn --arg key "$KEY" --arg from "$FROM_VERSION" --arg to "$TO_VERSION" \
  --argjson app "$P_JSON" --argjson relaunch_ok "$C_RELAUNCH_OK" \
  --arg after "$C_BUNDLE_VERSION" --argjson codesign "$C_CODESIGN" \
  --argjson total "$C_TOTAL_MS" --argjson tamper "$tamper_rejected" \
  --arg ff "${RELAUNCH_FIRST_FRAME:-}" --arg notes "$notes" \
  '{key: $key, from_version: $from, to_version: $to,
    download_ms: $app.download_ms, install_ms: $app.install_ms,
    relaunch_ok: $relaunch_ok, relaunch_first_frame_ms: (if $ff == "" then null else ($ff | tonumber) end),
    bundle_version_after: $after, signature_valid: $app.signature_valid,
    codesign_valid: $codesign, tamper_rejected: $tamper, total_ms: $total,
    notes: (if $notes == "" then null else $notes end)}' >"$RESULT"
cat "$RESULT"

ok=true
[[ "$C_BUNDLE_VERSION" == "$TO_VERSION" && "$C_CODESIGN" == true && "$C_RELAUNCH_OK" == true &&
  "$P_INSTALLED" == true && "$P_SIG_VALID" == true && $tamper_rejected == true ]] || ok=false
if [[ $ok != true ]]; then
  die "update flow failed for $KEY: ${notes:-see $WORK}"
fi
info "$KEY: update flow ok ($FROM_VERSION -> $TO_VERSION), result: $RESULT"
