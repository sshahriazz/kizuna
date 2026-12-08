"""Matsuri colour (docs/04-identity-matsuri.md §2): a slot for D12.

Every variable is None until D12 fills it from docs/design/identity/matsuri.html and
matsuri.json. identities/washi_colour.py shows each variable's shape. Fill all of them
in one change: a module with some set and some None fails every check (partial).
"""

LADDERS = None  # lightness and chroma factor per step, per base theme; see washi_colour.LADDERS
SCALES = None  # name: (hue, chroma, per-step [L, C] overrides); see washi_colour.SCALES
SCALE_NOTES = None  # name: its character, one line; see washi_colour.SCALE_NOTES
PEOPLE_HUES = None  # six hues, none within 50° of SELF_HUE; see washi_colour.PEOPLE_HUES
SELF_HUE = None  # the accent hue, yours alone; see washi_colour.SELF_HUE
PEOPLE_NAMES = None  # a colour name per slot, then yours; see washi_colour.PEOPLE_NAMES
PEOPLE = None  # theme: ((avatar L, C), (name L, C)); see washi_colour.PEOPLE
VALUES = None  # every shared token: (light recipe, dark recipe); see washi_colour.VALUES
HC = None  # theme: what the high-contrast themes change; see washi_colour.HC
