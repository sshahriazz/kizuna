"""Sumi colour (docs/04-identity-sumi.md §2): the values behind the shared tokens.

LADDERS: lightness per step and a chroma factor per step, per base theme.
SCALES: hue, chroma (a number, or a list per step) and per-step [L, C] overrides.
VALUES: each shared token's recipe in light and dark: a scale step "accent.9", another
token "@bg-app", a hex "#rrggbb[aa]" or OKLCH [L, C, h] / [L, C, h, alpha]; "/0.8" after
a step or token sets its alpha. HC: what the high-contrast themes change.
From the D0 page's data (docs/design/identity/sumi.json; sumi.css), mapped to the v2 token
names. The ladders and scales are the D0 values unchanged; the part's §2 lists every value
that moved and why (people hues, distinct surfaces, translucent state layers, a few tunings,
the high-contrast selected fill and hairline); text-selection and bg-highlight are v2 tokens.
"""

# Lightness per step and a chroma factor (times the scale's chroma) per step (D0, unchanged).
LADDERS = {
    "light": {"L": [0.995, 0.978, 0.958, 0.938, 0.915, 0.885, 0.835, 0.740, 0.620, 0.580, 0.500, 0.200],
              "C": [0.10, 0.18, 0.28, 0.38, 0.48, 0.58, 0.70, 0.85, 1.00, 1.00, 0.85, 0.45]},
    "dark": {"L": [0.150, 0.178, 0.205, 0.232, 0.260, 0.295, 0.345, 0.430, 0.620, 0.680, 0.770, 0.950],
             "C": [0.20, 0.25, 0.32, 0.40, 0.48, 0.56, 0.66, 0.80, 1.00, 0.95, 0.80, 0.30]},
}

# hue, chroma (a number, or a list per step), and per-step [L, C] overrides (D0, unchanged).
SCALES = {
    "neutral": (240, [0.002, 0.003, 0.003, 0.004, 0.004, 0.004, 0.005, 0.005, 0.005, 0.005, 0.005, 0.004], {}),
    "accent": (47, 0.19, {
        "light": {9: (0.640, 0.195), 10: (0.690, 0.185), 11: (0.520, 0.150), 12: (0.320, 0.090)},
        "dark": {9: (0.700, 0.185), 10: (0.750, 0.165), 11: (0.780, 0.140), 12: (0.940, 0.045)}}),
    "success": (150, 0.14, {"light": {9: (0.560, 0.140), 11: (0.470, 0.120)},
                            "dark": {9: (0.720, 0.160), 11: (0.800, 0.130)}}),
    "warning": (95, 0.12, {"light": {9: (0.600, 0.120), 11: (0.480, 0.100)},
                           "dark": {9: (0.860, 0.160), 11: (0.880, 0.130)}}),
    "danger": (20, 0.18, {"light": {9: (0.530, 0.190), 10: (0.480, 0.175), 11: (0.500, 0.170)},
                          "dark": {9: (0.560, 0.180), 10: (0.520, 0.170), 11: (0.760, 0.130)}}),
    "info": (235, 0.12, {"light": {9: (0.560, 0.130), 11: (0.480, 0.120)},
                         "dark": {9: (0.720, 0.120), 11: (0.800, 0.100)}}),
}

SCALE_NOTES = {
    "neutral": "Graphite, almost untinted (chroma up to 0.005): ink on paper, chalk on slate",
    "accent": "Signal orange: too bright for white text, so it carries ink-black text",
    "success": "Signal green",
    "warning": "Ochre yellow",
    "danger": "Crimson, pushed away from the accent; always with an icon",
    "info": "Steel blue",
}

# People: sixteen hues for everyone else (G39: the first six as before, ten more between them),
# picked by a stable hash of the account ID, or the one a person chose.
# The accent hue (47) is yours alone; no other person gets a hue within 50 degrees of it.
# D0's 25 and 85 sat 22° and 38° from the accent; they moved to 355 and 100 (52° and 53°).
PEOPLE_HUES = [355, 100, 150, 200, 255, 310, 117, 133, 167, 183, 218, 237, 273, 292, 325, 340]
SELF_HUE = 47
PEOPLE = {  # (avatar fill [L, C], name text [L, C]) per theme (D0, unchanged)
    "light": ((0.500, 0.060), (0.460, 0.080)),
    "dark": ((0.480, 0.060), (0.800, 0.070)),
    "high-contrast-light": ((0.380, 0.060), (0.360, 0.080)),
    "high-contrast-dark": ((0.380, 0.060), (0.880, 0.060)),
}
PEOPLE_NAMES = ["Rose", "Olive", "Green", "Teal", "Blue", "Violet", "Moss", "Sage", "Jade", "Aqua", "Steel", "Cobalt",
                "Indigo", "Purple", "Plum", "Berry", "Signal orange (the accent)"]

