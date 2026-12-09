"""Washi shape (docs/04-identity-washi.md §4 and §6): radii, line widths and density values.

RADII: px per radius token. CORNERS: the corners of avatars, tiles and pills, (fraction of the
size, at most px or None): min(fraction x size, at most); (0.5, None) is round.
LINES: px per line token (docs/04 §4 names them and their colours). DENSITY: every density
token (docs/04 §6), (comfortable, compact) in px; an object value has named parts.
Moved unchanged from geometry.py v2.0 (D2, D3).
"""

RADII = {
    "radius-xs": 6,
    "radius-sm": 10,
    "radius-md": 14,
    "radius-lg": 20,  # the page's menus and popovers (its composer is radius-composer, 18)
    "radius-xl": 20,
    "radius-full": 9999,
    # The page's own corners (2026-12-09): buttons and the send button 12, rows 11, file tiles 12, the
    # composer 18, toasts a pill; icon buttons, code blocks and mention pills keep the ladder's 10, 14 and 6.
    "radius-button": 12,
    "radius-icon-button": 10,
    "radius-send": 12,
    "radius-row": 11,
    "radius-file-tile": 12,
    "radius-composer": 18,
    "radius-toast": 9999,
    "radius-code": 14,
    "radius-mention": 6,
}

CORNERS = {
    "corner-avatar": (0.5, None),
    "corner-tile": (0.5, None),
    "corner-pill": (0.5, None),
    "corner-badge": (0.5, None),
    "corner-presence": (0.5, None),
    "corner-dot": (0.5, None),
}

LINES = {
    "line-divider": 1,
    "line-edge": 1,
    "line-strong": 1,
    "line-control": 1,
    "line-focus": 2,
    "line-halo": 2,
    "line-selected": 2,
    "line-mention": 3,
    "line-tone": 3,
    "line-quote": 3,
    "line-rail-pill": 4,
    "line-badge-ring": 3,
    "line-stack": 2,
    "line-swatch": 2,
    "line-caret": 2,
    "line-text": 1,
    "line-row-ring": 0,
    "line-code": 1,
    "line-sent": 0,
    "line-code-lead": 0,
    "line-rail-edge": 0,
    "line-avatar": 0,
}

DENSITY = {
    "size-control": (38, 30),
    "size-control-sm": (30, 26),
    "size-icon-button": (34, 28),
    "size-send": (32, 26),  # the page's 32; compact as size-control-sm
    "size-row-nav": (34, 26),
    "size-row-menu": (32, 26),
    "size-row-line": (40, 32),
    "size-chip": (32, 26),
    "size-reaction": (28, 24),
    "size-check": (18, 16),
    "size-icon-control": (18, 16),
    "size-icon-send": (18, 16),  # the page's 17 on whole pixels (centred in an even box)
    "size-emoji-reaction": (16, 14),
    "size-emoji-jumbo": (48, 40),
    "size-avatar-message": (38, 28),
    "size-avatar-row": (24, 20),
    "size-rail-tile": (44, 34),
    "size-presence-row": (11, 9),  # the page's 11-px mark on 24-px avatars; compact as Sumi's
    "size-typing-dot": (5, 5),
    "layout-rail": (72, 56),
    "layout-sidebar": (250, 236),
    "layout-header": (58, 44),
    "space-rail-gap": (10, 6),
    "space-sidebar-inset": (10, 6),
    "space-row-x": (10, 8),
    "space-row-icon": (10, 8),
    "space-row-gap": (1, 0),
    "space-section": (16, 12),
    "space-message-plate": (8, 4),
    "space-message-x": (14, 12),
    "space-message-y": (6, 4),
    "space-message-group": (8, 4),
    "space-avatar-gap": (14, 10),
    "space-day": (14, 10),
    "space-composer-edge": (16, 12),
    "space-composer-field": ({"top": 11, "x": 14, "bottom": 4}, {"top": 9, "x": 12, "bottom": 2}),
    "space-button-x": (16, 12),
    "space-typing-dot": (3, 3),
}

# Structure variants (docs/04 §9.0): what the page draws.
VARIANTS = {
    "message-time": "trail",
    "day-divider": "chip",
    "presence-shape": "round",
    "workspace-hint": "none",
}
