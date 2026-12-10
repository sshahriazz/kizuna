"""Compare the shared document, docs/04-DESIGN-LANGUAGE.md, with design-tokens.json v2.

run(data) -> ({check: values compared}, [differences]). Covers:
  §0    the identities table against each identity's meta
  §2    the step and token tables equal `palette.py --markdown`; the pair count
  §1-12 every backticked token name is defined (icon names in §8.4 skipped)
  §3    the roles table (names and jobs)
  §4    space and size tables (**D** for a density token, else the value), avatars,
        presence, hit target, inline values; the radius and line tables
  §4.1  the levels table
  §5    the region table
  §6    the density token set and the text rows
  §7    duration, curve and spring names; the shared durations and delays; epsilon,
        movement distances, loops and reduce motion
  §8    the weights, the icon list against icons.py, the icon motion table, emoji
  §0, §9.0  the structure variants: each identity's choices and every choice's drawing
"""
import os
import re

import geometry
import icons
import identity
import motion
import palette
import palette_model
import type_ramp
import variants
from doc_util import Checker, fmt, num, section, table, tables, tick

HERE = os.path.dirname(os.path.abspath(__file__))
DOC = os.path.join(os.path.dirname(HERE), "04-DESIGN-LANGUAGE.md")
COLOUR_PREFIXES = ("bg-", "text-", "border-", "accent-", "mention-", "code-", "presence-", "avatar-", "name-",
                   "success-", "warning-", "danger-", "info-", "focus-", "scrim", "rim-", "shadow-ink",
                   "unread-")
OTHER_PREFIXES = ("space-", "size-", "layout-", "radius-", "shadow-", "ring-", "duration-", "delay-", "ease-",
                  "spring-", "emoji-", "line-", "corner-")


def geo_tokens(sh):
    return {t["name"]: t for g in ("space", "size", "layout") for t in sh[g]["tokens"]}


def doc_value(value):
    if isinstance(value, dict) and "knob" in value:
        return f"{value['width']} × {value['height']}"
    if isinstance(value, dict) and "thumb" in value:
        return f"{value['thumb']} ({value['thumb_hovered']} hovered)"
    if isinstance(value, dict):
        return f"{value['y']} × {value['x']}"
    return fmt(value)


def check_identities(c, doc, data):
    s0 = section(doc, "## 0. Identities", "## 1. ")
    rows = {r[0]: r for _, rs in table(s0, "Identity") for r in rs}
    for ident in identity.ORDER:
        m = identity.meta(ident)
        key = f"**{m['NAME']}** ({m['KANJI']}, {m['MEANING']})"
        r = rows.get(key)
        c.eq(f"docs/04 §0 row {m['NAME']}", r is not None, True)
        if not r:
            continue
        state = "filled" if identity.complete(ident) else "slot"
        c.eq(f"docs/04 §0 {m['NAME']} part", tick(r[1].strip("[")), m["DOC"])
        c.eq(f"docs/04 §0 {m['NAME']} status", r[2], f"{state} ({m['TASK']})")
        c.eq(f"docs/04 §0 {m['NAME']} icon weight", r[3], m["ICON"]["weight"])
        c.eq(f"docs/04 §0 {m['NAME']} mark weight", r[4], m["ICON"]["mark_weight"])
        c.eq(f"docs/04 §0 {m['NAME']} D0 page", tick(r[5].strip("[")), os.path.basename(m["D0_PAGE"]))
    c.eq("docs/04 §0 rows", len(rows), len(identity.ORDER))
    d = identity.meta(identity.default())["NAME"]
    c.eq("docs/04 §0 default", f"{d} is the default identity." in s0, True)
    eff = data["effective_default"]
    c.eq("docs/04 §0 effective default", f"({identity.meta(eff)['NAME']})" in s0 if eff else True, True)


def variant_rows():
    """docs/04 §9.0's variants table body: one row per choice."""
    return [f"| `{n}` | `{k}` | {what} | {where} |" for n, _, ch, where in variants.CHOICES for k, what in ch.items()]


