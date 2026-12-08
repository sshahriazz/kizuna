"""design-language.html: the colour, type, scale, elevation and density sections, drawn
from one identity's merged tokens (tokens_view.view). Values come from the data only;
the words name no identity, so every identity's sections read the same.
"""
import html

THEME_SHORT = {"light": "Light", "dark": "Dark", "high-contrast-light": "HC light", "high-contrast-dark": "HC dark"}
HASH_ICON = ('<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round">'
             '<path d="M5 9h14M5 15h14M11 4 7 20M17 4l-4 16"/></svg>')


def esc(s):
    return html.escape(str(s), quote=True)


def val(v):
    """A token value as text: 8, or "y 12, x 14" for a value with parts."""
    return ", ".join(f"{k} {x:g}" for k, x in v.items()) if isinstance(v, dict) else f"{v:g}"


def colour_section(v):
    themes = v["themes"]
    head = "".join(f"<th>{esc(THEME_SHORT[t['id']])}</th>" for t in themes)
    rows, group = [], None
    for t in v["color"]["tokens"]:
        if t["group"] != group:
            group = t["group"]
            rows.append(f'<tr class="grp"><td colspan="{len(themes) + 2}">{esc(group)}</td></tr>')
        cells = "".join(
            f'<td class="sw"><div class="t-{th["id"]}" style="background:var(--bg-app)"><i style="background:'
            f'{t["value"][th["id"]]}"></i></div><small>{t["value"][th["id"]]}</small></td>' for th in themes)
        rows.append(f"<tr><td><code>{esc(t['name'])}</code></td>{cells}<td class=\"use\">{esc(t['usage'])}</td></tr>")
    strips = []
    for name, sc in v["color"]["scales"].items():
        for base in ("light", "dark"):
            cells = "".join(f'<i title="{name} {i} {s["hex"]}" style="background:{s["hex"]}"></i>'
                            for i, s in enumerate(sc[base], 1))
            strips.append(f'<div class="strip"><span>{esc(name)} · {base}</span>{cells}</div>')
    c = v["color"]["contrast"]
    return f"""<section id="colour-{v['identity']}"><h2>Colour</h2>
<p class="lead">{len(v['color']['tokens'])} semantic tokens in four themes, straight from <code>palette.json</code>
(docs/04 §2; values in the identity part's §2). Translucent tokens are shown over each theme's <code>bg-app</code>.
Contrast: {c['pairs'] - c['failures']} of {c['pairs']} pairs pass (<code>contrast-report.txt</code>).</p>
<div class="scroll-x"><table class="tbl"><thead><tr><th>Token</th>{head}<th>Use</th></tr></thead>
<tbody>{''.join(rows)}</tbody></table></div>
<h3>Scales (steps 1–12; for generators and this page, never for views)</h3>{''.join(strips)}</section>"""


def type_section(v):
    rows = []
    samples = {"display": "Welcome to the team", "title": "launch-plan", "heading": "Notifications",
               "code": "let reply = thread.latest()?;", "caption": "10:42 · 12 replies · 3.4 MB",
               "micro": "99+  ⌘K  10:42", "label": "design-review", "small": "Shared a file · 2.1 MB"}
    for t in v["type"]["tokens"]:
        feat = 'font-feature-settings:"tnum" 1;' if t["figures"] == "tabular" else ""
        style = (f"font-family:var(--font-{t['face']});font-size:{t['size']:g}px;line-height:{t['line_height']:g}px;"
                 f"font-weight:{t['weight']};{feat}")
        extra = ", ".join(f"{k} {x}" for k, x in t.get("weights", {}).items())
        wish = f" · tracking wished {t['tracking_wish']:g} %" if t.get("tracking_wish") else ""
        sample = samples.get(t["name"], "Shipped the onboarding flow. Feedback welcome, 3 days early.")
        rows.append(f'<div class="ramp-row"><div class="spec"><b>{esc(t["name"])}</b>{esc(t["family"])} · '
                    f'{t["size"]:g} / {t["line_height"]:g} · {t["weight"]}{" (" + esc(extra) + ")" if extra else ""}'
                    f' · {t["figures"]}{esc(wish)}</div><div style="{style}">{esc(sample)}</div></div>')
    faces = "; ".join(f"the {f['id']} face is {esc(f['family'])}" for f in v["type"]["faces"])
    sc = v["type"]["scaling"]
    return f"""<section id="type-{v['identity']}"><h2>Type</h2>
<p class="lead">Roles are shared (docs/04 §3); {faces} (the identity part's §3). Previewed here with Google Fonts
where they serve the face; GPUI draws tracking 0 everywhere. Text size scales {sc['min']:.0%}–{sc['max']:.0%}.</p>
{''.join(rows)}</section>"""


