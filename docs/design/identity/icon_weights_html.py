"""The sections of icon-weights.html (built by icon_weights.py)."""
import html

import icons
from icon_weights_data import BANDS, COMPARISON, IDENTITIES, SAMPLE, SUMMARY_ICONS, SUMMARY_SIZES, TABLER_BANDS

WEIGHT_ORDER = ["thin", "light", "regular", "bold", "duotone"]


def esc(s):
    return html.escape(str(s), quote=True)


def use(ref, size, cls="i"):
    return f'<svg class="{cls}" width="{size}" height="{size}" aria-hidden="true"><use href="#{ref}"/></svg>'


def px(weight, size):
    return f"{icons.line_text(weight, size)} px"


def tabler_ref(n, size):
    band = TABLER_BANDS[size]
    return f"t-{f'{band:g}'.replace('.', '_')}-{n}", band * size / 24


def strip(refs, size, text=None):
    out = []
    for ref in refs:
        out.append(use(ref, size) if ref else f'<span class="none" style="width:{size}px;height:{size}px">–</span>')
    if text:
        out.append(text)
    return f'<span class="strip">{"".join(out)}</span>'


def role_text(ident, size):
    role, fs, wt, face = ident["roles"][size]
    fam = f'font-family:"KZ {face}",monospace;' if face else ""
    return (f'<span class="txt" style="{fam}font-size:{fs:g}px;font-weight:{wt}">{esc(SAMPLE[role])}</span>', role,
            fs, wt, face)


# ------------------------------------------------------------------ header and summary

def header(prop, live):
    badges = "".join(f'<span class="badge">{esc(i["name"])}: {esc(prop[i["id"]])}</span>' for i in IDENTITIES)
    rows = "".join(f"<tr><td>{w}</td><td>{icons.LINE_UNITS[w]}/256</td>"
                   + "".join(f"<td>{icons.line_text(w, s)}</td>" for s in icons.SIZES) + "</tr>"
                   for w in WEIGHT_ORDER)
    tab = "".join(f"<td>{b * s / 24:.2f}</td>" for s, b in sorted(TABLER_BANDS.items()))
    return f"""<header><h1>Icon weights: Phosphor for every identity</h1>
<p class="lead">Kizuna's three identities share one icon library, Phosphor 2.1.1, and differ only in its weight. This
page is for choosing those weights before they are locked. Judge whether each identity's proposed weight reads as the
same weight as the text beside it, in <b>text-secondary</b> and in <b>text-muted</b> (resting icon buttons use muted,
so muted decides), on light and dark. <b>View it at 100 % on the display the app runs on</b>: on a 1× display a line
under one pixel turns grey rather than thin.</p>
<p>Proposed: {badges}. Marks (check, x, plus, minus, dots) use each identity's mark weight wherever they appear,
because their duotone tone is a box or bar behind the glyph; duotone's mark weight is regular. The mark weight is
proposed with the weight.</p>
<p><b>Line width.</b> Phosphor draws filled outlines whose line is fixed by the weight: on screen a line is
<i>units ÷ 256 × size</i>. Duotone exists only at regular's line weight (16/256) with a 0.2 tint behind it.</p>
<table class="facts"><tr><th>Weight</th><th>Units</th>{''.join(f'<th>{s} px</th>' for s in icons.SIZES)}</tr>{rows}
<tr class="ref"><td>Tabler bands (Washi, approved)</td><td>2 · 1.75 · 1.5 of 24</td>{tab}</tr></table>
<p><b>Risks.</b> Regular draws a 1.0 px line at 16 px, the line docs/04 v2.0 rejected as faint beside body text, and it
is 14–25 % thinner than Washi's approved Tabler lines at 12–20 px (equal at 24 and 32; bold is closest at 12–14). Light
is under one device pixel on 1× displays at every size up to 20 px, and thin up to 24. GPUI rasterises every icon at
twice its device size and samples it down, on every display. Duotone's tint is exact on macOS (Metal); on Linux and
Windows (wgpu) the contrast step lifts it to about 0.33 for dark icon colours: approximate, the final gamma value is
unverified until K10. {len(icons.DUOTONE_OWN)} of {len(icons.bundled())} glyphs draw a different foreground in duotone (closed carets and arrowheads, a smaller
check, a wedge for wifi-off). The glyphs fill about {live:.0%} of their box (measured over the comparison set).</p>
<p class="note">Fonts are Google Fonts' Latin woff2 subsets (from fontsource), not the pinned TTFs the app bundles;
titles are shown in the text face. Colours are each identity's D0 page (docs/design/identity/&lt;id&gt;.json).</p>
<p><button type="button" id="wgpu" aria-pressed="false">Show the Linux and Windows tint (light themes, about 0.33)
</button> <span class="note">approximate, contrast step only; unverified until K10</span></p></header>"""


