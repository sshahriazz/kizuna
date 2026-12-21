"""Motion: docs/04 §7 as data (shared): the duration names and what they are for, the
delays, `duration-instant`, `icon-turn`, the epsilon, movement
offsets, loops, reduce motion and the frame budget, plus §8.6's and §8.8's shared values.
Each identity gives its durations, special durations, curves, springs, the burst and the
icon motion values (identities/<id>_motion.py; its part §7).
Times are ms, distances px, angles degrees.
"""
import math

# (name, distance, use): each identity gives (in, exit)
DURATIONS = [
    ("duration-micro", "≤ 4 px", "Count cross-fades, a badge appearing, check marks, tooltips, the pending note"),
    ("duration-small", "≤ 8 px",
     "Menus, reaction chips, the typing line, a failed state, a pane's content fading in, the quick switcher"),
    ("duration-medium", "≤ 16 px",
     "Popovers, the emoji picker, dialogs, toasts, the \"N new messages\" pill"),
    ("duration-large", "edge to edge, or a size change over 200 px",
     "Scrims; the time spring-settle roughly takes (panes and sheets use the spring)"),
    ("duration-page", "none (fade only)", "Signing in to the shell, onboarding steps. Rare by design"),
    ("duration-reduced", "none (fade only)", "The reduced fade (reduce motion)"),
]
# Shared durations: the same in every identity.
FIXED = [
    ("duration-instant", 0, 0, "none",
     "Hover, press, selection, focus ring, typing, scrolling, channel and workspace switch, resize, theme, identity "
     "or density change, presence"),
]
# (name, use): each identity gives one value
SPECIAL = [
    ("duration-settle", "A tint fading back to the surface: a sent or arrived message, a jumped-to message, a dropped item"),
    ("duration-arrive", "A new message fading in, yours or another's (0: it appears in the same frame)"),
    ("delay-content", "A pane's content starts fading in this long after its surface starts to open (0: with it)"),
    ("duration-burst", "The reaction burst"),
    ("duration-loop", "One period of the typing wave"),
    ("duration-pulse", "One period of the skeleton pulse (there and back)"),
    ("duration-spin", "One turn of the spinner"),
]
DELAYS = [
    ("delay-tooltip", 500, "Pointer hover before a tooltip shows. Keyboard focus shows it at once, with no delay"),
    ("delay-tooltip-swap", 300, "For this long after a tooltip hides, the next one shows at once, with no delay"),
    ("delay-pending", 500, "A sending message waits this long before \"Sending…\" shows"),
    ("delay-toast", 5000, "How long a toast stays before it leaves by itself; errors stay until dismissed"),
    ("delay-toast-resume", 2000, "How long a paused toast stays after the pointer or focus leaves it"),
    ("delay-copied", 1500, "Copy: how long the check stays"),
    ("icon-quiet", 10000, "Inbox: at most one dip per this period"),
    ("delay-type-ahead", 1000, "Type-ahead: a pause longer than this starts a new search"),
    ("delay-search", 250, "Search as you type: a pause this long in a field that asks the server sends the search; each keystroke starts the wait again"),
    ("delay-list-settle", 67, "Message list: still this long (no wheel, bar or glide) before rows loaded mid-scroll get their height estimate"),
]
# Icon motion (§8.6): icon-turn (a chevron's collapsed angle is functional) and icon-send-alpha are shared;
# the rest are each identity's.
ICON_SHARED = [("icon-turn", -90, "deg", "Chevron: its collapsed angle"),
               ("icon-send-alpha", 0.85, "alpha", "Send: the plane's alpha at the far end of its nudge")]
