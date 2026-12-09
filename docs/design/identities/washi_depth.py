"""Washi depth (docs/04-identity-washi.md §5): shadow layers, the rim and high contrast.

DROP: per shadow token, its drop layers in paint order (bottom first: the soft key shadow,
then the tight contact shadow): (y, blur, spread, light opacity, dark opacity). x is always
0 (one light, straight above); blur is GPUI's sigma. RIM: the inset top line on raised
surfaces. HC_OUTLINE: the high-contrast outline. The focus ring comes from the line
widths (line-focus over line-halo). Moved unchanged from depth.py v2.0 (D4), layers reversed
into paint order.
"""

DROP = {
    "shadow-0": [],
    "shadow-1": [(6, 7, -6, 0.11, 0.55), (1, 1, 0, 0.09, 0.45)],
    "shadow-2": [(10, 9, -8, 0.14, 0.70), (2, 2, 0, 0.08, 0.40)],
    "shadow-3": [(16, 12, -10, 0.16, 0.80), (4, 4, 0, 0.06, 0.30)],
    "shadow-4": [(24, 12, -8, 0.20, 0.85), (6, 6, 0, 0.08, 0.40)],
    "shadow-button": [(1, 1, 0, 0.11, 0.55)],
    "shadow-pressed": [],
    "shadow-sticker": [],
}
RIM = {"from_level": 2, "themes": ["dark"], "offset_y": 1, "blur": 0, "spread": 0, "color": "rim-light"}
HC_OUTLINE = {"from_level": 3, "spread": 1, "color": "border-strong"}
