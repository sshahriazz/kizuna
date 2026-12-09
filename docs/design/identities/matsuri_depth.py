"""Matsuri depth (docs/04-identity-matsuri.md §5): shadow layers, the rim and high contrast.

DROP: per shadow token, its drop layers in paint order (bottom first): (y, blur, spread,
light opacity, dark opacity). x is always 0 (one light, straight above); blur is GPUI's
sigma. Matsuri's depth is the D0 page's hard "sticker" shadow: one zero-blur layer straight
down, in shadow-ink at 2.2 × the page's shadow alpha (0.26 in light; dark clamps to 1).
Overlays add the page's soft layer under it (CSS blur 22 px is sigma 11). RIM: none.
HC_OUTLINE: the high-contrast outline. The focus ring comes from the line widths.
"""

DROP = {
    "shadow-0": [],
    "shadow-1": [(3, 0, 0, 0.26, 1.0)],
    "shadow-2": [(4, 0, 0, 0.26, 1.0)],
    "shadow-3": [(14, 11, -10, 0.24, 1.0), (5, 0, 0, 0.26, 1.0)],
    "shadow-4": [(18, 12, -10, 0.24, 1.0), (6, 0, 0, 0.26, 1.0)],
    "shadow-composer": [(4, 0, 0, 0.26, 1.0)],  # the page's --sh-composer: its level 2
    "shadow-button": [(3, 0, 0, 0.26, 1.0)],
    "shadow-pressed": [],
    "shadow-sticker": [(2, 0, 0, 0.26, 1.0)],
}
RIM = {}
HC_OUTLINE = {"from_level": 3, "spread": 2, "color": "border-strong"}
