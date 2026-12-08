#!/usr/bin/env python3
"""Kizuna colour v2 (Washi): build the palette and check its contrast.

The source of truth for every colour in docs/04-DESIGN-LANGUAGE.md §2. It builds
12-step OKLCH scales, resolves the semantic tokens of four themes (light, dark,
high-contrast light, high-contrast dark), writes docs/design/palette.json and
checks every foreground/background pair the kit draws against WCAG 2.2.

    python3 docs/design/palette.py             # write palette.json, one line per theme
    python3 docs/design/palette.py --full      # also list every pair
    python3 docs/design/palette.py --markdown  # print the §2.1 and §2.2 tables

Minimums: text 4.5:1 and UI parts 3:1; high-contrast themes 7:1 and 4.5:1.
Translucent tokens (state layers, selection) are composited over the surface
they are checked on, in gamma-encoded sRGB, as browsers blend.
Exits 1 if any pair fails. Python 3 standard library only.
Colour maths adapted from docs/design/identity/contrast.py (D0).
"""
import json
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "palette.json")
THEMES = [("light", "Light", "light", False), ("dark", "Dark", "dark", False),
          ("high-contrast-light", "High contrast light", "light", True),
          ("high-contrast-dark", "High contrast dark", "dark", True)]
STEPS = 12

# ------------------------------------------------------------------ colour maths


def _lin(L, C, h):
    a, b = C * math.cos(math.radians(h)), C * math.sin(math.radians(h))
    l_ = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m_ = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s_ = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
            -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
            -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_)


def _fits(L, C, h):
    return all(-1e-6 <= v <= 1 + 1e-6 for v in _lin(L, C, h))


def fit_chroma(L, C, h):
    """Largest chroma <= C that keeps (L, C, h) inside sRGB (hue and lightness kept)."""
    if _fits(L, C, h):
        return C
    lo, hi = 0.0, C
    for _ in range(30):
        mid = (lo + hi) / 2
        lo, hi = (mid, hi) if _fits(L, mid, h) else (lo, mid)
    return lo


def _enc(x):
    x = min(max(x, 0.0), 1.0)
    return 12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055


