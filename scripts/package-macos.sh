#!/usr/bin/env bash
# Build release binaries and package each bench app as a macOS .app and .dmg in dist/.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--skip-build] [--out=DIR] [--version=X.Y.Z] [--app-only] [--jobs=N] [key...]

Packages apps/<key>-bench (default: every app that exists) with cargo-packager,
using the shared branding from docs/test-app.md "Packaging stage":

  product name  Battle <Framework>      bundle id  dev.battle.<key>
  icon          assets/icon/AppIcon.icns
  DMG           assets/dmg/background.png (+ @2x as a HiDPI TIFF), app left, Applications right

Output:
  <out>/<Product>.app                     the app bundle (ad-hoc signed)
  <out>/<Product>_<version>_<arch>.dmg    the disk image (unless --app-only)
  <out>/<Product>.app.tar.gz and .sig     the signed updater artifact, only when
                                          CARGO_PACKAGER_SIGN_PRIVATE_KEY is set
  <out>/bundles.json                      sizes and packaging time per app

Every bundle registers its own battle-<key>:// URL scheme (CFBundleURLTypes) and the .csv, .md and
.json file types as Viewer (CFBundleDocumentTypes).

The DMG is built here, not by cargo-packager (its create-dmg step drives Finder by AppleScript,
which opens a window and loses the background picture on macOS 27). cargo-packager builds the .app
only. Then the script stages the app, an Applications symlink, the HiDPI background and the volume
icon (.VolumeIcon.icns with the custom-icon flag), creates a read-write image with
"diskutil image create", mounts it with --nobrowse, writes the Finder view into .DS_Store with
scripts/dmg-ds-store.py (the ds_store and mac_alias Python packages, run through uv; no Finder),
ejects, recompresses to ULFO (lzfse) and signs it ad hoc. The volume is APFS. The volume name must
not be mounted already. uv downloads the two packages on first use.

Options:
  --skip-build       Use the existing release binary instead of running cargo build
  --out=DIR          Output directory (default: dist/). Use a separate one per run to
                     package in parallel without racing on bundles.json
  --version=X.Y.Z    Bundle version instead of the Cargo.toml one (Info.plist only: the
                     binary keeps its compiled-in version). For building an update payload
  --app-only         Skip the DMG (faster)
  --jobs=N           Package up to N apps at once (default: 4). Builds, when not skipped,
                     run one after another first; make build builds in parallel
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
JOBS=4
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
    --jobs=*) JOBS="${arg#*=}" ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) KEYS+=("$arg") ;;
  esac
done
if [[ ${#KEYS[@]} -eq 0 ]]; then
  for k in rune cpui gpui gpui-fast; do
    [[ -f "$ROOT/apps/$k-bench/Cargo.toml" ]] && KEYS+=("$k")
  done
fi
[[ ${#KEYS[@]} -gt 0 ]] || die "no apps found under apps/"

[[ "$(uname -s)" == "Darwin" ]] || die "macOS packaging only runs on macOS"
[[ "$(sw_vers -productVersion | cut -d. -f1)" -ge 26 ]] ||
  die "packaging needs macOS 26 or later (diskutil image)"
require_jq
require_tool cargo "Install the Rust toolchain with rustup."
require_tool cargo-packager "Install it with: make prepare (or cargo install cargo-packager --locked)"
require_tool codesign "codesign ships with the Xcode Command Line Tools."
require_tool diskutil
require_tool hdiutil # verify only: diskutil has no checksum check
require_tool tiffutil
require_tool ditto
require_tool xattr
if [[ $APP_ONLY -eq 0 ]]; then
  require_tool uv "Install it with: brew install uv (or see https://docs.astral.sh/uv/)"
fi
require_pos_int --jobs "$JOBS"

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
    gpui-fast) echo "Battle GPUI Fast" ;;
    *) die "unknown key '$1'" ;;
  esac
}

# Minimum macOS per framework, from docs/research/<key>.md.
min_macos() {
  case "$1" in
    rune) echo "13.0" ;; # rune scripts/mac-app.md (dev installer)
    cpui) echo "13.0" ;; # cpui README platform table
    gpui) echo "12.0" ;; # Zed bundle metadata (osx_minimum_system_version)
    gpui-fast) echo "12.0" ;; # gpui_apple/build.rs:146 (-mmacosx-version-min=12.0); no bundle metadata, same as gpui
  esac
}

detach_retry() {
  local i
  for i in 1 2 3 4 5; do
    diskutil eject "$1" >/dev/null 2>&1 && return 0
    sleep "$i"
  done
  diskutil unmountDisk force "$1" >/dev/null 2>&1
  diskutil eject "$1" >/dev/null 2>&1
}