def scale_section(v):
    space = [t for t in v["space"]["tokens"] if not t.get("density")]
    bars = "".join(f'<figure><i class="bar" style="width:{max(t["value"], 1)}px;height:{max(t["value"], 1)}px"></i>'
                   f'{esc(t["name"][6:])}<br>{t["value"]}</figure>' for t in space)
    sizes = [t for t in v["size"]["tokens"] if isinstance(t["value"], (int, float))
             and not t["name"].startswith(("size-avatar", "size-dialog", "size-sheet", "size-label", "size-field",
                                                "size-emoji-picker-"))]
    boxes = "".join(f'<figure><i class="box" style="display:block;width:{t["value"]}px;height:{t["value"]}px;'
                    f'border-radius:var(--radius-xs)"></i>{esc(t["name"][5:])}<br>{t["value"]}{" D" if t.get("density") else ""}'
                    f'</figure>' for t in sizes)
    avs = "".join(f'<figure><i class="av" style="display:block;width:{t["value"]}px;height:{t["value"]}px"></i>'
                  f'{t["value"]}</figure>' for t in v["size"]["tokens"] if t["name"][12:].isdigit())
    radii = "".join(f'<figure><i class="box" style="display:block;width:84px;height:64px;border-radius:{t["value"]}px">'
                    f'</i>{esc(t["name"])}<br>{t["value"]}</figure>' for t in v["radius"]["tokens"])
    lines = "".join(f"<tr><td><code>{esc(t['name'])}</code></td><td class=\"num\">{t['width']:g}</td>"
                    f"<td><span style=\"display:inline-block;width:64px;border-top:{t['width']:g}px solid "
                    f"var(--text-primary)\"></span></td><td>{esc(t['color'])}</td><td class=\"use\">{esc(t['usage'])}</td></tr>"
                    for t in v["line"]["tokens"])
    table = "".join(f"<tr><td><code>{esc(t['name'])}</code></td><td class=\"num\">{esc(val(t['value']))}"
                    f"{' D' if t.get('density') else ''}</td><td class=\"use\">{esc(t['usage'])}</td></tr>"
                    for g in ("space", "size", "radius", "layout") for t in v[g]["tokens"])
    return f"""<section id="scales-{v['identity']}"><h2>Space, size, radius and lines</h2>
<p class="lead">A 4-px grid with an 8-px rhythm; every fixed size is a token; the radius grows with the size of the
thing; every line width is a line token (docs/04 §4–§5). <b>D</b> marks a density token (compact values in the
density section).</p>
<h3>Space</h3><div class="scale">{bars}</div><h3>Sizes</h3><div class="scale">{boxes}</div>
<h3>Avatars</h3><div class="scale">{avs}</div><h3>Radii</h3><div class="scale">{radii}</div>
<h3>Lines</h3><div class="scroll-x"><table class="tbl"><thead><tr><th>Token</th><th>px</th><th></th><th>Colour</th>
<th>Use</th></tr></thead><tbody>{lines}</tbody></table></div>
<details><summary>Every space, size, radius and layout token</summary><div class="scroll-x"><table class="tbl">
<thead><tr><th>Token</th><th>Value (px)</th><th>Use</th></tr></thead><tbody>{table}</tbody></table></div></details>
</section>"""


