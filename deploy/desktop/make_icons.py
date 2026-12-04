#!/usr/bin/env python3
"""Draws the desktop app's icons, one per platform style, from one mark.

The mark: two speech bubbles linked like a chain, 絆 ("bond") made of
conversation, "Deep bonds, instant conversations". Indigo (the kit's accent)
for Kizuna, amber for Kizuna Dev, so testers tell the two installs apart.

Each platform's guidelines:
- macOS: Apple's 1024-px grid, an 824-px continuous-corner (superellipse)
  body, light from above, soft shadows under the body and the mark.
- Windows (Fluent): no plate; the mark itself in colour, lit from the top
  left, with a soft shadow; small sizes get bolder strokes and no shadow.
- Linux (GNOME HIG): a rounded plate seen slightly from above, with a darker
  bottom lip; 128, 256 and 512 px for the hicolor theme.

Everything is drawn from signed distances, so each size is rendered sharp
(no resampling). Standard library only.

    python3 deploy/desktop/make_icons.py [preview-dir]

Writes deploy/desktop/icons/<prod|dev>/: macos.png (1024; the .icns is made
from it), windows.ico (16-256), linux-128.png, linux-256.png, linux-512.png.
With a preview dir, also writes the Windows sizes there as PNGs.
"""

import math
import struct
import sys
import zlib
from pathlib import Path

OUT = Path(__file__).resolve().parent / "icons"

# tokens.rs: INDIGO and AMBER, steps 300 to 700.
PALETTES = {
    "prod": {
        "plate": (0x7C84F5, 0x4A4DB9),  # body: lit top → deep bottom
        "lip": 0x383B8E,
        "back": (0x97A3FA, 0x5B5EE3),  # Windows: the back bubble, lighter
        "front": (0x757EEF, 0x4A4DB9),  # Windows: the front bubble (stays clear of dark taskbars)
        "ink": (0xFFFFFF, 0xE4ECFF),  # the mark on a plate
        "shade": 0x1B1D47,
    },
    "dev": {
        "plate": (0xCFA261, 0x865000),
        "lip": 0x673D00,
        "back": (0xE4C192, 0xA46200),
        "front": (0xCFA261, 0x865000),
        "ink": (0xFFFFFF, 0xFFF3D4),
        "shade": 0x341D00,
    },
}


# ── geometry (units: the mark's bubbles have radius 0.36) ──────────────────


def clamp(v, lo=0.0, hi=1.0):
    return lo if v < lo else hi if v > hi else v


def smooth(e0, e1, x):
    t = clamp((x - e0) / (e1 - e0))
    return t * t * (3 - 2 * t)


def superellipse(x, y, half, n=5.0):
    """Approximate distance to Apple's continuous-corner square."""
    ax, ay = abs(x) / half, abs(y) / half
    if ax < 1e-9 and ay < 1e-9:
        return -half
    f = (ax**n + ay**n) ** (1 / n)
    # Divided by f's gradient length, so the edge is one pixel wide all round.
    norm = math.hypot(ax ** (n - 1), ay ** (n - 1)) / max(f ** (n - 1), 1e-9)
    return (f - 1) * half / max(norm, 1e-9)


def rounded_rect(x, y, hw, hh, r):
    qx, qy = abs(x) - hw + r, abs(y) - hh + r
    return math.hypot(max(qx, 0), max(qy, 0)) + min(max(qx, qy), 0) - r


def triangle(px, py, a, b, c):
    """Signed distance to a triangle (Inigo Quilez)."""

    def sub(p, q):
        return (p[0] - q[0], p[1] - q[1])

    def dot(p, q):
        return p[0] * q[0] + p[1] * q[1]

    p = (px, py)
    e0, e1, e2 = sub(b, a), sub(c, b), sub(a, c)
    v0, v1, v2 = sub(p, a), sub(p, b), sub(p, c)

    def edge(v, e):
        t = clamp(dot(v, e) / dot(e, e))
        return (v[0] - e[0] * t, v[1] - e[1] * t)

    pq0, pq1, pq2 = edge(v0, e0), edge(v1, e1), edge(v2, e2)
    s = 1 if e0[0] * e2[1] - e0[1] * e2[0] > 0 else -1
    # Component-wise minimum, as GLSL's min(vec2, vec2).
    dist = min(dot(pq0, pq0), dot(pq1, pq1), dot(pq2, pq2))
    inside = min(
        s * (v0[0] * e0[1] - v0[1] * e0[0]),
        s * (v1[0] * e1[1] - v1[1] * e1[0]),
        s * (v2[0] * e2[1] - v2[1] * e2[0]),
    )
    return -math.sqrt(dist) * (1 if inside > 0 else -1)


