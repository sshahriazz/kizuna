"""Matsuri motion (docs/04-identity-matsuri.md §7): durations, curves, springs, the burst and
the icon motion values. Times in ms, distances in px, angles in degrees.
Filled from the D0 page (docs/design/identity/matsuri.html, Motion) in D12: springier than
Washi's, in the same shared catalogue (docs/04 §7).
"""

# duration token: (in, exit)
DURATIONS = {
    "duration-micro": (80, 60),
    "duration-small": (120, 80),
    "duration-medium": (160, 140),
    "duration-large": (240, 160),
    "duration-page": (320, 220),
    "duration-reduced": (100, 80),
}
# special durations: one value each
SPECIAL = {
    "duration-settle": 520,
    "duration-arrive": 160,
    "delay-content": 40,
    "duration-burst": 390,
    "duration-loop": 1100,
    "duration-pulse": 1400,
    "duration-spin": 800,
}
# easing token: (cubic-bezier control points or None for linear, nearest GPUI SVG Easing, character)
EASINGS = {
    "ease-enter": ((0.2, 0.9, 0.3, 1), "EaseOutQuint", "Snappy start, firm landing"),
    "ease-exit": ((0.4, 0, 1, 1), "Quadratic", "Leaves quickly"),
    "ease-move": ((0.3, 0, 0.2, 1), "EaseInOut", "Quick and decisive"),
    "ease-settle": ((0.42, 0, 0.58, 1), "EaseInOut", "Even"),
    "ease-linear": (None, "Linear", "Constant"),
}
# spring token: (stiffness, damping, mass, overshoot, time to 95 % / 99 %)
SPRINGS = {
    "spring-settle": (300, 34, 1, "none visible", "about 270 / 370 ms"),
    "spring-snug": (520, 46, 1, "none (critically damped)", "about 210 / 300 ms"),
    "spring-lift": (420, 18, 1, "about 21 % of the travel (from 50 %: peaks near 111 %)",
                    "about 105 ms to 95 %, settled by about 430 ms"),
}
# The reaction burst and the emoji you add (docs/04 §7.3 rows 52 and 54).
# The emoji grows from 50 % of size-emoji-reaction (18 px) to a peak near 111 %: 18 × 0.61 ≈ 11 px.
BURST = {"dots": 8, "radius_px": [15, 35], "scale": [0.5, 1.15], "alpha": [1, 0],
         "emoji_from_scale": 0.5, "emoji_max_px": 11}
# Icon motion values (docs/04 §8.6): token: (value, unit)
ICON_MOTION = {
    "icon-nudge": (4, "px"),
    "icon-dip": (3, "px"),
    "icon-swing": (18, "deg"),
    "duration-swing": (690, "ms"),
    "icon-grow-from": (0.5, "scale"),
    "icon-press-from": (0.7, "scale"),
    "icon-press-turn": (-20, "deg"),
    "icon-sway": (12, "deg"),
    "duration-tint": (90, "ms"),
    "duration-tint-hold": (510, "ms"),
}

# How far the toast and the pill travel (docs/04 §7.2.4), px.
MOVES = {"move-toast": 12, "move-pill": 8}
# From the page (2026-12-09): the page's reduced fade 100 / 80 ms; a message fades in over 160; a pane's
# content 40 ms after it; icons tint in 90 ms and hold 510.

# Structure variants (docs/04 §9.0): the typing dots' loop and the bell's moment, as the page draws them.
VARIANTS = {
    "typing-dots": "wave",
    "bell": "swing",
}