ICON_USES = {
    "icon-nudge": "Send: travel along the plane's heading",
    "icon-dip": "Inbox: the drop",
    "icon-swing": "Bell: the first swing's amplitude",
    "duration-swing": "Bell: the whole swing",
    "icon-grow-from": "Check: its starting scale (as §7.3 row 43)",
    "icon-press-from": "Pin and bookmark: their starting scale",
    "icon-press-turn": "Pin: its starting angle",
    "icon-sway": "Search: the sway while searching, either way (±)",
    "duration-tint": "Reduce motion: an icon moment's tint to accent-text, in and out (0: at once)",
    "duration-tint-hold": "Reduce motion: how long the tint holds",
}
# How far things travel apart from fades (§7.2.4) where an identity's page draws its own distance: px.
MOVE_USES = {
    "move-toast": "Toast: the rise from the window's bottom edge",
    "move-pill": "The \"N new messages\" pill: the travel toward its resting place",
}
# The bell's swing, θ(t) = icon-swing · (1 − t)² · sin(5πt): its peaks as fractions of icon-swing (§8.6).
BELL_PEAKS = (0.82, -0.50, 0.26, -0.10)
# Icon moments and the burst (§8.6, §8.8.6): (what, the durations it runs for, one after the other).
MOMENTS = [("copy", ["duration-micro"]), ("chevron", ["duration-small"]),
           ("inbox", ["duration-micro", "duration-small"]), ("send", ["duration-small", "duration-medium"]),
           ("bell", ["duration-swing"]), ("the burst", ["duration-burst"])]


def bell_peaks():
    """The swing's turning points, measured: they must round to BELL_PEAKS."""
    f = [(1 - t / 2000) ** 2 * math.sin(5 * math.pi * t / 2000) for t in range(2001)]
    return [round(f[i], 2) for i in range(1, 2000) if (f[i] - f[i - 1]) * (f[i + 1] - f[i]) < 0][:4]


def frames(mo, names, hz=60):
    """Frames a moment runs at hz, from an identity's motion module."""
    ms = 0
    for n in names:
        ms += mo["ICON_MOTION"][n][0] if n in mo["ICON_MOTION"] else (
            mo["SPECIAL"][n] if n in mo["SPECIAL"] else mo["DURATIONS"][n][0])
    return round(ms * hz / 1000)


# Animated emoji (docs/04 §8.8.3): (name, value, unit, use). Shared: one emoji set for every identity.
EMOJI = [
    ("emoji-fps", 30, "fps", "The emoji clock: frames a second for every playing animated emoji (Noto's Lottie is 60 fps, drawn at 30)"),
    ("emoji-max-playing", 8, "count", "Animated emoji playing at once in a window: the clock's own cap, apart from §7.4's limits (the clock counts there once); the ninth shows its still"),
    ("emoji-hover-max", 5000, "ms", "A hover loop starts no new cycle once the pointer has rested this long; the emoji then rests until the pointer leaves and comes back"),
    ("emoji-ask-max", 1000, "ms", "A play asked for (a reaction added, a message arriving) waits at most this long for its art or its row to be drawn; a moment missed never plays later"),
]
EASING_USES = {
    "ease-enter": "Everything entering: fades in, rises, the burst",
    "ease-exit": "Everything leaving",
    "ease-move": "Something on screen changing state in place: chip colour, a failed tint, a count",
    "ease-settle": "Tints settling, the typing wave, the skeleton pulse",
    "ease-linear": "The spinner, the reduced fade, determinate progress",
}
SPRING_USES = {
    "spring-settle": "Panes and the sidebar opening, sheets, the toast stack closing a gap, the connection banner, scrolling to the latest message",
    "spring-snug": "Small controls and closing: the switch knob, the tab and category underline, the reorder gap, determinate progress, panes closing",
    "spring-lift": "Delight only: the reaction emoji you add",
}

EPSILON = {"size_px": 0.25, "offset_px": 0.25, "opacity": 0.005}

