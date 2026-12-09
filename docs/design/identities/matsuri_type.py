"""Matsuri type (docs/04-identity-matsuri.md §3): faces, the ramp's values, numerals.

FACES: the text, title and code faces (docs/04 §3 names the jobs). RAMP: per shared role
(type_ramp.py), the face, size / line height (px at 100 %, comfortable), weight, the
tracking wished (% of the size; GPUI draws 0), figures, and the named variants (weights or
line heights; docs/04 §3.2 names them, type_ramp.VARIANTS).
Filled from the D0 page (docs/design/identity/matsuri.html, Typography) in D12.
"""

FACES = [
    {"id": "text", "family": "Plus Jakarta Sans", "designer": "Tokotype (Gumpita Rahayu)",
     "styles": [{"weight": 400}, {"weight": 500}, {"weight": 700}, {"weight": 800},
                {"weight": 400, "italic": True}, {"weight": 700, "italic": True}],
     "files": ["PlusJakartaSans-Regular.ttf", "PlusJakartaSans-Medium.ttf", "PlusJakartaSans-Bold.ttf",
               "PlusJakartaSans-ExtraBold.ttf", "PlusJakartaSans-Italic.ttf", "PlusJakartaSans-BoldItalic.ttf"],
     "licence": "PlusJakartaSans-OFL.txt", "tabular_figures": True,
     "usage": "All UI and message text"},
    {"id": "title", "family": "Bricolage Grotesque", "designer": "Mathieu Triay",
     "styles": [{"weight": 800}], "files": ["BricolageGrotesque-ExtraBold.ttf"],
     "licence": "BricolageGrotesque-OFL.txt", "tabular_figures": False,
     "usage": "Names of places: workspace and channel titles, onboarding and empty-state headlines"},
    {"id": "code", "family": "Space Mono", "designer": "Colophon Foundry",
     "styles": [{"weight": 400}], "files": ["SpaceMono-Regular.ttf"], "licence": "SpaceMono-OFL.txt",
     "tabular_figures": None, "usage": "Code"},
]

# role: (face id, size, line height, weight, tracking wished in %, figures, extra)
RAMP = {
    "display": ("title", 34, 38, 800, -4, "proportional", {}),
    "title": ("title", 23, 28, 800, -2.5, "proportional", {"sizes": {"workspace": 21}}),
    "heading": ("text", 16, 22, 800, 0, "proportional", {}),
    "body": ("text", 14.5, 22, 400, 0, "proportional", {"weights": {"button": 700, "mention": 800}}),
    "body-strong": ("text", 14.5, 22, 800, 0, "proportional", {}),
    "label": ("text", 14.5, 20, 400, 0, "proportional", {"weights": {"selected": 700, "unread": 700, "name": 800}}),
    "small": ("text", 13, 20, 500, 0, "proportional",
              {"weights": {"typing": 400, "typing-name": 700, "file-name": 500, "thread": 500},
               "sizes": {"typing": 12}}),
    "caption": ("text", 12, 16, 400, 0, "tabular",
                {"weights": {"count": 700, "reaction": 700, "category": 800, "day-divider": 800},
                 "sizes": {"category": 12, "day-divider": 12}, "line_heights": {"day-divider": 22}}),
    "micro": ("text", 11, 14, 800, 0, "tabular", {"weights": {"gutter-time": 400}}),
    "code": ("code", 12.5, 20, 400, 0, "fixed", {}),
    "body-compact": ("text", 14, 20, 400, 0, "proportional", {"weights": {"mention": 800}}),
}

# No ExtraBold Italic is bundled: body-strong (800) in italic draws Bold Italic (700).
ITALIC = {"body": {"face": "text", "weight": 400, "italic": True},
          "body-strong": {"face": "text", "weight": 700, "italic": True},
          "other_weights": "nearest bundled italic (400 or 700)",
          "never_italic_or_bold": ["title", "code"]}
# tile: the rail tile's monogram (docs/04 §9.5); the page drew it in Bricolage 800.
INITIALS = {"face": "text", "weight": 700, "size_factor": 0.38, "tile": {"face": "title", "weight": 800, "size_factor": 1 / 3}}
TITLE_FALLBACK = {"face": "text", "weight": 800,
                  "when": "the title has a character the title face lacks (whole title, same size and line height)"}
# How each face gives tabular figures: a feature to turn on, or none needed (fixed width).
# Bricolage has tnum too, but the title face never sets numbers that change, so none is turned on.
NUMERALS = {"text": {"feature": ["tnum", 1]}, "title": {"feature": None}, "code": {"fixed_width": True}}
