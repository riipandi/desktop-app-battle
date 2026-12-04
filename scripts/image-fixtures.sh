#!/usr/bin/env bash
# Generate deterministic PNG thumbnails for the image-grid benchmark.
#
# Usage: scripts/image-fixtures.sh [out-dir]   (default: results/tmp/images)
#
# Output: thumb_0000.png .. thumb_0999.png, 1,000 files of 256x256, 8-bit RGB.
# The picture is computed from the file index only (no randomness): solid
# colors, horizontal gradients, vertical gradients, and diagonal gradients, in
# rotation. Files are written with python3 (stdlib zlib + struct), so the
# script needs nothing beyond the Xcode Command Line Tools. Existing
# thumb_*.png files in the directory are replaced; other files are left alone.
#
# The PNG bytes depend on the zlib build; the pixel content never does.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
}

case "${1:-}" in
  -h | --help)
    usage
    exit 0
    ;;
  -*) die "unknown option: $1 (see --help)" ;;
esac
[[ $# -le 1 ]] || {
  usage >&2
  exit 2
}

require_tool python3 "It ships with the Xcode Command Line Tools: xcode-select --install"

OUT="${1:-$ROOT/results/tmp/images}"
mkdir -p "$OUT"
# Replace our own files only.
find "$OUT" -maxdepth 1 -type f -name 'thumb_*.png' -delete

python3 -I - "$OUT" <<'PY'
import os
import struct
import sys
import zlib

out_dir = sys.argv[1]
COUNT = 1000
SIZE = 256


def chunk(tag, data):
    body = tag + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def png(width, height, rows):
    """rows: list of bytes objects, each width*3 bytes (RGB)."""
    raw = b"".join(b"\x00" + row for row in rows)  # filter type 0 per row
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 6))
        + chunk(b"IEND", b"")
    )


def lerp(a, b, t, steps):
    return a + (b - a) * t // (steps - 1)


def colors(i):
    c1 = ((i * 37) % 256, (i * 91 + 40) % 256, (i * 53 + 80) % 256)
    c2 = (255 - c1[0], (c1[1] + 128) % 256, (c1[2] * 3 + 17) % 256)
    return c1, c2


def image(i):
    c1, c2 = colors(i)
    kind = i % 4
    if kind == 0:  # solid
        row = bytes(c1) * SIZE
        return [row] * SIZE
    if kind == 1:  # horizontal gradient (same row everywhere)
        row = bytes(lerp(c1[ch], c2[ch], x, SIZE) for x in range(SIZE) for ch in range(3))
        return [row] * SIZE
    if kind == 2:  # vertical gradient (one color per row)
        return [bytes(lerp(c1[ch], c2[ch], y, SIZE) for ch in range(3)) * SIZE for y in range(SIZE)]
    # diagonal: rotate the horizontal-gradient row by one pixel per line
    row = bytes(lerp(c1[ch], c2[ch], x, SIZE) for x in range(SIZE) for ch in range(3))
    twice = row + row
    return [twice[(y * 3) % len(row):(y * 3) % len(row) + len(row)] for y in range(SIZE)]


for i in range(COUNT):
    path = os.path.join(out_dir, "thumb_%04d.png" % i)
    with open(path, "wb") as fh:
        fh.write(png(SIZE, SIZE, image(i)))
PY

COUNT="$(find "$OUT" -maxdepth 1 -type f -name 'thumb_*.png' | wc -l | tr -d ' ')"
[[ "$COUNT" == "1000" ]] || die "expected 1000 PNG files, found $COUNT"

# Spot-check that the files are real PNGs (sips ships with macOS).
if command -v sips >/dev/null 2>&1; then
  dims="$(sips -g pixelWidth -g pixelHeight "$OUT/thumb_0001.png" | awk '/pixel(Width|Height)/ {printf "%s ", $2}')"
  [[ "$dims" == "256 256 " ]] || die "thumb_0001.png is not 256x256 (sips says: $dims)"
fi

if command -v shasum >/dev/null 2>&1; then
  SUM="$(cd "$OUT" && find . -maxdepth 1 -name 'thumb_*.png' | LC_ALL=C sort | xargs cat | shasum -a 256 | cut -d' ' -f1)"
else
  SUM="$(cd "$OUT" && find . -maxdepth 1 -name 'thumb_*.png' | LC_ALL=C sort | xargs cat | sha256sum | cut -d' ' -f1)"
fi
TOTAL="$(find "$OUT" -maxdepth 1 -name 'thumb_*.png' -exec cat {} + | wc -c | tr -d ' ')"
info "wrote $COUNT PNG files (256x256, $TOTAL bytes total) to $OUT; combined sha256 ${SUM:0:16}"
