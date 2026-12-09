"""Sumi depth (docs/04-identity-sumi.md §5): flat. Lines, not shadows.

DROP: per shadow token, its drop layers in paint order (bottom first): (y, blur, spread,
light opacity, dark opacity). x is always 0; blur is GPUI's sigma (half a CSS blur).
RIM: none. HC_OUTLINE: the high-contrast outline. The focus ring comes from the line
widths (line-focus over line-halo).
From the D0 page (src/sumi.css): cards, buttons and the composer have no shadow; only things
that float cast one, D0's single overlay shadow "0 4px 12px" at 1.2 × the shadow opacity.
"""

DROP = {
    "shadow-0": [],
    "shadow-1": [],
    "shadow-2": [],
    "shadow-3": [(4, 6, 0, 0.12, 0.72)],
    "shadow-4": [(4, 6, 0, 0.12, 0.72)],
    "shadow-composer": [],  # no shadow, as on D0
    "shadow-button": [],
    "shadow-pressed": [],
    "shadow-sticker": [],  # flat: reaction chips and rail tiles keep their hairline
}
RIM = {}
HC_OUTLINE = {"from_level": 3, "spread": 1, "color": "border-strong"}
