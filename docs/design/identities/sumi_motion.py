"""Sumi motion (docs/04-identity-sumi.md §7): a slot for D13.

Every variable is None until D13 fills it from docs/design/identity/sumi.html and
sumi.json. identities/washi_motion.py shows each variable's shape. Fill all of them
in one change: a module with some set and some None fails every check (partial).
"""

DURATIONS = None  # duration token: (in, exit); see washi_motion.DURATIONS
SPECIAL = None  # special duration: ms; see washi_motion.SPECIAL
EASINGS = None  # easing: (control points, SVG Easing, character); see washi_motion.EASINGS
SPRINGS = None  # spring: (stiffness, damping, mass, overshoot, settle time); see washi_motion.SPRINGS
BURST = None  # the reaction burst and the emoji you add; see washi_motion.BURST
ICON_MOTION = None  # icon motion token: (value, unit); see washi_motion.ICON_MOTION
