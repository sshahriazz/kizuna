"""Compare docs/04-DESIGN-LANGUAGE.md with the generated tokens.

run(data, palette_module) -> (values compared, [differences]). Covers:
  §2    the scale and token tables equal `palette.py --markdown`; the pair count
  §1-12 every backticked token name (colour, space, size, layout, radius, shadow,
        ring, duration, delay, ease, spring) is defined; no v1 dotted names. Icon
        names (§8.4) are skipped, since some share a prefix (`info-circle`)
  §3.2  ramp: family, size / line height, weight, figures
  §4    space, size, icon and radius tables; avatar sizes; presence table
  §4.1  levels table; shadow layers (light, dark, rim)
  §4-5  inline "`token` N" and "N px (`token`)" values, **D** marks
  §5    region table (default, **D**, range)
  §6    density table (both values, the set of tokens, type roles)
  §7    durations, special durations, delays, easings, springs (k, c, m, ζ),
        epsilon, movement distances, loop and reduce-motion numbers
  §8.6  icon motion values
  §8.8  emoji sizes (the "Token | px" table) and emoji motion values
"""
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
DOC = os.path.join(os.path.dirname(HERE), "04-DESIGN-LANGUAGE.md")
COLOUR_PREFIXES = ("bg-", "text-", "border-", "accent-", "mention-", "code-", "presence-", "avatar-", "name-",
                   "success-", "warning-", "danger-", "info-", "focus-", "scrim", "rim-", "shadow-ink", "shimmer",
                   "unread-")
OTHER_PREFIXES = ("space-", "size-", "layout-", "radius-", "shadow-", "ring-", "duration-", "delay-", "ease-",
                  "spring-", "emoji-")


class Checker:
    def __init__(self):
        self.compared, self.diffs = 0, []

    def eq(self, where, got, want):
        self.compared += 1
        if got != want:
            self.diffs.append(f"docs/04 {where}: doc has {got!r}, generated {want!r}")


def section(doc, start, end):
    i = doc.index(start)
    j = doc.index(end, i) if end else len(doc)
    return doc[i:j]


def tables(text):
    """Every markdown table: (header cells, rows of cells)."""
    out, cur = [], None
    for line in text.split("\n"):
        if line.startswith("|"):
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if cur is None:
                cur = (cells, [])
                out.append(cur)
            elif not all(set(c) <= set("-: ") for c in cells):
                cur[1].append(cells)
        else:
            cur = None
    return out


def table(text, first_header):
    for head, rows in tables(text):
        if head[0] == first_header:
            yield head, rows


def tick(cell):
    m = re.match(r"`([^`]+)`", cell)
    return m.group(1) if m else None


def num(s):
    return float(s.replace("−", "-"))


def fmt(v):
    return f"{v:g}"


def doc_value(value, density):
    if isinstance(value, dict) and "knob" in value:
        return f"{value['width']} × {value['height']}"
    if isinstance(value, dict) and "thumb" in value:
        return f"{value['thumb']} ({value['thumb_hovered']} hovered)"
    if isinstance(value, dict):
        return f"{value['y']} × {value['x']}"
    return fmt(value) + (" **D**" if density else "")


def check_palette(c, doc, mod):
    md = mod.markdown()
    for block in md.split("\n\n"):
        c.compared += block.count("\n") + 1
        if block not in doc:
            c.diffs.append("docs/04 §2: a table differs from `palette.py --markdown` (paste its output)")
    total = mod.run_checks()[0]
    per = total // len(mod.THEMES)
    m = re.search(r"checks ([\d,]+) pairs per theme \(([\d,]+) in all\)", doc)
    got = tuple(int(g.replace(",", "")) for g in m.groups()) if m else None
    c.eq("§2.3 pair count", got, (per, total))


def icon_names(doc):
    """Our names and Tabler names from the §8.4 icon list."""
    s84 = section(doc, "### 8.4", "### 8.5")
    out = set()
    for head, rows in tables(s84):
        if head[0] == "Our name":
            for r in rows:
                out |= set(re.findall(r"`([a-z0-9-]+)`", r[0] + " " + r[1]))
    return out


def check_names(c, doc, data):
    text = doc[:doc.index("## 13. ")]
    text = re.sub(r"\*\*Renamed from v1\*\*.*?\nNew in v2", "New in v2", text, flags=re.S)  # v1 names on purpose
    icons = icon_names(doc)
    colours = {t["name"] for t in data["color"]["tokens"]}
    others = {t["name"] for g in ("space", "size", "radius", "layout") for t in data[g]["tokens"]}
    others |= {t["name"] for t in data["elevation"]["tokens"]}
    m = data["motion"]
    others |= {t["name"] for k in ("durations", "delays", "easings", "springs", "icon", "emoji") for t in m[k]}
    for name in sorted(set(re.findall(r"`([a-z][a-z0-9-]*[a-z0-9])`", text)) - icons):
        if name.startswith(COLOUR_PREFIXES):
            c.eq(f"colour token `{name}` defined in §2", name in colours, True)
        elif name.startswith(OTHER_PREFIXES):
            c.eq(f"token `{name}` defined in §4-§7", name in others, True)
    for name in sorted(set(re.findall(r"`([a-z]+\.[a-z][a-z.-]*)`", text))):
        if name.startswith(tuple(p.rstrip("-") + "." for p in COLOUR_PREFIXES)):
            c.diffs.append(f"docs/04: v1-style dotted colour name `{name}` (use the §2 name)")