def variant_identity_rows():
    """docs/04 §0's table of each identity's choices (header included)."""
    head = "| Part | " + " | ".join(f"`{n}`" for n in variants.NAMES) + " |"
    rows = [head, "|---" * (len(variants.NAMES) + 1) + "|"]
    for ident in identity.built():
        have = variants.choices(identity.module(ident, "shape"), identity.module(ident, "motion"))
        rows.append(f"| {identity.meta(ident)['NAME']} | " + " | ".join(f"`{have[n]}`" for n in variants.NAMES) + " |")
    return rows


def check_variants(c, doc):
    s0 = section(doc, "## 0. Identities", "## 1. ")
    s90 = section(doc, "### 9.0", "### 9.1")
    for label, text, rows in (("§9.0 variants table", s90, variant_rows()),
                              ("§0 structure variants table", s0, variant_identity_rows())):
        c.compared += len(rows)
        c.eq(f"docs/04 {label} (variants.CHOICES and each identity's VARIANTS)", "\n".join(rows) in text, True)


def check_palette(c, doc):
    for block in palette.markdown().split("\n\n"):
        c.compared += block.count("\n") + 1
        if block not in doc:
            c.diffs.append("docs/04 §2: a table differs from `palette.py --markdown` (paste its output)")
    per = len(palette_model.checks())
    m = re.search(r"checks ([\d,]+) pairs per theme in each identity \(([\d,]+) an identity\)", doc)
    got = tuple(int(g.replace(",", "")) for g in m.groups()) if m else None
    c.eq("docs/04 §2.3 pair count", got, (per, per * len(palette_model.THEMES)))


def icon_names(doc):
    s84 = section(doc, "### 8.4", "### 8.5")
    out = set()
    for head, rows in tables(s84):
        if head[0] == "Our name":
            for r in rows:
                out |= set(re.findall(r"`([a-z0-9-]+)`", " ".join(r[:4])))
    return out


def check_names(c, doc, data):
    text = doc[:doc.index("## 13. ")]
    text = re.sub(r"\*\*Renamed from v1\*\*.*?\nNew in v2", "New in v2", text, flags=re.S)  # v1 names on purpose
    sh = data["shared"]
    colours = {t["name"] for t in sh["color"]["tokens"]}
    others = set(geo_tokens(sh)) | {t["name"] for g in ("radius", "corner", "line", "elevation") for t in sh[g]["tokens"]}
    m = sh["motion"]
    others |= {t["name"] for k in ("durations", "delays", "easings", "springs", "icon", "emoji") for t in m[k]}
    for name in sorted(set(re.findall(r"`([a-z][a-z0-9-]*[a-z0-9])`", text)) - icon_names(doc) - set(variants.NAMES)):
        if name.startswith(COLOUR_PREFIXES):
            c.eq(f"docs/04: colour token `{name}` defined in §2", name in colours, True)
        elif name.startswith(OTHER_PREFIXES):
            c.eq(f"docs/04: token `{name}` defined in §4-§8", name in others, True)
    for name in sorted(set(re.findall(r"`([a-z]+\.[a-z][a-z.-]*)`", text))):
        if name.startswith(tuple(p.rstrip("-") + "." for p in COLOUR_PREFIXES)):
            c.diffs.append(f"docs/04: v1-style dotted colour name `{name}` (use the §2 name)")


def _use(cell):
    """A use as the modules write it: bold and parenthetical asides dropped."""
    return re.sub(r" \([^)]*\)", "", cell.replace("**", ""))


def variants_sentence():
    parts = []
    for role, kinds in type_ramp.VARIANTS.items():
        for kind, names in kinds.items():
            words = names[0] if len(names) == 1 else ", ".join(names[:-1]) + " and " + names[-1]
            noun = {"weights": "weight", "line_heights": "line height", "sizes": "size"}[kind] + ("s" if len(names) > 1 else "")
            parts.append(f"`{role}` {words} {noun}")
    return ", ".join(parts) + "."


