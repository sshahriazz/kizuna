"""Washi colour (docs/04-identity-washi.md §2): the values behind the shared tokens.

LADDERS: lightness per step and a chroma factor per step, per base theme.
SCALES: hue, chroma (a number, or a list per step) and per-step [L, C] overrides.
VALUES: each shared token's recipe in light and dark: a scale step "accent.9", another
token "@bg-app", a hex "#rrggbb[aa]" or OKLCH [L, C, h] / [L, C, h, alpha]; "/0.8" after
a step or token sets its alpha. HC: what the high-contrast themes change.
Moved unchanged from palette.py v2.0 (D1); palette.py and tokens.py read it.
"""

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

SCALE_NOTES = {
    "neutral": "Warm paper and ink (chroma up to 0.018), so greys read as paper, not steel",
    "accent": "Deep tea-green teal: calm, unusual in chat apps, far from v1's indigo",
    "success": "Leaf green",
    "warning": "Amber ochre",
    "danger": "Brick red",
    "info": "Ink blue",
}

# People: sixteen hues for everyone else (G39: the first six as before, ten more between them),
# picked by a stable hash of the account ID, or the one a person chose.
# The accent hue (192) is yours alone; no other person gets a hue within 50 degrees of it.
PEOPLE_HUES = [30, 75, 140, 255, 305, 350, 272, 288, 320, 335, 10, 45, 60, 91, 107, 124]
SELF_HUE = 192
PEOPLE = {  # (avatar fill [L, C], name text [L, C]) per theme
    "light": ((0.520, 0.100), (0.460, 0.110)),
    "dark": ((0.500, 0.090), (0.800, 0.090)),
    "high-contrast-light": ((0.380, 0.090), (0.360, 0.100)),
    "high-contrast-dark": ((0.380, 0.090), (0.880, 0.070)),
}
PEOPLE_NAMES = ["Terracotta", "Ochre", "Moss", "Blue", "Plum", "Rose", "Bellflower", "Wisteria", "Mulberry", "Peony",
                "Camellia", "Persimmon", "Chestnut", "Mustard", "Willow", "Bamboo", "Tea-green (the accent)"]

INK_L, INK_D = (0.300, 0.030, 72), (0.970, 0.010, 72)  # state-layer inks
VALUES = {
    "bg-rail": ("neutral.3", [0.155, 0.008, 72]),
    "bg-sunken": ([0.962, 0.010, 72], [0.165, 0.008, 72]),
    "bg-sidebar": ("neutral.2", "neutral.1"),
    "bg-app": ("neutral.1", "neutral.2"),
    "bg-raised": ([0.995, 0.005, 85], "neutral.3"),
    "bg-overlay": ([0.999, 0.003, 85], "neutral.4"),
    "scrim": ([0.200, 0.020, 72, 0.400], "#00000099"),
    "rim-light": ("#ffffff00", "#ffffff00"),  # no rim, as on the D0 page
    "shadow-ink": ([0.386, 0.068, 66], "#000000"),
    "bg-hover": ([*INK_L, 0.055], [*INK_D, 0.060]),
    "bg-control": ([*INK_L, 0.075], [*INK_D, 0.080]),
    "bg-pressed": ([*INK_L, 0.110], [*INK_D, 0.120]),
    "bg-selected": ("accent.4", "accent.4"),
    "bg-highlight": ([0.955, 0.050, 88], [0.270, 0.040, 80]),
    "text-selection": ("accent.9/0.22", "accent.9/0.32"),
    "border-subtle": ("neutral.6", "neutral.6"),
    "border-edge": ("@border-subtle", "@border-subtle"),
    "border-strong": ("neutral.7", "neutral.7"),
    "border-control": ("neutral.9", "neutral.9"),
    "text-primary": ("neutral.12", "neutral.12"),
    "text-secondary": ([0.380, 0.015, 72], "neutral.11"),
    "text-muted": ("neutral.11", [0.740, 0.014, 72]),
    "text-disabled": ("neutral.8", "neutral.8"),
    "accent-solid": ("accent.9", "accent.9"),
    "accent-solid-hover": ("accent.10", "accent.10"),
    "accent-subtle": ("accent.3", "accent.3"),
    "accent-border": ("accent.7", "accent.7"),
    "text-header-glyph": ("@accent-text", "@accent-text"),  # the page's tea-green hash: where you are
    "accent-edge": ("@accent-border", "@accent-border"),
    "accent-text": ("accent.11", "accent.11"),
    "text-on-accent": ("#ffffff", "neutral.1"),
    "focus-ring": ("accent.9", "accent.9"),
    "mention-bg": ("accent.2", "accent.2"),
    "mention-pill-bg": ("accent.4", "accent.4"),
    "mention-pill-text": ("accent.12", "accent.12"),
    "unread-dot": ("@text-primary", "@text-primary"),
    "badge-bg": ("@accent-solid", "@accent-solid"),
    "badge-text": ("@text-on-accent", "@text-on-accent"),
    "code-bg": ("@bg-sunken", "@bg-sunken"),
    "code-text": ("@text-primary", "@text-primary"),
    "code-muted": ("@text-muted", "@text-muted"),
    "code-inline-bg": ("@code-bg", "@code-bg"),
    "code-inline-text": ("@text-primary", "@text-primary"),
    "code-keyword": ("accent.11", "accent.11"),
    "code-string": ("success.11", "success.11"),
    "code-comment": ([0.500, 0.016, 72], "@text-muted"),
}
for _s in ("success", "warning", "danger", "info"):
    VALUES.update({f"{_s}-bg": (f"{_s}.3", f"{_s}.3"), f"{_s}-border": (f"{_s}.7", f"{_s}.7"),
                   f"{_s}-text": (f"{_s}.11", f"{_s}.11"), f"{_s}-solid": (f"{_s}.9", f"{_s}.9")})