class Mark:
    """Two ring-shaped speech bubbles, linked. `bold` thickens the strokes
    for small sizes."""

    R, OFF, CY = 0.36, 0.215, -0.04

    def __init__(self, bold=1.0):
        self.w = 0.125 * bold
        self.gap = 0.075 * min(bold, 1.25)
        r = self.R
        # Each bubble's tail: a short wedge off its outer, lower side,
        # pointing down and out (angles from the outward horizontal, down).
        self.tails = []
        for side in (-1, 1):
            cx = side * self.OFF

            def at(angle, dist, cx=cx, side=side):
                a = math.radians(angle)
                return (cx + side * dist * math.cos(a), self.CY + dist * math.sin(a))

            self.tails.append((at(28, r), at(72, r), at(52, r + self.w / 2 + 0.13)))

    def bubble(self, side, x, y):
        """Distance to bubble `side` (0 left, 1 right): ring ∪ tail."""
        cx = (-1 if side == 0 else 1) * self.OFF
        ring = abs(math.hypot(x - cx, y - self.CY) - self.R) - self.w / 2
        a, b, c = self.tails[side]
        tail = triangle(x, y, a, b, c) - 0.012  # softened corners
        return min(ring, tail)

    def layers(self, x, y):
        """(front, back) distances: which bubble lies on top swaps between
        the upper and lower crossing, so they interlock."""
        left, right = self.bubble(0, x, y), self.bubble(1, x, y)
        return (left, right) if y < self.CY else (right, left)

    def coverage(self, x, y, px):
        """(front, back) coverage; the back one is cut where the front one
        crosses it, leaving a gap that reads as 'under'."""
        front, back = self.layers(x, y)
        f = cover(front, px)
        b = cover(back, px) * (1 - cover(front - self.gap, px))
        return f, b

    def distance(self, x, y):
        return min(self.bubble(0, x, y), self.bubble(1, x, y))

    # Extent, for skipping empty pixels.
    BOX = (-0.80, -0.62, 0.80, 0.68)


def cover(d, px):
    return clamp(0.5 - d / px)


def rgb(h):
    return ((h >> 16) & 255, (h >> 8) & 255, h & 255)


