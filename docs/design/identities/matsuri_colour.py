"""Matsuri colour (docs/04-identity-matsuri.md §2): the values behind the shared tokens.

LADDERS: lightness per step and a chroma factor per step, per base theme.
SCALES: hue, chroma (a number, or a list per step) and per-step [L, C] overrides.
VALUES: each shared token's recipe in light and dark: a scale step "accent.9", another
token "@bg-app", a hex "#rrggbb[aa]" or OKLCH [L, C, h] / [L, C, h, alpha]; "/0.8" after
a step or token sets its alpha. HC: what the high-contrast themes change.
Filled from the D0 page (docs/design/identity/matsuri.json) in D12; every value that differs
from it is named in the part (§1, "How the D0 page meets the shared rules", and §2).
"""

# Lightness per step and a chroma factor (times the scale's chroma) per step: D0's, unchanged.
LADDERS = {
    "light": {"L": [0.990, 0.972, 0.950, 0.928, 0.904, 0.870, 0.815, 0.730, 0.600, 0.550, 0.470, 0.230],
              "C": [0.12, 0.20, 0.30, 0.40, 0.50, 0.60, 0.72, 0.86, 1.00, 0.97, 0.92, 0.55]},
    "dark": {"L": [0.180, 0.208, 0.240, 0.270, 0.300, 0.338, 0.392, 0.478, 0.620, 0.670, 0.810, 0.955],
             "C": [0.30, 0.34, 0.42, 0.50, 0.58, 0.64, 0.74, 0.85, 1.00, 0.95, 0.75, 0.30]},
}

# hue, chroma (a number, or a list per step), and per-step [L, C] overrides. D0's, except dark
# danger 9 and 10 (0.560 and 0.520 on the page): a step lighter, so presence-dnd holds 3:1 on bg-overlay.
SCALES = {
    "neutral": (312, [0.008, 0.012, 0.016, 0.018, 0.020, 0.022, 0.024, 0.025, 0.026, 0.025, 0.024, 0.030], {}),
    "accent": (352, 0.22, {
        "light": {9: (0.560, 0.225), 10: (0.510, 0.210), 11: (0.500, 0.200), 12: (0.310, 0.120)},
        "dark": {9: (0.740, 0.170), 10: (0.790, 0.145), 11: (0.810, 0.125), 12: (0.950, 0.040)}}),
    "success": (162, 0.14, {"light": {9: (0.580, 0.130), 11: (0.480, 0.110)},
                            "dark": {9: (0.770, 0.150), 11: (0.840, 0.120)}}),
    "warning": (72, 0.15, {"light": {9: (0.640, 0.150), 11: (0.500, 0.110)},
                           "dark": {9: (0.820, 0.150), 11: (0.860, 0.120)}}),
    "danger": (32, 0.19, {"light": {9: (0.550, 0.190), 10: (0.500, 0.180), 11: (0.510, 0.180)},
                          "dark": {9: (0.575, 0.180), 10: (0.530, 0.170), 11: (0.800, 0.110)}}),
    "info": (236, 0.13, {"light": {9: (0.580, 0.130), 11: (0.490, 0.120)},
                         "dark": {9: (0.760, 0.120), 11: (0.840, 0.090)}}),
}

SCALE_NOTES = {
    "neutral": "Plum-tinted (chroma up to 0.030), so greys feel festive rather than corporate; a deep night plum in dark",
    "accent": "Fuchsia: loud in small doses, far from indigo, blurple and aubergine",
    "success": "Mint green",
    "warning": "Marigold",
    "danger": "Vermilion",
    "info": "Sky blue",
}

# People: sixteen hues for everyone else (G39: the first six as before, ten more between them),
# picked by a stable hash of the account ID, or the one a person chose.
# The accent hue (352) is yours alone; no other person gets a hue within 50 degrees of it.
# D0 had 22, 75, 150, 205, 262 and 310; 22 and 310 sat 30° and 42° from the accent.
PEOPLE_HUES = [42, 80, 150, 205, 258, 298, 61, 97, 115, 132, 168, 187, 222, 240, 271, 285]
SELF_HUE = 352
PEOPLE = {  # (avatar fill [L, C], name text [L, C]) per theme: pastel avatars with dark initials
    "light": ((0.870, 0.090), (0.480, 0.150)),
    "dark": ((0.760, 0.110), (0.820, 0.110)),
    "high-contrast-light": ((0.900, 0.070), (0.370, 0.120)),
    "high-contrast-dark": ((0.850, 0.090), (0.880, 0.090)),
}
PEOPLE_NAMES = ["Tangerine", "Amber", "Mint", "Lagoon", "Periwinkle", "Grape", "Apricot", "Lemon", "Lime", "Clover", "Jade",
                "Aqua", "Azure", "Cornflower", "Iris", "Lavender", "Fuchsia (the accent)"]

