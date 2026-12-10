"""Icons: docs/04 §8 as data, shared by every identity.

One library (@phosphor-icons/core 2.1.1, MIT), one mapping, one asset pipeline;
an identity chooses only the weight (its part, §8). This module holds what every
identity shares: the mapping from our names to Phosphor, the fit notes, the line
width each weight draws, the active (fill) set, the marks, the duotone glyph flags
and the measured pivots. `tokens.py --check` compares the mapping with docs/04 §8.4.
"""

LIBRARY = {"name": "@phosphor-icons/core", "version": "2.1.1", "licence": "MIT",
           "copyright": "Copyright (c) 2023 Phosphor Icons", "url": "https://github.com/phosphor-icons/core",
           "grid": 256}
# Line width of each weight, in units of the 256 grid (fixed by the weight; fill has no line).
LINE_UNITS = {"thin": 8, "light": 12, "regular": 16, "bold": 24, "duotone": 16}
WEIGHTS = ("thin", "light", "regular", "bold", "fill", "duotone")
OUTLINE_WEIGHTS = ("thin", "light", "regular", "bold", "duotone")
TONE = 0.2  # the duotone background layer's opacity upstream
ACTIVE_WEIGHT = "fill"
ACTIVE = ["pin", "bookmark"]  # user toggles drawn in the fill weight when on (pinned, saved)
# Marks: glyphs whose duotone 0.2 layer is a box or bar behind the glyph; wherever they appear they
# use the identity's mark weight (regular when the weight is duotone).
MARKS = ["check", "x", "plus", "minus", "dots"]
SIZES = [12, 14, 16, 18, 20, 24, 32]

