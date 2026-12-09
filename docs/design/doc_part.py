"""Identity parts (docs/04-identity-<id>.md): their value tables, and the check that each
part holds them.

A filled part carries, under its eight headings, the tables `tokens.py --markdown ID`
prints (§2 from palette.py; §3-§8 from here), pasted as they are. A slot part has the
eight headings, each with its slot line, its icon weights (§8) and no tables. run() -> ({check: values
compared}, [differences]).
"""
import os

import depth
import geometry
import icons
import identity
import motion
import palette
import type_ramp
import variants
from doc_util import Checker, num_text, sections

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
HEADINGS = ["1. Personality and principles", "2. Colour", "3. Type", "4. Shape", "5. Depth", "6. Density values",
            "7. Motion values", "8. Icons"]


def proposed_line(ident):
    """A slot part's §8 line: its icon weights, proposed (D11) or approved (generated from the meta)."""
    ic = identity.meta(ident)["ICON"]
    marks = (f"marks in {ic['mark_weight']} wherever they appear, the active set in {icons.ACTIVE_WEIGHT}.")
    if ic["status"] == "approved":
        return (f"Weight: **{ic['weight']}** (approved by the owner on 2026-12-09, after seeing [the icon weights "
                f"page](design/identity/icon-weights.html)), {marks}")
    return (f"Proposed weight (D11): **{ic['weight']}**, {marks} The owner picks on [the icon weights page]"
            f"(design/identity/icon-weights.html).")


def path(ident):
    return os.path.join(ROOT, identity.meta(ident)["DOC"])


def slot_line(ident):
    m = identity.meta(ident)
    return (f"_Slot: {m['TASK']} writes this from [{os.path.basename(m['D0_PAGE'])}](design/identity/"
            f"{os.path.basename(m['D0_PAGE'])}) and `identity/{os.path.basename(m['D0_DATA'])}`._")


def _row(cells):
    return "| " + " | ".join(cells) + " |"


def _table(head, rows):
    return "\n".join([_row(head), "|" + "---|" * len(head)] + [_row(r) for r in rows])


def _layers(drops, light):
    return " + ".join(f"(0, {y}) · {b} · {num_text(s)} · {round((lo if light else do) * 100):g} %"
                      for y, b, s, lo, do in drops) or "none"


# ------------------------------------------------------------------ the tables of §3-§8

def variant_sizes(extra):
    """A role's size and line-height variants: "workspace 21", "day-divider 12 / 22" or "day-divider / 22"."""
    sizes, lhs = extra.get("sizes", {}), extra.get("line_heights", {})
    out = [f"{k} {v:g}" + (f" / {lhs[k]:g}" if k in lhs else "") for k, v in sizes.items()]
    return "; ".join(out + [f"{k} / {v:g}" for k, v in lhs.items() if k not in sizes])


def type_tables(typ):
    faces = _table(["Face", "Family", "Designer", "Styles", "Files", "Licence"],
                   [[f["id"], f"**{f['family']}**", f["designer"],
                     ", ".join(("italic " if s.get("italic") else "") + str(s["weight"]) for s in f["styles"]),
                     ", ".join(f"`{x}`" for x in f["files"]), f"`{f['licence']}`"] for f in typ["FACES"]])
    rows = []
    for name, _ in type_ramp.ROLES:
        face, size, lh, weight, wish, figures, extra = typ["RAMP"][name]
        weights = "; ".join(f"{k} {v}" for k, v in extra.get("weights", {}).items())
        heights = variant_sizes(extra)
        rows.append([f"`{name}`", face, f"{size:g} / {lh:g}" + (f" ({heights})" if heights else ""),
                     str(weight) + (f" ({weights})" if weights else ""),
                     f"{num_text(wish)} %", "fixed width" if figures == "fixed" else figures])
    ramp = _table(["Role", "Face", "Size / line height", "Weight", "Tracking wished", "Figures"], rows)
    num = _table(["Face", "Tabular figures"],
                 [[k, f"`{v['feature'][0]}` feature" if v.get("feature") else
                   ("fixed width" if v.get("fixed_width") else
                    "default figures (every digit is the same width)" if v.get("default_tabular") else
                    "none (never for numbers that change)")]
                  for k, v in typ["NUMERALS"].items()])
    return [faces, ramp, num]


