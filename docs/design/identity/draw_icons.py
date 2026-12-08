#!/usr/bin/env python3
"""Draw our own glyphs on Phosphor's 256 grid (offline, deterministic).

    python3 -I docs/design/identity/draw_icons.py          # write src/icons/own/<weight>/<name>.svg
    python3 -I docs/design/identity/draw_icons.py --check  # write nothing; exit 1 if a file is stale

smiley-plus (our add-reaction; Phosphor 2.1.1 has none), in thin, light, regular, bold
and duotone, measured from Phosphor's own files in each weight:
  - the face (eyes and mouth) is smiley-<weight>'s, unchanged;
  - the plus is user-circle-plus-<weight>'s, unchanged, at the upper right (centre 200, 56),
    where v1's Lucide smile-plus had it;
  - the ring is the smiley's (centre 128, 128; mid radius 96; the weight's line), opened round
    the plus with round caps at the angles user-circle-plus opens its ring (cap centres at
    279.6° and 350.4°, the same in every weight);
  - duotone: the regular foreground over a 0.2 disc of radius 96 (as smiley-duotone), with the
    plus area left out by a circular bite (centre 200, 56, radius 52).
If the owner rejects it, the fallback is plain `smiley` (never smiley-sticker).
"""
import math
import os
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
DESIGN = os.path.dirname(HERE)
for _p in (DESIGN, HERE):
    if _p not in sys.path:
        sys.path.insert(0, _p)

import icon_files  # noqa: E402
import svg_path  # noqa: E402

CENTRE, MID = (128.0, 128.0), 96.0
CAPS = (350.4, 279.6 + 360)  # centreline ends, degrees (SVG: y down, angles grow clockwise)
LINE = {"thin": 8, "light": 12, "regular": 16, "bold": 24}
PLUS_CENTRE, BITE = (200.0, 56.0), 52.0
HEAD = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="currentColor">'


def _pt(r, deg):
    t = math.radians(deg)
    return CENTRE[0] + r * math.cos(t), CENTRE[1] + r * math.sin(t)


def _f(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def ring(w):
    """The opened ring as one closed outline with round caps."""
    ro, ri, c = MID + w / 2, MID - w / 2, w / 2
    a, b = CAPS
    o1, o2, i2, i1 = _pt(ro, a), _pt(ro, b), _pt(ri, b), _pt(ri, a)
    large = 1 if (b - a) % 360 > 180 else 0
    return (f"M{_f(o1[0])},{_f(o1[1])}A{_f(ro)},{_f(ro)},0,{large},1,{_f(o2[0])},{_f(o2[1])}"
            f"A{_f(c)},{_f(c)},0,0,1,{_f(i2[0])},{_f(i2[1])}"
            f"A{_f(ri)},{_f(ri)},0,{large},0,{_f(i1[0])},{_f(i1[1])}"
            f"A{_f(c)},{_f(c)},0,0,1,{_f(o1[0])},{_f(o1[1])}Z")


def face(weight):
    """Eyes and mouth: the smiley's subpaths that are not its ring."""
    d = icon_files.load_phosphor(weight, "smiley")["layers"][-1][0]
    keep = []
    for sp in svg_path.subpaths(d):
        x0, y0, x1, y1 = svg_path.bounds(sp)
        if x1 - x0 < 150:
            keep.append(sp)
    if len(keep) != 3:
        raise SystemExit(f"smiley-{weight}: expected two eyes and a mouth, found {len(keep)} parts")
    return "".join(keep)


def plus(weight):
    d = icon_files.load_phosphor(weight, "user-circle-plus")["layers"][-1][0]
    for sp in svg_path.subpaths(d):
        x0, y0, x1, y1 = svg_path.bounds(sp)
        if x0 > 150 and y1 < 100:
            return sp
    raise SystemExit(f"user-circle-plus-{weight}: no plus found at the upper right")


def tone_layer():
    """A disc of radius MID less a circular bite round the plus."""
    (ax, ay), (bx, by) = CENTRE, PLUS_CENTRE
    d = math.hypot(bx - ax, by - ay)
    a = (MID ** 2 - BITE ** 2 + d ** 2) / (2 * d)
    h = math.sqrt(MID ** 2 - a ** 2)
    mx, my = ax + a * (bx - ax) / d, ay + a * (by - ay) / d
    p1 = (mx + h * (by - ay) / d, my - h * (bx - ax) / d)
    p2 = (mx - h * (by - ay) / d, my + h * (bx - ax) / d)
    # long way round the disc from p1 to p2, then the bite's arc back, bulging into the disc
    return (f"M{_f(p1[0])},{_f(p1[1])}A{_f(MID)},{_f(MID)},0,1,0,{_f(p2[0])},{_f(p2[1])}"
            f"A{_f(BITE)},{_f(BITE)},0,0,1,{_f(p1[0])},{_f(p1[1])}Z")


def glyph(weight):
    fg_weight = "regular" if weight == "duotone" else weight
    fg = ring(LINE[fg_weight]) + plus(fg_weight) + face(fg_weight)
    if weight == "duotone":
        return f'{HEAD}<path d="{tone_layer()}" opacity="0.2"/><path d="{fg}"/></svg>'
    return f'{HEAD}<path d="{fg}"/></svg>'


def outputs():
    out = {}
    for w in ("thin", "light", "regular", "bold", "duotone"):
        text = glyph(w)
        icon_files.phosphor(text.encode(), w, f"smiley-plus {w}")
        out[icon_files.own_path(w, "smiley-plus")] = text + "\n"
    return out


def check():
    stale = []
    for path, text in outputs().items():
        try:
            with open(path, encoding="utf-8") as f:
                if f.read() != text:
                    stale.append(path)
        except FileNotFoundError:
            stale.append(path)
    return [f"stale: {os.path.relpath(p, DESIGN)} (run identity/draw_icons.py)" for p in stale]


def main(argv):
    if "--check" in argv:
        problems = check()
        print("\n".join(problems) or "OK: our drawings are fresh")
        return 1 if problems else 0
    for path, text in outputs().items():
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
        print(f"wrote {os.path.relpath(path, DESIGN)}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