# (our name, Phosphor 2.1.1, fit, Tabler 3.56.0 (replaced), v1 Lucide (replaced), group)
# fit: exact, close or approximate, with a note; "ours" is drawn by us on Phosphor's grid.
MAPPING = [
    ("hash", "hash", "exact", "hash", "hash", "shell"),
    ("lock", "lock-simple", "close: no keyhole", "lock", "lock", "shell"),
    ("dm", "chat-circle", "exact", "message-circle", "message-square", "shell"),
    ("threads", "chats-circle", "exact", "messages", "messages-square", "shell"),
    ("forum", "chat-centered-text", "close: a square bubble with two lines and a centred tail", "message-2", "new", "shell"),
    ("inbox", "tray", "exact", "inbox", "inbox", "shell"),
    ("bookmark", "bookmark-simple", "exact", "bookmark", "bookmark", "shell"),
    ("compass", "compass", "exact", "compass", "new", "shell"),
    ("users", "users", "exact", "users", "users", "shell"),
    ("user", "user", "exact", "user", "user", "shell"),
    ("at", "at", "exact", "at", "at-sign", "shell"),
    ("search", "magnifying-glass", "exact", "search", "search", "shell"),
    ("settings", "gear", "exact", "settings", "settings", "shell"),
    ("sidebar", "sidebar-simple", "exact", "layout-sidebar", "new", "shell"),
    ("server", "hard-drives", "close: two stacked drives (Phosphor has no server)", "server", "monitor", "shell"),
    ("chevron", "caret-down", "close: a caret; in duotone a closed triangle", "chevron-down", "chevron-down", "shell"),
    ("chevron-up", "caret-up", "close: a caret; in duotone a closed triangle", "chevron-up", "chevron-up", "shell"),
    ("chevron-left", "caret-left", "close: a caret; in duotone a closed triangle", "chevron-left", "chevron-left", "shell"),
    ("chevron-right", "caret-right", "close: a caret; in duotone a closed triangle", "chevron-right", "chevron-right", "shell"),
    ("arrow-down", "arrow-down", "exact; in duotone a closed arrowhead", "arrow-down", "arrow-down", "shell"),
    ("arrow-up", "arrow-up", "exact; in duotone a closed arrowhead", "arrow-up", "arrow-up", "shell"),
    ("send", "paper-plane-tilt", "exact: points up and right", "send", "send-horizontal", "messages"),
    ("paperclip", "paperclip", "exact", "paperclip", "paperclip", "messages"),
    ("smile", "smiley", "exact", "mood-smile", "smile", "messages"),
    ("add-reaction", "smiley-plus", "ours, approved by the owner (2026-12-09): Phosphor has no smiley-plus; drawn on its grid (draw_icons.py)", "mood-plus", "smile-plus", "messages"),
    ("reply", "arrow-bend-up-left", "exact; in duotone a closed, tinted arrowhead", "arrow-back-up", "reply", "messages"),
    ("pencil", "pencil-simple", "exact", "pencil", "pencil", "messages"),
    ("trash", "trash", "exact", "trash", "trash-2", "messages"),
    ("dots", "dots-three", "exact", "dots", "ellipsis", "messages"),
    ("pin", "push-pin", "exact", "pin", "pin", "messages"),
    ("copy", "copy", "exact", "copy", "copy", "messages"),
    ("link", "link", "exact", "link", "new", "messages"),
    ("file", "file-text", "exact", "file-text", "file", "messages"),
    ("photo", "image", "exact", "photo", "image", "messages"),
    ("download", "download-simple", "exact", "download", "download", "messages"),
    ("external-link", "arrow-square-out", "exact", "external-link", "external-link", "messages"),
    ("phone", "phone", "exact", "phone", "phone", "messages"),
    ("clock", "clock", "exact", "clock", "clock", "messages"),
    ("hourglass", "hourglass", "exact", "hourglass", "new", "messages"),
    ("cloud-off", "cloud-slash", "exact", "cloud-off", "cloud-off", "messages"),
    ("wifi-off", "wifi-slash", "exact; in duotone the tinted part is a wedge", "wifi-off", "wifi-off", "messages"),
    ("refresh", "arrows-clockwise", "exact: two arcs", "refresh", "refresh-cw", "messages"),
    ("loader", "circle-notch", "close: a ring of about 311° with a 49° notch", "loader-2", "new", "messages"),
    ("tag", "tag", "exact", "tag", "new", "messages"),
    ("sort", "arrows-down-up", "exact", "arrows-sort", "new", "messages"),
    ("filter", "funnel", "exact", "filter", "new", "messages"),
    ("text", "text-t", "exact: a T", "new", "new", "messages"),
    ("list-bullets", "list-bullets", "exact", "new", "new", "messages"),
    ("list-numbers", "list-numbers", "exact", "new", "new", "messages"),
    ("quote", "quotes", "exact", "new", "new", "messages"),
    ("code-block", "code-block", "exact", "new", "new", "messages"),
    ("bold", "text-b", "exact", "new", "new", "messages"),
    ("italic", "text-italic", "exact", "new", "new", "messages"),
    ("strikethrough", "text-strikethrough", "exact", "new", "new", "messages"),
    ("code", "code", "exact: angle brackets", "new", "new", "messages"),
    ("cut", "scissors", "exact", "new", "new", "messages"),
    ("paste", "clipboard", "exact", "new", "new", "messages"),
    ("paste-text", "clipboard-text", "exact: a clipboard with lines", "new", "new", "messages"),
    ("select-all", "selection-all", "exact", "new", "new", "messages"),
    ("check", "check", "exact; in duotone a smaller check on a 0.2 box", "check", "check", "status"),
    ("circle-check", "check-circle", "exact", "circle-check", "circle-check", "status"),
    ("alert-circle", "warning-circle", "exact", "alert-circle", "circle-alert", "status"),
    ("alert-triangle", "warning", "exact", "alert-triangle", "triangle-alert", "status"),
    ("info-circle", "info", "exact", "info-circle", "info", "status"),
    ("help-circle", "question", "exact", "help-circle", "circle-question-mark", "status"),
    ("x", "x", "exact; in duotone on a 0.2 box", "x", "x", "status"),
    ("minus", "minus", "exact; in duotone on a 0.2 box", "minus", "minus", "status"),
    ("plus", "plus", "exact; in duotone on a 0.2 box", "plus", "plus", "status"),
    ("bell", "bell", "exact", "bell", "bell", "notifications"),
    ("bell-off", "bell-slash", "exact", "bell-off", "bell-off", "notifications"),
    ("moon", "moon", "exact", "moon", "moon", "notifications"),
    ("calendar", "calendar-blank", "exact", "calendar", "new", "notifications"),
    ("sun", "sun", "exact", "sun", "sun", "settings"),
    ("device-desktop", "desktop", "exact: a monitor on a stand", "device-desktop", "monitor", "settings"),
    ("device-mobile", "device-mobile", "exact", "device-mobile", "new", "settings"),
    ("world", "globe", "exact", "world", "new", "settings"),
    ("keyboard", "keyboard", "exact", "keyboard", "keyboard", "settings"),
    ("text-size", "text-aa", "close", "text-size", "new", "settings"),
    ("accessible", "person-simple-circle", "close: a figure in a circle", "accessible", "new", "settings"),
    ("eye", "eye", "exact", "eye", "eye", "settings"),
    ("eye-off", "eye-slash", "exact", "eye-off", "eye-off", "settings"),
    ("logout", "sign-out", "exact", "logout", "log-out", "settings"),
    ("shield", "shield", "exact", "shield", "new", "settings"),
    ("ban", "prohibit", "exact", "ban", "new", "settings"),
    ("user-x", "user-minus", "approximate: Phosphor has no user-x", "user-x", "new", "settings"),
    ("user-plus", "user-plus", "exact", "user-plus", "new", "settings"),
    ("mail", "envelope-simple", "exact", "mail", "new", "settings"),
    ("history", "clock-counter-clockwise", "exact", "history", "new", "settings"),
    ("plug", "plug", "exact", "plug", "new", "settings"),
    ("robot", "robot", "exact", "robot", "new", "settings"),
    ("power", "power", "exact", "power", "new", "settings"),
    ("activity", "pulse", "exact", "activity", "new", "settings"),
    ("star", "star", "exact; not bundled", "star", "star", "settings"),
    ("paw", "paw-print", "exact", "paw", "new", "emoji"),
    ("food", "fork-knife", "exact", "tools-kitchen-2", "new", "emoji"),
    ("car", "car", "close: a front view", "car", "new", "emoji"),
    ("ball", "soccer-ball", "exact", "ball-football", "new", "emoji"),
    ("bulb", "lightbulb", "exact", "bulb", "new", "emoji"),
    ("heart", "heart", "exact", "heart", "new", "emoji"),
    ("flag", "flag", "exact", "flag", "new", "emoji"),
]
UNBUNDLED = {"star"}
PHOSPHOR = {r[0]: r[1] for r in MAPPING}
OURS = {r[0] for r in MAPPING if r[2].startswith("ours")}

