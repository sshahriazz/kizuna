#!/usr/bin/env python3
"""Palette engine and WCAG 2.2 contrast check for the identity directions (D0).

Each direction keeps its palette as data in `<direction>.json` next to this file:
12-step OKLCH scales (Radix step roles), semantic tokens for four themes (light,
dark, high-contrast light, high-contrast dark) and per-person hues. This script
turns OKLCH into sRGB (reducing chroma until the colour fits the sRGB gamut, so
hue and lightness are kept), resolves every token and checks every colour pair
the pages draw.

    python3 docs/design/identity/contrast.py            # full table, exit 1 on any failure
    python3 docs/design/identity/contrast.py --summary  # one line per theme, plus failures
    python3 docs/design/identity/contrast.py sumi       # one direction only

Minimums: body text 4.5:1 and UI parts (control borders, focus ring, badges,
presence dots, status icons) 3:1. High-contrast themes ask for 7:1 and 4.5:1.

Standard library only. `build.py` imports this module to write the pages, so the
pages show exactly the values checked here.
"""
import json
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DIRECTIONS = ["washi", "sumi", "matsuri"]
THEMES = ["light", "dark", "hc-light", "hc-dark"]
STEPS = 12

# What each step of a 12-step scale is for (after Radix Colors).
STEP_ROLES = [
    "App background",
    "Subtle background",
    "UI element background",
    "Hovered UI element",
    "Active / selected element",
    "Subtle borders, separators",
    "UI element border",
    "Strong border, hovered border",
    "Solid background",
    "Hovered solid background",
    "Low-contrast text",
    "High-contrast text",
]

# ---------------------------------------------------------------- colour maths


def _oklab_to_linear_srgb(L, a, b):
    l_ = L + 0.3963377774 * a + 0.2158037573 * b
    m_ = L - 0.1055613458 * a - 0.0638541728 * b
    s_ = L - 0.0894841775 * a - 1.2914855480 * b
    l, m, s = l_ ** 3, m_ ** 3, s_ ** 3
    return (
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    )


def _lin_oklch(L, C, h):
    return _oklab_to_linear_srgb(L, C * math.cos(math.radians(h)), C * math.sin(math.radians(h)))


def _in_gamut(rgb, eps=1e-6):
    return all(-eps <= v <= 1 + eps for v in rgb)


def fit_chroma(L, C, h):
    """Largest chroma <= C that keeps (L, C, h) inside sRGB."""
    if _in_gamut(_lin_oklch(L, C, h)):
        return C
    lo, hi = 0.0, C
    for _ in range(30):
        mid = (lo + hi) / 2
        if _in_gamut(_lin_oklch(L, mid, h)):
            lo = mid
        else:
            hi = mid
    return lo


def _encode(x):
    x = min(max(x, 0.0), 1.0)
    return 12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055


def oklch_to_hex(L, C, h):
    return "#" + "".join(f"{round(_encode(v) * 255):02x}" for v in _lin_oklch(L, C, h))


def luminance(hexc):
    r, g, b = (int(hexc[i:i + 2], 16) / 255 for i in (1, 3, 5))
    f = lambda c: c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)