VALUES.update({
    "danger-solid-hover": ("danger.10", "danger.10"),
    "text-on-danger": ("#ffffff", "#ffffff"),
    "presence-online": ([0.555, 0.130, 145], "@success-solid"),
    "presence-idle": ([0.575, 0.135, 70], "@warning-solid"),
    "presence-dnd": ("@danger-solid", [0.645, 0.160, 28]),
    "presence-offline": ([0.570, 0.018, 72], [0.625, 0.018, 72]),
    "text-on-avatar": ("#ffffff", "#ffffff"),
})

# High contrast: the same design with stronger values.
HC = {
    "high-contrast-light": {
        "bg-app": "#ffffff", "bg-raised": "#ffffff", "bg-overlay": "#ffffff", "bg-sidebar": "neutral.1",
        "bg-rail": "neutral.2", "bg-sunken": "neutral.1",
        "bg-hover": [*INK_L, 0.10], "bg-control": [*INK_L, 0.07], "bg-pressed": [*INK_L, 0.16],
        "bg-selected": "accent.3", "mention-bg": "accent.2", "bg-highlight": [0.940, 0.070, 90],
        "text-selection": "accent.9/0.30", "scrim": [0.200, 0.020, 72, 0.60],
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
        "presence-online": "@success-solid", "presence-idle": "@warning-solid",
        "code-bg": "@bg-sunken", "code-keyword": [0.360, 0.075, 192], "code-string": [0.360, 0.090, 145],
        "code-comment": [0.340, 0.012, 72],
    },
    "high-contrast-dark": {
        "bg-rail": "#000000", "bg-sidebar": "#000000", "bg-sunken": "#000000",
        "bg-app": [0.130, 0.006, 72], "bg-raised": [0.180, 0.008, 72], "bg-overlay": [0.200, 0.008, 72],
        "scrim": "#000000cc", "rim-light": "#ffffff00",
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
        "presence-offline": [0.820, 0.010, 72],
        "presence-online": [0.805, 0.150, 145], "presence-dnd": [0.830, 0.120, 28],
        "code-bg": "#000000", "code-keyword": [0.880, 0.080, 192], "code-string": [0.880, 0.110, 145],
        "code-comment": [0.840, 0.010, 72],
    },
}