def check_type(c, doc, data):
    s3 = section(doc, "## 3. Typography", "## 4. ")
    roles = {t["name"]: t for t in data["type"]["tokens"]}
    seen = set()
    for _, rows in table(s3, "Role"):
        for r in rows:
            name = tick(r[0])
            t = roles.get(name)
            c.eq(f"§3.2 role `{name}` exists", t is not None, True)
            if not t:
                continue
            seen.add(name)
            c.eq(f"§3.2 `{name}` family", r[1], t["family"])
            c.eq(f"§3.2 `{name}` size / line height", r[2], f"{fmt(t['size'])} / {fmt(t['line_height'])}")
            c.eq(f"§3.2 `{name}` weight", int(re.match(r"\d+", r[3]).group()), t["weight"])
            c.eq(f"§3.2 `{name}` tracking", r[4], "0")
            c.eq(f"§3.2 `{name}` figures", r[5].replace("*", ""), "fixed width" if t["figures"] == "fixed" else t["figures"])
    c.eq("§3.2 every role in the table", seen, set(roles))


def geometry_tokens(data):
    out = {}
    for g in ("space", "size", "radius", "layout"):
        for t in data[g]["tokens"]:
            out[t["name"]] = t
    return out


def check_geometry(c, doc, data):
    s4 = section(doc, "## 4. Spacing", "### 4.1")
    s88 = section(doc, "### 8.8", "## 9. ")
    toks = geometry_tokens(data)
    for head, rows in tables(s4) + tables(s88):
        if head[:2] != ["Token", "px"]:
            continue
        for r in rows:
            name = tick(r[0])
            t = toks.get(name)
            c.eq(f"§4 `{name}` defined", t is not None, True)
            if t:
                c.eq(f"§4 `{name}`", r[1], doc_value(t["value"], t.get("density")))
    m = re.search(r"Avatars are round at every size: ([\d ·]+)", s4)
    sizes = [int(x) for x in re.findall(r"\d+", m.group(1))] if m else None
    c.eq("§4 avatar sizes", sizes, [t["value"] for n, t in toks.items() if re.fullmatch(r"size-avatar-\d+", n)])
    want = [[(f"{p['avatars'][0]}–{p['avatars'][-1]}" if len(p["avatars"]) > 1 else str(p["avatars"][0])),
             str(p["badge"]), str(p["ring"])] for p in data["size"]["presence"]]
    got = [r[:3] for _, rows in table(s4, "Avatar") for r in rows]
    c.eq("§4 presence badge table", got, want)
    c.eq("§4 hit target", "**24 × 24 px**" in s4, data["size"]["min_target"] == 24)
    s45 = section(doc, "## 4. Spacing", "## 6. ")
    for name, v, d in re.findall(r"`((?:size|space|layout)-[a-z0-9-]+)` (\d+)( \*\*D\*\*)?", s45):
        t = toks.get(name)
        c.eq(f"§4-5 inline `{name}` defined", t is not None, True)
        if t:
            c.eq(f"§4-5 inline `{name}`", int(v), t["value"])
            if d:
                c.eq(f"§4-5 inline `{name}` is a density token", bool(t.get("density")), True)
    for v, name in re.findall(r"(\d+) px(?: wide)? \(`([a-z0-9-]+)`\)", s45):
        t = toks.get(name)
        c.eq(f"§5 `{name}`", int(v), t["value"] if t else None)


def check_layout(c, doc, data):
    s5 = section(doc, "## 5. Layout", "## 6. ")
    toks = geometry_tokens(data)
    for _, rows in table(s5, "Region"):
        for r in rows:
            name = tick(r[1])
            if not name:
                continue
            t = toks.get(name)
            c.eq(f"§5 `{name}` defined", t is not None, True)
            if not t:
                continue
            if r[2] == "flexible":
                c.eq(f"§5 `{name}` minimum", r[3], f"min {t['value']}")
            else:
                c.eq(f"§5 `{name}` default", r[2], doc_value(t["value"], t.get("density")))
            rng = re.match(r"(\d+)–(\d+)", r[3])
            if rng or t.get("range"):
                got = [int(x) for x in rng.groups()] if rng else None
                c.eq(f"§5 `{name}` range", got, [t["range"]["min"], t["range"]["max"]] if t.get("range") else None)