def check_type(c, doc):
    s3 = section(doc, "## 3. Typography", "## 4. ")
    c.eq("docs/04 §3.2 the variants (type_ramp.VARIANTS)", variants_sentence() in s3, True)
    got = [(tick(r[0]), r[1]) for _, rows in table(s3, "Role") for r in rows]
    for (name, use), (want_n, want_u) in zip(got, type_ramp.ROLES):
        c.eq(f"docs/04 §3.2 role {want_n}", (name, use), (want_n, want_u))
    c.eq("docs/04 §3.2 roles", len(got), len(type_ramp.ROLES))
    faces = [r[0] for _, rows in table(s3, "Face") for r in rows][:3]
    c.eq("docs/04 §3.1 faces", faces, [f for f, _ in type_ramp.FACE_JOBS])


def check_geometry(c, doc, data):
    sh = data["shared"]
    toks = geo_tokens(sh)
    s4 = section(doc, "## 4. Spacing", "### 4.1")
    s88 = section(doc, "### 8.8", "## 9. ")
    for head, rows in tables(s4) + tables(s88):
        if head[:2] != ["Token", "px"]:
            continue
        for r in rows:
            name = tick(r[0])
            t = toks.get(name)
            c.eq(f"docs/04 §4 `{name}` defined", t is not None, True)
            if t:
                c.eq(f"docs/04 §4 `{name}`", r[1], "**D**" if t.get("density") else doc_value(t["value"]))
    m = re.search(r"Avatars take their corner from `corner-avatar` at every size \(below\): ([\d ·]+)", s4)
    sizes = [int(x) for x in re.findall(r"\d+", m.group(1))] if m else None
    c.eq("docs/04 §4 avatar sizes", sizes, [t["value"] for n, t in toks.items() if re.fullmatch(r"size-avatar-\d+", n)])
    want = [[(f"{p['avatars'][0]}–{p['avatars'][-1]}" if len(p["avatars"]) > 1 else str(p["avatars"][0])),
             f"`{p['badge']}` **D**" if isinstance(p["badge"], str) else str(p["badge"]), str(p["ring"])]
            for p in sh["size"]["presence"]]
    c.eq("docs/04 §4 presence badge table", [r[:3] for _, rows in table(s4, "Avatar") for r in rows], want)
    c.eq("docs/04 §4 hit target", "**24 × 24 px**" in s4, sh["size"]["min_target"] == 24)
    s45 = section(doc, "## 4. Spacing", "## 6. ")
    for name, v in re.findall(r"`((?:size|space|layout)-[a-z0-9-]+)` (\d+)\b", s45):
        t = toks.get(name)
        c.eq(f"docs/04 §4-5 inline `{name}` is shared", bool(t) and not t.get("density"), True)
        if t and not t.get("density"):
            c.eq(f"docs/04 §4-5 inline `{name}`", int(v), t["value"])
    for v, name in re.findall(r"(\d+)(?: px)?(?: wide)? \(`((?:size|space|layout)-[a-z0-9-]+)`\)", s45):
        t = toks.get(name)
        c.eq(f"docs/04 §4-5 `{name}` (in brackets) is shared", bool(t) and not t.get("density"), True)
        if t and not t.get("density"):
            c.eq(f"docs/04 §4-5 `{name}` (in brackets)", int(v), t["value"])
    for name in re.findall(r"`((?:size|space|layout)-[a-z0-9-]+)` \*\*D\*\*", s45):
        c.eq(f"docs/04 §4-5 inline `{name}` is a density token", bool(toks.get(name, {}).get("density")), True)
    radii = [(tick(r[0]), r[1]) for _, rows in table(s4, "Token") for r in rows if (tick(r[0]) or "").startswith("radius-")]
    c.eq("docs/04 §4 radii", radii, [(n, u) for n, u in geometry.RADIUS])
    c.compared += len(radii)
    corners = [(tick(r[0]), r[1]) for _, rows in table(s4, "Token") for r in rows
               if (tick(r[0]) or "").startswith("corner-")]
    c.eq("docs/04 §4 corners", corners, [(n, u) for n, u in geometry.CORNERS])
    c.compared += len(corners)
    lines = [(tick(r[0]), r[1].strip("`"), r[2]) for _, rows in table(s4, "Token") for r in rows
             if (tick(r[0]) or "").startswith("line-")]
    c.eq("docs/04 §4 lines", lines, [(n, col, u) for n, col, u in geometry.LINES])
    c.compared += len(lines) * 2


