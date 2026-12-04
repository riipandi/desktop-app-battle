#!/usr/bin/env bash
# Build the app icon and DMG assets in assets/ (deterministic; macOS tools only).
#
# Usage: scripts/make-icon.sh
#
# Output:
#   assets/icon/icon-1024.png, icon-1024-dark.png, icon-1024-tinted.png
#   assets/icon/AppIcon.icns    (all sizes 16–1024, from the light master)
#   assets/icon/icon-{16,32,64,128,256,512}.png  (for Windows .ico / Linux icon themes)
#   assets/dmg/background.png, background@2x.png, LICENSE.txt (kept as is)
#   assets/tray/macos/tray{,Busy}Template{,@2x}.png   (macOS menu bar template images)
#   assets/tray/color/tray{,-busy}-{16,20,24,32,48}.png and assets/tray/tray{,-busy}.ico
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

require_tool python3
require_tool sips "sips ships with macOS."
require_tool iconutil "iconutil ships with macOS (Xcode Command Line Tools)."

ASSETS="$ROOT/assets"
info "rendering PNG masters"
python3 -I "$ROOT/scripts/make-icon.py" "$ASSETS"

ICONSET="$(mktemp -d)/AppIcon.iconset"
mkdir -p "$ICONSET"
trap 'rm -rf "$(dirname "$ICONSET")"' EXIT

MASTER="$ASSETS/icon/icon-1024.png"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$MASTER" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" "$MASTER" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$ASSETS/icon/AppIcon.icns"

for size in 16 32 64 128 256 512; do
  sips -z "$size" "$size" "$MASTER" --out "$ASSETS/icon/icon-$size.png" >/dev/null
done

info "wrote assets/icon, assets/dmg, assets/tray"