def nearest(ident_id, prop, size):
    """The weight other than the proposed one whose line is closest to the identity's D0 icons."""
    target = TABLER_BANDS[size] * 256 / 24 if ident_id == "washi" else 16
    cands = [w for w in WEIGHT_ORDER if w != prop and not (w == "duotone" and prop == "regular")]
    return min(cands, key=lambda w: (abs(icons.LINE_UNITS[w] - target), w == "duotone"))


def summary(prop):
    head = "".join(f'<th colspan="2">{esc(i["name"])}</th>' for i in IDENTITIES)
    sub = "".join('<th>proposed</th><th>nearest to D0</th>' for _ in IDENTITIES)
    rows = []
    for s in SUMMARY_SIZES:
        cells = []
        for i in IDENTITIES:
            for w in (prop[i["id"]], nearest(i["id"], prop[i["id"]], s)):
                refs = [f"p-{w}-{n}" for n in SUMMARY_ICONS]
                cells.append(f'<td class="c-{i["id"]}-light t-light cell"><span class="w">{w} · {px(w, s)}</span>'
                             f'<span class="strip" style="color:var(--text-muted)">'
                             + "".join(use(r, s) for r in refs) + "</span></td>")
        rows.append(f"<tr><th>{s} px</th>{''.join(cells)}</tr>")
    return (f'<section id="summary"><h2>Summary</h2><p>Every icon in <b>text-muted</b> on each identity\'s light '
            f'app background. "Nearest to D0" is the other weight whose line is closest to the identity\'s D0 page '
            f'(Washi: the approved Tabler bands; Matsuri and Sumi: a 16/256 line).</p><div class="scroll">'
            f'<table class="sum"><tr><th></th>{head}</tr><tr><th></th>{sub}</tr>{"".join(rows)}</table></div></section>')


# ------------------------------------------------------------------ per identity

def d0_row(ident, size):
    if ident["d0_icons"] == "tabler":
        refs = [tabler_ref(n, size)[0] for n in COMPARISON]
        _, line = tabler_ref("hash", size)
        return f"D0 · Tabler {TABLER_BANDS[size]:g} · {line:.2f} px", refs
    if ident["d0_icons"] == "bootstrap":
        refs = [f"b-{n}" if n != "add-reaction" else None for n in COMPARISON]
        return "D0 · Bootstrap (filled)", refs
    return None, None


def band(ident, prop, size, theme):
    txt, role, fs, wt, face = role_text(ident, size)
    rows = []
    for w in WEIGHT_ORDER:
        refs = [f"p-{w}-{n}" for n in COMPARISON]
        cls = " prop" if w == prop else ""
        rows.append(f'<div class="row{cls}"><span class="lab">{w} · {px(w, size)}</span><span class="tones">'
                    f'<span style="color:var(--text-secondary)">{strip(refs, size, txt)}</span>'
                    f'<span style="color:var(--text-muted)">{strip(refs, size, txt)}</span></span></div>')
    label, refs = d0_row(ident, size)
    if label:
        rows.append(f'<div class="row d0"><span class="lab">{esc(label)}</span><span class="tones">'
                    f'<span style="color:var(--text-secondary)">{strip(refs, size, txt)}</span>'
                    f'<span style="color:var(--text-muted)">{strip(refs, size, txt)}</span></span></div>')
    if size == 16:
        refs = [f"p-{prop}-{n}" for n in COMPARISON]
        rows.append(f'<div class="row"><span class="lab">{prop} · text-disabled</span><span class="tones">'
                    f'<span style="color:var(--text-disabled)">{strip(refs, size, txt)}</span></span></div>')
    face_name = face or ident["face"]
    return (f'<div class="band"><h4>{size} px · beside <code>{role}</code> ({esc(face_name)} {fs:g} px, {wt})</h4>'
            + "".join(rows) + "</div>")