def check_layout(c, doc, data):
    s5 = section(doc, "## 5. Layout", "## 6. ")
    toks = geo_tokens(data["shared"])
    for _, rows in table(s5, "Region"):
        for r in rows:
            name = tick(r[1])
            if not name:
                continue
            t = toks.get(name)
            c.eq(f"docs/04 §5 `{name}` defined", t is not None, True)
            if not t:
                continue
            if r[2] == "flexible":
                c.eq(f"docs/04 §5 `{name}` minimum", r[3], f"min {t['value']}")
            else:
                c.eq(f"docs/04 §5 `{name}` default", r[2], "**D**" if t.get("density") else doc_value(t["value"]))
            rng = re.match(r"(\d+)–(\d+)", r[3])
            if rng or t.get("range"):
                got = [int(x) for x in rng.groups()] if rng else None
                c.eq(f"docs/04 §5 `{name}` range", got, [t["range"]["min"], t["range"]["max"]] if t.get("range") else None)


def valued(doc):
    """Every space, size and layout name whose value docs/04 states: a px table (§4, §8.8), the
    avatar line, §5's region table, an inline or bracketed value (§4-§5), or §6's density table."""
    s4 = section(doc, "## 4. Spacing", "### 4.1")
    s88 = section(doc, "### 8.8", "## 9. ")
    s45 = section(doc, "## 4. Spacing", "## 6. ")
    s6 = section(doc, "## 6. Density", "## 7. ")
    out = {tick(r[0]) for head, rows in tables(s4) + tables(s88) if head[:2] == ["Token", "px"] for r in rows}
    out |= {tick(r[1]) for _, rows in table(s45, "Region") for r in rows}
    out |= {tick(r[0]) for _, rows in table(s6, "Token") for r in rows}
    out |= set(re.findall(r"`((?:size|space|layout)-[a-z0-9-]+)` \d+\b", s45))
    out |= set(re.findall(r"\d+(?: px)?(?: wide)? \(`((?:size|space|layout)-[a-z0-9-]+)`\)", s45))
    m = re.search(r"Avatars take their corner from `corner-avatar` at every size \(below\): ([\d ·]+)", s4)
    out |= {f"size-avatar-{x}" for x in re.findall(r"\d+", m.group(1))} if m else set()
    return out


def check_complete(c, doc, data):
    """A lost row or table fails: every shared space, size and layout token has its value here."""
    have = valued(doc)
    for g in ("space", "size", "layout"):
        names = [t["name"] for t in data["shared"][g]["tokens"]]
        c.eq(f"docs/04 every {g} token with its value", [n for n in names if n not in have], [])
        c.compared += len(names) - 1


def check_density(c, doc, data):
    s6 = section(doc, "## 6. Density", "## 7. ")
    u = geometry.uses()
    seen = []
    for _, rows in table(s6, "Token"):
        for r in rows:
            seen.append(tick(r[0]))
            c.eq(f"docs/04 §6 `{tick(r[0])}` use", r[1], u.get(tick(r[0])))
    c.eq("docs/04 §6 the density tokens", seen, geometry.d_tokens())
    types = [(tick(r[1]), tick(r[2])) for _, rows in table(s6, "Text") for r in rows]
    c.eq("docs/04 §6 text rows", types, [(t["comfortable"], t["compact"]) for t in data["shared"]["density"]["type"]])


def check_depth(c, doc, data):
    s41 = section(doc, "### 4.1", "## 5. ")
    levels = {lv["shadow"]: lv for lv in data["shared"]["elevation"]["levels"]}
    rows = [r for _, rs in table(s41, "Level") for r in rs]
    for r in rows:
        lv = levels.get(tick(r[1]))
        c.eq(f"docs/04 §4.1 level {r[0]!r}", (r[0], sorted(re.findall(r"`([a-z-]+)`", r[3]))),
             (f"{lv['level']} {lv['name']}", sorted(lv["surfaces"])) if lv else None)
    c.eq("docs/04 §4.1 every level", len(rows), len(levels))


