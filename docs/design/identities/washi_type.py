"""Washi type (docs/04-identity-washi.md §3): faces, the ramp's values, numerals.

FACES: the text, title and code faces (docs/04 §3 names the jobs). RAMP: per shared role
(type_ramp.py), the face, size / line height (px at 100 %, comfortable), weight, the
tracking wished (% of the size; GPUI draws 0), figures, and the named variants (weights or
line heights; docs/04 §3.2 names them, type_ramp.VARIANTS).
Moved unchanged from type_ramp.py v2.0 (D2).
"""

FACES = [
    {"id": "text", "family": "Figtree", "designer": "Erik Kennedy",
     # No Medium (500): nothing uses it since `small` is 400 (owner, 2026-12-09).
     "styles": [{"weight": 400}, {"weight": 600}, {"weight": 700},
                {"weight": 400, "italic": True}, {"weight": 700, "italic": True}],
     "files": ["Figtree-Regular.ttf", "Figtree-SemiBold.ttf", "Figtree-Bold.ttf",
               "Figtree-Italic.ttf", "Figtree-BoldItalic.ttf"],
     "licence": "Figtree-OFL.txt", "tabular_figures": True,
     "usage": "All UI and message text"},
    {"id": "title", "family": "Fraunces 14pt", "designer": "Undercase Type (Phaedra Charles, Flavia Zimbardi)",
     "styles": [{"weight": 600}], "files": ["Fraunces14pt-SemiBold.ttf"],
     "licence": "Fraunces-OFL.txt", "tabular_figures": False,
     "instance": {"opsz": 14, "SOFT": 0, "WONK": 0, "wght": 600},
     "usage": "Names of places: workspace and channel titles, onboarding and empty-state headlines"},
    {"id": "code", "family": "DM Mono", "designer": "Colophon Foundry",
     "styles": [{"weight": 400}], "files": ["DMMono-Regular.ttf"], "licence": "DMMono-OFL.txt",
     "tabular_figures": None, "usage": "Code"},
]

# role: (face id, size, line height, weight, tracking wished in %, figures, extra)
RAMP = {
    "display": ("title", 32, 38, 600, -1, "proportional", {}),
    "title": ("title", 20, 26, 600, -1, "proportional", {"sizes": {"workspace": 19}}),
    "heading": ("text", 16, 22, 700, 0, "proportional", {}),
    "body": ("text", 15, 22, 400, 0, "proportional", {"weights": {"button": 600, "mention": 600}}),
    "body-strong": ("text", 15, 22, 700, 0, "proportional", {}),
    "label": ("text", 14.5, 20, 400, 0, "proportional", {"weights": {"selected": 600, "unread": 700, "name": 600}}),
    "small": ("text", 13.5, 20, 400, 0, "proportional",  # 400, as the channel draws it (2026-12-09)
              {"weights": {"typing": 400, "typing-name": 600, "file-name": 700, "thread": 700},
               "sizes": {"typing": 12.5}}),
    "caption": ("text", 12.5, 16, 400, 0, "tabular",
                {"weights": {"count": 600, "reaction": 700, "category": 600, "day-divider": 600},
                 "sizes": {"category": 12.5, "day-divider": 12.5}, "line_heights": {"day-divider": 20}}),
    "micro": ("text", 11, 14, 700, 0, "tabular", {"weights": {"gutter-time": 400}}),
    "code": ("code", 13, 21, 400, 0, "fixed", {}),
    "body-compact": ("text", 14, 20, 400, 0, "proportional", {"weights": {"mention": 600}}),
}

ITALIC = {"body": {"face": "text", "weight": 400, "italic": True},
          "body-strong": {"face": "text", "weight": 700, "italic": True},
          "other_weights": "nearest bundled italic (400 or 700)",
          "never_italic_or_bold": ["title", "code"]}
# tile: the rail tile's monogram (docs/04 §9.5), Figtree 700 as on the page.
INITIALS = {"face": "text", "weight": 700, "size_factor": 0.38, "tile": {"face": "text", "weight": 700, "size_factor": 1 / 3}}
TITLE_FALLBACK = {"face": "text", "weight": 700,
                  "when": "the title has a character the title face lacks (whole title, same size and line height)"}
# How each face gives tabular figures: a feature to turn on, or none needed (fixed width).
NUMERALS = {"text": {"feature": ["tnum", 1]}, "title": {"feature": None}, "code": {"fixed_width": True}}