# 32-byte com.apple.FinderInfo with a big-endian 16-bit flags word at offset 8.
finder_info() {
  printf '0000000000000000%s%044d' "$1" 0
}

arch_name() {
  case "$(uname -m)" in
    arm64) echo aarch64 ;;
    x86_64) echo x64 ;;
    *) uname -m ;;
  esac
}

# Build the DMG from a finished .app without Finder. See "The DMG is built here" in --help.
# Usage: make_dmg <app> <product> <dmg> <workdir>
make_dmg() {
  local app="$1" product="$2" dmg="$3" tmp="$4"
  local stage="$4/dmg-stage" rw="$4/rw.dmg" mnt="/Volumes/$2" dev
  local bg1="$ROOT/assets/dmg/background.png" bg2="$ROOT/assets/dmg/background@2x.png"
  [[ ! -e "$mnt" ]] || {
    warn "$mnt is already mounted; eject it and rerun"
    return 1
  }
  rm -rf "$stage" "$rw"
  mkdir -p "$stage/.background"
  ditto "$app" "$stage/$product.app" || return 1
  ln -s /Applications "$stage/Applications"
  cp "$ROOT/assets/icon/AppIcon.icns" "$stage/.VolumeIcon.icns"
  # Two PNGs in one TIFF: Finder picks the 2x image on Retina displays.
  tiffutil -cathidpicheck "$bg1" "$bg2" -out "$stage/.background/background.tiff" >/dev/null 2>&1 || return 1
  # diskutil prints "[5% completed]" progress to stderr; keep it out of the output unless a step fails.
  diskutil image create from --format RAW --volumeName "$product" "$stage" "$rw" \
    >"$tmp/diskutil.log" 2>&1 || {
    cat "$tmp/diskutil.log" >&2
    return 1
  }
  dev="$(diskutil image attach --nobrowse "$rw" 2>"$tmp/diskutil.log" |
    awk '/^\/dev\// {print $1; exit}')"
  [[ -n "$dev" && -d "$mnt" ]] || {
    cat "$tmp/diskutil.log" >&2
    [[ -z "$dev" ]] || detach_retry "$dev"
    return 1
  }
  # Custom volume icon: flag 0x0400 on the volume root. No Finder flag on the app: it breaks
  # "codesign --strict", and Finder hides the .app extension without one.
  xattr -wx com.apple.FinderInfo "$(finder_info 0400)" "$mnt"
  uv run --quiet --with ds_store --with mac_alias python -I "$ROOT/scripts/dmg-ds-store.py" \
    "$mnt" "$product.app" >"$tmp/ds-store.log" 2>&1 || {
    cat "$tmp/ds-store.log" >&2
    detach_retry "$dev"
    return 1
  }
  codesign --verify --deep --strict "$mnt/$product.app" || {
    detach_retry "$dev"
    return 1
  }
  rm -rf "$mnt/.fseventsd"
  detach_retry "$dev" || return 1
  rm -f "$dmg"
  diskutil image create from --format ULFO "$rw" "$dmg" >"$tmp/diskutil.log" 2>&1 || {
    cat "$tmp/diskutil.log" >&2
    return 1
  }
  rm -rf "$rw" "$stage"
  codesign --force --sign - "$dmg" >/dev/null 2>&1
}