def shape_tables(shape):
    radii = _table(["Token", "px"], [[f"`{n}`", f"{shape['RADII'][n]:g}"] for n, _ in geometry.RADIUS])
    corners = _table(["Token", "Fraction of the size", "At most (px)"],
                     [[f"`{n}`", f"{shape['CORNERS'][n][0]:g}",
                       "none" if shape["CORNERS"][n][1] is None else f"{shape['CORNERS'][n][1]:g}"]
                      for n, _ in geometry.CORNERS])
    lines = _table(["Token", "px"], [[f"`{n}`", f"{shape['LINES'][n]:g}"] for n, _, _ in geometry.LINES])
    return [radii, corners, lines, _table(["Variant", "Choice", "What it draws"], variants.markdown_rows(shape, "shape"))]


def depth_tables(dep):
    rows = []
    for name in depth.SHADOWS:
        lv = next((lv for lv, _, tok, _, _ in depth.LEVELS if tok == name), None)
        rim = dep["RIM"] and lv is not None and lv >= dep["RIM"]["from_level"]
        rows.append([f"`{name}`", _layers(dep["DROP"][name], True)
                     + (" + rim" if rim and "light" in dep["RIM"]["themes"] else ""),
                     _layers(dep["DROP"][name], False) + (" + rim" if rim and "dark" in dep["RIM"]["themes"] else "")])
    r = dep["RIM"]
    if r:
        rows.append(["rim", f"from level {r['from_level']}, {', '.join(r['themes'])} only",
                     f"(0, {r['offset_y']}) · {r['blur']} · {r['spread']}, **inset**, `{r['color']}`"])
    hc = dep["HC_OUTLINE"]
    rows.append(["high-contrast outline", f"from level {hc['from_level']}",
                 f"(0, 0) · 0 · {hc['spread']}, `{hc['color']}`"])
    return [_table(["Token", "Light: (x, y) · blur · spread · opacity, bottom first", "Dark: the same, bottom first"],
                   rows)]


def _dens(v):
    if isinstance(v, dict):
        return " × ".join(f"{x:g}" for x in v.values())
    return f"{v:g}"


def density_tables(shape):
    u = geometry.uses()
    rows = [[f"`{n}`", _dens(shape["DENSITY"][n][0]), _dens(shape["DENSITY"][n][1]), u[n]] for n in geometry.d_tokens()]
    return [_table(["Token", "Comfortable", "Compact", "Use"], rows)]


def motion_tables(mo):
    durs = _table(["Token", "In", "Exit"], [[f"`{n}`", f"{mo['DURATIONS'][n][0]} ms", f"{mo['DURATIONS'][n][1]} ms"]
                                            for n, _, _ in motion.DURATIONS])
    special = _table(["Token", "Value"], [[f"`{n}`", f"{mo['SPECIAL'][n]} ms"] for n, _ in motion.SPECIAL])
    eases = _table(["Token", "Value", "Character", "SVG `Easing`"],
                   [[f"`{n}`", f"`cubic-bezier({', '.join(f'{v:g}' for v in p)})`" if p else "`linear`", ch,
                     f"`{svg}`"] for n, (p, svg, ch) in mo["EASINGS"].items()])
    springs = _table(["Token", "Stiffness, damping, mass", "Damping ratio ζ", "Overshoot", "Time to 95 % / 99 %"],
                     [[f"`{n}`", f"{k}, {c}, {m}", f"{motion.damping_ratio(k, c, m):.2f}", o, t]
                      for n, (k, c, m, o, t) in mo["SPRINGS"].items()])
    b = mo["BURST"]
    burst = _table(["Burst", "Value"], [
        ["Dots on the ring", str(b["dots"])],
        ["Ring radius", f"{b['radius_px'][0]} → {b['radius_px'][1]} px"],
        ["Ring scale", f"{round(b['scale'][0] * 100)} % → {round(b['scale'][1] * 100)} %"],
        ["Alpha", f"{b['alpha'][0]} → {b['alpha'][1]}"],
        ["The emoji you add grows from", f"{round(b['emoji_from_scale'] * 100)} %"],
        ["The emoji's growth, at most", f"{b['emoji_max_px']} px"]])
    units = {"px": " px", "deg": "°", "ms": " ms", "scale": ""}
    icon = _table(["Token", "Value"], [[f"`{n}`", f"{num_text(v)}{units[u]}"] for n, (v, u) in mo["ICON_MOTION"].items()])
    moves = _table(["Token", "Value"], [[f"`{n}`", f"{mo['MOVES'][n]} px"] for n in motion.MOVE_USES])
    varied = _table(["Variant", "Choice", "What it draws"], variants.markdown_rows(mo, "motion"))
    return [durs, special, eases, springs, burst, icon, moves, varied, moments_line(mo)]


