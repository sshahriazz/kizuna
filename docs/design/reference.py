"""design-language.html: the v2 (Washi) reference page, built from design-tokens.json.

One file that opens from disk. Fonts come from Google Fonts for preview only (the
app bundles its own, §3.6); without a network the page falls back to system fonts.
"""
import html

from reference_css import CSS, FONTS
from reference_js import JS

THEME_SHORT = {"light": "Light", "dark": "Dark", "high-contrast-light": "HC light", "high-contrast-dark": "HC dark"}
HASH_ICON = ('<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round">'
             '<path d="M5 9h14M5 15h14M11 4 7 20M17 4l-4 16"/></svg>')


def esc(s):
    return html.escape(str(s), quote=True)


def css_shadow(layers):
    if not layers:
        return "none"
    return ", ".join(f"{'inset ' if lay['inset'] else ''}{lay['offset_x']}px {lay['offset_y']}px "
                     f"{lay['blur_radius'] * 2:g}px {lay['spread_radius']}px {lay['rgba']}" for lay in layers)


def val(v):
    """A token value as text: 8, or "y 12, x 14" for a value with parts."""
    return ", ".join(f"{k} {x:g}" for k, x in v.items()) if isinstance(v, dict) else f"{v:g}"


def px(v):
    return f"{v:g}px"


# ------------------------------------------------------------------ variables

def variables(data):
    fams = {f["id"]: f["family"] for f in data["type"]["families"]}
    root = [f"--font-text: \"{fams['text']}\", \"Figtree\", system-ui, sans-serif",
            "--font-title: \"Fraunces\", Georgia, serif",  # Google serves Fraunces at opsz 14 (§3.7)
            f"--font-code: \"{fams['code']}\", ui-monospace, monospace"]
    for g in ("space", "radius"):
        root += [f"--{t['name']}: {px(t['value'])}" for t in data[g]["tokens"] if isinstance(t["value"], (int, float))]
    out = [":root { " + "; ".join(root) + "; }"]
    shadows = {t["name"]: t["layers"] for t in data["elevation"]["tokens"]}
    for th in data["themes"]:
        tid = th["id"]
        vs = [f"--{t['name']}: {t['value'][tid]}" for t in data["color"]["tokens"]]
        vs += [f"--{n}: {css_shadow(layers[tid])}" for n, layers in shadows.items()]
        out.append(f".t-{tid} {{ " + "; ".join(vs) + "; color-scheme: " + th["base"] + "; }")
    roles = {t["name"]: t for t in data["type"]["tokens"]}
    for mode in ("comfortable", "compact"):
        vs = []
        for t in data["density"]["tokens"]:
            if isinstance(t[mode], (int, float)):
                short = t["name"].split("-", 1)[1]
                vs.append(f"--d-{short}: {px(t[mode])}")
        body = roles[next(x[mode] for x in data["density"]["type"] if x["what"] == "message-text")]
        vs += [f"--d-body-size: {px(body['size'])}", f"--d-body-lh: {px(body['line_height'])}"]
        out.append(f".dens-{mode} {{ " + "; ".join(vs) + "; }")
    return "\n".join(out)


def motion_css(data):
    m = data["motion"]
    loops = {lp["name"]: lp for lp in m["loops"]}
    dur = {d["name"]: d for d in m["durations"]}
    ease = {e["name"]: e["css"] for e in m["easings"]}
    dots, skel, spin = loops["typing-dots"], loops["skeleton"], loops["spinner"]
    lo, hi = dots["opacity"]
    a0, a1 = skel["alpha"]
    out = [f"@keyframes wave {{ 0%, 100% {{ opacity: {lo}; }} 50% {{ opacity: {hi}; }} }}",
           f".mo-typing.run i {{ animation: wave {dur[dots['period']]['in']}ms {ease[dots['easing']]} infinite; }}",
           f".mo-typing.still i {{ opacity: {dots['reduced']['opacity']}; }}"]
    out += [f".mo-typing.run i:nth-child({i + 1}) {{ animation-delay: {i * dots['stagger_ms']}ms; }}" for i in range(3)]
    out += [f"@keyframes pulse {{ 0%, 100% {{ opacity: {a0}; }} 50% {{ opacity: {a1}; }} }}",
            f".mo-skel.run i {{ animation: pulse {dur[skel['period']]['in']}ms {ease[skel['easing']]} infinite; }}",
            "@keyframes turn { to { transform: rotate(360deg); } }",
            f".mo-spin.run {{ animation: turn {dur[spin['period']]['in']}ms linear infinite; }}"]
    return "\n".join(out)


