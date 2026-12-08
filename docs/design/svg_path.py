"""SVG path geometry for the icon checks: parse a path's d, split it into
subpaths, flatten it into polygons, measure bounds and rasterise it (nonzero
rule). Enough for Phosphor's filled outlines, Tabler's stroked lines are not
measured here. Python 3.9 standard library only.
"""
import math
import re

_ARGS = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "T": 2, "A": 7, "Z": 0}


def _tokens(d):
    """Tokens of a path; arc flags written without separators ("a8,8,0,0110,10") are split."""
    out = []
    for cmd, args in re.findall(r"([MmLlHhVvCcSsQqTtAaZz])([^MmLlHhVvCcSsQqTtAaZz]*)", d):
        out.append(cmd)
        if cmd in "Aa":
            nums, rest = [], args
            while rest.strip(" ,"):
                for k in range(7):
                    rest = rest.lstrip(" ,")
                    if k in (3, 4):
                        nums.append(rest[0])
                        rest = rest[1:]
                    else:
                        m = re.match(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?", rest)
                        nums.append(m.group(0))
                        rest = rest[m.end():]
            out += nums
        else:
            out += re.findall(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?", args)
    return out


def parse(d):
    """A path as absolute segments: [("M", x, y), ("L", x, y), ("C", ...), ("A", ...), ("Z",)]."""
    toks, i, out = _tokens(d), 0, []
    cx = cy = sx = sy = 0.0
    prev_ctrl, prev_cmd, cmd = None, "", ""
    while i < len(toks):
        if re.match(r"[A-Za-z]", toks[i]):
            cmd = toks[i]
            i += 1
        up, rel = cmd.upper(), cmd.islower()
        n = _ARGS[up]
        args = [float(t) for t in toks[i:i + n]]
        i += n
        ox, oy = (cx, cy) if rel else (0.0, 0.0)
        if up == "Z":
            out.append(("Z",))
            cx, cy = sx, sy
            prev_ctrl = None
            prev_cmd = "Z"
            continue
        if up == "M":
            cx, cy = args[0] + ox, args[1] + oy
            sx, sy = cx, cy
            out.append(("M", cx, cy))
            cmd = "l" if rel else "L"  # following pairs are lines
            prev_ctrl = None
        elif up == "L":
            cx, cy = args[0] + ox, args[1] + oy
            out.append(("L", cx, cy))
            prev_ctrl = None
        elif up == "H":
            cx = args[0] + (cx if rel else 0.0)
            out.append(("L", cx, cy))
            prev_ctrl = None
        elif up == "V":
            cy = args[0] + (cy if rel else 0.0)
            out.append(("L", cx, cy))
            prev_ctrl = None
        elif up in "CS":
            if up == "S":
                x1, y1 = (2 * cx - prev_ctrl[0], 2 * cy - prev_ctrl[1]) if prev_cmd in "CS" and prev_ctrl else (cx, cy)
                x2, y2, x, y = args[0] + ox, args[1] + oy, args[2] + ox, args[3] + oy
            else:
                x1, y1, x2, y2 = args[0] + ox, args[1] + oy, args[2] + ox, args[3] + oy
                x, y = args[4] + ox, args[5] + oy
            out.append(("C", cx, cy, x1, y1, x2, y2, x, y))
            prev_ctrl = (x2, y2)
            cx, cy = x, y
        elif up in "QT":
            if up == "T":
                x1, y1 = (2 * cx - prev_ctrl[0], 2 * cy - prev_ctrl[1]) if prev_cmd in "QT" and prev_ctrl else (cx, cy)
                x, y = args[0] + ox, args[1] + oy
            else:
                x1, y1, x, y = args[0] + ox, args[1] + oy, args[2] + ox, args[3] + oy
            out.append(("Q", cx, cy, x1, y1, x, y))
            prev_ctrl = (x1, y1)
            cx, cy = x, y
        elif up == "A":
            rx, ry, rot, large, sweep = args[:5]
            x, y = args[5] + ox, args[6] + oy
            out.append(("A", cx, cy, rx, ry, rot, int(large), int(sweep), x, y))
            prev_ctrl = None
            cx, cy = x, y
        prev_cmd = up
    return out


def _arc_points(x1, y1, rx, ry, phi, fa, fs, x2, y2, n=24):
    """Points along an SVG arc (endpoint form), after (x1, y1)."""
    if rx == 0 or ry == 0 or (x1 == x2 and y1 == y2):
        return [(x2, y2)]
    p = math.radians(phi)
    cp, sp = math.cos(p), math.sin(p)
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    x1p, y1p = cp * dx + sp * dy, -sp * dx + cp * dy
    rx, ry = abs(rx), abs(ry)
    lam = (x1p / rx) ** 2 + (y1p / ry) ** 2
    if lam > 1:
        rx, ry = rx * math.sqrt(lam), ry * math.sqrt(lam)
    num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p
    den = rx * rx * y1p * y1p + ry * ry * x1p * x1p
    co = math.sqrt(max(0.0, num / den)) * (-1 if fa == fs else 1)
    cxp, cyp = co * rx * y1p / ry, -co * ry * x1p / rx
    cx = cp * cxp - sp * cyp + (x1 + x2) / 2
    cy = sp * cxp + cp * cyp + (y1 + y2) / 2

    def ang(ux, uy, vx, vy):
        a = math.atan2(ux * vy - uy * vx, ux * vx + uy * vy)
        return a

    t1 = ang(1, 0, (x1p - cxp) / rx, (y1p - cyp) / ry)
    dt = ang((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry)
    if not fs and dt > 0:
        dt -= 2 * math.pi
    elif fs and dt < 0:
        dt += 2 * math.pi
    out = []
    for k in range(1, n + 1):
        t = t1 + dt * k / n
        out.append((cx + rx * math.cos(t) * cp - ry * math.sin(t) * sp, cy + rx * math.cos(t) * sp + ry * math.sin(t) * cp))
    out[-1] = (x2, y2)
    return out


def polygons(segs, n=16):
    """Flatten absolute segments into closed polygons."""
    polys, cur = [], []
    for s in segs:
        k = s[0]
        if k == "M":
            if len(cur) > 1:
                polys.append(cur)
            cur = [(s[1], s[2])]
        elif k == "L":
            cur.append((s[1], s[2]))
        elif k == "C":
            _, x0, y0, x1, y1, x2, y2, x3, y3 = s
            for j in range(1, n + 1):
                t = j / n
                u = 1 - t
                cur.append((u ** 3 * x0 + 3 * u * u * t * x1 + 3 * u * t * t * x2 + t ** 3 * x3,
                            u ** 3 * y0 + 3 * u * u * t * y1 + 3 * u * t * t * y2 + t ** 3 * y3))
        elif k == "Q":
            _, x0, y0, x1, y1, x2, y2 = s
            for j in range(1, n + 1):
                t = j / n
                u = 1 - t
                cur.append((u * u * x0 + 2 * u * t * x1 + t * t * x2, u * u * y0 + 2 * u * t * y1 + t * t * y2))
        elif k == "A":
            cur += _arc_points(*s[1:], n=max(8, n))
        elif k == "Z":
            if len(cur) > 1:
                polys.append(cur)
            cur = [cur[0]] if cur else []
    if len(cur) > 1:
        polys.append(cur)
    return polys


def bounds(d):
    pts = [p for poly in polygons(parse(d)) for p in poly]
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    return (min(xs), min(ys), max(xs), max(ys))


def raster(ds, size=64, box=256.0):
    """Coverage of one or more paths as a set of (x, y) cells (nonzero rule, sampled at cell centres)."""
    polys = [p for d in ds for p in polygons(parse(d))]
    edges = []
    for poly in polys:
        for (x0, y0), (x1, y1) in zip(poly, poly[1:] + poly[:1]):
            if y0 != y1:
                edges.append((x0, y0, x1, y1))
    cells, scale = set(), box / size
    for row in range(size):
        y = (row + 0.5) * scale
        xs = []
        for x0, y0, x1, y1 in edges:
            if (y0 <= y < y1) or (y1 <= y < y0):
                xs.append((x0 + (y - y0) * (x1 - x0) / (y1 - y0), 1 if y1 > y0 else -1))
        xs.sort()
        wind = 0
        for (xa, w), nxt in zip(xs, xs[1:] + [(None, 0)]):
            wind += w
            if wind != 0 and nxt[0] is not None:
                for col in range(max(0, math.ceil(xa / scale - 0.5)), min(size, math.floor(nxt[0] / scale - 0.5) + 1)):
                    cells.add((col, row))
    return cells


def subpaths(d):
    """Split d into subpaths, each starting with an absolute M, so any subset can be drawn on its own."""
    out, cur, start = [], [], None
    for s in parse(d):
        if s[0] == "M":
            if cur:
                out.append(cur)
            cur = [s]
        else:
            cur.append(s)
    if cur:
        out.append(cur)
    return [serialise(sp) for sp in out]


def _n(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def serialise(segs):
    out = []
    for s in segs:
        k = s[0]
        if k in "ML":
            out.append(f"{k}{_n(s[1])},{_n(s[2])}")
        elif k == "C":
            out.append("C" + ",".join(_n(v) for v in s[3:]))
        elif k == "Q":
            out.append("Q" + ",".join(_n(v) for v in s[3:]))
        elif k == "A":
            rx, ry, rot, la, sw, x, y = s[3:]
            out.append(f"A{_n(rx)},{_n(ry)},{_n(rot)},{la},{sw},{_n(x)},{_n(y)}")
        elif k == "Z":
            out.append("Z")
    return "".join(out)
