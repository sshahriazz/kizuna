"""Washi motion (docs/04-identity-washi.md §7): durations, curves, springs, the burst and
the icon motion values. Times in ms, distances in px, angles in degrees.
Moved unchanged from motion.py v2.0 (D5).
"""

# duration token: (in, exit)
DURATIONS = {
    "duration-micro": (80, 60),
    "duration-small": (140, 100),
    "duration-medium": (200, 140),
    "duration-large": (260, 180),
    "duration-page": (360, 240),
    "duration-reduced": (100, 80),
}
# special durations: one value each
SPECIAL = {
    "duration-settle": 600,
    "duration-arrive": 200,
    "delay-content": 60,
    "duration-burst": 390,
    "duration-loop": 1400,
    "duration-pulse": 1600,
    "duration-spin": 900,
}
# easing token: (cubic-bezier control points or None for linear, nearest GPUI SVG Easing, character)
EASINGS = {
    "ease-enter": ((0.25, 0.8, 0.3, 1), "EaseOutQuint", "Quick start, long soft landing"),
    "ease-exit": ((0.4, 0, 1, 1), "Quadratic", "Leaves without lingering"),
    "ease-move": ((0.45, 0, 0.2, 1), "EaseInOut", "Gentle start and end"),
    "ease-settle": ((0.42, 0, 0.58, 1), "EaseInOut", "Even, unhurried"),
    "ease-linear": (None, "Linear", "Constant"),
}
# spring token: (stiffness, damping, mass, overshoot, time to 95 % / 99 %)
SPRINGS = {
    "spring-settle": (260, 30, 1, "none visible (under 0.1 %)", "about 260 / 350 ms"),
    "spring-snug": (500, 42, 1, "none visible", "about 200 / 270 ms"),
    "spring-lift": (380, 22, 1, "about 12 % of the travel (from 60 %: peaks near 105 %)",
                    "about 125 ms to 95 %, settled by about 500 ms"),
}
# The reaction burst and the emoji you add (docs/04 §7.3 rows 52 and 54).
BURST = {"dots": 8, "radius_px": [15, 35], "scale": [0.5, 1.15], "alpha": [1, 0],
         "emoji_from_scale": 0.6, "emoji_max_px": 9}
# Icon motion values (docs/04 §8.6): token: (value, unit)
ICON_MOTION = {
    "icon-nudge": (4, "px"),
    "icon-dip": (2, "px"),
    "icon-swing": (17, "deg"),
    "duration-swing": (700, "ms"),
    "icon-grow-from": (0.6, "scale"),
    "icon-press-from": (0.8, "scale"),
    "icon-press-turn": (-15, "deg"),
    "icon-sway": (10, "deg"),
    "duration-tint": (120, "ms"),
    "duration-tint-hold": (480, "ms"),
}

# How far the toast and the pill travel (docs/04 §7.2.4), px.
MOVES = {"move-toast": 12, "move-pill": 8}
# From the page (2026-12-09): the page's reduced fade 100 / 80 ms; a message fades in over 200; a pane's
# content 60 ms after it; icons tint in 120 ms and hold 480.

# Structure variants (docs/04 §9.0): the typing dots' loop and the bell's moment, as the page draws them.
VARIANTS = {
    "typing-dots": "wave",
    "bell": "swing",
}