def _dec(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


class Colour:
    """A resolved colour: 8-bit sRGB, alpha, and the OKLCH it came from (chroma fitted)."""

    def __init__(self, rgb, alpha=1.0, oklch=None):
        self.rgb, self.alpha, self.oklch = tuple(rgb), alpha, oklch

    @classmethod
    def oklch_(cls, L, C, h, alpha=1.0):
        h %= 360
        C = fit_chroma(L, C, h)
        return cls([round(_enc(v) * 255) for v in _lin(L, C, h)], alpha, (L, C, h))

    @classmethod
    def hex_(cls, text):
        t = text.lstrip("#")
        alpha = int(t[6:8], 16) / 255 if len(t) == 8 else 1.0
        return cls([int(t[i:i + 2], 16) for i in (0, 2, 4)], alpha)

    def with_alpha(self, alpha):
        return Colour(self.rgb, alpha, self.oklch)

    @property
    def hex(self):
        h = "#" + "".join(f"{v:02x}" for v in self.rgb)
        return h if self.alpha >= 1 else h + f"{round(self.alpha * 255):02x}"

    @property
    def css(self):
        if self.oklch is None:
            return self.hex
        L, C, h = self.oklch
        a = "" if self.alpha >= 1 else f" / {self.alpha:.2f}"
        return f"oklch({L:.3f} {C:.3f} {h:.0f}{a})"

    def over(self, base):
        """This colour laid over an opaque base."""
        a = self.alpha
        return Colour([round(a * f + (1 - a) * b) for f, b in zip(self.rgb, base.rgb)])


def luminance(c):
    r, g, b = (_dec(v / 255) for v in c.rgb)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    x, y = sorted((luminance(a), luminance(b)), reverse=True)
    return (x + 0.05) / (y + 0.05)

# ------------------------------------------------------------------ Washi scales

# What each step is for (Radix's model). Steps 9-10 cover small areas only.
STEP_ROLES = ["App background", "Subtle background", "UI element background",
              "Hovered UI element", "Selected / active element", "Subtle border, separator",
              "UI element border", "Strong border, hovered border", "Solid fill",
              "Hovered solid fill", "Low-contrast text", "High-contrast text"]

# Lightness per step and a chroma factor (times the scale's chroma) per step.
LADDERS = {
    "light": {"L": [0.988, 0.972, 0.952, 0.930, 0.906, 0.874, 0.826, 0.750, 0.600, 0.550, 0.480, 0.245],
              "C": [0.12, 0.20, 0.32, 0.42, 0.52, 0.62, 0.74, 0.88, 1.00, 0.95, 0.90, 0.55]},
    "dark": {"L": [0.175, 0.200, 0.232, 0.262, 0.292, 0.330, 0.385, 0.470, 0.600, 0.650, 0.800, 0.945],
             "C": [0.25, 0.30, 0.40, 0.50, 0.60, 0.65, 0.75, 0.85, 1.00, 0.95, 0.80, 0.40]},
}
# hue, chroma (a number, or a list per step), and per-step [L, C] overrides.
SCALES = {
    "neutral": (72, [0.006, 0.009, 0.011, 0.012, 0.013, 0.014, 0.016, 0.017, 0.018, 0.017, 0.016, 0.013], {}),
    "accent": (192, 0.11, {
        "light": {2: (0.972, 0.016), 3: (0.952, 0.026), 4: (0.930, 0.034), 5: (0.906, 0.042),
                  9: (0.530, 0.105), 10: (0.480, 0.095), 11: (0.470, 0.090), 12: (0.300, 0.055)},
        "dark": {9: (0.760, 0.110), 10: (0.820, 0.100), 11: (0.820, 0.095), 12: (0.950, 0.040)}}),
    "success": (145, 0.13, {"light": {9: (0.560, 0.130), 10: (0.500, 0.125), 11: (0.470, 0.110)},
                            "dark": {9: (0.700, 0.150), 10: (0.750, 0.140), 11: (0.820, 0.120)}}),
    "warning": (70, 0.13, {"light": {9: (0.640, 0.135), 10: (0.580, 0.125), 11: (0.500, 0.100)},
                           "dark": {9: (0.780, 0.140), 10: (0.820, 0.130), 11: (0.840, 0.110)}}),
    "danger": (28, 0.16, {"light": {9: (0.540, 0.170), 10: (0.490, 0.160), 11: (0.500, 0.150)},
                          "dark": {9: (0.560, 0.160), 10: (0.520, 0.150), 11: (0.800, 0.100)}}),
    "info": (248, 0.12, {"light": {9: (0.550, 0.130), 10: (0.490, 0.120), 11: (0.480, 0.120)},
                         "dark": {9: (0.720, 0.120), 10: (0.770, 0.110), 11: (0.820, 0.090)}}),
}

# People: six hues for everyone else, picked by a stable hash of the account ID.
# The accent hue (192) is yours alone; no other person gets a hue within 50 degrees of it.
PEOPLE_HUES = [30, 75, 140, 255, 305, 350]
SELF_HUE = 192
PEOPLE = {  # (avatar fill [L, C], name text [L, C]) per theme
    "light": ((0.520, 0.100), (0.460, 0.110)),
    "dark": ((0.500, 0.090), (0.800, 0.090)),
    "high-contrast-light": ((0.380, 0.090), (0.360, 0.100)),
    "high-contrast-dark": ((0.380, 0.090), (0.880, 0.070)),
}


def build_scales(base):
    out = {}
    ladder = LADDERS[base]
    for name, (hue, chroma, over) in SCALES.items():
        steps = []
        for i in range(STEPS):
            L = ladder["L"][i]
            C = chroma[i] if isinstance(chroma, list) else chroma * ladder["C"][i]
            L, C = over.get(base, {}).get(i + 1, (L, C))
            steps.append(Colour.oklch_(L, C, hue))
        out[name] = steps
    return out

# ------------------------------------------------------------------ semantic tokens

# (name, light value, dark value, use). A value is a scale step "accent.9", another
# token "@bg-app", a hex "#rrggbb[aa]" or OKLCH [L, C, h] / [L, C, h, alpha];
# "/0.8" after a step or token sets its alpha.
INK_L, INK_D = (0.300, 0.030, 72), (0.970, 0.010, 72)  # state-layer inks
TOKENS = [
    # surfaces, back to front: rail < sunken < sidebar < app < raised < overlay
    ("bg-rail", "neutral.3", [0.155, 0.008, 72], "Workspace rail: the furthest back."),
    ("bg-sunken", [0.962, 0.010, 72], [0.165, 0.008, 72], "Text inputs and code blocks: set into the surface."),
    ("bg-sidebar", "neutral.2", "neutral.1", "Channel sidebar: one step back from bg-app."),
    ("bg-app", "neutral.1", "neutral.2", "Main pane and message list (surface 0)."),
    ("bg-raised", [0.995, 0.005, 85], "neutral.3", "Cards, attachments, the composer (surface 1); with border-subtle and a soft shadow."),
    ("bg-overlay", [0.999, 0.003, 85], "neutral.4", "Menus, popovers, dialogs, toasts (surface 2)."),
    ("scrim", [0.200, 0.020, 72, 0.40], "#00000099", "Backdrop behind modals."),
    ("rim-light", "#ffffff00", "#ffffff0f", "Top-edge highlight on raised surfaces in the dark theme (none in high contrast, §4.1)."),
    ("shadow-ink", [0.386, 0.068, 66], "#000000",
     "Colour of every drop shadow, only ever at a level's opacity (§4.1): warm brown in light, black in dark."),
    ("shimmer", "#ffffff99", "#ffffff0f", "The highlight that sweeps over skeleton blocks (bg-control)."),
    # state layers: translucent, laid over whatever surface is underneath
    ("bg-hover", [*INK_L, 0.055], [*INK_D, 0.060], "State layer: hovered rows, messages, items and ghost buttons."),
    ("bg-control", [*INK_L, 0.075], [*INK_D, 0.080], "Resting fill of soft buttons, chips, tags and inline code."),
    ("bg-pressed", [*INK_L, 0.110], [*INK_D, 0.120], "State layer: pressed, and hovered chips or soft buttons."),
    ("bg-selected", "accent.4", "accent.4", "Selected channel or row (opaque); text-primary sits on it."),
    ("bg-highlight", [0.955, 0.050, 88], [0.270, 0.040, 80], "A message you jumped to (link, search, pin, reply): a warm marker tint that fades out."),
    ("text-selection", "accent.9/0.22", "accent.9/0.32", "Selected text in messages and inputs."),
    # borders
    ("border-subtle", "neutral.6", "neutral.6", "Dividers and card edges."),
    ("border-strong", "neutral.7", "neutral.7", "Emphasised dividers; edges of menus and floating toolbars."),
    ("border-control", "neutral.9", "neutral.9", "Outlines of inputs, checkboxes, radios and switches (3:1)."),
    # text
    ("text-primary", "neutral.12", "neutral.12", "Body text and names on every surface."),
    ("text-secondary", [0.380, 0.015, 72], "neutral.11", "Secondary labels, channel names in the sidebar."),
    ("text-muted", "neutral.11", [0.740, 0.014, 72], "Timestamps, hints, muted channels."),
    ("text-disabled", "neutral.8", "neutral.8", "Disabled controls only (exempt from contrast; pair with a tooltip)."),
    # accent: you, what you can act on, what needs you
    ("accent-solid", "accent.9", "accent.9", "Primary buttons, active switches, unread and mention pills, the mention bar."),
    ("accent-solid-hover", "accent.10", "accent.10", "Primary hover and press: moves away from text-on-accent, so contrast only grows."),
    ("accent-subtle", "accent.3", "accent.3", "Accent-tinted fills: your reaction chip, a just-sent message."),
    ("accent-border", "accent.7", "accent.7", "Edge of accent-subtle fills (your reaction chip)."),
    ("accent-text", "accent.11", "accent.11", "Links and accent labels."),
    ("text-on-accent", "#ffffff", "neutral.1", "Text and icons on accent-solid."),
    ("focus-ring", "accent.9", "accent.9", "2 px keyboard focus ring, drawn inside the control over a 2 px bg-app halo (ring-focus, §4.1) (3:1)."),
    # mentions
    ("mention-bg", "accent.2", "accent.3", "Row of a message that mentions you, with an accent-solid bar on its left edge."),
    ("mention-pill-bg", "accent.4", "accent.5", "The inline @name or @here pill."),
    ("mention-pill-text", "accent.12", "accent.12", "Text of the @name pill."),
    # unread: a mark beside the bold name, never colour alone
    ("unread-dot", "@text-primary", "@text-primary",
     "Unread mark: the 8 px pill on the rail and the dot (a badge without a count)."),
    # code
    ("code-bg", "@bg-sunken", "@bg-sunken", "Code blocks and inline code."),
    ("code-keyword", "accent.11", "accent.11", "Syntax: keywords."),
    ("code-string", "success.11", "success.11", "Syntax: strings."),
    ("code-comment", [0.500, 0.016, 72], "@text-muted", "Syntax: comments."),
]
for _s, _what in (("success", "Success"), ("warning", "Warning"), ("danger", "Danger"), ("info", "Info")):
    TOKENS += [
        (f"{_s}-bg", f"{_s}.3", f"{_s}.3", f"{_what} banner and toast fill (status triplet)."),
        (f"{_s}-border", f"{_s}.7", f"{_s}.7", f"{_what} banner edge (status triplet; decorative)."),
        (f"{_s}-text", f"{_s}.11", f"{_s}.11", f"{_what} text and icons (status triplet)."),
        (f"{_s}-solid", f"{_s}.9", f"{_s}.9", f"{_what} dots and filled badges (3:1)."),
    ] + ([("danger-solid-hover", "danger.10", "danger.10", "Danger button hover and press."),
          ("text-on-danger", "#ffffff", "#ffffff", "Text on danger-solid.")] if _s == "danger" else [])
TOKENS += [
    ("presence-online", "@success-solid", "@success-solid", "Online: filled circle."),
    ("presence-idle", "@warning-solid", "@warning-solid", "Idle: crescent."),
    ("presence-dnd", "@danger-solid", "@danger-solid", "Do not disturb: circle with a bar."),
    ("presence-offline", "neutral.9", "neutral.9", "Offline: hollow ring."),
    ("text-on-avatar", "#ffffff", "#ffffff", "Initials on avatar-1 to avatar-6 and avatar-self."),
]
# People tokens are generated from PEOPLE_HUES; listed here for order and use.
PEOPLE_TOKENS = ([(f"avatar-{i}", f"Avatar fallback fill, hue {h}; picked by account ID.") for i, h in enumerate(PEOPLE_HUES, 1)]
                 + [("avatar-self", "Your own avatar fallback: the accent hue, reserved for you.")]
                 + [(f"name-{i}", f"Name colour, hue {h}, when names are coloured by person.") for i, h in enumerate(PEOPLE_HUES, 1)]
                 + [("name-self", "Your own name when names are coloured by person: the accent hue.")])

# High contrast: the same design with stronger values (from Washi's hc themes).
HC = {
    "high-contrast-light": {
        "bg-app": "#ffffff", "bg-raised": "#ffffff", "bg-overlay": "#ffffff", "bg-sidebar": "neutral.1",
        "bg-rail": "neutral.2", "bg-sunken": "neutral.1",
        "bg-hover": [*INK_L, 0.10], "bg-control": [*INK_L, 0.07], "bg-pressed": [*INK_L, 0.16],
        "bg-selected": "accent.3", "mention-bg": "accent.2", "bg-highlight": [0.940, 0.070, 90],
        "text-selection": "accent.9/0.30", "shimmer": "#ffffff99", "scrim": [0.200, 0.020, 72, 0.60],
        "border-subtle": [0.550, 0.016, 72], "border-strong": [0.420, 0.016, 72], "border-control": [0.400, 0.016, 72],
        "text-primary": [0.150, 0.010, 72], "text-secondary": [0.260, 0.012, 72], "text-muted": [0.340, 0.012, 72],
        "accent-solid": [0.400, 0.080, 192], "accent-solid-hover": [0.340, 0.070, 192],
        "accent-text": [0.360, 0.075, 192], "focus-ring": [0.400, 0.080, 192], "accent-border": [0.500, 0.080, 192],
        "mention-pill-bg": "accent.4", "mention-pill-text": [0.260, 0.050, 192],
        "success-text": [0.360, 0.090, 145], "warning-text": [0.380, 0.080, 70],
        "danger-text": [0.380, 0.130, 28], "info-text": [0.360, 0.110, 248],
        "success-solid": [0.440, 0.110, 145], "warning-solid": [0.460, 0.100, 70],
        "danger-solid": [0.440, 0.150, 28], "info-solid": [0.440, 0.130, 248],
        "danger-solid-hover": [0.380, 0.130, 28], "presence-offline": [0.440, 0.010, 72],
        "code-bg": "@bg-sunken", "code-keyword": [0.360, 0.075, 192], "code-string": [0.360, 0.090, 145],
        "code-comment": [0.340, 0.012, 72],
    },
    "high-contrast-dark": {
        "bg-rail": "#000000", "bg-sidebar": "#000000", "bg-sunken": "#000000",
        "bg-app": [0.130, 0.006, 72], "bg-raised": [0.180, 0.008, 72], "bg-overlay": [0.200, 0.008, 72],
        "scrim": "#000000cc", "rim-light": "#ffffff00", "shimmer": "#ffffff1a",
        "bg-hover": [*INK_D, 0.12], "bg-control": [*INK_D, 0.10], "bg-pressed": [*INK_D, 0.18],
        "bg-selected": [0.300, 0.050, 192], "mention-bg": [0.220, 0.035, 192], "bg-highlight": [0.250, 0.050, 80],
        "text-selection": "accent.9/0.40",
        "border-subtle": [0.550, 0.014, 72], "border-strong": [0.700, 0.014, 72], "border-control": [0.740, 0.014, 72],
        "text-primary": "#ffffff", "text-secondary": [0.930, 0.008, 72], "text-muted": [0.880, 0.010, 72],
        "accent-solid": [0.860, 0.100, 192], "accent-solid-hover": [0.920, 0.070, 192],
        "accent-text": [0.880, 0.080, 192], "text-on-accent": "#000000", "focus-ring": [0.880, 0.100, 192],
        "accent-border": [0.700, 0.090, 192],
        "mention-pill-bg": [0.340, 0.060, 192], "mention-pill-text": "#ffffff",
        "success-text": [0.880, 0.110, 145], "warning-text": [0.880, 0.110, 70],
        "danger-text": [0.860, 0.090, 28], "info-text": [0.870, 0.080, 248],
        "success-solid": [0.800, 0.150, 145], "warning-solid": [0.840, 0.140, 70],
        "danger-solid": [0.780, 0.120, 28], "info-solid": [0.800, 0.110, 248],
        "danger-solid-hover": [0.860, 0.090, 28], "text-on-danger": "#000000",
        "presence-offline": [0.760, 0.010, 72],
        "code-bg": "#000000", "code-keyword": [0.880, 0.080, 192], "code-string": [0.880, 0.110, 145],
        "code-comment": [0.840, 0.010, 72],
    },
}
NAMES = [t[0] for t in TOKENS] + [t[0] for t in PEOPLE_TOKENS]
USAGE = {t[0]: t[3] for t in TOKENS} | dict(PEOPLE_TOKENS)


def resolve(theme):
    """Token name -> Colour for one theme."""
    _, _, base, _ = next(t for t in THEMES if t[0] == theme)
    scales = build_scales(base)
    raw = {name: (lv if base == "light" else dv) for name, lv, dv, _ in TOKENS}
    raw.update(HC.get(theme, {}))
    (aL, aC), (nL, nC) = PEOPLE[theme]
    for i, hue in enumerate(PEOPLE_HUES + [SELF_HUE], 1):
        key = "self" if i > len(PEOPLE_HUES) else i
        raw[f"avatar-{key}"] = [aL, aC, hue]
        raw[f"name-{key}"] = [nL, nC, hue]
    done = {}

    def get(name, seen=()):
        if name in done:
            return done[name]
        if name in seen:
            raise ValueError(f"token cycle at {name}")
        v = raw[name]
        if isinstance(v, list):
            c = Colour.oklch_(*v)
        elif v.startswith("#"):
            c = Colour.hex_(v)
        else:
            ref, _, alpha = v.partition("/")
            if ref.startswith("@"):
                c = get(ref[1:], seen + (name,))
            else:
                scale, step = ref.rsplit(".", 1)
                c = scales[scale][int(step) - 1]
            if alpha:
                c = c.with_alpha(float(alpha))
        done[name] = c
        return c

    return {n: get(n) for n in NAMES}, scales

# ------------------------------------------------------------------ checks

TEXT, UI = "text", "ui"
MIN = {False: {TEXT: 4.5, UI: 3.0}, True: {TEXT: 7.0, UI: 4.5}}
SURFACES = ["bg-rail", "bg-sunken", "bg-sidebar", "bg-app", "bg-raised", "bg-overlay"]
# Every surface a message can sit on: plain, hovered, jumped-to, mentioning you, in a thread,
# and your own message's tints: pending, queued or just arrived (accent-subtle), failed (danger-bg).
MESSAGE = ["bg-app", "bg-hover@bg-app", "bg-highlight", "bg-hover@bg-highlight",
           "mention-bg", "bg-hover@mention-bg", "bg-raised", "bg-hover@bg-raised",
           "accent-subtle", "bg-hover@accent-subtle", "danger-bg", "bg-hover@danger-bg"]
ROWS = [f"{layer}@{s}" for layer in ("bg-hover", "bg-pressed") for s in ("bg-sidebar", "bg-overlay")]


def checks():
    """(foreground, background, kind). "a@b" is translucent a laid over b."""
    c = []
    text_bgs = SURFACES + ROWS + MESSAGE[1:6] + ["bg-selected", "bg-control@bg-app", "bg-control@bg-raised"]
    for fg in ("text-primary", "text-secondary", "text-muted"):
        c += [(fg, bg, TEXT) for bg in dict.fromkeys(text_bgs + MESSAGE)]
    c += [("text-primary", f"text-selection@{s}", TEXT) for s in ("bg-app", "bg-sunken", "bg-raised")]
    c += [("accent-text", bg, TEXT) for bg in dict.fromkeys(MESSAGE + SURFACES + ["accent-subtle", "bg-selected"])]
    c += [("text-on-accent", "accent-solid", TEXT), ("text-on-accent", "accent-solid-hover", TEXT),
          ("mention-pill-text", "mention-pill-bg", TEXT),
          ("text-on-danger", "danger-solid", TEXT), ("text-on-danger", "danger-solid-hover", TEXT)]
    for s in ("success", "warning", "danger", "info"):
        c += [(f"{s}-text", bg, TEXT) for bg in (f"{s}-bg", "bg-app", "bg-raised", "bg-overlay")]
        if s == "danger":  # a failed message: "Couldn't send." on its hovered tint
            c += [("danger-text", "bg-hover@danger-bg", TEXT)]
        c += [(f"{s}-solid", bg, UI) for bg in ("bg-app", "bg-sidebar", "bg-raised")]
    c += [(f"code-{k}", "code-bg", TEXT) for k in ("keyword", "string", "comment")]
    c += [("text-primary", "code-bg", TEXT)]
    keys = [str(i) for i in range(1, len(PEOPLE_HUES) + 1)] + ["self"]
    c += [("text-on-avatar", f"avatar-{k}", TEXT) for k in keys]
    c += [(f"name-{k}", bg, TEXT) for k in keys for bg in MESSAGE]
    c += [("border-control", bg, UI) for bg in SURFACES]
    c += [("focus-ring", bg, UI) for bg in SURFACES + ["bg-selected", "mention-bg"]]
    c += [("accent-solid", bg, UI) for bg in ("bg-app", "bg-rail", "bg-sidebar", "bg-raised", "mention-bg")]
    c += [("unread-dot", bg, UI) for bg in ("bg-rail", "bg-sidebar", "bg-selected")]
    c += [(f"presence-{p}", bg, UI) for p in ("online", "idle", "dnd", "offline")
          for bg in ("bg-sidebar", "bg-app", "bg-raised", "bg-overlay")]
    return c


def colour_of(tokens, spec):
    if "@" in spec:
        layer, base = spec.split("@")
        return tokens[layer].over(tokens[base])
    return tokens[spec]


def run_checks(full=False):
    failures, total, lines = [], 0, []
    for theme, label, _, hc in THEMES:
        tokens, _ = resolve(theme)
        bad = 0
        if full:
            lines.append(f"\n== {label} ({'7:1 text, 4.5:1 UI' if hc else '4.5:1 text, 3:1 UI'})")
        for fg, bg, kind in checks():
            f, b = colour_of(tokens, fg), colour_of(tokens, bg)
            if f.alpha < 1 or b.alpha < 1:
                raise ValueError(f"{theme}: {fg} on {bg} is translucent; name the surface under it")
            r, need = contrast(f, b), MIN[hc][kind]
            total += 1
            ok = r >= need - 1e-9
            if not ok:
                bad += 1
                failures.append(f"  FAIL {theme}: {fg} on {bg} = {r:.2f} (min {need})")
            if full:
                lines.append(f" {'PASS' if ok else 'FAIL'} {fg:<20} {bg:<26} {f.hex} {b.hex} {r:6.2f}  {need}")
        if not hc:  # surfaces must be distinct values (high contrast relies on borders instead)
            hexes = [tokens[s].hex for s in SURFACES]
            if len(set(hexes)) != len(hexes):
                failures.append(f"  FAIL {theme}: surfaces share a value: {dict(zip(SURFACES, hexes))}")
                bad += 1
        n = len(checks())
        lines.append(f"{label:<22} {n - bad:>3} of {n} pass")
    return total, failures, lines

# ------------------------------------------------------------------ output


GROUP_OF = {n: "effect" for n in ("scrim", "rim-light", "shadow-ink", "shimmer")}
GROUP_OF.update({n: "state" for n in ("bg-hover", "bg-control", "bg-pressed", "bg-selected", "bg-highlight",
                                     "text-selection")})
GROUP_OF.update({"text-on-accent": "accent", "focus-ring": "accent", "text-on-danger": "status",
                 "text-on-avatar": "people"})
GROUP_PREFIX = [("bg-", "surface"), ("border-", "border"), ("text-", "text"), ("accent-", "accent"),
                ("mention-", "mention"), ("unread-", "unread"), ("code-", "code"), ("presence-", "presence"), ("avatar-", "people"),
                ("name-", "people"), ("", "status")]


def to_json(result):
    themes = {t[0]: resolve(t[0]) for t in THEMES}
    scales = {}
    for name, (hue, _, _) in SCALES.items():
        scales[name] = {"hue": hue}
        for base in ("light", "dark"):
            steps = themes[base][1][name]
            scales[name][base] = [{"hex": c.hex, "oklch": c.css} for c in steps]
    tokens = []
    for name in NAMES:
        group = GROUP_OF.get(name) or next(g for p, g in GROUP_PREFIX if name.startswith(p))
        tokens.append({"name": name, "group": group, "usage": USAGE[name],
                       "value": {t: themes[t][0][name].hex for t, *_ in THEMES},
                       "oklch": {t: themes[t][0][name].css for t, *_ in THEMES}})
    total, failures, _ = result
    return {
        "name": "Kizuna", "identity": "Washi", "version": 2,
        "note": "Generated by docs/design/palette.py; do not edit. Values are sRGB hex (#rrggbb or "
                "#rrggbbaa); oklch is the source, chroma fitted to sRGB. Read by tokens v2 (D7).",
        "themes": [{"id": t, "name": n, "base": b, "high_contrast": hc} for t, n, b, hc in THEMES],
        "step_roles": STEP_ROLES,
        "scales": scales,
        "people": {"hues": PEOPLE_HUES, "self_hue": SELF_HUE,
                   "assign": "stable hash of the account ID mod 6; your own account always gets -self",
                   "coloured_names": {"setting": "Colour names by person", "default": False}},
        "tokens": tokens,
        "contrast": {"pairs": total, "failures": len(failures),
                     "minimums": {"text": 4.5, "ui": 3.0, "high_contrast_text": 7.0, "high_contrast_ui": 4.5}},
    }


def markdown():
    data = to_json(run_checks())
    out = ["| Scale | Theme | " + " | ".join(str(i) for i in range(1, 13)) + " |",
           "|---|---|" + "---|" * 12]
    for name, sc in data["scales"].items():
        for base in ("light", "dark"):
            out.append(f"| `{name}` | {base} | " + " | ".join(f"`{s['hex']}`" for s in sc[base]) + " |")
    out += ["", "| Token | Light | Dark | HC light | HC dark | Use |", "|---|---|---|---|---|---|"]
    for t in data["tokens"]:
        vals = " | ".join(f"`{t['value'][th]}`" for th, *_ in THEMES)
        out.append(f"| `{t['name']}` | {vals} | {t['usage']} |")
    return "\n".join(out)


def main(argv):
    if "--markdown" in argv:
        print(markdown())
        return 0
    total, failures, lines = result = run_checks(full="--full" in argv)
    data = to_json(result)
    with open(OUT, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=1, ensure_ascii=False)
        f.write("\n")
    print("\n".join(lines))
    print(f"\n{total - len(failures)} of {total} pairs pass; {len(data['tokens'])} tokens, "
          f"{len(THEMES)} themes; wrote {os.path.relpath(OUT)}", end="")
    print(f"; {len(failures)} fail:" if failures else ".")
    if failures:
        print("\n".join(failures))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
