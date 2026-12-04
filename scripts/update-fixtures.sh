#!/usr/bin/env bash
# Generate a test minisign keypair, a fake update artifact and signed manifests for the
# "Check for updates" benchmark. Output is gitignored (results/tmp).
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--base-url=URL] [--target=KEY] [out-dir]

Writes into <out-dir> (default: results/tmp/http/update):
  latest.json    version 0.2.0, valid signature      -> "update available"
  current.json   version 0.1.0 (the apps' version)   -> "up to date"
  tampered.json  version 0.2.0, wrong signature      -> verification fails
  app.tar.gz, app.tar.gz.sig, pubkey.b64

and prints pubkey=<base64>, which the apps take with --update-pubkey=<base64>.
The key pair is random on every run; the secret key is discarded.

Options:
  --base-url=URL  where <out-dir> is served (default: http://127.0.0.1:8787/update)
  --target=KEY    updater platform key (default: macos-aarch64 on Apple silicon;
                  derived from uname otherwise)
  -h, --help      Show this help

Requires cargo. Serve the parent directory with scripts/http-server.py.
USAGE
}

BASE_URL="http://127.0.0.1:8787/update"
TARGET=""
POS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    --base-url=*) BASE_URL="${arg#*=}" ;;
    --target=*) TARGET="${arg#*=}" ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) POS+=("$arg") ;;
  esac
done
[[ ${#POS[@]} -le 1 ]] || {
  usage >&2
  exit 2
}
OUT="${POS[0]:-$ROOT/results/tmp/http/update}"

require_tool cargo "Install Rust with rustup."

if [[ -z "$TARGET" ]]; then
  case "$(uname -s)" in
    Darwin) os="macos" ;;
    Linux) os="linux" ;;
    *) os="windows" ;;
  esac
  arch="$(uname -m)"
  [[ "$arch" == "arm64" ]] && arch="aarch64"
  TARGET="$os-$arch"
fi

export CARGO_TARGET_DIR="$ROOT/results/tmp/update-fixtures-target"
cargo run --release --quiet --manifest-path "$ROOT/scripts/update-fixtures/Cargo.toml" -- \
  "$OUT" "$BASE_URL" "$TARGET"