def check_motion(c, doc, data):
    s7 = section(doc, "## 7. Motion", "## 8. ")
    m = data["shared"]["motion"]
    shared = {d["name"]: d for d in m["durations"] if "in" in d}
    delays = {d["name"]: d for d in m["delays"] if "value" in d}
    listed = set()
    for head, rows in table(s7, "Token"):
        for r in rows:
            name = tick(r[0])
            listed.add(name)
            if head[1] == "Value" and name in delays:
                c.eq(f"docs/04 §7.2.1 `{name}`", r[1], f"{delays[name]['value']} ms")
            elif head[1] == "Value" and name in shared:
                d = shared[name]
                c.eq(f"docs/04 §7.2.1 `{name}`", r[1], f"{d['in']} ms" if d["in"] == d["exit"] else
                     f"{d['in']} ms in, {d['exit']} ms out")
    for label, uses in (("easing", motion.EASING_USES), ("spring", motion.SPRING_USES)):
        got = {tick(r[0]): _use(r[1]) for head, rows in table(s7, "Token") if head[1] == "Used for" for r in rows
               if tick(r[0]) in uses}
        for name, use in uses.items():
            c.eq(f"docs/04 §7.2 {label} `{name}` use", got.get(name), use)
    for group, names in (("durations", [n for n, _, _ in motion.DURATIONS] + [n for n, _ in motion.SPECIAL]
                          + list(motion.MOVE_USES)),
                         ("easings", list(motion.EASING_USES)), ("springs", list(motion.SPRING_USES)),
                         ("shared values", list(shared) + list(delays))):
        c.eq(f"docs/04 §7.2 every {group} token in a table", sorted(set(names) - listed), [])
    e = re.search(r"epsilon is ([\d.]+) px for sizes and offsets and ([\d.]+) for opacity", s7)
    eps = m["spring_epsilon"]
    c.eq("docs/04 §7.2.3 epsilon", (num(e.group(1)), num(e.group(2))) if e else None, (eps["size_px"], eps["opacity"]))
    moves = {mv["what"]: mv for mv in m["movement"]}
    rows = {r[0]: r for _, rs in table(s7, "What") for r in rs}
    for label, key in (("Menus, popovers, the emoji picker", "menu-popover-picker"), ("Quick switcher", "quick-switcher"),
                       ("Dialog", "dialog"), ("Toast", "toast"), ("\"N new messages\" pill", "new-messages-pill")):
        mv = moves[key]
        c.eq(f"docs/04 §7.2.4 {label} distance", rows[label][2] if label in rows else None,
             f"`{mv['token']}` (the part's §7)" if "token" in mv else f"{mv['px']} px")
    loops = {lp["name"]: lp for lp in m["loops"]}
    dots = loops["typing-dots"]
    c.eq("docs/04 §7.3 typing dots stagger", bool(re.search(rf"each dot {dots['stagger_ms']} ms behind", s7)), True)
    c.eq("docs/04 §7.3 typing dots opacity", "35 % → 100 % → 35 %" in s7, dots["opacity"] == [0.35, 1.0])
    c.eq("docs/04 §7.3 skeleton alpha", "alpha 100 % → 55 % → 100 %" in s7, loops["skeleton"]["alpha"] == [1.0, 0.55])
    c.eq("docs/04 §7.2.5 reduced dots", f"dots at {round(dots['reduced']['opacity'] * 100)} % opacity" in s7, True)
    red = m["reduce_motion"]["fade"]
    c.eq("docs/04 §7.2.5 reduced fade", f"`duration-reduced` (the part's §7), `{red['easing']}`" in s7, True)