# State-layer inks: graphite in light, chalk in dark (D0's hover and pressed were opaque steps).
INK_L, INK_D = (0.200, 0.004, 240), (0.980, 0.002, 240)
VALUES = {
    "bg-rail": ("neutral.3", [0.130, 0.002, 240]),
    "bg-sunken": ([0.968, 0.003, 240], [0.140, 0.002, 240]),
    "bg-sidebar": ("neutral.2", "neutral.1"),
    "bg-app": ("neutral.1", "neutral.2"),
    "bg-raised": ([0.998, 0.001, 240], "neutral.3"),
    "bg-overlay": ("#ffffff", "neutral.4"),
    "scrim": ([0.150, 0.004, 240, 0.400], "#00000099"),
    "rim-light": ("#ffffff00", "#ffffff00"),
    "shadow-ink": ("#101418", "#000000"),
    "bg-hover": ([*INK_L, 0.060], [*INK_D, 0.060]),
    "bg-control": ([*INK_L, 0.070], [*INK_D, 0.080]),
    "bg-pressed": ([*INK_L, 0.110], [*INK_D, 0.120]),
    "bg-selected": ("neutral.5", "neutral.6"),
    "bg-highlight": ("info.3", "info.5"),
    "text-selection": ("accent.9/0.15", "accent.9/0.25"),
    "border-subtle": ("neutral.6", "neutral.6"),
    "border-edge": ("@border-strong", "@border-strong"),  # cards, chips, menus edged as D0 draws cards (owner, 2026-12-09)
    "border-strong": ("neutral.7", "neutral.7"),
    "border-control": ("neutral.9", "neutral.9"),
    "text-primary": ("neutral.12", "neutral.12"),
    "text-secondary": ([0.380, 0.005, 240], "neutral.11"),
    "text-muted": ([0.485, 0.005, 240], [0.720, 0.005, 240]),
    "text-disabled": ("neutral.8", "neutral.8"),
    "accent-solid": ("accent.9", "accent.9"),
    "accent-solid-hover": ("accent.10", "accent.10"),
    "accent-subtle": ("accent.3", "accent.3"),
    "accent-border": ("accent.7", "accent.7"),
    "text-header-glyph": ("@text-muted", "@text-muted"),  # D0's muted hash
    "accent-edge": ("@accent-border", "@accent-border"),
    "accent-text": ("accent.11", "accent.11"),
    "text-on-accent": ("neutral.12", "neutral.1"),
    "focus-ring": ("accent.11", "accent.9"),
    "mention-bg": ("accent.2", "accent.2"),
    "mention-pill-bg": ("accent.4", "accent.4"),
    "mention-pill-text": ("accent.12", "accent.12"),
    "unread-dot": ("accent.11", "accent.9"),
    "badge-bg": ("neutral.12", "neutral.12"),
    "badge-text": ("neutral.1", "neutral.1"),
    "code-bg": ("neutral.2", "neutral.1"),
    "code-text": ("@text-primary", "@text-primary"),
    "code-muted": ("@text-muted", "@text-muted"),
    "code-inline-bg": ("@code-bg", "@code-bg"),
    "code-inline-text": ("@text-primary", "@text-primary"),
    "code-keyword": ("accent.11", "accent.11"),
    "code-string": ("info.11", "info.11"),
    "code-comment": ([0.500, 0.005, 240], [0.700, 0.005, 240]),
}
for _s in ("success", "warning", "danger", "info"):
    VALUES.update({f"{_s}-bg": (f"{_s}.3", f"{_s}.3"), f"{_s}-border": (f"{_s}.7", f"{_s}.7"),
                   f"{_s}-text": (f"{_s}.11", f"{_s}.11"), f"{_s}-solid": (f"{_s}.9", f"{_s}.9")})
VALUES.update({
    "danger-solid-hover": ("danger.10", "danger.10"),
    "text-on-danger": ("#ffffff", "#ffffff"),
    "presence-online": ([0.535, 0.140, 150], "@success-solid"),
    "presence-idle": ([0.550, 0.120, 95], "@warning-solid"),
    "presence-dnd": ("@danger-solid", [0.680, 0.180, 20]),
    "presence-offline": ([0.550, 0.005, 240], [0.660, 0.005, 240]),
    "text-on-avatar": ("#ffffff", "#ffffff"),
})

