"""Matsuri shape (docs/04-identity-matsuri.md §4 and §6): radii, line widths and density values.

RADII: px per radius token. CORNERS: the corners of avatars, tiles and pills, (fraction of the
size, at most px or None): min(fraction x size, at most); (0.5, None) is round.
LINES: px per line token (docs/04 §4 names them and their colours). DENSITY: every density
token (docs/04 §6), (comfortable, compact) in px; an object value has named parts.
Filled from the D0 page (docs/design/identity/matsuri.html, Shape and Density) in D12: chunky
2-px lines, big radii.
"""

RADII = {
    "radius-xs": 6,
    "radius-sm": 12,
    "radius-md": 16,
    "radius-lg": 20,
    "radius-xl": 22,
    "radius-full": 9999,
    # The page's own corners (2026-12-09): buttons 14, icon buttons 10 (its --r-sm), a round send button,
    # rows and file tiles 12, the composer 20, toasts and code blocks 14, the mention pill 8.
    "radius-button": 14,
    "radius-icon-button": 10,
    "radius-send": 9999,
    "radius-row": 12,
    "radius-file-tile": 12,
    "radius-composer": 20,
    "radius-toast": 14,
    "radius-code": 14,
    "radius-mention": 8,
}

# The page's rounded-square avatars (14 at 40, 8 at 24) and squircle tiles (16 at 48), the same
# shape at every size; its chips and reactions at 12 (round up to a 24-px pill, softer above).
CORNERS = {
    "corner-avatar": (0.35, None),
    "corner-tile": (0.33, None),
    "corner-pill": (0.5, 12),
    "corner-badge": (0.5, 8),  # the page's count badges: 8 px, a soft square at 18
    "corner-presence": (0.5, None),
    "corner-dot": (0.5, None),
}

LINES = {
    "line-divider": 1,
    "line-edge": 2,
    "line-strong": 2,
    "line-control": 2,
    "line-focus": 2,
    "line-halo": 2,
    "line-selected": 3,
    "line-mention": 4,
    "line-tone": 4,
    "line-quote": 4,
    "line-rail-pill": 5,
    "line-badge-ring": 3,
    "line-stack": 2,
    "line-swatch": 2,
    "line-caret": 2,
    "line-text": 1,
    "line-row-ring": 2,
    "line-code": 0,
    "line-sent": 0,
    "line-code-lead": 0,
    "line-rail-edge": 0,
    "line-avatar": 2,
}

DENSITY = {
    "size-control": (40, 32),
    "size-control-sm": (32, 28),
    "size-icon-button": (36, 28),
    "size-send": (36, 28),  # the page's round 36-px send; compact as size-control-sm
    "size-row-nav": (34, 30),
    "size-row-menu": (34, 28),
    "size-row-line": (44, 36),
    "size-chip": (32, 28),
    "size-reaction": (30, 24),
    "size-check": (20, 18),
    "size-icon-control": (18, 16),
    "size-icon-send": (18, 16),  # the page's 17 on whole pixels (centred in an even box)
    "size-emoji-reaction": (16, 14),
    "size-emoji-jumbo": (48, 40),
    "size-avatar-message": (38, 32),
    "size-avatar-row": (24, 20),
    "size-rail-tile": (48, 40),
    "size-presence-row": (12, 10),  # the page's 12-px mark on its 24-px DM avatars; half the avatar
    "size-typing-dot": (6, 6),  # the page's dots (its hop and person colours were declined; the size stays)
    "layout-rail": (76, 64),
    "layout-sidebar": (256, 240),
    "layout-header": (62, 52),
    "space-rail-gap": (12, 8),
    "space-sidebar-inset": (10, 8),
    "space-row-x": (10, 8),
    "space-row-icon": (10, 8),
    "space-row-gap": (2, 0),
    "space-section": (16, 12),
    "space-message-plate": (8, 4),
    "space-message-x": (12, 10),
    "space-message-y": (6, 4),
    "space-message-group": (10, 6),
    "space-avatar-gap": (14, 10),
    "space-day": (14, 10),
    "space-composer-edge": (14, 10),
    "space-composer-field": ({"top": 11, "x": 14, "bottom": 4}, {"top": 9, "x": 12, "bottom": 2}),
    "space-button-x": (16, 12),
    "space-typing-dot": (4, 4),
}

# Structure variants (docs/04 §9.0): what the page draws.
VARIANTS = {
    "message-time": "trail",
    "day-divider": "chip",
    "presence-shape": "round",
    "workspace-hint": "none",
}
