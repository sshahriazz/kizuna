"""Typography: docs/04 §3 as data (families, the ramp, numerals, scaling).

Sizes and line heights are px at 100 % text size, comfortable density. Compact
density changes only message text, to `body-compact` (§3, §6).
"""

FAMILIES = [
    {"id": "text", "family": "Figtree", "designer": "Erik Kennedy",
     "styles": [{"weight": 400}, {"weight": 500}, {"weight": 600}, {"weight": 700},
                {"weight": 400, "italic": True}, {"weight": 700, "italic": True}],
     "files": ["Figtree-Regular.ttf", "Figtree-Medium.ttf", "Figtree-SemiBold.ttf", "Figtree-Bold.ttf",
               "Figtree-Italic.ttf", "Figtree-BoldItalic.ttf"],
     "licence": "Figtree-OFL.txt", "tabular_figures": True,
     "usage": "All UI and message text"},
    {"id": "title", "family": "Fraunces 14pt", "designer": "Undercase Type (Phaedra Charles, Flavia Zimbardi)",
     "styles": [{"weight": 600}], "files": ["Fraunces14pt-SemiBold.ttf"],
     "licence": "Fraunces-OFL.txt", "tabular_figures": False,
     "instance": {"opsz": 14, "SOFT": 0, "WONK": 0, "wght": 600},
     "fallback_family": {"family": "Figtree", "weight": 700,
                         "when": "the title has a character Fraunces 14pt lacks (whole title, same size and line height)"},
     "usage": "Names of places: workspace and channel titles, onboarding and empty-state headlines"},
    {"id": "code", "family": "DM Mono", "designer": "Colophon Foundry",
     "styles": [{"weight": 400}], "files": ["DMMono-Regular.ttf"], "licence": "DMMono-OFL.txt",
     "tabular_figures": None, "usage": "Code"},
]

# (role, family id, size, line height, weight, figures, use, extra)
RAMP = [
    ("display", "title", 32, 38, 600, "proportional", "Onboarding and empty-state headlines", {}),
    ("title", "title", 20, 26, 600, "proportional",
     "Channel name in the header, workspace name in the sidebar header, dialog and settings-page titles", {}),
    ("heading", "text", 16, 22, 700, "proportional", "Section headers in settings, panels and dialogs", {}),
    ("body", "text", 15, 22, 400, "proportional", "Message text, most UI text, inputs and the composer",
     {"weights": {"button": 600}}),
    ("body-strong", "text", 15, 22, 700, "proportional", "Author names, bold in messages", {}),
    ("label", "text", 14.5, 20, 400, "proportional", "Sidebar rows, member rows, menu items",
     {"weights": {"selected": 600, "unread": 700}}),
    ("small", "text", 13.5, 20, 500, "proportional",
     "Secondary text: channel topic, file details, thread summary, the account strip, hints under inputs", {}),
    ("caption", "text", 12.5, 16, 600, "tabular", "Timestamps, counts, category labels, the day divider",
     {"line_heights": {"day-divider": 20}}),
    ("micro", "text", 11, 14, 700, "tabular", "Unread and mention badges, key-hint caps",
     {"weights": {"gutter-time": 400}}),
    ("code", "code", 13, 21, 400, "fixed", "Code blocks. Inline code is 13 px inside the line height of the role around it", {}),
    ("body-compact", "text", 14, 20, 400, "proportional", "Message text in compact density", {}),
]

FAMILY_NAME = {f["id"]: f["family"] for f in FAMILIES}


def build():
    tokens = []
    for name, fam, size, lh, weight, figures, use, extra in RAMP:
        t = {"name": name, "family": FAMILY_NAME[fam], "size": size, "line_height": lh, "weight": weight,
             "tracking": 0, "figures": figures, "usage": use}
        if figures == "tabular":
            t["features"] = [["tnum", 1]]
        t.update(extra)
        tokens.append(t)
    return {
        "note": "Sizes and line heights in px at 100 % text size (comfortable density). Tracking is 0: "
                "GPUI's TextStyle has no letter-spacing. Tabular roles turn on tnum through FontFeatures. "
                "Bundled fonts are static TrueType; other scripts come from the OS fallback (§3.4).",
        "families": FAMILIES,
        "tokens": tokens,
        "italic": {"body": {"family": "Figtree", "weight": 400, "italic": True},
                   "body-strong": {"family": "Figtree", "weight": 700, "italic": True},
                   "other_weights": "nearest bundled italic (400 or 700)",
                   "never_italic_or_bold": ["Fraunces 14pt", "DM Mono"]},
        "scaling": {"min": 0.9, "max": 1.3, "round_line_heights": True,
                    "applies_to": "every size and line height in the ramp"},
        "minimums": {"badge_key_cap_gutter": "micro", "readable": "caption", "paragraph": "small"},
        "badge_max": "99+",
        "avatar_initials": {"family": "Figtree", "weight": 700, "size_factor": 0.38},
        "density": {"compact_roles": {"body": "body-compact"},
                    "rule": "body-compact is the only type size compact density uses; every other role stays"},
    }
