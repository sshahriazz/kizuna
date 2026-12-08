"""Elevation and shadows: docs/04 §4.1 as GPUI BoxShadow layers per theme.

GPUI's blur_radius is the Gaussian sigma, half a CSS blur; the values here are
GPUI's. Each layer's colour is a colour token at an opacity; `rgba` is that
resolved per theme, so the kit can build each level's Vec<BoxShadow> once.
"""

LEVELS = [
    (0, "page", "shadow-0", "Panes, rows, messages, reactions, chips, inputs (sunken), code blocks (sunken)",
     ["bg-app", "bg-sidebar", "bg-rail", "bg-sunken"]),
    (1, "sheet", "shadow-1", "Cards, files, link previews and attachments in messages", ["bg-raised"]),
    (2, "lifted", "shadow-2", "The composer, a hovered card, the \"N new messages\" pill, the floating message toolbar, "
     "a selected attachment", ["bg-raised"]),
    (3, "overlay", "shadow-3", "Menus, popovers, tooltips, toasts, the selection toolbar, a sidebar or right panel "
     "over the main pane", ["bg-overlay"]),
    (4, "modal", "shadow-4", "Dialogs, sheets and the quick switcher (over scrim); an item being dragged", ["bg-overlay"]),
]

# Drop layers: (y, blur, spread, light opacity, dark opacity). x is always 0: one light, straight above.
DROP = {
    "shadow-0": [],
    "shadow-1": [(1, 1, 0, 0.09, 0.45), (6, 7, -6, 0.11, 0.55)],
    "shadow-2": [(2, 2, 0, 0.08, 0.40), (10, 9, -8, 0.14, 0.70)],
    "shadow-3": [(4, 4, 0, 0.06, 0.30), (16, 12, -10, 0.16, 0.80)],
    "shadow-4": [(6, 6, 0, 0.08, 0.40), (24, 12, -8, 0.20, 0.85)],
    "shadow-button": [(1, 1, 0, 0.11, 0.55)],
    "shadow-pressed": [],
}
USAGE = {
    "shadow-0": "Level 0, page: no shadow.",
    "shadow-1": "Level 1, sheet: cards, files, link previews and attachments in messages.",
    "shadow-2": "Level 2, lifted: the composer, a hovered card, the pill, the floating message toolbar.",
    "shadow-3": "Level 3, overlay: menus, popovers, tooltips, toasts, panes over the main pane.",
    "shadow-4": "Level 4, modal: dialogs, sheets, the quick switcher, a dragged item.",
    "shadow-button": "Primary and secondary buttons at rest.",
    "shadow-pressed": "Pressed buttons: the shadow flattens.",
}
RIM_FROM_LEVEL = 2          # dark themes: inset 1 px top line in rim-light from level 2
HC_OUTLINE_FROM_LEVEL = 3   # high contrast: 1 px outline outside the edge from level 3


def _hex_alpha(hex_, opacity):
    base = hex_[:7]
    a = (int(hex_[7:9], 16) / 255 if len(hex_) == 9 else 1.0) * opacity
    return base if a >= 1 else base + f"{round(a * 255):02x}"


def _layer(colours, y, blur, spread, colour, opacity, inset=False, role="drop"):
    return {"role": role, "offset_x": 0, "offset_y": y, "blur_radius": blur, "spread_radius": spread,
            "inset": inset, "color": colour, "opacity": opacity, "rgba": _hex_alpha(colours[colour], opacity)}


def _level(name):
    return next((lvl for lvl, _, tok, _, _ in LEVELS if tok == name), None)


def layers(name, colours, base, high_contrast):
    """The BoxShadow list for one shadow token in one theme."""
    level = _level(name)
    if high_contrast:  # no soft shadows; overlays and modals get an outline in border-strong
        if level is not None and level >= HC_OUTLINE_FROM_LEVEL:
            return [_layer(colours, 0, 0, 1, "border-strong", 1.0, role="outline")]
        return []
    dark = base == "dark"
    out = [_layer(colours, y, blur, spread, "shadow-ink", dark_o if dark else light_o)
           for y, blur, spread, light_o, dark_o in DROP[name]]
    if dark and level is not None and level >= RIM_FROM_LEVEL:
        out.append(_layer(colours, 1, 0, 0, "rim-light", 1.0, inset=True, role="rim"))
    return out


def ring_focus(colours):
    """ring-focus: a 2 px focus-ring over a 2 px bg-app halo, inside the control (inset shadows).
    Listed top layer first, as in CSS: the ring covers the outer 2 px of the halo's 4 px band."""
    return [
        {"role": "ring", "offset_x": 0, "offset_y": 0, "blur_radius": 0, "spread_radius": 2, "inset": True,
         "color": "focus-ring", "opacity": 1.0, "rgba": colours["focus-ring"]},
        {"role": "halo", "offset_x": 0, "offset_y": 0, "blur_radius": 0, "spread_radius": 4, "inset": True,
         "color": "bg-app", "opacity": 1.0, "rgba": colours["bg-app"]},
    ]


def build(themes, colours_by_theme):
    """themes: palette.json "themes"; colours_by_theme: theme id -> {token: hex}."""
    tokens = []
    for name in DROP:
        value = {t["id"]: layers(name, colours_by_theme[t["id"]], t["base"], t["high_contrast"])
                 for t in themes}
        tokens.append({"name": name, "usage": USAGE[name], "layers": value})
    tokens.append({"name": "ring-focus",
                   "usage": "Keyboard focus: a 2 px focus-ring over a 2 px bg-app halo, drawn inside the control.",
                   "layers": {t["id"]: ring_focus(colours_by_theme[t["id"]]) for t in themes}})
    edges = {t["id"]: ("border-strong" if t["high_contrast"] else "border-subtle") for t in themes}
    return {
        "note": "GPUI BoxShadow fields (offset_x/offset_y, blur_radius = Gaussian sigma = half a CSS blur, "
                "spread_radius, inset); color is a colour token, opacity multiplies its alpha, rgba is the result. "
                "Every drop shadow falls downwards (x 0, y > 0). Blur never above 12; at most two drop layers plus "
                "the rim. The theme builds each list once.",
        "levels": [{"level": lvl, "name": n, "shadow": tok, "usage": use, "surfaces": s,
                    "edge": None if lvl == 0 else edges} for lvl, n, tok, use, s in LEVELS],
        "tokens": tokens,
        "rules": {"rim_from_level": RIM_FROM_LEVEL, "rim_themes": "dark only (not high contrast)",
                  "high_contrast_outline_from_level": HC_OUTLINE_FROM_LEVEL, "max_blur_radius": 12,
                  "max_drop_layers": 2, "no_shadow_in_lists": True},
    }