# What moves apart from fades (§7.2.4): (what, how far, how)
MOVEMENT = [
    ("menu-popover-picker", {"px": 4, "direction": "away from the anchor"}, "offset"),
    ("quick-switcher", {"px": 4, "direction": "up"}, "offset"),
    ("dialog", {"px": 8, "direction": "up"}, "offset"),
    ("toast", {"token": "move-toast", "direction": "up from the window's bottom edge"}, "offset"),
    ("new-messages-pill", {"token": "move-pill", "direction": "toward its resting place"}, "offset"),
    ("pane-over-main", {"travel": "full width (compact sheets: height)", "spring": "spring-settle"}, "offset"),
    ("pane-beside-main", {"travel": "its width", "spring": "spring-settle"}, "size"),
    ("connection-banner", {"travel": "its height", "max_px": 40}, "size"),
    ("toast-stack-gap", {"travel": "one toast's height", "spring": "spring-settle"}, "offset"),
    ("reaction-emoji", {"spring": "spring-lift", "values": "the identity's burst (emoji_from_scale, emoji_max_px)"},
     "drawn size"),
    ("reaction-burst", {"values": "the identity's burst (dots, radius_px, scale, alpha)"}, "svg scale"),
    ("switch-knob", {"travel": "the track's travel", "spring": "spring-snug"}, "offset"),
    ("tab-underline", {"travel": "distance between tabs", "spring": "spring-snug"}, "offset and width"),
    ("reorder-gap", {"travel": "one row's height", "spring": "spring-snug"}, "placeholder size"),
    ("check-mark", {"scale_from": "icon-grow-from", "scale_to": 1.0}, "svg scale"),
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
    "fade": {"duration": "duration-reduced", "easing": "ease-linear", "property": "opacity",
             "driver": "the kit's caller-owned samplers (request_animation_frame while the fade runs)"},
    "rules": [
        {"what": "entering: movement or size change", "becomes": "reduced fade at the end position and size"},
        {"what": "leaving: movement or size change", "becomes": "reduced fade out where it is, then removed"},
        {"what": "movement of something that stays (knob, underline, reorder gap, toast stack, scrolling)", "becomes": "instant"},
        {"what": "colour changes and cross-fades", "becomes": "instant"},
        {"what": "a tint that carries meaning (a jumped-to message)", "becomes": "hold", "hold_ms": 1000},
        {"what": "a tint that only decorates (sent or arrived message)", "becomes": "none"},
        {"what": "spring-lift and the burst", "becomes": "none"},
        {"what": "icon moments (§8.6)", "becomes": "tint", "colour": "accent-text", "in_out": "duration-tint",
         "hold": "duration-tint-hold"},
        {"what": "loops", "becomes": "static", "typing_dots_opacity": 0.7, "skeleton_opacity": 1.0,
         "spinner": "still icon with its text label"},
    ],
    "springs": "snap to target",
}
RULES = {"max_move_px": 16, "icon_max_move_px": 4, "exit_ratio": "about 2/3 of the entrance",
         "badge_debounce_ms": 500, "arrival_tint_quiet_ms": 1000, "tests_zero_tokens": True}
BUDGET = [
    {"class": "gpu", "cpu_ms": 0, "max_fps": {"pulse": 30, "spin": 60}, "at_once": None},
    {"class": "leaf", "cpu_ms": 1, "at_once": 8},
    {"class": "row", "cpu_ms": 2, "at_once": 4},
    {"class": "region", "cpu_ms": 3, "at_once": 1},
    {"class": "pane", "cpu_ms": 3, "at_once": 2},
    {"class": "frame", "cpu_ms": 8},
]


def damping_ratio(k, c, m):
    return c / (2 * math.sqrt(k * m))


def shared():
    return {
        "note": "Times in ms, distances in px. All motion values are theme tokens so tests can zero them. Each "
                "identity gives its durations (in and exit), special durations, easings, springs, the burst and "
                "the icon motion values; these are shared. Easings: cubic-bezier control points for with_animation, "
                "and the nearest GPUI SVG Easing for timed transformations. Springs: GPUI SpringConfig.",
        "durations": [{"name": n, "in": i, "exit": o, "distance": d, "usage": u} for n, i, o, d, u in FIXED]
        + [{"name": n, "distance": d, "usage": u} for n, d, u in DURATIONS]
        + [{"name": n, "usage": u} for n, u in SPECIAL if n.startswith("duration-")],
        "delays": [{"name": n, "value": v, "usage": u} for n, v, u in DELAYS]
        + [{"name": n, "usage": u} for n, u in SPECIAL if n.startswith("delay-")],
        "easings": [{"name": n, "usage": u} for n, u in EASING_USES.items()],
        "springs": [{"name": n, "usage": u} for n, u in SPRING_USES.items()],
        "icon": [{"name": n, "value": v, "unit": un, "usage": u} for n, v, un, u in ICON_SHARED]
        + [{"name": n, "usage": u} for n, u in ICON_USES.items()],
        "moves": [{"name": n, "usage": u} for n, u in MOVE_USES.items()],
        "emoji": [{"name": n, "value": v, "unit": un, "usage": u} for n, v, un, u in EMOJI],
        "spring_epsilon": EPSILON,
        "movement": [{"what": w, "how": h, **far} for w, far, h in MOVEMENT],
        "loops": LOOPS,
        "reduce_motion": REDUCE,
        "rules": RULES,
        "budget": BUDGET,
    }


