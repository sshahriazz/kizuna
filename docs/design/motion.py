"""Motion: docs/04 §7 as data (durations, delays, easings, springs, movement,
loops, reduce motion and the frame budget), §8.6's icon motion values and
§8.8's animated-emoji values.
Times are ms, distances px, angles degrees.
"""
import math

# (name, in, exit, distance, use)
DURATIONS = [
    ("duration-instant", 0, 0, "none",
     "Hover, press, selection, focus ring, typing, scrolling, channel and workspace switch, resize, theme change, presence"),
    ("duration-micro", 80, 60, "≤ 4 px", "Count cross-fades, a badge appearing, check marks, tooltips, the pending note"),
    ("duration-small", 140, 100, "≤ 8 px",
     "Menus, reaction chips, the typing line, a failed state, a pane's content fading in, the quick switcher"),
    ("duration-medium", 200, 140, "≤ 16 px",
     "Messages fading in, popovers, the emoji picker, dialogs, toasts, the \"N new messages\" pill"),
    ("duration-large", 260, 180, "edge to edge, or a size change over 200 px",
     "Scrims; the time spring-settle roughly takes (panes and sheets use the spring)"),
    ("duration-page", 360, 240, "none (fade only)", "Signing in to the shell, onboarding steps. Rare by design"),
]
# (name, in, exit or None, use)
SPECIAL = [
    ("duration-settle", 600, None, "A tint fading back to the surface: a sent or arrived message, a jumped-to message, a dropped item"),
    ("duration-burst", 390, None, "The reaction burst (borrowed from Matsuri as is)"),
    ("duration-loop", 1400, None, "One period of the typing wave"),
    ("duration-pulse", 1600, None, "One period of the skeleton pulse (there and back)"),
    ("duration-spin", 900, None, "One turn of the spinner"),
    ("duration-reduced", 100, 80, "The reduced fade (reduce motion)"),
]
DELAYS = [
    ("delay-tooltip", 500, "Pointer hover before a tooltip shows. Keyboard focus shows it at once, with no delay", {}),
    ("delay-tooltip-swap", 300, "For this long after a tooltip hides, the next one shows at once, with no delay", {}),
    ("delay-pending", 500, "A sending message waits this long before \"Sending…\" shows", {}),
    ("delay-content", 60, "A pane's content starts fading in this long after its surface starts to open", {}),
    ("delay-toast", 5000, "How long a toast stays before it leaves by itself; errors stay until dismissed", {}),
    ("delay-toast-resume", 2000, "How long a paused toast stays after the pointer or focus leaves it", {}),
]
# Icon motion values (docs/04 §8.6): (name, value, unit, use). Theme tokens beside the ones above.
ICON = [
    ("icon-nudge", 4, "px", "Send: travel along the plane's heading"),
    ("icon-dip", 2, "px", "Inbox: the drop"),
    ("icon-swing", 14, "deg", "Bell: the first swing's amplitude"),
    ("duration-swing", 600, "ms", "Bell: the whole swing"),
    ("icon-turn", -90, "deg", "Chevron: its collapsed angle"),
    ("icon-grow-from", 0.6, "scale", "Check: its starting scale (as §7.3 row 43)"),
    ("icon-press-from", 0.8, "scale", "Pin and bookmark: their starting scale"),
    ("icon-press-turn", -15, "deg", "Pin: its starting angle"),
    ("icon-sway", 10, "deg", "Search: the sway while searching, either way (±)"),
    ("delay-copied", 1500, "ms", "Copy: how long the check stays"),
    ("icon-quiet", 10000, "ms", "Inbox: at most one dip per this period"),
]
# Animated emoji (docs/04 §8.8.3): (name, value, unit, use). Theme tokens beside the ones above.
EMOJI = [
    ("emoji-fps", 30, "fps", "The emoji clock: frames a second for every playing animated emoji (Noto's Lottie is 60 fps, drawn at 30)"),
    ("emoji-max-playing", 8, "count", "Animated emoji playing at once in a window: the clock's own cap, apart from §7.4's limits (the clock counts there once); the ninth shows its still"),
    ("emoji-hover-max", 5000, "ms", "A hover loop starts no new cycle once the pointer has rested this long; the emoji then rests until the pointer leaves and comes back"),
]
# (name, control points or None for linear, SVG Easing, use)
EASINGS = [
    ("ease-enter", (0.25, 0.8, 0.3, 1), "EaseOutQuint", "Everything entering: fades in, rises, the burst"),
    ("ease-exit", (0.4, 0, 1, 1), "Quadratic", "Everything leaving"),
    ("ease-move", (0.45, 0, 0.2, 1), "EaseInOut",
     "Something on screen changing state in place: chip colour, a failed tint, a count"),
    ("ease-settle", (0.42, 0, 0.58, 1), "EaseInOut", "Tints settling, the typing wave, the skeleton pulse"),
    ("ease-linear", None, "Linear", "The spinner, the reduced fade, determinate progress"),
]
# (name, stiffness, damping, mass, overshoot, use)
SPRINGS = [
    ("spring-settle", 260, 30, 1, "none visible (under 0.1 %)",
     "Panes and the sidebar opening, sheets, the toast stack closing a gap, the connection banner, scrolling to the latest message"),
    ("spring-snug", 500, 42, 1, "none visible",
     "Small controls and closing: the switch knob, the tab and category underline, the reorder gap, determinate progress, panes closing"),
    ("spring-lift", 380, 22, 1, "about 12 % of the travel (from 60 %: peaks near 105 %)",
     "Delight only: the reaction emoji you add"),
]
EPSILON = {"size_px": 0.25, "offset_px": 0.25, "opacity": 0.005}

