"""Washi (和紙, hand-made paper): identity meta. Generator input for docs/04-identity-washi.md.

The meta names the identity and its files; the values live in washi_colour.py,
washi_type.py, washi_shape.py, washi_depth.py and washi_motion.py (see README.md).
"""

ID = "washi"
NAME = "Washi"
KANJI = "和紙"
MEANING = "hand-made paper"
DEFAULT = False
TASK = "D11"
DOC = "docs/04-identity-washi.md"
D0_PAGE = "docs/design/identity/washi.html"
D0_DATA = "docs/design/identity/washi.json"

# Icons (docs/04 §8; this identity's part, §8). The weight stays "proposed" until the owner has
# seen docs/design/identity/icon-weights.html. second_tone: duotone only; None is upstream 0.2
# (another value needs owner approval and a rewrite of the opacity attribute at copy time).
ICON = {"weight": "regular", "status": "proposed", "mark_weight": "regular", "second_tone": None}