def context(ident, prop, theme):
    mark = icons.mark_weight(prop)
    p = lambda n, s, w=prop: use(f"p-{w}-{n}", s)  # noqa: E731

    def checkbox(w):
        return (f'<span class="cb on" style="color:var(--text-on-accent)">{p("check", 14, w)}</span>'
                f'<span class="cb"></span>')

    def menu(w):
        return (f'<span class="menu"><span class="mi">{p("check", 16, w)}Newest first</span>'
                f'<span class="mi"><span class="sp16"></span>Oldest first</span></span>')

    def chip(w):
        return f'<span class="chip">design<span class="cx">{p("x", 12, w)}</span></span>'

    def sent(w):
        return (f'<span class="sent"><span class="txt">Reading it now, thanks</span>'
                f'<span class="tl">{p("check", 14, w)}</span></span>')

    rule = (f'<div class="ctx-l"><b>Marks rule ({mark}):</b> {chip(mark)} {checkbox(mark)} {menu(mark)} {sent(mark)}'
            f'</div><div class="ctx-l"><b>Without ({prop}):</b> {chip(prop)} {checkbox(prop)} {menu(prop)} '
            f'{sent(prop)}</div>')
    btns = (f'<span class="ib">{p("bell", 18)}</span><span class="ib hov">{p("bell", 18)}</span>'
            f'<span class="tb"><span class="ib">{p("add-reaction", 18)}</span><span class="ib hov">'
            f'{p("reply", 18)}</span><span class="ib">{p("dots", 18, mark)}</span></span>')
    side = (f'<div class="side"><div class="sr">{p("hash", 16)}general</div>'
            f'<div class="sr sel">{p("hash", 16)}design-review</div>'
            f'<div class="sr un">{p("hash", 16)}launch-plan<span class="cnt">3</span></div>'
            f'<div class="sr">{p("lock", 16)}private-notes</div>'
            f'<div class="sr">{p("forum", 16)}ideas<span class="tl">{p("lock", 12)}</span>'
            f'<small>A: forum keeps its glyph, trailing lock</small></div>'
            f'<div class="sr">{p("hash", 16)}private-notes<span class="tl">{p("lock", 12)}</span>'
            f'<small>B: kind glyph and a trailing lock for both</small></div></div>')
    err = f'<div class="err">{p("alert-circle", 14)}Couldn\'t send. Try again.</div>'
    act = "".join(f'<span class="act">{p(n, s)}<span style="color:var(--accent-text)">{p(n, s, "fill")}</span></span>'
                  for n in icons.ACTIVE for s in (16, 18))
    return (f'<div class="ctx"><h4>In context</h4><p class="note">Control sizes and radii here are Washi\'s for '
            f'every column until D12 and D13 fill theirs; the last item of each marks row is the sent check beside '
            f'your message.</p><div class="ctx-l">{btns}</div>{rule}{side}{err}'
            f'<div class="ctx-l"><b>Active (fill) beside the outline:</b> {act}</div></div>')


def identity_block(ident, prop):
    themes = []
    for theme in ("light", "dark"):
        bands = "".join(band(ident, prop, s, theme) for s in BANDS)
        themes.append(f'<div class="panel c-{ident["id"]}-{theme} t-{theme}"><h3>{theme.title()}</h3>{bands}'
                      f'{context(ident, prop, theme)}</div>')
    return (f'<section id="{ident["id"]}"><h2>{esc(ident["name"])} <span class="kanji">{esc(ident["kanji"])}</span>'
            f'</h2><p>Proposed: <b>{esc(prop)}</b> (outlined). Text face {esc(ident["face"])}. D0 page today: '
            f'{esc(ident["d0_note"])}. Each band shows the strip in text-secondary, then text-muted, each followed by '
            f'the role that sits beside icons of that size.</p>{"".join(themes)}</section>')


def contact_sheet():
    rows = []
    for n, ph, fit, *_ in icons.MAPPING:
        cells = "".join(f"<td>{use(f'p-{w}-{n}', 16)}{use(f'p-{w}-{n}', 32)}</td>" for w in ("regular", "light", "duotone"))
        flag = " · duotone draws its own glyph" if n in icons.DUOTONE_OWN else ""
        rows.append(f"<tr><td><code>{n}</code></td><td><code>{ph}</code></td><td>{esc(fit)}{flag}</td>{cells}</tr>")
    return (f'<section id="sheet"><h2>Every icon ({len(icons.MAPPING)})</h2><p>Our name, the Phosphor glyph and its '
            f'fit, in regular, light and duotone at 16 and 32 px, so every fit claim in docs/04 §8.4 has been seen. '
            f'add-reaction is our own drawing (smiley-plus), approved by the owner on 2026-12-09.'
            f'</p><table class="sheet"><tr><th>Ours</th><th>Phosphor</th><th>Fit</th><th>Regular</th><th>Light</th>'
            f'<th>Duotone</th></tr>{"".join(rows)}</table></section>')