INK_L, INK_D = (0.300, 0.100, 312), (0.970, 0.012, 312)  # state-layer inks: plum, and a plum-white
VALUES = {
    "bg-rail": ("neutral.3", [0.160, 0.026, 312]),
    "bg-sunken": ([0.962, 0.014, 312], [0.165, 0.010, 312]),
    "bg-sidebar": ("neutral.2", "neutral.1"),
    "bg-app": ("neutral.1", "neutral.2"),
    "bg-raised": ([0.996, 0.004, 312], "neutral.3"),
    "bg-overlay": ("#ffffff", "neutral.4"),
    "scrim": ([0.220, 0.050, 312, 0.400], "#00000099"),
    "rim-light": ("#ffffff00", "#ffffff00"),
    "shadow-ink": ("#46145a", "#000000"),
    "bg-hover": ([*INK_L, 0.075], [*INK_D, 0.070]),
    "bg-control": ([*INK_L, 0.100], [*INK_D, 0.090]),
    "bg-pressed": ([*INK_L, 0.130], [*INK_D, 0.120]),
    "bg-selected": ("accent.4", "accent.4"),
    "bg-highlight": ([0.955, 0.060, 95], [0.290, 0.050, 85]),
    "text-selection": ("accent.9/0.22", "accent.9/0.32"),
    "border-subtle": ("neutral.6", "neutral.6"),
    "border-edge": ("@border-strong", "@border-strong"),  # the page's dark sticker outline
    "border-strong": ("neutral.8", "neutral.7"),
    "border-control": ("neutral.9", "neutral.9"),
    "text-primary": ("neutral.12", "neutral.12"),
    "text-secondary": ([0.370, 0.025, 312], "neutral.11"),
    "text-muted": ("neutral.11", [0.750, 0.022, 312]),
    "text-disabled": ("neutral.8", "neutral.8"),
    "accent-solid": ("accent.9", "accent.9"),
    "accent-solid-hover": ("accent.10", "accent.10"),
    "accent-subtle": ("accent.3", "accent.3"),
    "accent-border": ("accent.7", "accent.7"),
    "text-header-glyph": ("@text-muted", "@text-muted"),  # the page's muted hash
    "accent-edge": ("@accent-solid", "@accent-solid"),  # the page's own reaction chip: a strong fuchsia edge
    "accent-text": ("accent.11", "accent.11"),
    "text-on-accent": ("#ffffff", "neutral.1"),
    "focus-ring": ("accent.9", "accent.9"),
    "mention-bg": ("accent.2", "accent.2"),
    "mention-pill-bg": ("accent.4", "accent.4"),
    "mention-pill-text": ("accent.12", "accent.12"),
    "unread-dot": ("accent.9", "accent.9"),
    "badge-bg": ("@accent-solid", "@accent-solid"),  # count badges stay the accent pill (Sumi's S2; no-op here)
    "badge-text": ("@text-on-accent", "@text-on-accent"),
    "code-bg": ([0.240, 0.030, 312], [0.140, 0.025, 312]),  # a dark plum card in both themes
    "code-text": ([0.950, 0.010, 312], [0.950, 0.010, 312]),
    "code-muted": ("@code-comment", "@code-comment"),  # the card's own quiet colour, so it follows HC
    "code-inline-bg": ("@bg-sunken", "@code-bg"),  # inline code stays a light tint in light; dark: the dark card, as before P1
    "code-inline-text": ("@text-primary", "@text-primary"),
    "code-keyword": ([0.800, 0.120, 352], [0.800, 0.120, 352]),
    "code-string": ([0.840, 0.120, 162], [0.840, 0.120, 162]),
    "code-comment": ([0.760, 0.025, 312], [0.740, 0.022, 312]),
}
for _s in ("success", "warning", "danger", "info"):
    VALUES.update({f"{_s}-bg": (f"{_s}.3", f"{_s}.3"), f"{_s}-border": (f"{_s}.7", f"{_s}.7"),
                   f"{_s}-text": (f"{_s}.11", f"{_s}.11"), f"{_s}-solid": (f"{_s}.9", f"{_s}.9")})
VALUES.update({
    "danger-solid-hover": ("danger.10", "danger.10"),
    "text-on-danger": ("#ffffff", "#ffffff"),
    "presence-online": ([0.535, 0.127, 162], "@success-solid"),
    "presence-idle": ([0.555, 0.137, 72], "@warning-solid"),
    "presence-dnd": ("@danger-solid", [0.650, 0.180, 32]),
    "presence-offline": ([0.555, 0.026, 312], [0.635, 0.026, 312]),
    "text-on-avatar": ([0.240, 0.030, 312], [0.200, 0.030, 312]),
})

