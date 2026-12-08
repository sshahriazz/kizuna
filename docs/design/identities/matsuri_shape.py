"""Matsuri shape (docs/04-identity-matsuri.md §4 and §6): a slot for D12.

Every variable is None until D12 fills it from docs/design/identity/matsuri.html and
matsuri.json. identities/washi_shape.py shows each variable's shape. Fill all of them
in one change: a module with some set and some None fails every check (partial).
"""

RADII = None  # radius token: px; see washi_shape.RADII
LINES = None  # line token: px; see washi_shape.LINES
DENSITY = None  # density token: (comfortable, compact); see washi_shape.DENSITY