CSS = """
*{box-sizing:border-box}body{margin:0;font:15px/1.5 system-ui,sans-serif;color:#222;background:#f6f6f4}
header,section{max-width:1680px;margin:0 auto;padding:16px 24px}h1{font-size:28px;margin:8px 0}
h2{font-size:22px;margin:24px 0 8px}h3{margin:0 0 8px;font-size:15px}h4{margin:12px 0 4px;font-size:13px;font-weight:600}
.lead{font-size:16px}.note{color:#666;font-size:13px}.badge{display:inline-block;border:1px solid #888;border-radius:4px;
padding:0 6px;margin-right:6px}table{border-collapse:collapse}td,th{padding:4px 8px;text-align:left;vertical-align:middle}
.facts td,.facts th{border-bottom:1px solid #ddd;font-variant-numeric:tabular-nums}.facts .ref td{color:#555}
.scroll{overflow-x:auto}.sum th{font-size:13px}.cell{padding:8px}.cell .w{display:block;font-size:11px;color:var(--text-muted)}
.i{display:block;flex:none}.tone{opacity:var(--tone,0.2)}.wgpu .t-light{--tone:0.33}
.strip{display:flex;gap:8px;align-items:center}.none{display:flex;align-items:center;justify-content:center;color:#aaa;font-size:10px}
.panel{background:var(--bg-app);color:var(--text-primary);padding:16px;margin:12px 0;border-radius:8px;overflow-x:auto}
.panel h4{color:var(--text-muted);font-family:system-ui,sans-serif}.row{display:flex;align-items:center;gap:12px;
padding:4px 6px;border:1px solid transparent;border-radius:6px}.row.prop{border-color:var(--accent-solid)}
.lab{width:170px;flex:none;font:12px/1.3 ui-monospace,monospace;color:var(--text-muted)}.tones{display:flex;gap:28px}
.txt{white-space:nowrap;margin-left:4px}.ctx{margin-top:16px}.ctx-l{display:flex;align-items:center;gap:12px;margin:8px 0;
flex-wrap:wrap;font-size:13px}.ib{width:34px;height:34px;display:inline-flex;align-items:center;justify-content:center;
border-radius:8px;color:var(--text-muted)}.ib.hov{background:var(--bg-hover);color:var(--text-primary)}
.tb{display:inline-flex;background:var(--bg-raised);border:1px solid var(--border-subtle);border-radius:10px;padding:2px}
.chip{display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 6px 0 12px;border-radius:14px;
background:var(--bg-hover);color:var(--text-secondary);font-size:13px}.cx{color:var(--text-muted)}
.cb{width:18px;height:18px;border:1.5px solid var(--border-control);border-radius:4px;display:inline-flex;
align-items:center;justify-content:center}.cb.on{background:var(--accent-solid);border-color:var(--accent-solid)}
.menu{display:inline-flex;flex-direction:column;background:var(--bg-overlay);border:1px solid var(--border-subtle);
border-radius:10px;padding:4px}.mi{display:flex;gap:8px;align-items:center;padding:4px 10px;font-size:14px}
.sp16{width:16px}.side{background:var(--bg-sidebar);padding:8px;border-radius:8px;max-width:560px}
.sr{display:flex;align-items:center;gap:10px;height:32px;padding:0 10px;border-radius:8px;color:var(--text-secondary);
font-size:14.5px}.sr.sel{background:var(--bg-selected);color:var(--text-primary)}.sr.un{color:var(--text-primary);
font-weight:700}.sr small{color:var(--text-muted);font-size:11px;font-weight:400;margin-left:auto}
.tl{color:var(--text-muted)}.sent{display:inline-flex;align-items:center;gap:6px;font-size:15px}.cnt{margin-left:auto;background:var(--badge-bg);color:var(--badge-text);
border-radius:9px;min-width:18px;height:18px;font-size:11px;display:inline-flex;align-items:center;justify-content:center}
.err{display:flex;align-items:center;gap:6px;color:var(--danger-text);font-size:13.5px}.act{display:inline-flex;gap:6px;
color:var(--text-muted);margin-right:16px}.sheet td{border-bottom:1px solid #e4e4e0;font-size:13px}
.sheet td:nth-child(n+4){display:table-cell}.sheet td svg{display:inline-block;margin-right:8px;vertical-align:middle}
.kanji{font-weight:400;color:#777}button{font:inherit;padding:4px 10px}
"""
JS = """
var b = document.getElementById("wgpu");
b.addEventListener("click", function () {
  var on = document.body.classList.toggle("wgpu");
  b.setAttribute("aria-pressed", on ? "true" : "false");
});
"""


def page(symbols, fonts, themes, prop, live):
    nav = "".join(f'<a href="#{i["id"]}">{esc(i["name"])}</a> · ' for i in IDENTITIES)
    body = "".join(identity_block(i, prop[i["id"]]) for i in IDENTITIES)
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Kizuna icon weights: Phosphor for Matsuri, Washi and Sumi</title>
<!-- Generated by docs/design/identity/icon_weights.py; do not edit. No network at view time. -->
<style>
{fonts}
{themes}
{CSS}
</style>
</head>
<body>
{symbols}
{header(prop, live)}
<section><p><a href="#summary">Summary</a> · {nav}<a href="#sheet">Every icon</a></p></section>
{summary(prop)}
{body}
{contact_sheet()}
<script>{JS}</script>
</body>
</html>
"""