def check_icons(c, doc):
    s8 = section(doc, "## 8. Iconography", "### 8.8")
    units = {r[0]: r[1] for _, rows in table(s8, "Weight") for r in rows}
    for w in icons.WEIGHTS:
        want = icons.LINE_UNITS.get(w)
        got = units.get(w, "")
        c.eq(f"docs/04 §8.2 {w} line units", int(re.match(r"\d+", got).group()) if re.match(r"\d+", got) else None, want)
    s84 = section(doc, "### 8.4", "### 8.5")
    rows = [r for _, rs in table(s84, "Our name") for r in rs]
    mapping = {r[0]: r for r in icons.MAPPING}
    for r in rows:
        name = tick(r[0])
        want = mapping.get(name)
        c.eq(f"docs/04 §8.4 `{name}` in icons.py", want is not None, True)
        if want:
            c.eq(f"docs/04 §8.4 `{name}` Phosphor", tick(r[1]), want[1])
            c.eq(f"docs/04 §8.4 `{name}` fit", r[2], want[2])
            tab, v1 = (x.strip() for x in r[3].split("/", 1)) if "/" in r[3] else (r[3], "")
            tab_name = ["new"] if tab.startswith("new") else re.findall(r"`([a-z0-9-]+)`", tab)[:1]
            c.eq(f"docs/04 §8.4 `{name}` replaces (D10)", tab_name, [want[3]])
            v1_name = ["new"] if v1.startswith("new") else re.findall(r"`([a-z0-9-]+)`", v1)[:1]
            c.eq(f"docs/04 §8.4 `{name}` replaces (v1)", v1_name, [want[4]])
    c.eq("docs/04 §8.4 every icon", sorted(tick(r[0]) for r in rows), sorted(mapping))
    s86 = section(doc, "### 8.6", "### 8.7")
    icon = {t[0]: t for t in motion.ICON_SHARED}
    seen = []
    for _, rs in table(s86, "Token"):
        for r in rs:
            name = tick(r[0])
            seen.append(name)
            if name in icon:
                c.eq(f"docs/04 §8.6 `{name}`", num(re.match(r"[−\d.]+", r[1]).group()), icon[name][1])
            else:
                c.eq(f"docs/04 §8.6 `{name}` is the part's", r[1], "the part's")
    c.eq("docs/04 §8.6 every icon motion token", sorted(seen), sorted(list(icon) + list(motion.ICON_USES)))
    peaks = ", ".join(f"{p:.2f}".replace("-", "−") for p in motion.BELL_PEAKS[:-1])
    peaks += f" and {motion.BELL_PEAKS[-1]:.2f}".replace("-", "−")
    c.eq("docs/04 §8.6 the bell's peaks (motion.BELL_PEAKS)", f"peaks at about {peaks} of `icon-swing`" in s86, True)


def check_emoji(c, doc, data):
    s88 = section(doc, "### 8.8", "## 9. ")
    emoji = {t["name"]: t for t in data["shared"]["motion"]["emoji"]}
    seen = set()
    for head, rows in table(s88, "Token"):
        if head[1] != "Value":
            continue
        for r in rows:
            name = tick(r[0])
            seen.add(name)
            t = emoji.get(name)
            c.eq(f"docs/04 §8.8 `{name}` defined", t is not None, True)
            if t:
                m = re.match(r"(\d+)", r[1])
                c.eq(f"docs/04 §8.8 `{name}`", int(m.group(1)) if m else None, t["value"])
    c.eq("docs/04 §8.8 every emoji motion token", seen, set(emoji))
    sizes = {t["name"] for t in data["shared"]["size"]["tokens"] if t["name"].startswith("size-emoji-")}
    listed = {tick(r[0]) for head, rows in table(s88, "Token") if head[1] == "px" for r in rows}
    c.eq("docs/04 §8.8 every emoji size token", listed, sizes)


def run(data):
    with open(DOC, encoding="utf-8") as f:
        doc = f.read()
    counts, diffs = {}, []
    for name, fn, args in (("identities", check_identities, (doc, data)), ("palette", check_palette, (doc,)),
                           ("names", check_names, (doc, data)), ("type", check_type, (doc,)),
                           ("geometry", check_geometry, (doc, data)), ("layout", check_layout, (doc, data)),
                           ("complete", check_complete, (doc, data)),
                           ("density", check_density, (doc, data)), ("depth", check_depth, (doc, data)),
                           ("motion", check_motion, (doc, data)), ("icons", check_icons, (doc,)),
                           ("emoji", check_emoji, (doc, data)), ("variants", check_variants, (doc,))):
        c = Checker()
        try:
            fn(c, *args)
        except (ValueError, AttributeError, KeyError) as e:  # a renamed heading or a broken table
            c.diffs.append(f"docs/04: the {name} check could not read the document ({type(e).__name__}: {e}); "
                           f"a heading or table it reads was renamed or removed")
        counts[name] = c.compared
        diffs += c.diffs
    return counts, diffs