# Duotone foreground against the regular file (measured by icon_weights.measure() from the
# files; tokens.py --check tests these flags). "same": the same glyph (some re-encoded);
# "own": duotone draws a different glyph at the same weight.
DUOTONE_OWN = {"chevron", "chevron-up", "chevron-left", "chevron-right", "arrow-down", "arrow-up",
               "reply", "check", "wifi-off"}

# Pivots measured on the 256 grid, as fractions of the box (x, y). The carets sit 8/256
# off the box centre so that a turn about the box centre lands on the next caret.
PIVOTS = {
    "bell": {"pivot": [0.5, 0.094], "note": "the top of the bell, where it hangs"},
    "chevron": {"pivot": [0.5, 0.5], "note": "the box centre; the caret is 8/256 below it, so a −90° turn "
                                            "lands exactly on caret-right. Never pivot on the glyph"},
    "search": {"pivot": [0.5, 0.5], "note": "the box centre (an SVG timed transformation); the lens is "
                                           "about 1 px off it at 16 px, which moves the sway by about 0.25 px"},
}


def line_px(weight, size):
    """On-screen line width of a weight at a size, in logical px."""
    return LINE_UNITS[weight] * size / 256 if weight in LINE_UNITS else None


def line_text(weight, size):
    """line_px to two places, half up (18 px regular is 1.125: "1.13"), as docs/04 and the pages print it."""
    from decimal import ROUND_HALF_UP, Decimal
    return str(Decimal(repr(line_px(weight, size))).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP))


def mark_weight(weight):
    """Marks use regular when the weight is duotone, otherwise the weight itself."""
    return "regular" if weight == "duotone" else weight


def bundled():
    return [r[0] for r in MAPPING if r[0] not in UNBUNDLED]


def required_files(weights):
    """(weight, Phosphor name) for every bundled icon in the given weights, plus the active set in fill."""
    out = set()
    for w in weights:
        for name in bundled():
            out.add((w, PHOSPHOR[name]))
    for name in ACTIVE:
        out.add((ACTIVE_WEIGHT, PHOSPHOR[name]))
    return out


def shipped(identities):
    """The weight folders the app ships: every filled identity's weight and mark weight, and fill."""
    ws = {ic[k] for ic in identities.values() for k in ("weight", "mark_weight")} | {"regular", ACTIVE_WEIGHT}
    return [w for w in WEIGHTS if w in ws]


def build(identities):
    """The shared icons block of design-tokens.json. identities: {id: ICON dict} of complete identities."""
    return {
        "ships": {"weights": shipped(identities),
                  "rule": "regular always; every filled identity's weight and mark weight (the switch is one redraw, "
                          "so all are in the binary); fill holds only the active set"},
        "note": "One library for every identity; an identity picks the weight. Files keep upstream bytes. "
                "line_units are out of the 256 grid; on screen a line is units / 256 x size.",
        "library": LIBRARY,
        "weights": [{"weight": w, "line_units": LINE_UNITS.get(w)} for w in WEIGHTS],
        "tone": TONE,
        "active": {"weight": ACTIVE_WEIGHT, "icons": ACTIVE},
        "marks": MARKS,
        "pivots": PIVOTS,
        "mapping": [{"name": n, "phosphor": p, "fit": f, "replaces": {"tabler": t, "v1": v}, "group": g,
                     "bundled": n not in UNBUNDLED,
                     "duotone_glyph": "own" if n in DUOTONE_OWN else "same"}
                    for n, p, f, t, v, g in MAPPING],
    }