def lerp(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


class Canvas:
    """Premultiplied RGBA floats, composited 'over'."""

    def __init__(self):
        self.c = [0.0, 0.0, 0.0, 0.0]

    def over(self, color, alpha):
        if alpha <= 0:
            return
        k = 1 - alpha
        c = self.c
        c[0] = color[0] * alpha + c[0] * k
        c[1] = color[1] * alpha + c[1] * k
        c[2] = color[2] * alpha + c[2] * k
        c[3] = alpha + c[3] * k

    def bytes(self):
        r, g, b, a = self.c
        if a <= 0:
            return b"\0\0\0\0"
        return bytes((round(clamp(r / a, 0, 255)), round(clamp(g / a, 0, 255)),
                      round(clamp(b / a, 0, 255)), round(a * 255)))


def render(size, units_per_canvas, pixel):
    """Rows of RGBA bytes; `pixel(x, y, px)` paints one pixel (x, y centred,
    in mark units; px = one pixel in those units)."""
    px = units_per_canvas / size
    rows = []
    for j in range(size):
        y = (j + 0.5) * px - units_per_canvas / 2
        row = bytearray()
        for i in range(size):
            x = (i + 0.5) * px - units_per_canvas / 2
            row += pixel(x, y, px)
        rows.append(bytes(row))
    return rows


def in_box(x, y, pad=0.0):
    x0, y0, x1, y1 = Mark.BOX
    return x0 - pad <= x <= x1 + pad and y0 - pad <= y <= y1 + pad


# ── platform styles ────────────────────────────────────────────────────────


def macos(size, pal):
    """Apple grid: body 824/1024, i.e. half-width 0.805 of the half-canvas."""
    mark = Mark()
    half = 1.05  # body half-width in mark units: mark ≈ 62 % of the body
    units = 2 * half / (824 / 1024)
    top, bottom = rgb(pal["plate"][0]), rgb(pal["plate"][1])
    ink_top, ink_bottom = rgb(pal["ink"][0]), rgb(pal["ink"][1])
    shade = rgb(pal["shade"])

    def pixel(x, y, px):
        c = Canvas()
        # Drop shadow: 12 px down, 28 px soft (at 1024).
        k = units / 1024
        d = superellipse(x, y - 12 * k, half)
        c.over((0, 0, 0), 0.30 * (1 - smooth(-28 * k, 28 * k, d)))
        body = cover(superellipse(x, y, half), px)
        if body > 0:
            t = (y + half) / (2 * half)
            col = lerp(top, bottom, t)
            # A soft glow from the top, as if lit from above.
            glow = 0.10 * (1 - smooth(0.0, 1.3, math.hypot(x, y + half * 0.9)))
            col = lerp(col, (255, 255, 255), glow)
            c.over(col, body)
            if in_box(x, y, 0.1):
                # The mark's own shadow on the body.
                sd = mark.distance(x, y - 0.03)
                c.over(shade, body * 0.28 * (1 - smooth(-0.04, 0.05, sd)))
                f, b = mark.coverage(x, y, px)
                ink = lerp(ink_top, ink_bottom, clamp((y + 0.6) / 1.3))
                c.over(ink, body * b)
                c.over(ink, body * f)
        return c.bytes()

    return render(size, units, pixel)


def windows(size, pal):
    """Fluent: the mark alone, full colour, lit from the top left."""
    bold = 1.0 if size >= 48 else 1.35 if size >= 24 else 1.6
    mark = Mark(bold)
    units = 1.70 if size >= 48 else 1.62
    back_a, back_b = rgb(pal["back"][0]), rgb(pal["back"][1])
    front_a, front_b = rgb(pal["front"][0]), rgb(pal["front"][1])
    shadow = size >= 32

    def pixel(x, y, px):
        c = Canvas()
        if shadow:
            sd = mark.distance(x, y - 0.035)
            c.over((0, 0, 0), 0.22 * (1 - smooth(-0.03, 0.06, sd)))
        f, b = mark.coverage(x, y, px)
        t = clamp((x + y + 1.2) / 2.4)  # top left → bottom right
        left_front = y < Mark.CY
        # The front (left, darker) bubble and the back (right, lighter) one
        # keep their colours on both crossings.
        cf = lerp(front_a, front_b, t) if left_front else lerp(back_a, back_b, t)
        cb = lerp(back_a, back_b, t) if left_front else lerp(front_a, front_b, t)
        c.over(cb, b)
        c.over(cf, f)
        return c.bytes()

    return render(size, units, pixel)


def linux(size, pal):
    """GNOME: a plate seen slightly from above, darker lip at the bottom."""
    mark = Mark(1.0 if size >= 64 else 1.3)
    half = 1.0
    units = 2 * half / (112 / 128)
    top, bottom = rgb(pal["plate"][0]), rgb(pal["plate"][1])
    lip = rgb(pal["lip"])
    ink_top, ink_bottom = rgb(pal["ink"][0]), rgb(pal["ink"][1])
    k = units / 128  # one pixel of the 128-px design grid
    face_hh = half - 4 * k  # the face; the lip shows 8 grid px below it
    radius = 0.30

    def pixel(x, y, px):
        c = Canvas()
        # Lip: the plate's side, 8 grid px deeper.
        c.over(lip, cover(rounded_rect(x, y - 4 * k, half, face_hh, radius), px))
        face = cover(rounded_rect(x, y - (-4 * k), half, face_hh, radius), px)
        if face > 0:
            col = lerp(top, bottom, clamp((y + half) / (2 * half)))
            c.over(col, face)
            if in_box(x, y, 0.1):
                f, b = mark.coverage(x, y + 4 * k, px)
                ink = lerp(ink_top, ink_bottom, clamp((y + 0.6) / 1.3))
                c.over(ink, face * b)
                c.over(ink, face * f)
        return c.bytes()

    return render(size, units, pixel)


# ── files ──────────────────────────────────────────────────────────────────


def png(rows, size):
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    raw = b"".join(b"\0" + r for r in rows)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def ico(images):
    """An .ico of PNGs (read by Windows Vista and later)."""
    head = struct.pack("<HHH", 0, 1, len(images))
    offset = len(head) + 16 * len(images)
    entries, blobs = b"", b""
    for size, data in images:
        dim = 0 if size >= 256 else size
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
        blobs += data
    return head + entries + blobs


WINDOWS_SIZES = (16, 20, 24, 32, 40, 48, 64, 96, 256)


def main():
    preview = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    for channel, pal in PALETTES.items():
        out = OUT / channel
        out.mkdir(parents=True, exist_ok=True)
        for old in out.glob("icon*"):
            old.unlink()
        (out / "macos.png").write_bytes(png(macos(1024, pal), 1024))
        win = {s: png(windows(s, pal), s) for s in WINDOWS_SIZES}
        (out / "windows.ico").write_bytes(ico(sorted(win.items())))
        for s in (128, 256, 512):
            (out / f"linux-{s}.png").write_bytes(png(linux(s, pal), s))
        if preview:
            preview.mkdir(parents=True, exist_ok=True)
            for s, data in win.items():
                (preview / f"{channel}-windows-{s}.png").write_bytes(data)
        print(f"{out}: macos.png, windows.ico, linux-128/256/512.png")


if __name__ == "__main__":
    main()
