#!/usr/bin/env python3
"""Render the app icon and DMG backgrounds as PNG (stdlib only, deterministic).

Usage: python3 -I scripts/make-icon.py <out-root>
Writes <out-root>/icon/icon-1024{,-dark,-tinted}.png and
<out-root>/dmg/background{,@2x}.png. Shapes are drawn from signed distance
fields with analytic anti-aliasing, so the output is identical on every run.
"""

import math
import os
import struct
import sys
import zlib


# ─── PNG + canvas ────────────────────────────────────────────────────────────


def write_png(path, w, h, px):
    """px: list of premultiplied RGBA floats (0..1), row-major."""
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        row = y * w * 4
        for x in range(w):
            i = row + x * 4
            a = px[i + 3]
            if a <= 0:
                raw += b"\0\0\0\0"
                continue
            for c in range(3):
                raw.append(max(0, min(255, round(px[i + c] / a * 255))))
            raw.append(max(0, min(255, round(a * 255))))

    def chunk(tag, data):
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(png)


class Canvas:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.px = [0.0] * (w * h * 4)

    def paint(self, bbox, coverage, color):
        """coverage(x, y) -> 0..1; color(x, y) -> (r, g, b, a) straight alpha."""
        x0, y0, x1, y1 = (max(0, int(bbox[0])), max(0, int(bbox[1])),
                          min(self.w, int(math.ceil(bbox[2]))),
                          min(self.h, int(math.ceil(bbox[3]))))
        px = self.px
        for y in range(y0, y1):
            py = y + 0.5
            for x in range(x0, x1):
                cov = coverage(x + 0.5, py)
                if cov <= 0:
                    continue
                r, g, b, a = color(x + 0.5, py)
                a *= cov
                i = (y * self.w + x) * 4
                k = 1 - a
                px[i] = r * a + px[i] * k
                px[i + 1] = g * a + px[i + 1] * k
                px[i + 2] = b * a + px[i + 2] * k
                px[i + 3] = a + px[i + 3] * k


def _erase(self, bbox, coverage):
    """Make pixels transparent in proportion to coverage(x, y)."""
    x0, y0 = max(0, int(bbox[0])), max(0, int(bbox[1]))
    x1, y1 = min(self.w, int(math.ceil(bbox[2]))), min(self.h, int(math.ceil(bbox[3])))
    for y in range(y0, y1):
        for x in range(x0, x1):
            k = 1 - coverage(x + 0.5, y + 0.5)
            if k < 1:
                i = (y * self.w + x) * 4
                for j in range(4):
                    self.px[i + j] *= k


Canvas.erase = _erase


# ─── Shapes ──────────────────────────────────────────────────────────────────


def sd_round_rect(x, y, cx, cy, hw, hh, r):
    qx = abs(x - cx) - (hw - r)
    qy = abs(y - cy) - (hh - r)
    return math.hypot(max(qx, 0), max(qy, 0)) + min(max(qx, qy), 0) - r


def sd_capsule(x, y, ax, ay, bx, by, r):
    pax, pay, bax, bay = x - ax, y - ay, bx - ax, by - ay
    h = max(0.0, min(1.0, (pax * bax + pay * bay) / (bax * bax + bay * bay)))
    return math.hypot(pax - bax * h, pay - bay * h) - r


def aa(d, scale=1.0):
    return max(0.0, min(1.0, 0.5 - d / scale))


def hexc(s):
    return tuple(int(s[i:i + 2], 16) / 255 for i in (1, 3, 5))


def lerp(a, b, t):
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(len(a)))


def vgrad(top, bottom, y0, y1, alpha=1.0):
    top, bottom = hexc(top), hexc(bottom)

    def color(_x, y):
        t = max(0.0, min(1.0, (y - y0) / (y1 - y0)))
        return (*lerp(top, bottom, t), alpha)

    return color


# ─── Icon ────────────────────────────────────────────────────────────────────