def owned(mo):
    return {
        "durations": [{"name": n, "in": mo["DURATIONS"][n][0], "exit": mo["DURATIONS"][n][1]} for n, _, _ in DURATIONS]
        + [{"name": n, "in": mo["SPECIAL"][n], "exit": mo["SPECIAL"][n]} for n, _ in SPECIAL if n.startswith("duration-")],
        "delays": [{"name": n, "value": mo["SPECIAL"][n]} for n, _ in SPECIAL if n.startswith("delay-")],
        "moves": [{"name": n, "value": mo["MOVES"][n], "unit": "px"} for n in MOVE_USES],
        "easings": [{"name": n, "cubic_bezier": list(p) if p else None,
                     "css": f"cubic-bezier({', '.join(f'{v:g}' for v in p)})" if p else "linear",
                     "svg_easing": svg, "character": ch} for n, (p, svg, ch) in mo["EASINGS"].items()],
        "springs": [{"name": n, "stiffness": k, "damping": c, "mass": m,
                     "damping_ratio": round(damping_ratio(k, c, m), 3), "overshoot": o, "settle": t}
                    for n, (k, c, m, o, t) in mo["SPRINGS"].items()],
        "icon": [{"name": n, "value": v, "unit": u} for n, (v, u) in mo["ICON_MOTION"].items()],
        "burst": mo["BURST"],
    }


def key_problems(mo, ident):
    out = []
    for var, want in (("DURATIONS", [n for n, _, _ in DURATIONS]), ("SPECIAL", [n for n, _ in SPECIAL]),
                      ("EASINGS", list(EASING_USES)), ("SPRINGS", list(SPRING_USES)), ("ICON_MOTION", list(ICON_USES)),
                      ("MOVES", list(MOVE_USES))):
        got = set(mo[var])
        if got != set(want):
            out.append(f"{ident}_motion: {var} keys differ: missing {sorted(set(want) - got)}, extra {sorted(got - set(want))}")
    for n, (i, o) in mo["DURATIONS"].items():
        if o > i:
            out.append(f"{ident}_motion: {n} exits ({o} ms) slower than it enters ({i} ms)")
    for n in ("icon-nudge", "icon-dip"):  # §8.6: an icon's movement stays inside its button or row
        if n in mo["ICON_MOTION"] and abs(mo["ICON_MOTION"][n][0]) > RULES["icon_max_move_px"]:
            out.append(f"{ident}_motion: {n} moves more than {RULES['icon_max_move_px']} px (docs/04 §8.6 clipping)")
    for n in ("icon-grow-from", "icon-press-from"):  # §8.6: scale never goes above 1
        if n in mo["ICON_MOTION"] and not 0 < mo["ICON_MOTION"][n][0] < 1:
            out.append(f"{ident}_motion: {n} must be above 0 and below 1 (docs/04 §8.6: moments grow into place)")
    for n, px in mo["MOVES"].items():
        if not 0 < px <= RULES["max_move_px"]:
            out.append(f"{ident}_motion: {n} is {px} px; offsets are above 0 and at most {RULES['max_move_px']} (docs/04 §7.2.4)")
    b = mo["BURST"]
    if b and not 0 < b["emoji_from_scale"] < 1:
        out.append(f"{ident}_motion: BURST emoji_from_scale must be above 0 and below 1")
    return out


def offset_problems():
    if tuple(bell_peaks()) != BELL_PEAKS:
        return [f"motion: BELL_PEAKS {BELL_PEAKS} differ from the swing's measured peaks {bell_peaks()}"]
    return [f"motion: {m[0]} moves {m[1]['px']} px (offsets at most {RULES['max_move_px']})"
            for m in MOVEMENT if m[2] == "offset" and m[1].get("px", 0) > RULES["max_move_px"]]