# ------------------------------------------------------------------ sections

def colour_section(data):
    themes = data["themes"]
    head = "".join(f"<th>{esc(THEME_SHORT[t['id']])}</th>" for t in themes)
    rows, group = [], None
    for t in data["color"]["tokens"]:
        if t["group"] != group:
            group = t["group"]
            rows.append(f'<tr class="grp"><td colspan="{len(themes) + 2}">{esc(group)}</td></tr>')
        cells = "".join(
            f'<td class="sw"><div class="t-{th["id"]}" style="background:var(--bg-app)"><i style="background:'
            f'{t["value"][th["id"]]}"></i></div><small>{t["value"][th["id"]]}</small></td>' for th in themes)
        rows.append(f"<tr><td><code>{esc(t['name'])}</code></td>{cells}<td class=\"use\">{esc(t['usage'])}</td></tr>")
    strips = []
    for name, sc in data["color"]["scales"].items():
        for base in ("light", "dark"):
            cells = "".join(f'<i title="{name} {i} {s["hex"]}" style="background:{s["hex"]}"></i>'
                            for i, s in enumerate(sc[base], 1))
            strips.append(f'<div class="strip"><span>{esc(name)} · {base}</span>{cells}</div>')
    c = data["color"]["contrast"]
    return f"""<section id="colour"><h2>Colour</h2>
<p class="lead">{len(data['color']['tokens'])} semantic tokens in four themes, straight from <code>palette.json</code>
(§2). Translucent tokens are shown over each theme's <code>bg-app</code>. Contrast: {c['pairs'] - c['failures']} of
{c['pairs']} pairs pass (<code>contrast-report.txt</code>).</p>
<div class="scroll-x"><table class="tbl"><thead><tr><th>Token</th>{head}<th>Use</th></tr></thead>
<tbody>{''.join(rows)}</tbody></table></div>
<h3>Scales (steps 1–12; for generators and this page, never for views)</h3>{''.join(strips)}</section>"""


def type_section(data):
    rows = []
    fam_css = {"Figtree": "var(--font-text)", "Fraunces 14pt": "var(--font-title)", "DM Mono": "var(--font-code)"}
    samples = {"display": "Welcome to Tea Circle", "title": "launch-plan", "heading": "Notifications",
               "code": "let reply = thread.latest()?;", "caption": "10:42 · 12 replies · 3.4 MB",
               "micro": "99+  ⌘K  10:42", "label": "design-review", "small": "Shared a file · 2.1 MB"}
    for t in data["type"]["tokens"]:
        feat = 'font-feature-settings:"tnum" 1;' if t["figures"] == "tabular" else ""
        style = (f"font-family:{fam_css[t['family']]};font-size:{px(t['size'])};line-height:{px(t['line_height'])};"
                 f"font-weight:{t['weight']};{feat}")
        extra = ", ".join(f"{k} {v}" for k, v in t.get("weights", {}).items())
        sample = samples.get(t["name"], "Shipped the onboarding flow. Feedback welcome, 3 days early.")
        rows.append(f'<div class="ramp-row"><div class="spec"><b>{esc(t["name"])}</b>{esc(t["family"])} · '
                    f'{t["size"]:g} / {t["line_height"]:g} · {t["weight"]}{" (" + esc(extra) + ")" if extra else ""}'
                    f' · {t["figures"]}</div><div style="{style}">{esc(sample)}</div></div>')
    return f"""<section id="type"><h2>Type</h2>
<p class="lead">Figtree for everything people read and type, Fraunces 14pt for the names of places, DM Mono for code
(§3). Previewed here with Google Fonts; tracking is 0 everywhere. Text size scales
{data['type']['scaling']['min']:.0%}–{data['type']['scaling']['max']:.0%}.</p>{''.join(rows)}</section>"""


