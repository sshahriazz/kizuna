"""Data for the icon-weight comparison page (icon_weights.py) and fetch_icons.py.

Each identity column uses its D0 page: colours from <id>.json (contrast.resolve_theme),
its text face, and the sizes and weights of the roles that sit beside icons in its D0
CSS (src/<id>.css: --fs-meta, --fs-small, --fs-side, --fs-body, --fs-title).
"""

# The 20 glyphs D0 compared, plus four that change most between weights.
COMPARISON = ["at", "bell", "bell-off", "check", "chevron", "compass", "dm", "download", "file", "hash",
              "inbox", "lock", "paperclip", "plus", "reply", "search", "send", "smile", "threads", "users",
              "wifi-off", "arrow-down", "alert-circle", "add-reaction"]
# Context-row glyphs beyond the comparison set, needed in every outline weight.
CONTEXT = ["x", "dots", "lock", "forum", "pin", "bookmark"]
BANDS = [12, 14, 16, 18, 20, 24]
SUMMARY_SIZES = [12, 14, 16, 18, 20, 24, 32]
SUMMARY_ICONS = ["hash", "bell", "search", "send", "reply", "check", "chevron", "add-reaction"]

# fontsource packages (Google Fonts' Latin subsets, OFL 1.1), pinned.
FONTS = [
    {"family": "Plus Jakarta Sans", "package": "plus-jakarta-sans", "version": "5.3.1", "weights": [400, 600, 700]},
    {"family": "Figtree", "package": "figtree", "version": "5.3.1", "weights": [400, 600, 700]},
    {"family": "IBM Plex Sans", "package": "ibm-plex-sans", "version": "5.3.1", "weights": [400, 600, 700]},
    {"family": "IBM Plex Mono", "package": "ibm-plex-mono", "version": "5.3.2", "weights": [400, 500]},
]

# Tabler's approved stroke bands on the Washi D0 page and in docs/04 v2.0 (file stroke, 24 grid).
TABLER_BANDS = {12: 2.0, 14: 2.0, 16: 1.75, 18: 1.75, 20: 1.75, 24: 1.5, 32: 1.5}

# Per identity: the D0 text face, the role beside each band (size px, weight, face), the D0 icon set.
IDENTITIES = [
    {"id": "matsuri", "name": "Matsuri", "kanji": "祭り", "task": "D12", "face": "Plus Jakarta Sans",
     "d0_icons": None, "d0_note": "D0 already drew Phosphor duotone",
     "roles": {12: ("meta", 12, 700, None), 14: ("small", 13, 400, None), 16: ("side", 14.5, 400, None),
               18: ("body", 14.5, 400, None), 20: ("title", 23, 700, None), 24: ("title", 23, 700, None)}},
    {"id": "washi", "name": "Washi", "kanji": "和紙", "task": "D11", "face": "Figtree",
     "d0_icons": "tabler", "d0_note": "Tabler at the approved stroke bands",
     "roles": {12: ("meta", 12.5, 600, None), 14: ("small", 13.5, 400, None), 16: ("side", 14.5, 400, None),
               18: ("body", 15, 400, None), 20: ("title", 20, 600, None), 24: ("title", 20, 600, None)}},
    {"id": "sumi", "name": "Sumi", "kanji": "墨", "task": "D13", "face": "IBM Plex Sans",
     "d0_icons": "bootstrap", "d0_note": "Bootstrap Icons, filled, 16 grid",
     "roles": {12: ("meta", 11.5, 500, "IBM Plex Mono"), 14: ("small", 12.5, 400, None),
               16: ("side", 13, 400, None), 18: ("body", 14, 400, None), 20: ("title", 15, 600, None),
               24: ("title", 15, 600, None)}},
]
SAMPLE = {"meta": "10:42 · 12 replies", "small": "Shared a file · 2.1 MB", "side": "design-review",
          "body": "Reading it now, thanks", "title": "launch-plan"}