LIGHT = {
    "bg": ("#3A3F9E", "#151845"),
    "bars": [("#FFB067", "#FF6A3D"), ("#6EF0B8", "#1FB58A"), ("#7DBBFF", "#3D6BFF")],
    "glow": 0.10,
    "base": (1, 1, 1, 0.28),
}
DARK = {
    "bg": ("#26272E", "#0B0B0F"),
    "bars": [("#FF9A57", "#E2552E"), ("#52D9A0", "#169A74"), ("#69A8F5", "#2F5AD8")],
    "glow": 0.06,
    "base": (1, 1, 1, 0.18),
}

S = 1024
BODY = (512, 512, 412, 412, 185)  # Apple macOS grid: 824 px body, ~22.5% corner radius
BARS = [(302, 300), (512, 460), (722, 380)]  # (center x, height)
BAR_W, BAR_R, BASE_Y = 150, 38, 742


def render_icon(theme):
    c = Canvas(S, S)
    cx, cy, hw, hh, r = BODY

    # Drop shadow: soft falloff outside the body, shifted down.
    def shadow_cov(x, y):
        d = sd_round_rect(x, y - 14, cx, cy, hw, hh, r)
        return 0.0 if d > 28 else (1.0 - max(0.0, d) / 28) ** 2

    c.paint((60, 80, 964, 1000), shadow_cov, lambda x, y: (0, 0, 0, 0.22))

    # Body with vertical gradient.
    c.paint((cx - hw - 2, cy - hh - 2, cx + hw + 2, cy + hh + 2),
            lambda x, y: aa(sd_round_rect(x, y, cx, cy, hw, hh, r)),
            vgrad(*theme["bg"], cy - hh, cy + hh))

    # Top glow, clipped to the body.
    def glow_color(x, y):
        t = max(0.0, 1.0 - math.hypot(x - 512, y - 120) / 620)
        return (1, 1, 1, theme["glow"] * t * t)

    c.paint((cx - hw, cy - hh, cx + hw, cy + hh),
            lambda x, y: aa(sd_round_rect(x, y, cx, cy, hw, hh, r)), glow_color)

    # Baseline.
    c.paint((200, BASE_Y + 16, 824, BASE_Y + 46),
            lambda x, y: aa(sd_capsule(x, y, 226, BASE_Y + 31, 798, BASE_Y + 31, 9)),
            lambda x, y: theme["base"])

    # Bars: soft shadow, then gradient fill, then a thin top highlight.
    for (bx, h), (top, bottom) in zip(BARS, theme["bars"]):
        y0, y1 = BASE_Y - h, BASE_Y
        bcx, bcy, bhw, bhh = bx, (y0 + y1) / 2, BAR_W / 2, h / 2

        def bar_shadow(x, y, bcx=bcx, bcy=bcy, bhh=bhh, bhw=bhw):
            d = sd_round_rect(x, y - 10, bcx, bcy, bhw, bhh, BAR_R)
            return 0.0 if d > 24 else 1.0 - max(0.0, d) / 24

        c.paint((bx - bhw - 30, y0 - 20, bx + bhw + 30, y1 + 40), bar_shadow,
                lambda x, y: (0, 0, 0, 0.22))
        c.paint((bx - bhw - 2, y0 - 2, bx + bhw + 2, y1 + 2),
                lambda x, y, bcx=bcx, bcy=bcy, bhw=bhw, bhh=bhh:
                aa(sd_round_rect(x, y, bcx, bcy, bhw, bhh, BAR_R)),
                vgrad(top, bottom, y0, y1))

        def highlight(x, y, bcx=bcx, bcy=bcy, bhw=bhw, bhh=bhh):
            inside = aa(sd_round_rect(x, y, bcx, bcy, bhw, bhh, BAR_R))
            inner = aa(sd_round_rect(x, y + 6, bcx, bcy, bhw, bhh, BAR_R))
            return max(0.0, inside - inner)

        c.paint((bx - bhw, y0, bx + bhw, y0 + 40), highlight, lambda x, y: (1, 1, 1, 0.45))
    return c


def tinted(src):
    """macOS 'tinted' icons are grayscale; the system applies the tint."""
    out = Canvas(src.w, src.h)
    p, q = src.px, out.px
    for i in range(0, len(p), 4):
        lum = 0.2126 * p[i] + 0.7152 * p[i + 1] + 0.0722 * p[i + 2]
        q[i] = q[i + 1] = q[i + 2] = lum
        q[i + 3] = p[i + 3]
    return out


