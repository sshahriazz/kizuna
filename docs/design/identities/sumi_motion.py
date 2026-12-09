"""Sumi motion (docs/04-identity-sumi.md §7): durations, curves, springs, the burst and
the icon motion values. Times in ms, distances in px, angles in degrees.
From the D0 page (docs/design/identity/sumi.html, Motion and Icons; src/sumi.css): instant
or nearly, 0-120 ms, linear exits. D0's tokens map as: tick 80 ms (micro, small, medium),
quick 120 ms (large, page; spring-settle), exit 60-80 ms, mark 300-400 ms (settle),
ease-exact (ease-enter), spring-critical (folded into spring-snug).
"""

# duration token: (in, exit)
DURATIONS = {
    "duration-micro": (80, 60),
    "duration-small": (80, 60),
    "duration-medium": (80, 60),
    "duration-large": (120, 80),
    "duration-page": (120, 80),
    "duration-reduced": (60, 60),
}
# special durations: one value each
SPECIAL = {
    "duration-settle": 400,
    "duration-arrive": 0,
    "delay-content": 0,
    "duration-burst": 160,
    "duration-loop": 900,
    "duration-pulse": 1200,
    "duration-spin": 800,
}
# easing token: (cubic-bezier control points or None for linear, nearest GPUI SVG Easing, character)
EASINGS = {
    "ease-enter": ((0.2, 0, 0, 1), "EaseOutQuint", "Fast start, firm stop"),
    "ease-exit": (None, "Linear", "Straight out, no lingering"),
    "ease-move": (None, "Linear", "Straight"),
    "ease-settle": ((0.4, 0, 0.6, 1), "EaseInOut", "Even"),
    "ease-linear": (None, "Linear", "Constant"),
}
# spring token: (stiffness, damping, mass, overshoot, time to 95 % / 99 %); measured by simulation
SPRINGS = {
    "spring-settle": (1600, 80, 1, "none (critically damped)", "about 120 / 165 ms"),
    "spring-snug": (2500, 100, 1, "none (critically damped)", "about 95 / 135 ms"),
    "spring-lift": (1400, 52, 1, "about 5 % of the travel (from 88 %: peaks near 100.6 %, under half a pixel)",
                    "about 75 ms to 95 %, settled by about 175 ms"),
}
# The reaction burst and the emoji you add (docs/04 §7.3 rows 52 and 54), in Sumi's style:
# few dots, a short ring, a linear fade, the emoji dipping only to D0's key-press 88 %.
BURST = {"dots": 4, "radius_px": [10, 16], "scale": [0.8, 1.0], "alpha": [1, 0],
         "emoji_from_scale": 0.88, "emoji_max_px": 2}
# Icon motion values (docs/04 §8.6): token: (value, unit). D0: bell ±10° in 240 ms, send 3 px, press to 88 %.
ICON_MOTION = {
    "icon-nudge": (3, "px"),
    "icon-dip": (2, "px"),
    "icon-swing": (10, "deg"),
    "duration-swing": (240, "ms"),
    "icon-grow-from": (0.88, "scale"),
    "icon-press-from": (0.88, "scale"),
    "icon-press-turn": (-10, "deg"),
    "icon-sway": (6, "deg"),
    "duration-tint": (0, "ms"),
    "duration-tint-hold": (600, "ms"),
}

# How far the toast and the pill travel (docs/04 §7.2.4), px.
MOVES = {"move-toast": 4, "move-pill": 4}
# From the page (2026-12-09): D0's 60-ms reduced fade; messages appear in the same frame and a pane's content
# with it; icons tint at once and hold 600 ms; the toast and the pill move 4 px.

# Structure variants (docs/04 §9.0): the typing dots' loop and the bell's moment, as the page draws them.
VARIANTS = {
    "typing-dots": "step",
    "bell": "tick",
}