def contrast(a, b):
    la, lb = sorted((luminance(a), luminance(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


class Colour:
    """A resolved colour: OKLCH as drawn (chroma fitted to sRGB) and its hex."""

    def __init__(self, L, C, h, source=""):
        self.L, self.h = L, h % 360
        self.C = fit_chroma(L, C, self.h)
        self.hex = oklch_to_hex(self.L, self.C, self.h)
        self.source = source

    @property
    def oklch(self):
        return f"oklch({self.L:.3f} {self.C:.3f} {self.h:.0f})"


def from_hex(hexc, source=""):
    """A literal hex colour; OKLCH is computed back so the pages can show it."""
    r, g, b = (int(hexc[i:i + 2], 16) / 255 for i in (1, 3, 5))
    f = lambda c: c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = f(r), f(g), f(b)
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    L = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s
    a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
    bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
    c = Colour(L, math.hypot(a, bb), math.degrees(math.atan2(bb, a)), source)
    c.hex = hexc.lower()
    return c


# ---------------------------------------------------------------- palettes

# Token defaults, so each direction's JSON lists only what it decides differently.
# A value is a scale step ("accent.9"), another token ("@text.on-accent"),
# a hex ("#ffffff") or an OKLCH triple ([L, C, h]).
DEFAULTS = {
    "bg.app": "neutral.1", "bg.sidebar": "neutral.2", "bg.rail": "neutral.3",
    "bg.raised": "neutral.1", "bg.sunken": "neutral.2", "bg.overlay": "neutral.1",
    "bg.hover": "neutral.4", "bg.pressed": "neutral.5", "bg.selected": "accent.4",
    "bg.mention": "accent.2",
    "border.subtle": "neutral.6", "border.strong": "neutral.7", "border.control": "neutral.9",
    "focus.ring": "accent.9",
    "text.primary": "neutral.12", "text.secondary": "neutral.11", "text.muted": "neutral.11",
    "text.disabled": "neutral.8",
    "accent.solid": "accent.9", "accent.solid.hover": "accent.10", "accent.subtle": "accent.3",
    "accent.border": "accent.7", "accent.text": "accent.11", "text.on-accent": "#ffffff",
    "mention.bg": "accent.4", "mention.text": "accent.12",
    "badge.bg": "@accent.solid", "badge.text": "@text.on-accent", "unread.dot": "@text.primary",
    "text.on-danger": "#ffffff",
    "presence.online": "@success.solid", "presence.idle": "@warning.solid", "presence.dnd": "@danger.solid",
    "presence.offline": "neutral.9",
    "code.bg": "@bg.sunken", "code.text": "@text.primary", "code.keyword": "accent.11",
    "code.string": "success.11", "code.comment": "neutral.11",
    "text.on-avatar": "#ffffff",
}
for _s in ("success", "warning", "danger", "info"):
    DEFAULTS.update({f"{_s}.bg": f"{_s}.3", f"{_s}.border": f"{_s}.7",
                     f"{_s}.solid": f"{_s}.9", f"{_s}.text": f"{_s}.11"})

PEOPLE = 6
REQUIRED = list(DEFAULTS) + [f"avatar.{i}" for i in range(1, PEOPLE + 1)] + [
    f"person.{i}" for i in range(1, PEOPLE + 1)]


def load(direction):
    with open(os.path.join(HERE, f"{direction}.json"), encoding="utf-8") as f:
        return json.load(f)


def build_scales(data, base):
    """Every scale of a direction for one base theme ("light" or "dark")."""
    ladder = data["ladders"][base]
    out = {}
    for name, sc in data["scales"].items():
        chroma = sc["chroma"]
        steps = []
        for i in range(STEPS):
            L = ladder["L"][i]
            if isinstance(chroma, list):
                C = chroma[i]
            else:
                C = chroma * ladder["C"][i]
            h = sc["hue"]
            ov = sc.get("steps", {}).get(base, {}).get(str(i + 1))
            if ov:
                L, C = ov[0], ov[1]
                h = ov[2] if len(ov) > 2 else h
            steps.append(Colour(L, C, h, f"{name}.{i + 1}"))
        out[name] = steps
    return out


def resolve_theme(data, theme):
    """Token name -> Colour for one theme, with defaults and `extends` applied."""
    spec = data["themes"][theme]
    chain = [spec]
    while "extends" in chain[-1]:
        chain.append(data["themes"][chain[-1]["extends"]])
    base = chain[-1]["base"]
    raw = dict(DEFAULTS)
    for s in reversed(chain):
        raw.update(s.get("tokens", {}))
    scales = build_scales(data, base)
    people = data["people"]
    pl = people[theme] if theme in people else people[base]
    for i, hue in enumerate(people["hues"], 1):
        raw[f"avatar.{i}"] = [pl["avatar"][0], pl["avatar"][1], hue]
        raw[f"person.{i}"] = [pl["text"][0], pl["text"][1], hue]

    done = {}

    def get(name, seen=()):
        if name in done:
            return done[name]
        if name in seen:
            raise ValueError(f"token cycle at {name}")
        v = raw[name]
        if isinstance(v, list):
            c = Colour(v[0], v[1], v[2], "oklch")
        elif v.startswith("@"):
            c = get(v[1:], seen + (name,))
        elif v.startswith("#"):
            c = from_hex(v, v)
        else:
            scale, step = v.rsplit(".", 1)
            c = scales[scale][int(step) - 1]
        done[name] = c
        return c

    missing = [t for t in REQUIRED if t not in raw]
    if missing:
        raise KeyError(f"{data['id']} {theme}: missing tokens {missing}")
    return {t: get(t) for t in raw}, scales, base


# ---------------------------------------------------------------- checks

TEXT, UI = "text", "ui"
MIN = {False: {TEXT: 4.5, UI: 3.0}, True: {TEXT: 7.0, UI: 4.5}}


def checks():
    """(foreground, background, kind) for every pair the pages draw."""
    c = []
    surfaces = ["bg.app", "bg.sidebar", "bg.rail", "bg.raised", "bg.sunken", "bg.overlay",
                "bg.hover", "bg.pressed", "bg.selected", "bg.mention"]
    c += [("text.primary", s, TEXT) for s in surfaces]
    c += [("text.secondary", s, TEXT) for s in
          ["bg.app", "bg.sidebar", "bg.rail", "bg.raised", "bg.overlay", "bg.hover", "bg.selected",
           "bg.mention"]]
    c += [("text.muted", s, TEXT) for s in
          ["bg.app", "bg.sidebar", "bg.rail", "bg.raised", "bg.sunken", "bg.hover", "bg.selected",
           "bg.mention"]]
    c += [("accent.text", s, TEXT) for s in
          ["bg.app", "bg.sidebar", "bg.raised", "bg.hover", "bg.mention", "accent.subtle"]]
    c += [("text.on-accent", "accent.solid", TEXT), ("text.on-accent", "accent.solid.hover", TEXT),
          ("mention.text", "mention.bg", TEXT), ("badge.text", "badge.bg", TEXT),
          ("text.on-danger", "danger.solid", TEXT)]
    for s in ("success", "warning", "danger", "info"):
        c += [(f"{s}.text", "bg.app", TEXT), (f"{s}.text", f"{s}.bg", TEXT),
              (f"{s}.solid", "bg.app", UI)]
    c += [(f"code.{k}", "code.bg", TEXT) for k in ("text", "keyword", "string", "comment")]
    c += [("text.on-avatar", f"avatar.{i}", TEXT) for i in range(1, PEOPLE + 1)]
    c += [(f"person.{i}", s, TEXT) for i in range(1, PEOPLE + 1) for s in ("bg.app", "bg.hover", "bg.mention")]
    c += [("border.control", s, UI) for s in ("bg.app", "bg.raised", "bg.sunken")]
    c += [("focus.ring", s, UI) for s in ("bg.app", "bg.sidebar", "bg.rail", "bg.raised")]
    c += [("accent.solid", "bg.app", UI), ("accent.solid", "bg.rail", UI),
          ("badge.bg", "bg.rail", UI), ("badge.bg", "bg.sidebar", UI),
          ("unread.dot", "bg.rail", UI), ("unread.dot", "bg.sidebar", UI)]
    c += [(f"presence.{p}", s, UI) for p in ("online", "idle", "dnd", "offline")
          for s in ("bg.sidebar", "bg.app")]
    return c


def run(directions, summary=False):
    failures, total = [], 0
    for d in directions:
        data = load(d)
        for theme in THEMES:
            tokens, _, _ = resolve_theme(data, theme)
            hc = data["themes"][theme].get("high_contrast", False)
            rows = []
            for fg, bg, kind in checks():
                need = MIN[hc][kind]
                r = contrast(tokens[fg].hex, tokens[bg].hex)
                ok = r >= need - 1e-9
                total += 1
                rows.append((ok, fg, bg, tokens[fg].hex, tokens[bg].hex, r, need))
                if not ok:
                    failures.append((d, theme, fg, bg, r, need))
            bad = sum(not r[0] for r in rows)
            label = f"{data['name']} / {theme}"
            if summary:
                print(f"{label:<24} {len(rows) - bad:>3} of {len(rows)} pass")
                continue
            print(f"\n== {label}  ({'7:1 text, 4.5:1 UI' if hc else '4.5:1 text, 3:1 UI'})")
            print(f"   {'foreground':<20} {'background':<18} {'fg':<8} {'bg':<8} {'ratio':>6}  min")
            for ok, fg, bg, fh, bh, r, need in rows:
                print(f" {'PASS' if ok else 'FAIL'} {fg:<18} {bg:<18} {fh} {bh} {r:6.2f}  {need}")
    print(f"\n{total - len(failures)} of {total} pairs pass", end="")
    print(f"; {len(failures)} fail:" if failures else ".")
    for d, theme, fg, bg, r, need in failures:
        print(f"  FAIL {d} {theme}: {fg} on {bg} = {r:.2f} (min {need})")
    return 1 if failures else 0


def main(argv):
    summary = "--summary" in argv
    names = [a for a in argv if not a.startswith("-")] or DIRECTIONS
    unknown = [n for n in names if n not in DIRECTIONS]
    if unknown:
        print(f"unknown direction(s): {', '.join(unknown)}; expected {', '.join(DIRECTIONS)}")
        return 2
    return run(names, summary)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
