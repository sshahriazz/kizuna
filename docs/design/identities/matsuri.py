"""Matsuri (祭り, festival): identity meta. Generator input for docs/04-identity-matsuri.md.

The meta names the identity and its files; the values live in matsuri_colour.py,
matsuri_type.py, matsuri_shape.py, matsuri_depth.py and matsuri_motion.py (see README.md).
They are slots for D12: every value is None until D12 fills them from the D0 page.
"""

ID = "matsuri"
NAME = "Matsuri"
KANJI = "祭り"
MEANING = "festival"
DEFAULT = True
TASK = "D12"
DOC = "docs/04-identity-matsuri.md"
D0_PAGE = "docs/design/identity/matsuri.html"
D0_DATA = "docs/design/identity/matsuri.json"

# Icons (docs/04 §8; this identity's part, §8). The weight stays "proposed" until the owner has
# seen docs/design/identity/icon-weights.html. second_tone: duotone only; None is upstream 0.2
# (another value needs owner approval and a rewrite of the opacity attribute at copy time).
ICON = {"weight": "duotone", "status": "proposed", "mark_weight": "regular", "second_tone": None}
