#!/usr/bin/env bash
# Build release binaries and package each bench app as a macOS .app and .dmg in dist/.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--skip-build] [--out=DIR] [--version=X.Y.Z] [--app-only] [key...]

Packages apps/<key>-bench (default: every app that exists) with cargo-packager,
using the shared branding from AGENTS.md "Packaging stage":

  product name  Battle <Framework>      bundle id  dev.battle.<key>
  icon          assets/icon/AppIcon.icns
  DMG           assets/dmg/background.png, app left, Applications right

Output:
  <out>/<Product>.app                     the app bundle (ad-hoc signed)
  <out>/<Product>_<version>_<arch>.dmg    the disk image (unless --app-only)
  <out>/<Product>.app.tar.gz and .sig     the signed updater artifact, only when
                                          CARGO_PACKAGER_SIGN_PRIVATE_KEY is set
  <out>/bundles.json                      sizes and packaging time per app

Every bundle registers the battle:// URL scheme (CFBundleURLTypes) and the .csv, .md and
.json file types as Viewer (CFBundleDocumentTypes). The DMG volume icon is the app icon
(cargo-packager passes it to create-dmg as --volicon).

Options:
  --skip-build       Use the existing release binary instead of running cargo build
  --out=DIR          Output directory (default: dist/). Use a separate one per run to
                     package in parallel without racing on bundles.json
  --version=X.Y.Z    Bundle version instead of the Cargo.toml one (Info.plist only: the
                     binary keeps its compiled-in version). For building an update payload
  --app-only         Skip the DMG (faster)
  -h, --help         Show this help

Environment:
  CARGO_PACKAGER_SIGN_PRIVATE_KEY           Private key (file path or content) from
                                            "cargo packager signer generate"
  CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD  Its password (empty string for none)
USAGE
}

SKIP_BUILD=0
OUT_DIR="$ROOT/dist"
VERSION_OVERRIDE=""
APP_ONLY=0
KEYS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    --skip-build) SKIP_BUILD=1 ;;
    --out=*) OUT_DIR="${arg#*=}" ;;
    --version=*) VERSION_OVERRIDE="${arg#*=}" ;;
    --app-only) APP_ONLY=1 ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) KEYS+=("$arg") ;;
  esac
done
if [[ ${#KEYS[@]} -eq 0 ]]; then
  for k in rune cpui gpui; do
    [[ -f "$ROOT/apps/$k-bench/Cargo.toml" ]] && KEYS+=("$k")
  done
fi
[[ ${#KEYS[@]} -gt 0 ]] || die "no apps found under apps/"

[[ "$(uname -s)" == "Darwin" ]] || die "macOS packaging only runs on macOS"
require_jq
require_tool cargo "Install the Rust toolchain with rustup."
require_tool cargo-packager "Install it with: make prepare (or cargo install cargo-packager --locked)"
require_tool codesign "codesign ships with the Xcode Command Line Tools."
require_tool hdiutil

[[ -n "$VERSION_OVERRIDE" ]] && ! [[ "$VERSION_OVERRIDE" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] &&
  die "--version must look like 0.2.0 (got '$VERSION_OVERRIDE')"
mkdir -p "$OUT_DIR"
DIST="$(cd "$OUT_DIR" && pwd)"
WORK="$DIST/.work"
mkdir -p "$DIST" "$WORK"
SUMMARY="$DIST/bundles.json"
[[ -f "$SUMMARY" ]] || echo '{}' >"$SUMMARY"

product_name() {
  case "$1" in
    rune) echo "Battle Rune" ;;
    cpui) echo "Battle CPUI" ;;
    gpui) echo "Battle GPUI" ;;
    *) die "unknown key '$1'" ;;
  esac
}

# Minimum macOS per framework, from docs/research/<key>.md.
min_macos() {
  case "$1" in
    rune) echo "13.0" ;; # rune scripts/mac-app.md (dev installer)
    cpui) echo "13.0" ;; # cpui README platform table
    gpui) echo "12.0" ;; # Zed bundle metadata (osx_minimum_system_version)
  esac
}

