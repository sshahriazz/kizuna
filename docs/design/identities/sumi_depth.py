"""Sumi depth (docs/04-identity-sumi.md §5): a slot for D13.

Every variable is None until D13 fills it from docs/design/identity/sumi.html and
sumi.json. identities/washi_depth.py shows each variable's shape. Fill all of them
in one change: a module with some set and some None fails every check (partial).
"""

DROP = None  # shadow token: drop layers in paint order; see washi_depth.DROP
RIM = None  # the rim, or {} for none; see washi_depth.RIM
HC_OUTLINE = None  # the high-contrast outline; see washi_depth.HC_OUTLINE
