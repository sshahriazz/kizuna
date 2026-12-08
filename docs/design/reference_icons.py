"""design-language.html: the icons section (docs/04 §8; the weight is the identity part's
§8). Draws every bundled icon in the identity's weight from the upstream files in
docs/design/identity/src/icons/, the active set in fill and the marks in the mark weight,
and links the comparison page (identity/icon-weights.html).
"""
import html

import icon_files
import icons


def esc(s):
    return html.escape(str(s), quote=True)


def drawn(views):
    """weight -> the icon names the page draws in it."""
    out = {}
    for v in views:
        ic = v["icons"]
        out.setdefault(ic["weight"], set()).update(icons.bundled())
        out.setdefault(ic["mark_weight"], set()).update(icons.MARKS)
        out.setdefault(ic["active_weight"], set()).update(icons.ACTIVE)
    return out


def symbols(views):
    """One hidden <svg> with a symbol per (weight, icon) the page draws."""
    out = []
    for w, names in sorted(drawn(views).items()):
        for n in sorted(names):
            glyph = icon_files.load_phosphor(w, icons.PHOSPHOR[n])
            tone = ' class="tone"'
            paths = "".join(f'<path{tone if o else ""} d="{esc(d)}"/>' for d, o in glyph["layers"])
            out.append(f'<symbol id="p-{w}-{n}" viewBox="0 0 256 256">{paths}</symbol>')
    return '<svg width="0" height="0" style="position:absolute" aria-hidden="true">' + "".join(out) + "</svg>"


def use(weight, name, size):
    return (f'<svg width="{size}" height="{size}" fill="currentColor" aria-hidden="true">'
            f'<use href="#p-{weight}-{name}"/></svg>')


def section(v):
    ic = v["icons"]
    w, mark = ic["weight"], ic["mark_weight"]
    rows = []
    for e in ic["line_px"]:
        if isinstance(e["size"], dict):
            size = f"{e['size']['comfortable']:g} / {e['size']['compact']:g}"
            line = (f"{icons.line_text(w, e['size']['comfortable'])} / "
                    f"{icons.line_text(w, e['size']['compact'])}")
        else:
            size, line = f"{e['size']:g}", icons.line_text(w, e["size"])
        rows.append(f"<tr><td><code>{esc(e['name'])}</code></td><td class=\"num\">{size}</td>"
                    f"<td class=\"num\">{line}</td></tr>")
    grid = "".join(f'<figure>{use(w, n, 24)}{use(w, n, 16)}<span>{esc(n)}</span></figure>' for n in icons.bundled())
    active = "".join(f'<figure>{use(w, n, 20)}{use(icons.ACTIVE_WEIGHT, n, 20)}<span>{esc(n)}: off, on</span></figure>'
                     for n in icons.ACTIVE)
    marks = "".join(f'<figure>{use(mark, n, 16)}<span>{esc(n)}</span></figure>' for n in icons.MARKS)
    status = "proposed: the owner picks on the comparison page" if ic["status"] == "proposed" else ic["status"]
    return f"""<section id="icons-{v['identity']}"><h2>Icons</h2>
<p class="lead">One library for every identity, {esc(icons.LIBRARY['name'])} {esc(icons.LIBRARY['version'])}
({esc(icons.LIBRARY['licence'])}); an identity picks the weight (docs/04 §8; the identity part's §8). This identity:
<b>{esc(w)}</b> ({esc(status)}), marks in <b>{esc(mark)}</b> wherever they appear, the active set in
<b>{esc(ic['active_weight'])}</b>. A line is {ic['line_units']} / {ic['grid']} of the icon's size. Compare the
weights at every size on <a href="identity/icon-weights.html">the icon weights page</a>.</p>
<div class="scroll-x"><table class="tbl"><thead><tr><th>Size token</th><th>px</th><th>Line (px)</th></tr></thead>
<tbody>{''.join(rows)}</tbody></table></div>
<h3>Every bundled icon (24 and 16 px)</h3><div class="ico-grid">{grid}</div>
<h3>Active set (fill when on)</h3><div class="ico-grid">{active}</div>
<h3>Marks (in the mark weight)</h3><div class="ico-grid">{marks}</div></section>"""
