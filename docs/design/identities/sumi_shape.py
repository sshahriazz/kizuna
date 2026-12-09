"""Sumi shape (docs/04-identity-sumi.md §4 and §6): radii, line widths and density values.

RADII: px per radius token. CORNERS: the corners of avatars, tiles and pills, (fraction of the
size, at most px or None): min(fraction x size, at most); (0.5, None) is round.
LINES: px per line token (docs/04 §4 names them and their colours). DENSITY: every density
token (docs/04 §6), (comfortable, compact) in px; an object value has named parts.
From the D0 page (docs/design/identity/sumi.html, Shape and Density; src/sumi.css). The D0
page is compact by default: its values are Sumi's compact column. Its Density table gives
the comfortable rows (30), avatar (32), rail tile (38 in a 60 rail), header (50) and composer
(16). The rest follow from compact: controls, rows, chips, small avatars and the larger gaps
+4; glyph boxes and the small gaps +2; the row icon gap, the message plate, the sidebar and
the composer field's sides unchanged; jumbo emoji 32 -> 40. Corners are D0's (S3, approved by
the owner on 2026-12-09): square avatars (3 px small, 4 from 28) and tiles (4), 3-px pills, 6-px menus and dialogs,
kept sharp rather than concentric (docs/04 §4 lets a sharp part do so).
"""

RADII = {
    "radius-xs": 2,
    "radius-sm": 4,
    "radius-md": 4,
    "radius-lg": 6,
    "radius-xl": 6,
    "radius-full": 9999,
    # D0's own corners (2026-12-09): rows 3, the composer and toasts 4; buttons, icon buttons, send, file
    # tiles and code blocks keep the ladder's 4, mention pills its 2.
    "radius-button": 4,
    "radius-icon-button": 4,
    "radius-send": 4,
    "radius-row": 3,
    "radius-file-tile": 4,
    "radius-composer": 4,
    "radius-toast": 4,
    "radius-code": 4,
    "radius-mention": 2,
}

# D0's square avatars: 3 px on its 18- and 22-px avatars, 4 px from 28 up; 0.15 of the size, at most 4,
# gives 3 at 20, 3.6 at 24 and 4 from 28 (2.4 at 16). Tiles (4 px) and 3-px pills: round only below 8
# and 6 px, sizes nothing reaches, so the limit is the corner everywhere.
CORNERS = {
    "corner-avatar": (0.15, 4),
    "corner-tile": (0.5, 4),
    "corner-pill": (0.5, 3),
    "corner-badge": (0.5, 3),
    "corner-presence": (0.5, 2),  # D0's square marks, 2-px corners
    "corner-dot": (0.5, 1),  # D0's 1-px corners on its typing squares
}

LINES = {
    "line-edge": 1,
    "line-divider": 1,
    "line-strong": 1,
    "line-control": 1,
    "line-focus": 2,
    "line-halo": 1,
    "line-selected": 2,
    "line-mention": 2,
    "line-tone": 2,
    "line-quote": 2,
    "line-rail-pill": 2,
    "line-badge-ring": 3,
    "line-stack": 2,
    "line-swatch": 2,
    "line-caret": 2,
    "line-text": 1,
    "line-row-ring": 0,
    "line-code": 1,
    "line-sent": 3,  # D0's 3-px orange commit mark, settling to border-subtle in 400 ms and staying
    "line-code-lead": 2,  # D0's 2-px border-strong edge on a code block's left
    "line-rail-edge": 1,
    "line-avatar": 0,
}

DENSITY = {
    "size-control": (34, 30),
    "size-control-sm": (30, 26),
    "size-icon-button": (32, 28),
    "size-send": (32, 28),  # D0's compact 28; comfortable +4, as the controls
    "size-row-nav": (30, 26),
    "size-row-menu": (30, 26),
    "size-row-line": (36, 32),
    "size-chip": (28, 24),
    "size-reaction": (26, 24),
    "size-check": (16, 14),
    "size-icon-control": (18, 16),
    "size-icon-send": (16, 14),  # D0's compact 14; comfortable +2, as the glyph boxes
    "size-emoji-reaction": (16, 14),
    "size-emoji-jumbo": (40, 32),
    "size-avatar-message": (32, 28),
    "size-avatar-row": (24, 20),
    "size-rail-tile": (38, 34),
    "size-presence-row": (11, 9),  # D0: 9 on its 18-px (compact) avatars; comfortable +2
    "size-typing-dot": (4, 4),
    "layout-rail": (60, 56),
    "layout-sidebar": (236, 236),
    "layout-header": (50, 44),
    "space-rail-gap": (8, 6),
    "space-sidebar-inset": (8, 6),
    "space-row-x": (10, 8),
    "space-row-icon": (8, 8),
    "space-row-gap": (2, 0),
    "space-section": (16, 12),
    "space-message-plate": (4, 4),
    "space-message-x": (16, 12),
    "space-message-y": (4, 2),
    "space-message-group": (12, 8),
    "space-avatar-gap": (12, 10),
    "space-day": (12, 10),
    "space-composer-edge": (16, 12),
    "space-composer-field": ({"top": 11, "x": 12, "bottom": 4}, {"top": 9, "x": 12, "bottom": 2}),
    "space-button-x": (12, 10),
    "space-typing-dot": (3, 3),
}

# Structure variants (docs/04 §9.0): what the page draws.
VARIANTS = {
    "message-time": "lead",
    "day-divider": "plain",
    "presence-shape": "square",
    "workspace-hint": "shortcut",
}
