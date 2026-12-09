"""design-language.html: the v2 tokens reference page, built from design-tokens.json.

One file that opens from disk. An identity switch at the top shows one identity's tokens
(slots are listed, disabled, with their task); the page opens on the effective default and
keeps the choice in the hash (#washi). Every identity's variables are scoped to
`.id-<id>`, so its sections draw with its own values. Fonts come from Google Fonts for
preview only (the app bundles its own); without a network the page falls back to system
fonts. Sections: reference_sections.py, reference_icons.py, reference_motion.py.
"""
import json
import re

import reference_icons
import reference_motion
import reference_sections as S
from reference_css import CSS, FALLBACK, FAMILY_FALLBACK, GOOGLE, fonts_url
from reference_js import JS
from tokens_view import view

esc = S.esc


def css_shadow(layers):
    """CSS box-shadow: top layer first, so the JSON's paint order (bottom first) reversed."""
    if not layers:
        return "none"
    return ", ".join(f"{'inset ' if lay['inset'] else ''}{lay['offset_x']}px {lay['offset_y']}px "
                     f"{lay['blur_radius'] * 2:g}px {lay['spread_radius']}px {lay['rgba']}" for lay in reversed(layers))


def px(v):
    return f"{v:g}px"


def variables(v):
    sid = f".id-{v['identity']}"
    fams = {f["id"]: f["family"] for f in v["type"]["faces"]}
    root = [f"--font-{k}: \"{GOOGLE.get(fam, (fam,))[0]}\", {FAMILY_FALLBACK.get(fam, FALLBACK[k])}"
            for k, fam in fams.items()]
    for g in ("space", "radius"):
        root += [f"--{t['name']}: {px(t['value'])}" for t in v[g]["tokens"] if isinstance(t["value"], (int, float))]
    root += [f"--{t['name']}: {px(t['width'])}" for t in v["line"]["tokens"]]
    # corner = min(fraction x size, at most): the fraction and the limit (none: a size no pill reaches)
    root += [f"--{t['name']}-f: {t['fraction']:g}; --{t['name']}-max: {px(9999 if t['max'] is None else t['max'])}"
             for t in v["corner"]["tokens"]]
    out = [f"{sid} {{ " + "; ".join(root) + "; }"]
    shadows = {t["name"]: t["layers"] for t in v["elevation"]["tokens"]}
    for th in v["themes"]:
        tid = th["id"]
        vs = [f"--{t['name']}: {t['value'][tid]}" for t in v["color"]["tokens"]]
        vs += [f"--{n}: {css_shadow(layers[tid])}" for n, layers in shadows.items()]
        out.append(f"{sid}.t-{tid}, {sid} .t-{tid} {{ " + "; ".join(vs) + "; color-scheme: " + th["base"] + "; }")
    roles = {t["name"]: t for t in v["type"]["tokens"]}
    for mode in ("comfortable", "compact"):
        vs = []
        for t in v["density"]["tokens"]:
            if isinstance(t[mode], (int, float)):
                vs.append(f"--d-{t['name'].split('-', 1)[1]}: {px(t[mode])}")
        body = roles[next(x[mode] for x in v["density"]["type"] if x["what"] == "message-text")]
        vs += [f"--d-body-size: {px(body['size'])}", f"--d-body-lh: {px(body['line_height'])}"]
        out.append(f"{sid} .dens-{mode} {{ " + "; ".join(vs) + "; }")
    return "\n".join(out)


def motion_css(v):
    sid, i = f".id-{v['identity']}", v["identity"]
    m = v["motion"]
    loops = {lp["name"]: lp for lp in m["loops"]}
    dur = {d["name"]: d for d in m["durations"]}
    ease = {e["name"]: e["css"] for e in m["easings"]}
    dots, skel, spin = loops["typing-dots"], loops["skeleton"], loops["spinner"]
    lo, hi = dots["opacity"]
    a0, a1 = skel["alpha"]
    out = [f"@keyframes wave-{i} {{ 0%, 100% {{ opacity: {lo}; }} 50% {{ opacity: {hi}; }} }}",
           f"{sid} .mo-typing.run i {{ animation: wave-{i} {dur[dots['period']]['in']}ms {ease[dots['easing']]} infinite; }}",
           f"{sid} .mo-typing.still i {{ opacity: {dots['reduced']['opacity']}; }}"]
    out += [f"{sid} .mo-typing.run i:nth-child({n + 1}) {{ animation-delay: {n * dots['stagger_ms']}ms; }}" for n in range(3)]
    out += [f"@keyframes pulse-{i} {{ 0%, 100% {{ opacity: {a0}; }} 50% {{ opacity: {a1}; }} }}",
            f"{sid} .mo-skel.run i {{ animation: pulse-{i} {dur[skel['period']]['in']}ms {ease[skel['easing']]} infinite; }}",
            "@keyframes turn { to { transform: rotate(360deg); } }",
            f"{sid} .mo-spin.run {{ animation: turn {dur[spin['period']]['in']}ms linear infinite; }}"]
    return "\n".join(out)