FAILED=()
for key in "${KEYS[@]}"; do
  validate_key "$key"
  dir="$ROOT/apps/$key-bench"
  [[ -f "$dir/Cargo.toml" ]] || {
    warn "skip $key: $dir/Cargo.toml not found"
    continue
  }
  product="$(product_name "$key")"
  version="$(cd "$dir" && cargo metadata --no-deps --format-version 1 |
    jq -r --arg n "$key-bench" '.packages[] | select(.name == $n) | .version')"
  [[ -n "$VERSION_OVERRIDE" ]] && version="$VERSION_OVERRIDE"
  bin_dir="$dir/target/release"
  formats="app,dmg"
  [[ $APP_ONLY -eq 1 ]] && formats="app"

  if [[ $SKIP_BUILD -eq 0 ]]; then
    info "$key: cargo build --release"
    (cd "$dir" && cargo build --release) || {
      warn "$key: build failed"
      FAILED+=("$key")
      continue
    }
  fi
  [[ -x "$bin_dir/$key-bench" ]] || {
    warn "$key: $bin_dir/$key-bench not found (build it or drop --skip-build)"
    FAILED+=("$key")
    continue
  }

  out="$WORK/$key"
  rm -rf "$out"
  mkdir -p "$out"
  # Set "name" in the config: without it cargo-packager 0.11 tries to chdir into the config
  # file path to find a package name and fails with "Not a directory".
  config="$WORK/$key.packager.json"
  jq -n \
    --arg product "$product" --arg version "$version" --arg key "$key" \
    --arg bin_dir "$bin_dir" --arg out "$out" --arg min "$(min_macos "$key")" \
    --arg icon "$ROOT/assets/icon/AppIcon.icns" --arg formats "$formats" \
    --arg background "$ROOT/assets/dmg/background.png" \
    '{
      name: ($key + "-bench"),
      productName: $product,
      version: $version,
      identifier: ("dev.battle." + $key),
      description: ("Benchmark test build of the " + $key + " bench app"),
      copyright: "Benchmark test build, provided as is.",
      category: "DeveloperTool",
      binariesDir: $bin_dir,
      binaries: [{path: ($key + "-bench"), main: true}],
      outDir: $out,
      formats: ($formats | split(",")),
      icons: [$icon],
      macos: {minimumSystemVersion: $min, signingIdentity: "-"},
      deepLinkProtocols: [{schemes: ["battle"], name: "Battle deep link", role: "viewer"}],
      fileAssociations: [
        {extensions: ["csv"], mimeType: "text/csv", description: "CSV table", name: "CSV", role: "viewer"},
        {extensions: ["md"], mimeType: "text/markdown", description: "Markdown document", name: "Markdown", role: "viewer"},
        {extensions: ["json"], mimeType: "application/json", description: "JSON file", name: "JSON", role: "viewer"}
      ],
      dmg: {
        background: $background,
        windowSize: {width: 660, height: 400},
        appPosition: {x: 165, y: 190},
        appFolderPosition: {x: 495, y: 190}
      }
    }' >"$config"

  info "$key: packaging $product $version"
  start="$(now_ms)"
  if ! (cd "$dir" && cargo packager --config "$config" --formats "$formats") >"$out/packager.log" 2>&1; then
    tail -n 30 "$out/packager.log" >&2
    warn "$key: cargo packager failed (full log: $out/packager.log)"
    FAILED+=("$key")
    continue
  fi
  elapsed=$(($(now_ms) - start))

  app_src="$(find "$out" -maxdepth 2 -name "$product.app" -type d | head -n1)"
  dmg_src="$(find "$out" -maxdepth 2 -name '*.dmg' -type f | head -n1)"
  [[ -n "$app_src" && ( $APP_ONLY -eq 1 || -n "$dmg_src" ) ]] || {
    warn "$key: .app or .dmg missing in $out"
    FAILED+=("$key")
    continue
  }
  rm -rf "$DIST/$product.app"
  mv "$app_src" "$DIST/"
  dmg_name=""
  if [[ $APP_ONLY -eq 0 ]]; then
    dmg_name="$(basename "$dmg_src")"
    mv -f "$dmg_src" "$DIST/$dmg_name"
  fi
  # cargo-packager writes <Product>.app.tar.gz and .sig next to the .app when a key is set.
  updater_artifact=""
  if [[ -n "${CARGO_PACKAGER_SIGN_PRIVATE_KEY:-}" ]]; then
    tgz="$(find "$out" -maxdepth 2 -name '*.app.tar.gz' -type f | head -n1)"
    [[ -n "$tgz" && -f "$tgz.sig" ]] || {
      warn "$key: signed updater artifact missing in $out (see $out/packager.log)"
      FAILED+=("$key")
      continue
    }
    updater_artifact="$(basename "$tgz")"
    mv -f "$tgz" "$tgz.sig" "$DIST/"
  fi

  codesign --verify --deep --strict "$DIST/$product.app" 2>"$out/codesign.log" &&
    signed=true || signed=false
  dmg_ok=null
  dmg_bytes=null
  if [[ -n "$dmg_name" ]]; then
    hdiutil verify "$DIST/$dmg_name" >/dev/null 2>&1 && dmg_ok=true || dmg_ok=false
    dmg_bytes="$(stat -f%z "$DIST/$dmg_name")"
  fi
  app_kb="$(du -sk "$DIST/$product.app" | cut -f1)"
  bin_bytes="$(stat -f%z "$bin_dir/$key-bench")"

  tmp="$(mktemp)"
  jq --arg key "$key" --arg product "$product" --arg version "$version" \
    --arg dmg "$dmg_name" --arg ts "$(iso_now)" --arg updater "$updater_artifact" \
    --argjson ms "$elapsed" --argjson app_kb "$app_kb" --argjson dmg_bytes "$dmg_bytes" \
    --argjson bin_bytes "$bin_bytes" --argjson signed "$signed" --argjson dmg_ok "$dmg_ok" \
    '.[$key] = {product: $product, version: $version, timestamp: $ts,
      packaging_ms: $ms, binary_bytes: $bin_bytes, app_kib: $app_kb,
      dmg: (if $dmg == "" then null else $dmg end), dmg_bytes: $dmg_bytes,
      adhoc_signature_valid: $signed, dmg_checksum_valid: $dmg_ok,
      updater_artifact: (if $updater == "" then null else $updater end)}' "$SUMMARY" >"$tmp" && mv "$tmp" "$SUMMARY"

  info "$key: $product.app ($app_kb KiB)${dmg_name:+, $dmg_name ($dmg_bytes bytes)} in ${elapsed} ms"
done

rm -rf "$WORK"
info "bundles in $DIST (summary: $SUMMARY)"
if [[ ${#FAILED[@]} -gt 0 ]]; then
  die "failed: ${FAILED[*]}"
fi
