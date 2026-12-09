"""Sumi type (docs/04-identity-sumi.md §3): faces, the ramp's values, numerals.

FACES: the text, title and code faces (docs/04 §3 names the jobs). RAMP: per shared role
(type_ramp.py), the face, size / line height (px at 100 %, comfortable), weight, the
tracking wished (% of the size; GPUI draws 0), figures, and the named variants (weights or
line heights; docs/04 §3.2 names them, type_ramp.VARIANTS).
From the D0 page (docs/design/identity/sumi.html, Typography; src/sumi.css). The page has no
display face: titles are the text face at 600; captions are the code face, D0's Meta. It
loaded no Plex Sans 700, so every bold the owner saw was SemiBold 600, and 600 is Sumi's
bold here too.
"""

_DESIGNER = "Mike Abbink, Paul van der Laan and Pieter van Rosmalen (Bold Monday), for IBM"
# reserved_name: the name the faces' licence reserves ("Plex"), so they ship unmodified (docs/04 §3.6).

FACES = [
    {"id": "text", "family": "IBM Plex Sans", "designer": _DESIGNER,
     "styles": [{"weight": 400}, {"weight": 600}, {"weight": 400, "italic": True}, {"weight": 600, "italic": True}],
     "files": ["IBMPlexSans-Regular.ttf", "IBMPlexSans-SemiBold.ttf", "IBMPlexSans-Italic.ttf",
               "IBMPlexSans-SemiBoldItalic.ttf"],
     "licence": "IBMPlex-OFL.txt", "reserved_name": "Plex", "tabular_figures": True,
     "usage": "All UI and message text"},
    {"id": "title", "family": "IBM Plex Sans", "designer": _DESIGNER,
     "styles": [{"weight": 600}], "files": ["IBMPlexSans-SemiBold.ttf"],
     "licence": "IBMPlex-OFL.txt", "reserved_name": "Plex", "tabular_figures": True,
     "usage": "Names of places: the text face at 600 (the D0 page has no display face)"},
    {"id": "code", "family": "IBM Plex Mono", "designer": _DESIGNER,
     "reserved_name": "Plex",
     "styles": [{"weight": 400}, {"weight": 500}, {"weight": 600}],
     "files": ["IBMPlexMono-Regular.ttf", "IBMPlexMono-Medium.ttf", "IBMPlexMono-SemiBold.ttf"],
     "licence": "IBMPlex-OFL.txt",
     "tabular_figures": None,
     "usage": "Code, and caption: times, counts, category labels, the day divider"},
]

# role: (face id, size, line height, weight, tracking wished in %, figures, extra)
# Plex Sans has only tabular figures (every digit 600 units, no pnum), so every text role says so.
RAMP = {
    "display": ("title", 28, 34, 600, -2, "tabular", {}),
    "title": ("title", 15, 20, 600, 0, "tabular", {"sizes": {"workspace": 14}}),
    "heading": ("text", 14, 20, 600, 0, "tabular", {}),
    "body": ("text", 14, 20, 400, 0, "tabular", {"weights": {"button": 600, "mention": 600}}),
    "body-strong": ("text", 14, 20, 600, 0, "tabular", {}),
    "label": ("text", 13, 18, 400, 0, "tabular", {"weights": {"selected": 600, "unread": 600, "name": 600}}),
    "small": ("text", 12.5, 18, 400, 0, "tabular",
              {"weights": {"typing": 400, "typing-name": 600, "file-name": 400, "thread": 400},
               "sizes": {"typing": 11.5}}),
    "caption": ("code", 11.5, 16, 400, 0, "fixed",
                {"weights": {"count": 400, "reaction": 400, "category": 500, "day-divider": 500},
                 "sizes": {"category": 10.5, "day-divider": 10.5}, "line_heights": {"day-divider": 16}}),
    "micro": ("text", 11, 14, 600, 0, "tabular", {"weights": {"gutter-time": 400}}),
    "code": ("code", 12.5, 19, 400, 0, "fixed", {}),
    "body-compact": ("text", 14, 20, 400, 0, "tabular", {"weights": {"mention": 600}}),
}

ITALIC = {"body": {"face": "text", "weight": 400, "italic": True},
          "body-strong": {"face": "text", "weight": 600, "italic": True},
          "other_weights": "nearest bundled italic (400 or 600)",
          "never_italic_or_bold": ["title", "code"]}
# tile: the rail tile's monogram (docs/04 §9.5); D0 drew Plex Mono 600, which Sumi doesn't bundle.
INITIALS = {"face": "text", "weight": 600, "size_factor": 0.38, "tile": {"face": "code", "weight": 600, "size_factor": 0.35}}  # D0: Plex Mono 600, 12 px on its 34-px tile
TITLE_FALLBACK = {"face": "text", "weight": 600,
                  "when": "never in practice: the title face is the text face, so a title is never mixed"}
# How each face gives tabular figures: a feature to turn on, none needed because the default
# figures are already tabular (default_tabular), or a fixed-width face. "proportional": False says
# the face has no proportional figures at all, so running text is tabular too (docs/04 §3.3).
NUMERALS = {"text": {"feature": None, "default_tabular": True, "proportional": False},
            "title": {"feature": None, "default_tabular": True, "proportional": False},
            "code": {"fixed_width": True}}