# package_app <key>: build the .app (and .dmg), verify, write $WORK/<key>.json. Runs in a
# subshell, one per app; returns non-zero on failure.
package_app() {
  local key="$1" dir="$ROOT/apps/$1-bench" product version bin_dir formats out config start
  local app_src dmg_name="" elapsed updater_artifact="" tgz signed dmg_ok=null dmg_bytes=null
  local app_kb bin_bytes
  product="$(product_name "$key")"
  version="$(cd "$dir" && cargo metadata --no-deps --format-version 1 |
    jq -r --arg n "$key-bench" '.packages[] | select(.name == $n) | .version')"
  [[ -n "$VERSION_OVERRIDE" ]] && version="$VERSION_OVERRIDE"
  bin_dir="$dir/target/release"
  formats="app"
  [[ -x "$bin_dir/$key-bench" ]] || {
    warn "$key: $bin_dir/$key-bench not found (build it or drop --skip-build)"
    return 1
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
      deepLinkProtocols: [{schemes: [("battle-" + $key)], name: "Battle deep link", role: "viewer"}],
      fileAssociations: [
        {extensions: ["csv"], mimeType: "text/csv", description: "CSV table", name: "CSV", role: "viewer"},
        {extensions: ["md"], mimeType: "text/markdown", description: "Markdown document", name: "Markdown", role: "viewer"},
        {extensions: ["json"], mimeType: "application/json", description: "JSON file", name: "JSON", role: "viewer"}
      ]
    }' >"$config"

  info "$key: packaging $product $version"
  start="$(now_ms)"
  if ! (cd "$dir" && cargo packager --config "$config" --formats "$formats") >"$out/packager.log" 2>&1; then
    tail -n 30 "$out/packager.log" >&2
    warn "$key: cargo packager failed (full log: $out/packager.log)"
    return 1
  fi

  app_src="$(find "$out" -maxdepth 2 -name "$product.app" -type d | head -n1)"
  [[ -n "$app_src" ]] || {
    warn "$key: .app missing in $out"
    return 1
  }
  rm -rf "$DIST/$product.app"
  mv "$app_src" "$DIST/"
  if [[ $APP_ONLY -eq 0 ]]; then
    dmg_name="${product}_${version}_$(arch_name).dmg"
    info "$key: building the DMG"
    make_dmg "$DIST/$product.app" "$product" "$DIST/$dmg_name" "$out" || {
      warn "$key: DMG step failed"
      return 1
    }
  fi
  elapsed=$(($(now_ms) - start))
  # cargo-packager writes <Product>.app.tar.gz and .sig next to the .app when a key is set.
  if [[ -n "${CARGO_PACKAGER_SIGN_PRIVATE_KEY:-}" ]]; then
    tgz="$(find "$out" -maxdepth 2 -name '*.app.tar.gz' -type f | head -n1)"
    [[ -n "$tgz" && -f "$tgz.sig" ]] || {
      warn "$key: signed updater artifact missing in $out (see $out/packager.log)"
      return 1
    }
    updater_artifact="$(basename "$tgz")"
    mv -f "$tgz" "$tgz.sig" "$DIST/"
  fi

  codesign --verify --deep --strict "$DIST/$product.app" 2>"$out/codesign.log" &&
    signed=true || signed=false
  if [[ -n "$dmg_name" ]]; then
    hdiutil verify "$DIST/$dmg_name" >/dev/null 2>&1 && dmg_ok=true || dmg_ok=false
    dmg_bytes="$(stat -f%z "$DIST/$dmg_name")"
  fi
  app_kb="$(du -sk "$DIST/$product.app" | cut -f1)"
  bin_bytes="$(stat -f%z "$bin_dir/$key-bench")"

  jq -n --arg product "$product" --arg version "$version" \
    --arg dmg "$dmg_name" --arg ts "$(iso_now)" --arg updater "$updater_artifact" \
    --argjson ms "$elapsed" --argjson app_kb "$app_kb" --argjson dmg_bytes "$dmg_bytes" \
    --argjson bin_bytes "$bin_bytes" --argjson signed "$signed" --argjson dmg_ok "$dmg_ok" \
    '{product: $product, version: $version, timestamp: $ts,
      packaging_ms: $ms, binary_bytes: $bin_bytes, app_kib: $app_kb,
      dmg: (if $dmg == "" then null else $dmg end), dmg_bytes: $dmg_bytes,
      adhoc_signature_valid: $signed, dmg_checksum_valid: $dmg_ok,
      updater_artifact: (if $updater == "" then null else $updater end)}' >"$WORK/$key.json"

  info "$key: $product.app ($app_kb KiB)${dmg_name:+, $dmg_name ($dmg_bytes bytes)} in ${elapsed} ms"
}

FAILED=()
TODO=()
for key in "${KEYS[@]}"; do
  validate_key "$key"
  dir="$ROOT/apps/$key-bench"
  [[ -f "$dir/Cargo.toml" ]] || {
    warn "skip $key: $dir/Cargo.toml not found"
    continue
  }
  if [[ $SKIP_BUILD -eq 0 ]]; then
    info "$key: cargo build --release"
    (cd "$dir" && cargo build --release) || {
      warn "$key: build failed"
      FAILED+=("$key")
      continue
    }
  fi
  TODO+=("$key")
done

# Fan out: at most $JOBS apps at once. Each app has its own work dir, DMG volume name and
# result file, so nothing is shared until the summary below.
PIDS=()
for key in "${TODO[@]}"; do
  while [[ "$(jobs -pr | wc -l)" -ge "$JOBS" ]]; do sleep 0.2; done
  package_app "$key" &
  PIDS+=("$!")
done
for i in "${!TODO[@]}"; do
  wait "${PIDS[$i]}" || FAILED+=("${TODO[$i]}")
done

for key in "${TODO[@]}"; do
  [[ -f "$WORK/$key.json" ]] || continue
  tmp="$(mktemp)"
  jq --arg key "$key" --slurpfile e "$WORK/$key.json" '.[$key] = $e[0]' "$SUMMARY" >"$tmp" &&
    mv "$tmp" "$SUMMARY"
done

rm -rf "$WORK"
info "bundles in $DIST (summary: $SUMMARY)"
if [[ ${#FAILED[@]} -gt 0 ]]; then
  die "failed: ${FAILED[*]}"
fi