def elevation_section(v):
    e = v["elevation"]
    stages = []
    for th in v["themes"]:
        figs = []
        for lv in e["levels"]:
            surface = lv["surfaces"][0]
            edge = f"var(--line-edge) solid var(--{lv['edge'][th['id']]})" if lv["edge"] else "none"
            figs.append(f'<figure style="background:var(--{surface});border:{edge};box-shadow:var(--{lv["shadow"]})">'
                        f'<b>{lv["level"]} {esc(lv["name"])}</b><code>{esc(lv["shadow"])}</code><br>{esc(surface)}</figure>')
        figs.append('<figure style="background:var(--bg-raised);border:var(--line-edge) solid var(--border-subtle);'
                    'box-shadow:var(--shadow-button)"><b>button</b><code>shadow-button</code></figure>')
        figs.append('<figure style="background:var(--bg-raised);box-shadow:var(--ring-focus)"><b>focus</b>'
                    '<code>ring-focus</code></figure>')
        stages.append(f'<div class="stage t-{th["id"]}"><h4>{esc(th["name"])}</h4><div class="elev">{"".join(figs)}</div></div>')
    rows = []
    for t in e["tokens"]:
        for th in v["themes"]:
            layers = t["layers"][th["id"]]
            desc = " + ".join(f"{lay['role']} ({lay['offset_x']}, {lay['offset_y']}) · {lay['blur_radius']} · "
                              f"{lay['spread_radius']}{' inset' if lay['inset'] else ''} · {lay['color']} "
                              f"{lay['opacity']:.0%}" for lay in layers) or "none"
            rows.append(f"<tr><td><code>{esc(t['name'])}</code></td><td>{esc(THEME_SHORT[th['id']])}</td>"
                        f"<td>{esc(desc)}</td></tr>")
    rim = e["rules"]["rim"]
    rim_text = (f"The rim is drawn from level {rim['from_level']} in the {', '.join(rim['themes'])} theme"
                if rim else "This identity has no rim")
    return f"""<section id="depth-{v['identity']}"><h2>Elevation and shadows</h2>
<p class="lead">Five levels, each a surface, an edge and a shadow (docs/04 §4.1; values in the identity part's §5).
Values are GPUI's (blur = sigma); this page doubles the blur for CSS and lists the layers top first, the reverse of
the JSON's paint order. {rim_text}; high contrast drops soft shadows for a <code>border-strong</code> edge and an
outline on overlays.</p>
<div class="levels">{''.join(stages)}</div>
<details><summary>Every layer, per theme, in paint order (GPUI BoxShadow: (x, y) · blur · spread)</summary>
<div class="scroll-x"><table class="tbl"><thead><tr><th>Token</th><th>Theme</th><th>Layers</th></tr></thead>
<tbody>{''.join(rows)}</tbody></table></div></details></section>"""


def density_section(v):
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
                   for t in v["density"]["tokens"])
    rows += "".join(f"<tr><td>{esc(t['what'])}</td><td class=\"num\"><code>{esc(t['comfortable'])}</code></td>"
                    f"<td class=\"num\"><code>{esc(t['compact'])}</code></td><td class=\"use\">type role</td></tr>"
                    for t in v["density"]["type"])
    return f"""<section id="density-{v['identity']}"><h2>Density</h2>
<p class="lead">Comfortable is the default; compact is the tighter spacing every identity offers. Only space and
size change (docs/04 §6); shapes, colours, type families, shadows and motion stay.</p>
<div class="dens">{mock('comfortable')}{mock('compact')}</div>
<div class="scroll-x"><table class="tbl" style="margin-top:20px"><thead><tr><th>Token</th><th>Comfortable</th>
<th>Compact</th><th>Use</th></tr></thead><tbody>{rows}</tbody></table></div></section>"""