def check_density(c, doc, data):
    s6 = section(doc, "## 6. Density", "## 7. ")
    dens = {t["name"]: t for t in data["density"]["tokens"]}
    types = {t["comfortable"]: t for t in data["density"]["type"]}
    seen = set()
    for _, rows in table(s6, "Token"):
        for r in rows:
            name = tick(r[0])
            if name:
                seen.add(name)
                t = dens.get(name)
                c.eq(f"§6 `{name}` is a density token", t is not None, True)
                if t:
                    c.eq(f"§6 `{name}` comfortable", r[1], doc_value(t["comfortable"], False))
                    c.eq(f"§6 `{name}` compact", r[2], doc_value(t["compact"], False))
            else:
                t = types.get(tick(r[1]))
                c.eq(f"§6 type row {r[0]!r}", (tick(r[1]), tick(r[2])), (t["comfortable"], t["compact"]) if t else None)
    c.eq("§6 the set of density tokens", seen, set(dens))


def parse_layers(cell):
    out, rim = [], False
    for part in cell.split(" + "):
        if part.strip() == "rim":
            rim = True
            continue
        m = re.match(r"\((−?\d+), (−?\d+)\) · (−?\d+) · (−?\d+) · (\d+) %", part.strip())
        if m:
            x, y, b, s, o = (num(g) for g in m.groups())
            out.append((x, y, b, s, round(o / 100, 2)))
    return out, rim


def check_depth(c, doc, data):
    s41 = section(doc, "### 4.1", "## 5. ")
    shadows = {t["name"]: t["layers"] for t in data["elevation"]["tokens"]}
    levels = {lv["shadow"]: lv for lv in data["elevation"]["levels"]}
    for _, rows in table(s41, "Level"):
        for r in rows:
            name, lv = tick(r[1]), levels.get(tick(r[1]))
            c.eq(f"§4.1 level {r[0]!r}", (r[0], sorted(re.findall(r"`([a-z-]+)`", r[3]))),
                 (f"{lv['level']} {lv['name']}", sorted(lv["surfaces"])) if lv else None)
    for head, rows in table(s41, "Token"):
        if not head[1].startswith("Light"):
            continue
        for r in rows:
            name = tick(r[0])
            if name is None:  # the rim row
                rim = next(layer for layer in shadows["shadow-2"]["dark"] if layer["role"] == "rim")
                c.eq("§4.1 rim", r[2], f"({rim['offset_x']}, {rim['offset_y']}) · {rim['blur_radius']} · "
                     f"{rim['spread_radius']}, **inset**, `{rim['color']}`")
                continue
            for col, theme in ((1, "light"), (2, "dark")):
                layers = shadows[name][theme]
                want = [(lay["offset_x"], lay["offset_y"], lay["blur_radius"], lay["spread_radius"],
                         round(lay["opacity"], 2)) for lay in layers if lay["role"] == "drop"]
                got, rim = parse_layers(r[col])
                c.eq(f"§4.1 `{name}` {theme}", got, want)
                c.eq(f"§4.1 `{name}` {theme} rim", rim, any(lay["role"] == "rim" for lay in layers))


def ms(cell):
    return int(re.match(r"(\d+) ms", cell).group(1))