# High contrast: the same design with stronger values (D0's hc-light and hc-dark, translated).
HC = {
    "high-contrast-light": {
        "bg-app": "#ffffff", "bg-raised": "#ffffff", "bg-overlay": "#ffffff", "bg-sidebar": "neutral.1",
        "bg-rail": "neutral.2", "bg-sunken": "neutral.1",
        "bg-hover": [*INK_L, 0.09], "bg-control": [*INK_L, 0.08], "bg-pressed": [*INK_L, 0.16],
        "bg-selected": "accent.3", "mention-bg": "accent.2", "bg-highlight": [0.940, 0.080, 95],
        "text-selection": "accent.9/0.30", "scrim": [0.220, 0.050, 312, 0.60],
        "border-subtle": [0.520, 0.025, 312], "border-strong": [0.380, 0.025, 312], "border-control": [0.380, 0.025, 312],
        "text-primary": [0.150, 0.025, 312], "text-secondary": [0.260, 0.025, 312], "text-muted": [0.330, 0.025, 312],
        "accent-solid": [0.420, 0.170, 352], "accent-solid-hover": [0.360, 0.150, 352],
        "accent-text": [0.400, 0.160, 352], "focus-ring": [0.400, 0.160, 352], "accent-border": [0.520, 0.160, 352],
        "mention-pill-bg": "accent.4", "mention-pill-text": [0.300, 0.120, 352],
        "unread-dot": [0.400, 0.160, 352], "text-on-avatar": [0.150, 0.025, 312],
        "success-text": [0.370, 0.090, 162], "warning-text": [0.380, 0.085, 72],
        "danger-text": [0.400, 0.150, 32], "info-text": [0.380, 0.110, 236],
        "success-solid": [0.450, 0.110, 162], "warning-solid": [0.470, 0.100, 72],
        "danger-solid": [0.440, 0.160, 32], "info-solid": [0.450, 0.120, 236],
        "danger-solid-hover": [0.380, 0.140, 32], "presence-offline": [0.440, 0.020, 312],
        "presence-online": [0.445, 0.099, 162], "presence-idle": [0.460, 0.100, 72],
        "code-bg": [0.150, 0.025, 312], "code-text": "#ffffff", "code-keyword": [0.860, 0.090, 352],
        "code-string": [0.880, 0.100, 162], "code-comment": [0.840, 0.020, 312],
    },
    "high-contrast-dark": {
        "bg-rail": "#000000", "bg-sidebar": "#000000", "bg-sunken": "#000000",
        "bg-app": [0.130, 0.020, 312], "bg-raised": [0.180, 0.024, 312], "bg-overlay": [0.210, 0.026, 312],
        "scrim": "#000000cc",
        "bg-hover": [*INK_D, 0.12], "bg-control": [*INK_D, 0.10], "bg-pressed": [*INK_D, 0.18],
        "bg-selected": [0.320, 0.080, 352], "mention-bg": [0.230, 0.060, 352], "bg-highlight": [0.260, 0.060, 85],
        "text-selection": "accent.9/0.40",
        "border-subtle": [0.560, 0.022, 312], "border-strong": [0.720, 0.020, 312], "border-control": [0.750, 0.020, 312],
        "text-primary": "#ffffff", "text-secondary": [0.930, 0.012, 312], "text-muted": [0.880, 0.014, 312],
        "accent-solid": [0.840, 0.110, 352], "accent-solid-hover": [0.900, 0.075, 352],
        "accent-text": [0.870, 0.090, 352], "text-on-accent": "#000000", "focus-ring": [0.870, 0.100, 352],
        "accent-border": [0.700, 0.110, 352],
        "mention-pill-bg": [0.360, 0.110, 352], "mention-pill-text": "#ffffff",
        "unread-dot": [0.870, 0.100, 352], "text-on-avatar": "#000000",
        "success-text": [0.880, 0.110, 162], "warning-text": [0.880, 0.110, 72],
        "danger-text": [0.860, 0.090, 32], "info-text": [0.870, 0.080, 236],
        "success-solid": [0.810, 0.140, 162], "warning-solid": [0.840, 0.140, 72],
        "danger-solid": [0.780, 0.130, 32], "info-solid": [0.800, 0.110, 236],
        "danger-solid-hover": [0.860, 0.090, 32], "text-on-danger": "#000000",
        "presence-offline": [0.825, 0.020, 312],
        "presence-dnd": [0.830, 0.130, 32],
        "code-bg": "#000000", "code-text": "#ffffff", "code-keyword": [0.870, 0.100, 352],
        "code-string": [0.880, 0.110, 162],
        "code-comment": [0.850, 0.014, 312],
    },
}