def moments_line(mo):
    """The frame counts and bell peaks docs/04 §8.6 leaves to the part (a sentence, generated)."""
    counts = ", ".join(f"{what} {motion.frames(mo, names)}" for what, names in motion.MOMENTS)
    swing = mo["ICON_MOTION"]["icon-swing"][0]
    if mo["VARIANTS"]["bell"] == "tick":
        bell = f"The bell ticks to +{swing:g}°, −{swing:g}° and +{swing:g}°, then rests (`bell` `tick`)."
    else:
        peaks = ", ".join(f"{'+' if p > 0 else '−'}{abs(p * swing):.1f}°" for p in motion.BELL_PEAKS)
        bell = f"The bell's peaks are about {peaks}."
    return f"At 60 Hz the icon moments (docs/04 §8.6) and the burst run about this many frames: {counts}. {bell}"


def icon_tables(ident):
    ic = identity.meta(ident)["ICON"]
    w = ic["weight"]
    shape = identity.module(ident, "shape")
    rows = []
    for name, value, _ in geometry.SIZE:
        if not name.startswith("size-icon-") or name == "size-icon-button":
            continue
        sizes = shape["DENSITY"][name] if value is geometry.D else (value,)
        rows.append([f"`{name}`", " / ".join(f"{s:g}" for s in sizes),
                     " / ".join(icons.line_text(w, s) for s in sizes)])
    head = _table(["Weight", "Status", "Marks", "Active (on)", "Line units"],
                  [[f"**{w}**", ic["status"], ic["mark_weight"], icons.ACTIVE_WEIGHT,
                    f"{icons.LINE_UNITS[w]} / {icons.LIBRARY['grid']}"]])
    return [head, _table(["Size token", "px", "Line (px)"], rows)]


def blocks(ident):
    """{part heading: [markdown tables]} for a complete identity."""
    shape = identity.module(ident, "shape")
    return {
        "2. Colour": palette.markdown(ident).split("\n\n"),
        "3. Type": type_tables(identity.module(ident, "type")),
        "4. Shape": shape_tables(shape),
        "5. Depth": depth_tables(identity.module(ident, "depth")),
        "6. Density values": density_tables(shape),
        "7. Motion values": motion_tables(identity.module(ident, "motion")),
        "8. Icons": icon_tables(ident),
    }


def markdown(ident):
    return "\n\n".join(f"<!-- §{h} -->\n" + "\n\n".join(tabs) for h, tabs in blocks(ident).items())


# ------------------------------------------------------------------ the check

def _values(block):
    """Cells in a table's body: the values a pasted block carries."""
    lines = block.split("\n")[2:]
    return sum(max(1, line.count("|") - 2) for line in lines)


def check_part(c, ident):
    m = identity.meta(ident)
    try:
        with open(path(ident), encoding="utf-8") as f:
            text = f.read()
    except FileNotFoundError:
        c.diffs.append(f"{m['DOC']}: missing")
        return
    title = f"# Kizuna design language v2 · identity part: {m['NAME']} ({m['KANJI']})"
    c.eq(f"{m['DOC']} title", text.split("\n", 1)[0], title)
    secs = sections(text, "## ")
    c.eq(f"{m['DOC']} headings", list(secs), HEADINGS)
    if identity.complete(ident):
        for head, tabs in blocks(ident).items():
            body = secs.get(head, "")
            for block in tabs:
                c.compared += _values(block)
                if block not in body:
                    first = block.split("\n", 1)[0]
                    c.diffs.append(f"{m['DOC']} §{head}: a table differs from `tokens.py --markdown {ident}` "
                                   f"(the one headed {first!r}; paste its output)")
        c.eq(f"{m['DOC']} names no slot line", "_Slot:" in text, False)
    else:
        line = slot_line(ident)
        for head in HEADINGS:
            c.eq(f"{m['DOC']} §{head} slot line", line in secs.get(head, ""), True)
        c.eq(f"{m['DOC']} §8 icon weights line", proposed_line(ident) in secs.get("8. Icons", ""), True)
        tabs = [ln for ln in text.split("\n") if ln.startswith("|")]
        c.eq(f"{m['DOC']}: a slot holds no value tables", tabs, [])


def run():
    counts, diffs = {}, []
    for ident in identity.ORDER:
        c = Checker()
        check_part(c, ident)
        counts[f"part {ident}"] = c.compared
        diffs += c.diffs
    return counts, diffs