def scale_section(data):
    space = [t for t in data["space"]["tokens"] if not t.get("density")]
    bars = "".join(f'<figure><i class="bar" style="width:{max(t["value"], 1)}px;height:{max(t["value"], 1)}px"></i>'
                   f'{esc(t["name"][6:])}<br>{t["value"]}</figure>' for t in space)
    sizes = [t for t in data["size"]["tokens"] if isinstance(t["value"], (int, float))
             and not t["name"].startswith(("size-avatar", "size-dialog", "size-sheet", "size-label", "size-field",
                                                "size-emoji-picker-"))]
    boxes = "".join(f'<figure><i class="box" style="display:block;width:{t["value"]}px;height:{t["value"]}px;'
                    f'border-radius:var(--radius-xs)"></i>{esc(t["name"][5:])}<br>{t["value"]}{" D" if t.get("density") else ""}'
                    f'</figure>' for t in sizes)
    avs = "".join(f'<figure><i class="av" style="display:block;width:{t["value"]}px;height:{t["value"]}px"></i>'
                  f'{t["value"]}</figure>' for t in data["size"]["tokens"] if t["name"][12:].isdigit())
    radii = "".join(f'<figure><i class="box" style="display:block;width:84px;height:64px;border-radius:{t["value"]}px">'
                    f'</i>{esc(t["name"])}<br>{t["value"]}</figure>' for t in data["radius"]["tokens"])
    table = "".join(f"<tr><td><code>{esc(t['name'])}</code></td><td class=\"num\">{esc(val(t['value']))}"
                    f"{' D' if t.get('density') else ''}</td><td class=\"use\">{esc(t['usage'])}</td></tr>"
                    for g in ("space", "size", "radius", "layout") for t in data[g]["tokens"])
    return f"""<section id="scales"><h2>Space, size and radius</h2>
<p class="lead">A 4-px grid with an 8-px rhythm; every fixed size is a token; the radius grows with the size of the
thing (§4–§5). <b>D</b> marks a density token (compact values in the density section).</p>
<h3>Space</h3><div class="scale">{bars}</div><h3>Sizes</h3><div class="scale">{boxes}</div>
<h3>Avatars</h3><div class="scale">{avs}</div><h3>Radii</h3><div class="scale">{radii}</div>
<details><summary>Every space, size, radius and layout token</summary><div class="scroll-x"><table class="tbl">
<thead><tr><th>Token</th><th>Value (px)</th><th>Use</th></tr></thead><tbody>{table}</tbody></table></div></details>
</section>"""


def elevation_section(data):
    e = data["elevation"]
    stages = []
    for th in data["themes"]:
        figs = []
        for lv in e["levels"]:
            surface = lv["surfaces"][0]
            edge = f"1px solid var(--{lv['edge'][th['id']]})" if lv["edge"] else "none"
            figs.append(f'<figure style="background:var(--{surface});border:{edge};box-shadow:var(--{lv["shadow"]})">'
                        f'<b>{lv["level"]} {esc(lv["name"])}</b><code>{esc(lv["shadow"])}</code><br>{esc(surface)}</figure>')
        figs.append('<figure style="background:var(--bg-raised);border:1px solid var(--border-subtle);'
                    'box-shadow:var(--shadow-button)"><b>button</b><code>shadow-button</code></figure>')
        figs.append('<figure style="background:var(--bg-raised);box-shadow:var(--ring-focus)"><b>focus</b>'
                    '<code>ring-focus</code></figure>')
        stages.append(f'<div class="stage t-{th["id"]}"><h4>{esc(th["name"])}</h4><div class="elev">{"".join(figs)}</div></div>')
    rows = []
    for t in e["tokens"]:
        for th in data["themes"]:
            layers = t["layers"][th["id"]]
            desc = " + ".join(f"{lay['role']} ({lay['offset_x']}, {lay['offset_y']}) · {lay['blur_radius']} · "
                              f"{lay['spread_radius']}{' inset' if lay['inset'] else ''} · {lay['color']} "
                              f"{lay['opacity']:.0%}" for lay in layers) or "none"
            rows.append(f"<tr><td><code>{esc(t['name'])}</code></td><td>{esc(THEME_SHORT[th['id']])}</td>"
                        f"<td>{esc(desc)}</td></tr>")
    return f"""<section id="depth"><h2>Elevation and shadows</h2>
<p class="lead">Paper on paper: a lighter sheet, a hairline edge and a soft, low, warm shadow from one light above
(§4.1). Values are GPUI's (blur = sigma); this page doubles the blur for CSS. Dark themes add the rim from level 2;
high contrast drops soft shadows for a <code>border-strong</code> edge and, from level 3, an outline.</p>
<div class="levels">{''.join(stages)}</div>
<details><summary>Every layer, per theme (GPUI BoxShadow: (x, y) · blur · spread)</summary><div class="scroll-x">
<table class="tbl"><thead><tr><th>Token</th><th>Theme</th><th>Layers</th></tr></thead><tbody>{''.join(rows)}</tbody>
</table></div></details></section>"""