# What moves apart from fades (§7.2.4): (what, how far, how)
MOVEMENT = [
    ("menu-popover-picker", {"px": 4, "direction": "away from the anchor"}, "offset"),
    ("quick-switcher", {"px": 4, "direction": "up"}, "offset"),
    ("dialog", {"px": 8, "direction": "up"}, "offset"),
    ("toast", {"px": 12, "direction": "up from the window's bottom edge"}, "offset"),
    ("new-messages-pill", {"px": 8, "direction": "toward its resting place"}, "offset"),
    ("pane-over-main", {"travel": "full width (compact sheets: height)", "spring": "spring-settle"}, "offset"),
    ("pane-beside-main", {"travel": "its width", "spring": "spring-settle"}, "size"),
    ("connection-banner", {"travel": "its height", "max_px": 40}, "size"),
    ("toast-stack-gap", {"travel": "one toast's height", "spring": "spring-settle"}, "offset"),
    ("reaction-emoji", {"from_scale": 0.6, "max_px": 9, "spring": "spring-lift"}, "drawn size"),
    ("reaction-burst", {"dots": 8, "radius_px": [15, 35], "scale": [0.5, 1.15], "alpha": [1, 0]}, "svg scale"),
    ("switch-knob", {"travel": "the track's travel", "spring": "spring-snug"}, "offset"),
    ("tab-underline", {"travel": "distance between tabs", "spring": "spring-snug"}, "offset and width"),
    ("reorder-gap", {"travel": "one row's height", "spring": "spring-snug"}, "placeholder size"),
    ("check-mark", {"scale": [0.6, 1.0]}, "svg scale"),
    ("drag-preview", {"travel": "follows the pointer"}, "none"),
]
LOOPS = [
    {"name": "typing-dots", "period": "duration-loop", "easing": "ease-settle", "opacity": [0.35, 1.0],
     "stagger_ms": 180, "max_fps": 30, "reduced": {"opacity": 0.7}},
    {"name": "skeleton", "period": "duration-pulse", "easing": "ease-settle", "alpha": [1.0, 0.55],
     "svg_easing": "EaseInOut", "max_fps": 30, "reduced": {"opacity": 1.0}},
    {"name": "spinner", "period": "duration-spin", "easing": "ease-linear", "max_fps": 60,
     "reduced": {"static": True, "with_label": True}},
]
REDUCE = {
    "fade": {"duration": "duration-reduced", "in": 100, "out": 80, "easing": "ease-linear", "property": "opacity",
             "frames_about": 6, "driver": "request_animation_frame (the kit's only hand-written loop)"},
    "rules": [
        {"what": "entering: movement or size change", "becomes": "reduced fade at the end position and size"},
        {"what": "leaving: movement or size change", "becomes": "reduced fade out where it is, then removed"},
        {"what": "movement of something that stays (knob, underline, reorder gap, toast stack, scrolling)", "becomes": "instant"},
        {"what": "colour changes and cross-fades", "becomes": "instant"},
        {"what": "a tint that carries meaning (a jumped-to message)", "becomes": "hold", "hold_ms": 1000},
        {"what": "a tint that only decorates (sent or arrived message)", "becomes": "none"},
        {"what": "spring-lift and the burst", "becomes": "none"},
        {"what": "loops", "becomes": "static", "typing_dots_opacity": 0.7, "skeleton_opacity": 1.0,
         "spinner": "still icon with its text label"},
    ],
    "springs": "snap to target",
}
RULES = {"max_move_px": 16, "exit_ratio": "about 2/3 of the entrance",
         "badge_debounce_ms": 500, "arrival_tint_quiet_ms": 1000, "tests_zero_tokens": True}
BUDGET = [
    {"class": "gpu", "cpu_ms": 0, "max_fps": {"pulse": 30, "spin": 60}, "at_once": None},
    {"class": "leaf", "cpu_ms": 1, "at_once": 8},
    {"class": "row", "cpu_ms": 2, "at_once": 4},
    {"class": "region", "cpu_ms": 3, "at_once": 1},
    {"class": "frame", "cpu_ms": 8},
]


def damping_ratio(k, c, m):
    return c / (2 * math.sqrt(k * m))


def build():
    return {
        "note": "Times in ms, distances in px. All motion values are theme tokens so tests can zero them. "
                "Durations: in and exit. Easings: cubic-bezier control points for with_animation, and the "
                "nearest GPUI SVG Easing for timed transformations. Springs: GPUI SpringConfig.",
        "durations": [{"name": n, "in": i, "exit": o, "distance": d, "usage": u} for n, i, o, d, u in DURATIONS]
        + [{"name": n, "in": i, "exit": o if o is not None else i, "usage": u} for n, i, o, u in SPECIAL],
        "delays": [dict({"name": n, "value": v, "usage": u}, **x) for n, v, u, x in DELAYS],
        "easings": [{"name": n, "cubic_bezier": list(p) if p else None,
                     "css": f"cubic-bezier({', '.join(f'{v:g}' for v in p)})" if p else "linear",
                     "svg_easing": svg, "usage": u} for n, p, svg, u in EASINGS],
        "springs": [{"name": n, "stiffness": k, "damping": c, "mass": m,
                     "damping_ratio": round(damping_ratio(k, c, m), 3), "overshoot": o, "usage": u}
                    for n, k, c, m, o, u in SPRINGS],
        "icon": [{"name": n, "value": v, "unit": un, "usage": u} for n, v, un, u in ICON],
        "emoji": [{"name": n, "value": v, "unit": un, "usage": u} for n, v, un, u in EMOJI],
        "spring_epsilon": EPSILON,
        "movement": [{"what": w, "how": h, **far} for w, far, h in MOVEMENT],
        "loops": LOOPS,
        "reduce_motion": REDUCE,
        "rules": RULES,
        "budget": BUDGET,
    }