# High contrast: the D0 hc-light and hc-dark blocks, with translucent state layers.
HC = {
    "high-contrast-light": {
        "bg-app": "#ffffff", "bg-raised": "#ffffff", "bg-overlay": "#ffffff", "bg-sidebar": "neutral.1",
        "bg-rail": "neutral.2", "bg-sunken": "neutral.1",
        "bg-hover": [*INK_L, 0.10], "bg-control": [*INK_L, 0.07], "bg-pressed": [*INK_L, 0.16],
        "bg-selected": "neutral.6", "mention-bg": "accent.2", "bg-highlight": "info.3",
        "text-selection": "accent.9/0.20", "scrim": [0.150, 0.004, 240, 0.60],
        "border-subtle": [0.550, 0.005, 240], "border-strong": [0.400, 0.005, 240],
        "border-control": [0.400, 0.005, 240],
        "text-primary": "#000000", "text-secondary": [0.250, 0.004, 240], "text-muted": [0.330, 0.004, 240],
        "accent-solid": [0.440, 0.130, 47], "accent-solid-hover": [0.380, 0.115, 47],
        "accent-text": [0.380, 0.115, 47], "text-on-accent": "#ffffff", "focus-ring": [0.400, 0.120, 47],
        "mention-pill-bg": "accent.4", "mention-pill-text": [0.300, 0.090, 47], "unread-dot": "#000000",
        "badge-bg": "#000000", "badge-text": "#ffffff",
        "success-text": [0.370, 0.090, 150], "warning-text": [0.380, 0.080, 95],
        "danger-text": [0.400, 0.150, 20], "info-text": [0.380, 0.110, 235],
        "success-solid": [0.440, 0.110, 150], "warning-solid": [0.460, 0.095, 95],
        "danger-solid": [0.440, 0.160, 20], "info-solid": [0.440, 0.120, 235],
        "danger-solid-hover": [0.380, 0.140, 20], "presence-offline": [0.410, 0.005, 240],
        "presence-online": [0.400, 0.110, 150], "presence-idle": [0.410, 0.094, 95], "presence-dnd": [0.430, 0.160, 20],
        "code-keyword": [0.400, 0.120, 47], "code-string": [0.380, 0.110, 235], "code-comment": [0.330, 0.004, 240],
    },
    "high-contrast-dark": {
        "bg-rail": "#000000", "bg-sidebar": "#000000", "bg-app": "#000000", "bg-sunken": "#000000",
        "bg-raised": [0.170, 0.003, 240], "bg-overlay": [0.200, 0.003, 240],
        "scrim": "#000000cc",
        "bg-hover": [*INK_D, 0.14], "bg-control": [*INK_D, 0.10], "bg-pressed": [*INK_D, 0.18],
        "bg-selected": [0.320, 0.004, 240], "mention-bg": [0.220, 0.045, 47], "bg-highlight": "info.4",
        "text-selection": "accent.9/0.30",
        "border-subtle": [0.600, 0.004, 240], "border-strong": [0.720, 0.004, 240],
        "border-control": [0.740, 0.004, 240],
        "text-primary": "#ffffff", "text-secondary": [0.930, 0.003, 240], "text-muted": [0.900, 0.004, 240],
        "accent-solid": [0.800, 0.150, 47], "accent-solid-hover": [0.860, 0.120, 47],
        "accent-text": [0.870, 0.110, 47], "text-on-accent": "#000000", "focus-ring": [0.840, 0.130, 47],
        "mention-pill-bg": [0.340, 0.080, 47], "mention-pill-text": "#ffffff", "unread-dot": "#ffffff",
        "badge-bg": "#ffffff", "badge-text": "#000000",
        "success-text": [0.870, 0.120, 150], "warning-text": [0.900, 0.130, 95],
        "danger-text": [0.840, 0.090, 20], "info-text": [0.860, 0.080, 235],
        "success-solid": [0.800, 0.160, 150], "warning-solid": [0.880, 0.160, 95],
        "danger-solid": [0.760, 0.130, 20], "info-solid": [0.800, 0.110, 235],
        "danger-solid-hover": [0.840, 0.090, 20], "text-on-danger": "#000000",
        "presence-offline": [0.845, 0.004, 240],
        "presence-online": [0.830, 0.160, 150], "presence-dnd": [0.855, 0.130, 20],
        "code-bg": "#000000", "code-keyword": [0.840, 0.120, 47], "code-string": [0.860, 0.080, 235],
        "code-comment": [0.840, 0.004, 240],
    },
}
