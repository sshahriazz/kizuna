"""Elevation and shadows: docs/04 §4.1 as GPUI BoxShadow layers per theme (shared rules,
each identity's values from identities/<id>_depth.py and its line widths).

GPUI's blur_radius is the Gaussian sigma, half a CSS blur. GPUI paints a box's shadows
in slice order, bottom first, so every list here is in paint order (CSS lists the top
layer first: the reference page reverses them). Each layer's colour is a colour token
at an opacity; `rgba` is that resolved per theme, so the kit builds each list once.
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
USAGE = {
    "shadow-0": "Level 0, page: no shadow.",
    "shadow-1": "Level 1, sheet: cards, files, link previews and attachments in messages.",
    "shadow-2": "Level 2, lifted: the composer, a hovered card, the pill, the floating message toolbar.",
    "shadow-3": "Level 3, overlay: menus, popovers, tooltips, toasts, panes over the main pane.",
    "shadow-4": "Level 4, modal: dialogs, sheets, the quick switcher, a dragged item.",
    "shadow-composer": "The composer, at rest and while focused: level 2 in the identity's own drawing "
                       "(the same layers as shadow-2 where it has none of its own).",
    "shadow-button": "Primary and secondary buttons at rest.",
    "shadow-pressed": "Pressed buttons: the shadow flattens.",
    "shadow-sticker": "Level 0 lift for reaction chips and rail tiles where the identity draws them as stickers: "
                      "one zero-blur layer, or none. Pressed: shadow-pressed.",
}
SHADOWS = list(USAGE)
RING_USAGE = "Keyboard focus: a focus-ring line over a bg-app halo, drawn inside the control (line-focus, line-halo)."
LIMITS = {"max_blur_radius": 12, "max_drop_layers": 2, "no_blurred_shadow_in_lists": True, "sticker_max_layers": 1, "paint_order": "bottom first",
          "built_once_per_theme": True}


def _hex_alpha(hex_, opacity):
    base = hex_[:7]
    a = (int(hex_[7:9], 16) / 255 if len(hex_) == 9 else 1.0) * opacity
    return base if a >= 1 else base + f"{round(a * 255):02x}"


def _layer(colours, y, blur, spread, colour, opacity, inset=False, role="drop"):
    return {"role": role, "offset_x": 0, "offset_y": y, "blur_radius": blur, "spread_radius": spread,
            "inset": inset, "color": colour, "opacity": opacity, "rgba": _hex_alpha(colours[colour], opacity)}


def _level(name):
    return next((lvl for lvl, _, tok, _, _ in LEVELS if tok == name), None)


def layers(dep, name, colours, base, high_contrast):
    """The BoxShadow list for one shadow token in one theme, bottom first."""
    level = _level(name)
    if high_contrast:  # no soft shadows; overlays and modals get an outline
        hc = dep["HC_OUTLINE"]
        if level is not None and level >= hc["from_level"]:
            return [_layer(colours, 0, 0, hc["spread"], hc["color"], 1.0, role="outline")]
        return []
    dark = base == "dark"
    out = [_layer(colours, y, blur, spread, "shadow-ink", dark_o if dark else light_o)
           for y, blur, spread, light_o, dark_o in dep["DROP"][name]]
    rim = dep["RIM"]
    if rim and base in rim["themes"] and level is not None and level >= rim["from_level"]:
        out.append(_layer(colours, rim["offset_y"], rim["blur"], rim["spread"], rim["color"], 1.0, inset=True,
                          role="rim"))
    return out


def ring_focus(lines, colours):
    """The focus ring: a bg-app halo, then the focus-ring line on top (paint order), both inset."""
    ring = lines["line-focus"]
    halo = ring + lines["line-halo"]
    return [
        {"role": "halo", "offset_x": 0, "offset_y": 0, "blur_radius": 0, "spread_radius": halo, "inset": True,
         "color": "bg-app", "opacity": 1.0, "rgba": colours["bg-app"]},
        {"role": "ring", "offset_x": 0, "offset_y": 0, "blur_radius": 0, "spread_radius": ring, "inset": True,
         "color": "focus-ring", "opacity": 1.0, "rgba": colours["focus-ring"]},
    ]


def shared(themes):
    edges = {t["id"]: ("border-strong" if t["high_contrast"] else "border-edge") for t in themes}
    return {
        "note": "GPUI BoxShadow fields (offset_x/offset_y, blur_radius = Gaussian sigma = half a CSS blur, "
                "spread_radius, inset); color is a colour token, opacity multiplies its alpha, rgba is the result. "
                "Every list is in paint order, bottom first (GPUI paints in slice order; CSS reverses). Every drop "
                "shadow falls downwards (x 0, y > 0). Blur never above 12; at most two drop layers plus the rim. "
                "The theme builds each list once.",
        "levels": [{"level": lvl, "name": n, "shadow": tok, "usage": use, "surfaces": s,
                    "edge": None if lvl == 0 else edges} for lvl, n, tok, use, s in LEVELS],
        "tokens": [{"name": n, "usage": USAGE[n]} for n in SHADOWS] + [{"name": "ring-focus", "usage": RING_USAGE}],
        "limits": LIMITS,
    }


def owned(dep, lines, themes, colours_by_theme):
    tokens = []
    for name in SHADOWS:
        tokens.append({"name": name, "layers": {t["id"]: layers(dep, name, colours_by_theme[t["id"]], t["base"],
                                                                 t["high_contrast"]) for t in themes}})
    tokens.append({"name": "ring-focus", "layers": {t["id"]: ring_focus(lines, colours_by_theme[t["id"]])
                                                    for t in themes}})
    return {"tokens": tokens,
            "rules": {"rim": dep["RIM"], "high_contrast_outline": dep["HC_OUTLINE"]}}


def limit_problems(dep, lines, ident):
    """Blur, layer count, paint order and the ring (docs/04 §4.1)."""
    out = []
    if set(dep["DROP"]) != set(SHADOWS):
        out.append(f"{ident}_depth: DROP keys differ from {SHADOWS}")
    for name, drops in dep["DROP"].items():
        if len(drops) > LIMITS["max_drop_layers"]:
            out.append(f"{ident}_depth: {name} has {len(drops)} drop layers (at most 2)")
        for y, blur, spread, lo, do in drops:
            if blur > LIMITS["max_blur_radius"] or y <= 0:
                out.append(f"{ident}_depth: {name} layer (y {y}, blur {blur}) breaks blur ≤ 12 or y > 0")
        if name == "shadow-sticker" and (len(drops) > LIMITS["sticker_max_layers"] or any(d[1] for d in drops)):
            out.append(f"{ident}_depth: shadow-sticker is in lists: at most one layer, with blur 0 (docs/04 §4.1)")
        blurs = [d[1] for d in drops]
        if blurs != sorted(blurs, reverse=True):
            out.append(f"{ident}_depth: {name} is not in paint order (the key, larger blur, first)")
    if lines["line-focus"] < 2:
        out.append(f"{ident}_shape: line-focus is {lines['line-focus']} px; the ring is at least 2")
    return out
