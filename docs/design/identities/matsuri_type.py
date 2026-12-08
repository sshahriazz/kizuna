"""Matsuri type (docs/04-identity-matsuri.md §3): a slot for D12.

Every variable is None until D12 fills it from docs/design/identity/matsuri.html and
matsuri.json. identities/washi_type.py shows each variable's shape. Fill all of them
in one change: a module with some set and some None fails every check (partial).
"""

FACES = None  # the text, title and code faces; see washi_type.FACES
RAMP = None  # role: (face, size, line height, weight, tracking wished %, figures, extra); see washi_type.RAMP
ITALIC = None  # how italic resolves; see washi_type.ITALIC
INITIALS = None  # avatar initials: face, weight, size factor; see washi_type.INITIALS
TITLE_FALLBACK = None  # the face and weight a title falls back to; see washi_type.TITLE_FALLBACK
NUMERALS = None  # face: how it gives tabular figures; see washi_type.NUMERALS
