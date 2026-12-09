"""Sumi (墨, ink): identity meta. Generator input for docs/04-identity-sumi.md.

The meta names the identity and its files; the values live in sumi_colour.py,
sumi_type.py, sumi_shape.py, sumi_depth.py and sumi_motion.py (see README.md), filled
by D13 from the D0 page (sumi.html, sumi.json, src/sumi.css).
"""

ID = "sumi"
NAME = "Sumi"
KANJI = "墨"
MEANING = "ink"
DEFAULT = False
TASK = "D13"
DOC = "docs/04-identity-sumi.md"
D0_PAGE = "docs/design/identity/sumi.html"
D0_DATA = "docs/design/identity/sumi.json"

# Icons (docs/04 §8; this identity's part, §8). The weight stays "proposed" until the owner has
# seen docs/design/identity/icon-weights.html. second_tone: duotone only; None is upstream 0.2
# (another value needs owner approval and a rewrite of the opacity attribute at copy time).
ICON = {"weight": "light", "status": "approved", "mark_weight": "light", "second_tone": None}