# ─── DMG background ──────────────────────────────────────────────────────────


def render_dmg(scale):
    w, h = 660 * scale, 400 * scale
    c = Canvas(w, h)
    c.paint((0, 0, w, h), lambda x, y: 1.0, vgrad("#F7F8FC", "#E4E7F0", 0, h))
    s = scale
    # Arrow from the app icon (x=165) towards Applications (x=495), at y=190.
    col = (*hexc("#9AA1B8"), 1.0)
    ay = 190 * s
    segments = [
        (250 * s, ay, 395 * s, ay),
        (395 * s, ay, 370 * s, ay - 25 * s),
        (395 * s, ay, 370 * s, ay + 25 * s),
    ]
    for x0, y0, x1, y1 in segments:
        c.paint((min(x0, x1) - 8 * s, min(y0, y1) - 8 * s, max(x0, x1) + 8 * s,
                 max(y0, y1) + 8 * s),
                lambda x, y, x0=x0, y0=y0, x1=x1, y1=y1:
                aa(sd_capsule(x, y, x0, y0, x1, y1, 3.5 * s)),
                lambda x, y: col)
    # Three small bars under the arrow, echoing the icon.
    for i, (bh, color) in enumerate([(14, "#FF8A4C"), (22, "#2BC796"), (18, "#4F86FF")]):
        bx = (310 + i * 20) * s
        c.paint((bx - 7 * s, (300 - bh) * s - 2, bx + 7 * s, 302 * s),
                lambda x, y, bx=bx, bh=bh:
                aa(sd_round_rect(x, y, bx, (300 - bh / 2) * s, 6 * s, bh / 2 * s, 3 * s)),
                lambda x, y, color=color: (*hexc(color), 0.55))
    return c


def main():
    if len(sys.argv) != 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    root = sys.argv[1]
    light = render_icon(LIGHT)
    write_png(f"{root}/icon/icon-1024.png", S, S, light.px)
    write_png(f"{root}/icon/icon-1024-dark.png", S, S, render_icon(DARK).px)
    write_png(f"{root}/icon/icon-1024-tinted.png", S, S, tinted(light).px)
    for scale, name in ((1, "background.png"), (2, "background@2x.png")):
        bg = render_dmg(scale)
        write_png(f"{root}/dmg/{name}", bg.w, bg.h, bg.px)
    render_tray_set(f"{root}/tray")
    return 0


# ─── Tray icons ──────────────────────────────────────────────────────────────
#
# Drawn per target size (not downscaled from the app icon) so edges land on pixel
# boundaries. Geometry is defined on an 18-unit grid (macOS menu bar: 18 pt).
#
#   macOS:   black glyph + alpha, used as a template image (the system tints it for light,
#            dark, highlighted, and inactive menu bars). 18 px @1x, 36 px @2x.
#   Windows/Linux: full-color glyph on transparent background at 16, 20, 24, 32, 48 px,
#            plus .ico files that embed the PNGs.
#
# Variants: "idle" (three bars) and "busy" (third bar shorter, plus a status dot), used for
# the dynamic tray icon update while a DB write or fetch runs.

TRAY_HEIGHTS = (8.5, 13.0, 10.5)  # bar heights in units (18-unit grid)
TRAY_COLORS = ["#FF7A45", "#22C08F", "#4C7DFF"]
TRAY_DOT_COLOR = "#FF3B30"


def px(v):
    """Round half up (Python's round() is banker's rounding)."""
    return math.floor(v + 0.5)