def check_motion(c, doc, data):
    s7 = section(doc, "## 7. Motion", "## 8. ")
    m = data["motion"]
    durs = {d["name"]: d for d in m["durations"]}
    delays = {d["name"]: d for d in m["delays"]}
    for head, rows in table(s7, "Token"):
        for r in rows:
            name = tick(r[0])
            if head[1] == "In":
                c.eq(f"§7.2.1 `{name}`", (ms(r[1]), ms(r[2])), (durs[name]["in"], durs[name]["exit"]) if name in durs else None)
            elif head[1] == "Value" and name in delays:
                c.eq(f"§7.2.1 `{name}`", ms(r[1]), delays[name]["value"])
            elif head[1] == "Value" and name in durs:
                d = durs[name]
                want = f"{d['in']} ms" if d["in"] == d["exit"] else f"{d['in']} ms in, {d['exit']} ms out"
                c.eq(f"§7.2.1 `{name}`", r[1], want)
            elif head[1] == "Value":
                e = next((e for e in m["easings"] if e["name"] == name), None)
                c.eq(f"§7.2.2 `{name}`", (tick(r[1]), tick(r[4])), (e["css"], e["svg_easing"]) if e else None)
            elif head[1].startswith("Stiffness"):
                s = next((s for s in m["springs"] if s["name"] == name), None)
                c.eq(f"§7.2.3 `{name}`", (r[1], r[2]),
                     (f"{s['stiffness']}, {s['damping']}, {s['mass']}", f"{s['damping_ratio']:.2f}") if s else None)
    names = {*durs, *delays, *(e["name"] for e in m["easings"]), *(s["name"] for s in m["springs"])}
    listed = {tick(r[0]) for _, rows in table(s7, "Token") for r in rows}
    c.eq("§7.2 every motion token in a table", listed >= names, True)
    e = re.search(r"epsilon is ([\d.]+) px for sizes and offsets and ([\d.]+) for opacity", s7)
    eps = m["spring_epsilon"]
    c.eq("§7.2.3 epsilon", (num(e.group(1)), num(e.group(2))) if e else None, (eps["size_px"], eps["opacity"]))
    moves = {mv["what"]: mv for mv in m["movement"]}
    rows = {r[0]: r for _, rs in table(s7, "What") for r in rs}
    for label, key in (("Menus, popovers, the emoji picker", "menu-popover-picker"), ("Quick switcher", "quick-switcher"),
                       ("Dialog", "dialog"), ("Toast", "toast"), ("\"N new messages\" pill", "new-messages-pill")):
        c.eq(f"§7.2.4 {label} distance", rows[label][2] if label in rows else None, f"{moves[key]['px']} px")
    burst = moves["reaction-burst"]
    c.eq("§7.2.4 burst radius", rows.get("Reaction burst", ["", "", ""])[2],
         f"Ring radius {burst['radius_px'][0]} → {burst['radius_px'][1]} px")
    loops = {lp["name"]: lp for lp in m["loops"]}
    dots = loops["typing-dots"]
    c.eq("§7.3 typing dots stagger", bool(re.search(rf"each dot {dots['stagger_ms']} ms behind", s7)), True)
    c.eq("§7.3 typing dots opacity", "35 % → 100 % → 35 %" in s7, dots["opacity"] == [0.35, 1.0])
    c.eq("§7.3 skeleton alpha", "alpha 100 % → 55 % → 100 %" in s7, loops["skeleton"]["alpha"] == [1.0, 0.55])
    c.eq("§7.2.5 reduced dots", f"dots at {round(dots['reduced']['opacity'] * 100)} % opacity" in s7, True)
    red = m["reduce_motion"]["fade"]
    c.eq("§7.2.5 reduced fade", f"`duration-reduced` ({red['in']} ms in, {red['out']} ms out), `{red['easing']}`" in s7, True)


def icon_value(cell):
    """"4 px", "−90°", "±10°", "0.6", "600 ms", "10 s" -> a number (ms for times)."""
    m = re.fullmatch(r"±?(−?[\d.]+) ?(px|°|ms|s)?", cell.strip())
    if not m:
        return None
    v = num(m.group(1))
    return v * 1000 if m.group(2) == "s" else v


def check_icon_motion(c, doc, data):
    s86 = section(doc, "### 8.6", "### 8.7")
    icon = {t["name"]: t for t in data["motion"]["icon"]}
    seen = set()
    for head, rows in table(s86, "Token"):
        for r in rows:
            name = tick(r[0])
            seen.add(name)
            t = icon.get(name)
            c.eq(f"§8.6 `{name}` defined", t is not None, True)
            if t:
                c.eq(f"§8.6 `{name}`", icon_value(r[1]), t["value"])
    c.eq("§8.6 every icon motion token in the table", seen, set(icon))


def check_emoji(c, doc, data):
    s88 = section(doc, "### 8.8", "## 9. ")
    emoji = {t["name"]: t for t in data["motion"]["emoji"]}
    seen = set()
    for head, rows in table(s88, "Token"):
        if head[1] != "Value":
            continue
        for r in rows:
            name = tick(r[0])
            seen.add(name)
            t = emoji.get(name)
            c.eq(f"§8.8 `{name}` defined", t is not None, True)
            if t:
                m = re.match(r"(\d+)", r[1])
                c.eq(f"§8.8 `{name}`", int(m.group(1)) if m else None, t["value"])
    c.eq("§8.8 every emoji motion token in the table", seen, set(emoji))
    sizes = {t["name"] for t in data["size"]["tokens"] if t["name"].startswith("size-emoji-")}
    listed = {tick(r[0]) for head, rows in table(s88, "Token") if head[1] == "px" for r in rows}
    c.eq("§8.8 every emoji size token in the table", listed, sizes)


def run(data, palette_module):
    with open(DOC, encoding="utf-8") as f:
        doc = f.read()
    c = Checker()
    check_palette(c, doc, palette_module)
    check_names(c, doc, data)
    check_type(c, doc, data)
    check_geometry(c, doc, data)
    check_layout(c, doc, data)
    check_density(c, doc, data)
    check_depth(c, doc, data)
    check_motion(c, doc, data)
    check_icon_motion(c, doc, data)
    check_emoji(c, doc, data)
    return c.compared, c.diffs
