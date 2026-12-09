"""Matsuri (祭り, festival): identity meta. Generator input for docs/04-identity-matsuri.md.

The meta names the identity and its files; the values live in matsuri_colour.py,
matsuri_type.py, matsuri_shape.py, matsuri_depth.py and matsuri_motion.py (see README.md),
filled from the D0 page in D12. Matsuri is the default identity.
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

# Icons (docs/04 §8; this identity's part, §8). The owner approved duotone with regular marks on
# 2026-12-09, after seeing docs/design/identity/icon-weights.html. second_tone: None is upstream
# 0.2, the 20 % docs/04 §8.2 fixes; identity.problems() refuses any other value until the owner
# approves one (it would also need the opacity attribute rewritten at copy time).
ICON = {"weight": "duotone", "status": "approved", "mark_weight": "regular", "second_tone": None}