def render_tray(size, variant, template, heights=None):
    u = size / 18.0  # pixels per unit
    c = Canvas(size, size)
    # Integer pixel layout so all three bars get the same width at every size.
    bar_w = max(2, px(3.0 * u))
    gap = max(1, px(2.0 * u))
    total = 3 * bar_w + 2 * gap
    left = (size - total) // 2
    base = px(15.5 * u)
    heights = list(heights or TRAY_HEIGHTS)
    radius = max(0.6, 0.9 * u)
    for i, (h, color) in enumerate(zip(heights, TRAY_COLORS)):
        x0 = left + i * (bar_w + gap)
        x1 = x0 + bar_w
        y0 = base - max(2, px(h * u))
        cx, cy, hw, hh = (x0 + x1) / 2, (y0 + base) / 2, bar_w / 2, (base - y0) / 2
        r = min(radius, hw)
        fill = (0.0, 0.0, 0.0, 1.0) if template else (*hexc(color), 1.0)
        c.paint((x0 - 1, y0 - 1, x1 + 1, base + 1),
                lambda x, y, cx=cx, cy=cy, hw=hw, hh=hh, r=r:
                aa(sd_round_rect(x, y, cx, cy, hw, hh, r)),
                lambda x, y, fill=fill: fill)
    if variant == "busy":
        # Status badge in the top-right corner, with a transparent ring cut out of the bars
        # underneath so it stays legible at 16 px and in template rendering.
        dr = max(1.6, 2.6 * u)
        ring = max(1.2, 1.6 * u)
        dcx, dcy = size - dr - 0.2 * u, dr + 0.2 * u
        bbox = (dcx - dr - ring - 1, dcy - dr - ring - 1, dcx + dr + ring + 1, dcy + dr + ring + 1)
        c.erase(bbox, lambda x, y: aa(math.hypot(x - dcx, y - dcy) - dr - ring))
        fill = (0.0, 0.0, 0.0, 1.0) if template else (*hexc(TRAY_DOT_COLOR), 1.0)
        c.paint(bbox, lambda x, y: aa(math.hypot(x - dcx, y - dcy) - dr),
                lambda x, y, fill=fill: fill)
    return c


def png_bytes(path):
    with open(path, "rb") as f:
        return f.read()


def write_ico(path, png_paths):
    """ICO container with embedded PNG images (supported since Windows Vista)."""
    images = [png_bytes(p) for p in png_paths]
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries, data = b"", b""
    for blob in images:
        w, h = struct.unpack(">II", blob[16:24])
        entries += struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
        data += blob
    with open(path, "wb") as f:
        f.write(header + entries + data)


TRAY_ANIM_FRAMES = 8


def tray_anim_heights(frame):
    """Bar heights for one frame of the 'working' animation: a wave across the three bars."""
    out = []
    for i in range(3):
        phase = 2 * math.pi * (frame / TRAY_ANIM_FRAMES - i / 3)
        out.append(round(4.0 + 9.0 * (0.5 + 0.5 * math.sin(phase)), 3))
    return out


def render_tray_set(out):
    for variant, mac_name in (("idle", "trayTemplate"), ("busy", "trayBusyTemplate")):
        for scale, suffix in ((1, ""), (2, "@2x")):
            img = render_tray(18 * scale, variant, template=True)
            write_png(f"{out}/macos/{mac_name}{suffix}.png", img.w, img.h, img.px)
        paths = []
        for size in (16, 20, 24, 32, 48):
            img = render_tray(size, variant, template=False)
            name = "tray" if variant == "idle" else "tray-busy"
            p = f"{out}/color/{name}-{size}.png"
            write_png(p, size, size, img.px)
            paths.append(p)
        write_ico(f"{out}/{'tray' if variant == 'idle' else 'tray-busy'}.ico",
                  [p for p in paths if not p.endswith("-20.png")])
    # Animation frames for the "working" state, played at 10 fps while a long task runs.
    for f in range(TRAY_ANIM_FRAMES):
        h = tray_anim_heights(f)
        for scale, suffix in ((1, ""), (2, "@2x")):
            img = render_tray(18 * scale, "idle", template=True, heights=h)
            write_png(f"{out}/macos/anim/trayAnim{f}Template{suffix}.png", img.w, img.h, img.px)
        for size in (16, 24, 32):
            img = render_tray(size, "idle", template=False, heights=h)
            write_png(f"{out}/color/anim/tray-anim{f}-{size}.png", size, size, img.px)


if __name__ == "__main__":
    sys.exit(main())