SECTIONS = (("colour", "Colour"), ("type", "Type"), ("scales", "Space and size"), ("depth", "Elevation"),
            ("density", "Density"), ("icons", "Icons"), ("motion", "Motion"))


def identity_switch(data, built):
    out = []
    for ident, block in data["identities"].items():
        name = block["meta"]["name"] if ident in built else ident.title()
        if ident in built:
            out.append(f'<button type="button" data-identity="{ident}" aria-pressed="'
                       f'{str(ident == data["effective_default"]).lower()}">{esc(name)}</button>')
        else:
            out.append(f'<button type="button" disabled title="A slot: {esc(block["task"])} builds it">'
                       f'{esc(name)} ({esc(block["task"])})</button>')
    return '<div class="idents" role="group" aria-label="Identity">' + "".join(out) + "</div>"


def render(data):
    built = [i for i, b in data["identities"].items() if b["status"] == "complete"]
    views = [view(data, i) for i in built]
    first = data["effective_default"]
    nav = "".join(f'<a href="#{first}" data-section="{s}">{t}</a>' for s, t in SECTIONS)
    themes = "".join(f'<button type="button" data-theme="{t["id"]}" aria-pressed="{str(t["id"] == "light").lower()}">'
                     f'{esc(S.THEME_SHORT[t["id"]])}</button>' for t in data["themes"])
    families = list(dict.fromkeys(f["family"] for v in views for f in v["type"]["faces"]))
    blocks = []
    for v in views:
        body = "".join([S.colour_section(v), S.type_section(v), S.scale_section(v), S.elevation_section(v),
                        S.density_section(v), reference_icons.section(v), reference_motion.section(v)])
        hidden = "" if v["identity"] == first else " hidden"
        blocks.append(f'<div class="ident" data-identity="{v["identity"]}"{hidden}>{body}</div>')
    motion = json.dumps({v["identity"]: v["motion"] for v in views}, ensure_ascii=False).replace("</", "<\\/")
    style = "\n".join([variables(v) + "\n" + motion_css(v) for v in views])
    slots = [i for i in data["identities"] if i not in built]
    slot_note = (f" Slots ({', '.join(slots)}) show in the switch, disabled, until their task builds them."
                 if slots else "")
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Kizuna design language v2: tokens reference</title>
<!-- Generated by docs/design/tokens.py from design-tokens.json; do not edit. -->
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="{esc(fonts_url(families))}">
<style>
{style}
{CSS}
</style>
</head>
<body class="t-light id-{first}">
{reference_icons.symbols(views)}
<div class="topbar"><div class="wrap"><a class="brand" href="#{first}">Kizuna</a>{identity_switch(data, built)}<nav>{nav}</nav>
<div class="themes" role="group" aria-label="Page theme">{themes}</div></div></div>
<div class="wrap" id="top">
<header class="hero"><h1>Design tokens v2</h1>
<p>Every token in <code>design-tokens.json</code> v{data['version']}, drawn per identity: colour in four themes,
type, space, size, radius, lines, elevation, density, icons and motion. The shared rules are
<code>docs/04-DESIGN-LANGUAGE.md</code>; each identity's values are its part
(<code>docs/04-identity-&lt;id&gt;.md</code>). This page is generated: change those and re-run
<code>tokens.py</code>.{slot_note}</p></header>
{''.join(blocks)}
</div>
<script type="application/json" id="motion-data">{motion}</script>
<script>{JS}</script>
</body>
</html>
"""


def shadow_problems(data, page):
    """The page's CSS shadows are the JSON layers reversed (top first), per identity and theme."""
    out, n = [], 0
    for ident, block in data["identities"].items():
        if block["status"] != "complete":
            continue
        for th in data["themes"]:
            m = re.search(rf"\.id-{ident}\.t-{th['id']}, [^{{]*\{{([^}}]*)\}}", page)
            css = dict(re.findall(r"--((?:shadow|ring)-[a-z0-9-]+): ([^;]*)", m.group(1))) if m else {}
            for t in block["elevation"]["tokens"]:
                layers = t["layers"][th["id"]]
                parts = [] if css.get(t["name"]) in (None, "none") else css[t["name"]].split(", ")
                # CSS lists the top layer first, and its blur is twice GPUI's blur radius.
                want = [f"{'inset ' if lay['inset'] else ''}{lay['offset_x']}px {lay['offset_y']}px "
                        f"{2 * lay['blur_radius']:g}px {lay['spread_radius']}px {lay['rgba']}" for lay in layers[::-1]]
                n += 1
                if parts != want:
                    out.append(f"design-language.html: {ident} {th['id']} {t['name']} is not the JSON reversed")
    return n, out