def density_section(data):
    def mock(mode):
        rows = "".join(f'<div class="d-row{c}">{HASH_ICON}<span>{n}</span></div>'
                       for n, c in (("general", " unread"), ("design-review", " sel"), ("launch-plan", ""), ("random", "")))
        msgs = ('<div class="d-msg"><div class="d-av">AT</div><div><div class="d-name">Aiko Tanaka<time>10:42</time></div>'
                '<div class="d-text">The new onboarding copy is in the doc. Could someone read it before Friday?</div></div></div>'
                '<div class="d-msg hover"><div></div><div class="d-text">I left two notes on the second step.</div></div>'
                '<div class="d-msg new"><div class="d-av" style="background:var(--avatar-5)">MR</div><div><div class="d-name">'
                'Mateo Ruiz<time>10:47</time></div><div class="d-text">Reading it now.</div></div></div>')
        ctrls = ('<div class="d-ctrls"><span class="d-btn">Send</span><span class="d-chip">Unread</span>'
                 '<span class="d-react">👍 3</span></div>')
        return (f'<div><p class="frame-label"><b>{mode.title()}</b></p><div class="stage t-light dens-{mode}">'
                f'<div class="d-side"><div class="d-head">Channels</div>{rows}</div>'
                f'<div class="d-main">{msgs}{ctrls}</div></div></div>')
    rows = "".join(f"<tr><td><code>{esc(t['name'])}</code></td><td class=\"num\">{esc(val(t['comfortable']))}</td>"
                   f"<td class=\"num\">{esc(val(t['compact']))}</td><td class=\"use\">{esc(t['usage'])}</td></tr>"
                   for t in data["density"]["tokens"])
    rows += "".join(f"<tr><td>{esc(t['what'])}</td><td class=\"num\"><code>{esc(t['comfortable'])}</code></td>"
                    f"<td class=\"num\"><code>{esc(t['compact'])}</code></td><td class=\"use\">type role</td></tr>"
                    for t in data["density"]["type"])
    return f"""<section id="density"><h2>Density</h2>
<p class="lead">Comfortable is Washi's own spacing and the default; compact is Sumi's spacing worn by Washi. Only
space and size change (§6); shapes, colours, type families, shadows and motion stay.</p>
<div class="dens">{mock('comfortable')}{mock('compact')}</div>
<div class="scroll-x"><table class="tbl" style="margin-top:20px"><thead><tr><th>Token</th><th>Comfortable</th>
<th>Compact</th><th>Use</th></tr></thead><tbody>{rows}</tbody></table></div></section>"""


def render(data):
    from reference_motion import section as motion_section
    nav = "".join(f'<a href="#{i}">{t}</a>' for i, t in (("colour", "Colour"), ("type", "Type"), ("scales", "Space and size"),
                                                         ("depth", "Elevation"), ("density", "Density"), ("motion", "Motion")))
    themes = "".join(f'<button type="button" data-theme="{t["id"]}" aria-pressed="{str(t["id"] == "light").lower()}">'
                     f'{esc(THEME_SHORT[t["id"]])}</button>' for t in data["themes"])
    body = "".join([colour_section(data), type_section(data), scale_section(data), elevation_section(data),
                    density_section(data), motion_section(data)])
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Kizuna design language v2 (Washi): tokens reference</title>
<!-- Generated by docs/design/tokens.py from design-tokens.json; do not edit. -->
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="{esc(FONTS)}">
<style>
{variables(data)}
{CSS}
{motion_css(data)}
</style>
</head>
<body class="t-light">
<div class="topbar"><div class="wrap"><a class="brand" href="#top">Kizuna · Washi</a><nav>{nav}</nav>
<div class="themes" role="group" aria-label="Page theme">{themes}</div></div></div>
<div class="wrap" id="top">
<header class="hero"><h1>Design tokens v2</h1>
<p>Every token in <code>design-tokens.json</code> v{data['version']}, drawn: colour in four themes, type, space, size,
radius, elevation, density and motion. The source is <code>docs/04-DESIGN-LANGUAGE.md</code> and
<code>palette.json</code>; this page is generated, so change those and re-run <code>tokens.py</code>.</p></header>
{body}
</div>
<script>{JS}</script>
</body>
</html>
"""
