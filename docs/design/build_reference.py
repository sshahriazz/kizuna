#!/usr/bin/env python3
"""Build docs/design/design-language.html from docs/design/design-tokens.json.

The page is a self-contained visual reference of the Kizuna design language
(docs/04-DESIGN-LANGUAGE.md). Regenerate after any token change:

    python3 docs/design/build_reference.py
"""
import html
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
TOKENS = json.loads((HERE / "design-tokens.json").read_text())
THEMES = [t["id"] for t in TOKENS["color"]["themes"]]


def lum(hexc: str) -> float:
    r, g, b = (int(hexc[i:i + 2], 16) / 255 for i in (1, 3, 5))
    f = lambda c: c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)


def contrast(a: str, b: str) -> float:
    x, y = sorted((lum(a), lum(b)), reverse=True)
    return (x + 0.05) / (y + 0.05)


def value(token, theme):
    v = token["value"]
    return v if isinstance(v, str) else v.get(theme, v[THEMES[0]])


# Semantic tokens have a value per theme; scale steps have one value.
semantic = [t for t in TOKENS["color"]["tokens"] if isinstance(t["value"], dict)]
scales = {}
for t in TOKENS["color"]["tokens"]:
    head, _, step = t["name"].rpartition("-")
    if step.isdigit() and isinstance(t["value"], str):
        scales.setdefault(head, []).append((step, t["value"]))

# ── CSS variables per theme ────────────────────────────────────────────────
css_vars = []
for theme in THEMES:
    sel = ":root, [data-theme='light']" if theme == "light" else f"[data-theme='{theme}']"
    decl = [f"--{t['name']}: {value(t, theme)};" for t in semantic]
    decl += [f"--{t['name']}: {value(t, theme)};" for t in TOKENS["shadow"]["tokens"]]
    css_vars.append(f"{sel} {{ {' '.join(decl)} }}")
# follow the OS when no explicit choice is made
dark_decl = " ".join(f"--{t['name']}: {value(t, 'dark')};" for t in semantic + TOKENS["shadow"]["tokens"])
css_vars.append(f"@media (prefers-color-scheme: dark) {{ [data-theme='auto'] {{ {dark_decl} }} }}")
for fam in ("spacing", "radius", "duration", "easing", "layout"):
    css_vars.append(":root { " + " ".join(f"--{t['name']}: {t['value']};" for t in TOKENS[fam]["tokens"]) + " }")
css_vars.append(":root { --font-sans: %s; --font-mono: %s; }" % (TOKENS["type"]["families"]["sans"], TOKENS["type"]["families"]["mono"]))

# ── semantic token table with measured contrast ────────────────────────────
TEXT_ON = {"text-primary": "bg-app", "text-secondary": "bg-app", "text-muted": "bg-sidebar", "accent-text": "bg-app",
           "text-on-accent": "accent-solid", "mention-text": "mention-bg", "success-text": "bg-app",
           "warning-text": "bg-app", "danger-text": "bg-app", "text-on-danger": "danger-solid", "border-control": "bg-app", "focus-ring": "bg-app",
           "presence-online": "bg-sidebar", "presence-idle": "bg-sidebar", "presence-dnd": "bg-sidebar",
           "presence-offline": "bg-sidebar",
           **{f"avatar-{i}": "text-on-avatar" for i in range(1, 7)}}
by_name = {t["name"]: t for t in semantic}
rows = []
for t in semantic:
    cells = []
    for theme in THEMES:
        v = value(t, theme)
        ratio = ""
        if t["name"] in TEXT_ON:
            bg = value(by_name[TEXT_ON[t["name"]]], theme)
            ratio = f"<span class='ratio'>{contrast(v, bg):.1f}:1 on {TEXT_ON[t['name']]}</span>"
        cells.append(f"<td><span class='chip' style='background:{v}'></span><code>{v}</code>{ratio}</td>")
    rows.append(f"<tr><td><code>{t['name']}</code><div class='use'>{html.escape(t['usage'])}</div></td>{''.join(cells)}</tr>")
token_table = f"<table class='tokens'><thead><tr><th>Token</th>{''.join(f'<th>{t}</th>' for t in THEMES)}</tr></thead><tbody>{''.join(rows)}</tbody></table>"

scale_rows = "".join(
    f"<div class='scale'><div class='scale-name'>{name}</div>"
    + "".join(f"<div class='step' style='background:{v};color:{'#fff' if lum(v) < 0.25 else '#111'}'><b>{s}</b><span>{v}</span></div>" for s, v in steps)
    + "</div>"
    for name, steps in scales.items()
)

type_rows = "".join(
    f"<div class='type-row'><div class='type-meta'><code>{s['name']}</code><span>{s['fontSize']} / {s['lineHeight']} · {s['fontWeight']}</span><span class='use'>{html.escape(s['usage'])}</span></div>"
    f"<div style=\"font-family:var(--font-{g['family']});font-size:{s['fontSize']};line-height:{s['lineHeight']};font-weight:{s['fontWeight']}\">{html.escape(s['sample'])}</div></div>"
    for g in TOKENS["type"]["groups"] for s in g["styles"]
)

spacing_rows = "".join(
    f"<div class='space-row'><code>{t['name']}</code><span class='bar' style='width:{t['value']}'></span><span>{t['value']}</span><span class='use'>{html.escape(t['usage'])}</span></div>"
    for t in TOKENS["spacing"]["tokens"]
)
radius_rows = "".join(
    f"<div class='radius-box' style='border-radius:{t['value']}'><code>{t['name']}</code><span>{t['value']}</span></div>"
    for t in TOKENS["radius"]["tokens"]
)

PRESENCE = {
    "online": "<circle cx='12' cy='12' r='10' fill='var(--presence-online)'/>",
    "idle": "<mask id='m-idle'><rect width='24' height='24' fill='#fff'/><circle cx='6' cy='7' r='8' fill='#000'/></mask><circle cx='12' cy='12' r='10' fill='var(--presence-idle)' mask='url(#m-idle)'/>",
    "dnd": "<circle cx='12' cy='12' r='10' fill='var(--presence-dnd)'/><rect x='6' y='10' width='12' height='4' rx='2' fill='var(--bg-sidebar)'/>",
    "offline": "<circle cx='12' cy='12' r='8' fill='none' stroke='var(--presence-offline)' stroke-width='4'/>",
}
presence = "".join(f"<div class='presence-item'><svg width='24' height='24' viewBox='0 0 24 24'>{svg}</svg><span>{name}</span></div>" for name, svg in PRESENCE.items())

PAGE = f"""<!doctype html>
<html lang="en" data-theme="auto">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Kizuna Design Language</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;650;700&family=JetBrains+Mono:wght@400&display=swap" rel="stylesheet">
<style>
{chr(10).join(css_vars)}
* {{ box-sizing: border-box; }}
body {{ margin: 0; font-family: var(--font-sans); font-size: 14px; line-height: 20px; background: var(--bg-app); color: var(--text-primary);
  transition: background var(--duration-standard) cubic-bezier(.2,0,0,1), color var(--duration-standard) cubic-bezier(.2,0,0,1); }}
@media (prefers-reduced-motion: reduce) {{ body {{ transition: none; }} }}
header {{ position: sticky; top: 0; z-index: 5; display: flex; align-items: center; gap: var(--space-4); padding: var(--space-3) var(--space-8);
  background: var(--bg-sidebar); border-bottom: 1px solid var(--border-subtle); }}
header h1 {{ font-size: 16px; line-height: 22px; font-weight: 600; margin: 0; flex: 1; }}
header .seg {{ display: flex; gap: 2px; background: var(--bg-hover); padding: 2px; border-radius: var(--radius-md); }}
header .seg button {{ font: 500 12px/16px var(--font-sans); border: 0; background: transparent; color: var(--text-secondary); padding: var(--space-1-5) var(--space-3); border-radius: var(--radius-sm); cursor: pointer; }}
header .seg button[aria-pressed='true'] {{ background: var(--bg-app); color: var(--text-primary); box-shadow: var(--shadow-1); }}
main {{ max-width: 1120px; margin: 0 auto; padding: var(--space-8); }}
section {{ margin-bottom: var(--space-12); }}
h2 {{ font-size: 20px; line-height: 26px; font-weight: 600; margin: 0 0 var(--space-2); }}
.lede {{ color: var(--text-secondary); margin: 0 0 var(--space-6); max-width: 720px; }}
code {{ font-family: var(--font-mono); font-size: 12px; }}
.use {{ color: var(--text-muted); font-size: 12px; line-height: 16px; }}
:focus-visible {{ outline: none; box-shadow: var(--glow-focus); }}
/* tokens */
table.tokens {{ width: 100%; border-collapse: collapse; font-size: 13px; }}
table.tokens th {{ text-align: left; font: 600 12px/16px var(--font-sans); color: var(--text-muted); padding: var(--space-2); border-bottom: 1px solid var(--border-strong); }}
table.tokens td {{ padding: var(--space-2); border-bottom: 1px solid var(--border-subtle); vertical-align: top; }}
.chip {{ display: inline-block; width: 16px; height: 16px; border-radius: var(--radius-sm); vertical-align: -3px; margin-right: var(--space-2); border: 1px solid var(--border-subtle); }}
.ratio {{ display: block; color: var(--success-text); font-size: 11px; margin-top: 2px; }}
.scale {{ display: grid; grid-template-columns: 80px repeat(11, 1fr); gap: 4px; margin-bottom: 4px; align-items: stretch; }}
.scale-name {{ font-weight: 600; font-size: 12px; align-self: center; }}
.step {{ border-radius: var(--radius-sm); padding: 6px; font-size: 10px; line-height: 13px; min-height: 44px; display: flex; flex-direction: column; justify-content: space-between; }}
.type-row {{ display: grid; grid-template-columns: 260px 1fr; gap: var(--space-4); padding: var(--space-3) 0; border-bottom: 1px solid var(--border-subtle); align-items: baseline; }}
.type-meta {{ display: flex; flex-direction: column; gap: 2px; font-size: 12px; color: var(--text-secondary); }}
.space-row {{ display: grid; grid-template-columns: 90px 70px 50px 1fr; gap: var(--space-3); align-items: center; padding: 4px 0; }}
.bar {{ height: 12px; background: var(--accent-solid); border-radius: 2px; display: block; min-width: 1px; }}
.radii {{ display: flex; gap: var(--space-4); flex-wrap: wrap; }}
.radius-box {{ width: 120px; height: 72px; background: var(--accent-subtle); border: 1px solid var(--border-strong); display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; font-size: 12px; }}
.row {{ display: flex; gap: var(--space-3); flex-wrap: wrap; align-items: center; margin-bottom: var(--space-4); }}
/* components */
.btn {{ height: 32px; padding: 0 var(--space-3); border-radius: var(--radius-md); font: 600 14px/20px var(--font-sans); border: 1px solid transparent; cursor: pointer;
  transition: background var(--duration-instant) cubic-bezier(.2,0,0,1); }}
.btn-primary {{ background: var(--accent-solid); color: var(--text-on-accent); }}
.btn-primary:hover {{ background: var(--accent-solid-hover); }}
.btn-secondary {{ background: var(--bg-hover); color: var(--text-primary); }}
.btn-ghost {{ background: transparent; color: var(--text-primary); }}
.btn-ghost:hover {{ background: var(--bg-hover); }}
.btn-danger {{ background: var(--danger); color: #fff; }}
.btn[disabled] {{ opacity: .4; cursor: not-allowed; }}
.input {{ height: 32px; width: 280px; padding: 0 var(--space-3); border-radius: var(--radius-md); border: 1px solid var(--border-control); background: var(--bg-sunken); color: var(--text-primary); font: 400 14px/20px var(--font-sans); }}
.input:focus {{ outline: none; box-shadow: var(--glow-focus); }}
.input.error {{ border-color: var(--danger); }}
.err {{ color: var(--danger-text); font-size: 12px; }}
.pill {{ display: inline-flex; align-items: center; justify-content: center; min-width: 18px; height: 18px; padding: 0 5px; border-radius: 9999px; background: var(--accent-solid); color: var(--text-on-accent); font: 600 11px/14px var(--font-sans); font-variant-numeric: tabular-nums; }}
.presence-item {{ display: flex; align-items: center; gap: var(--space-2); font-size: 13px; }}
/* app shell */
.shell {{ display: grid; grid-template-columns: var(--layout-rail) 240px 1fr; height: 440px; border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); overflow: hidden; }}
.rail {{ background: var(--bg-rail); display: flex; flex-direction: column; align-items: center; gap: var(--space-2); padding: var(--space-3) 0; position: relative; }}
.ws {{ width: 40px; height: 40px; border-radius: var(--radius-lg); display: flex; align-items: center; justify-content: center; font-weight: 700; color: #fff; position: relative; }}
.ws.active::before {{ content: ""; position: absolute; left: -12px; width: 4px; height: 24px; border-radius: 2px; background: var(--accent-solid); }}
.side {{ background: var(--bg-sidebar); border-right: 1px solid var(--border-subtle); padding: var(--space-3) var(--space-2); font-size: 13px; line-height: 18px; }}
.side h4 {{ margin: var(--space-3) var(--space-2) var(--space-1); font: 600 12px/16px var(--font-sans); color: var(--text-muted); }}
.srow {{ height: 32px; display: flex; align-items: center; gap: var(--space-2); padding: 0 var(--space-2); border-radius: var(--radius-md); color: var(--text-secondary); }}
.srow:hover {{ background: var(--bg-hover); }}
.srow.unread {{ color: var(--text-primary); font-weight: 600; }}
.srow.selected {{ background: var(--bg-selected); color: var(--text-primary); }}
.srow.muted {{ color: var(--text-muted); }}
.srow .grow {{ flex: 1; }}
.mainpane {{ display: flex; flex-direction: column; background: var(--bg-app); min-width: 0; }}
.chead {{ height: var(--layout-header); border-bottom: 1px solid var(--border-subtle); display: flex; align-items: center; gap: var(--space-3); padding: 0 var(--space-4); }}
.chead b {{ font-size: 16px; }} .chead span {{ color: var(--text-muted); font-size: 13px; }}
.banner {{ background: var(--warning); color: #1a1300; font: 500 12px/16px var(--font-sans); padding: var(--space-1) var(--space-4); }}
.msgs {{ flex: 1; overflow: hidden; padding: var(--space-4); display: flex; flex-direction: column; gap: var(--space-4); }}
.msg {{ display: grid; grid-template-columns: 36px 1fr; gap: var(--space-3); padding: var(--space-1) var(--space-2); border-radius: var(--radius-md); position: relative; }}
.msg:hover {{ background: var(--bg-hover); }}
.msg.mention {{ background: var(--mention-bg); box-shadow: inset 2px 0 0 var(--accent-solid); }}
.msg .who {{ font-weight: 600; }} .msg .time {{ color: var(--text-muted); font-size: 12px; font-variant-numeric: tabular-nums; margin-left: var(--space-2); font-weight: 500; }}
.at {{ color: var(--mention-text); font-weight: 600; }}
.av {{ width: 36px; height: 36px; border-radius: 9999px; display: flex; align-items: center; justify-content: center; color: #fff; font-weight: 600; font-size: 13px; position: relative; }}
.av .dot {{ position: absolute; right: -2px; bottom: -2px; }}
pre.code {{ margin: var(--space-2) 0 0; background: var(--bg-sunken); border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); padding: var(--space-3); font: 400 13px/20px var(--font-mono); }}
.composer {{ margin: 0 var(--space-4) var(--space-4); min-height: 44px; border: 1px solid var(--border-control); border-radius: var(--radius-lg); background: var(--bg-sunken); display: flex; align-items: center; padding: 0 var(--space-3); color: var(--text-muted); }}
.toast {{ display: inline-flex; gap: var(--space-3); align-items: center; background: var(--bg-raised); border: 1px solid var(--border-subtle); box-shadow: var(--shadow-1); border-radius: var(--radius-lg); padding: var(--space-3) var(--space-4); max-width: 360px; }}
.toast a {{ color: var(--accent-text); font-weight: 600; text-decoration: none; }}
/*EXTRA_CSS*/
ul.principles {{ margin: 0; padding-left: 18px; color: var(--text-secondary); max-width: 780px; }}
ul.principles li {{ margin-bottom: var(--space-2); }} ul.principles b {{ color: var(--text-primary); }}
</style>
</head>
<body>
<header>
  <h1>Kizuna Design Language <span class="use">· calm &amp; focused · indigo · follows the OS</span></h1>
  <div class="seg" role="group" aria-label="Theme">
    <button data-set="auto" aria-pressed="true">Follow OS</button>
    <button data-set="light" aria-pressed="false">Light</button>
    <button data-set="dark" aria-pressed="false">Dark</button>
    <button data-set="high-contrast" aria-pressed="false">High contrast</button>
  </div>
</header>
<main>
<section>
  <h2>Principles</h2>
  <p class="lede">Generated from <code>docs/design/design-tokens.json</code>. Full rationale: <code>docs/04-DESIGN-LANGUAGE.md</code>.</p>
  <ul class="principles">
    <li><b>Conversation first.</b> Neutral chrome, one accent; the most saturated thing on screen is something you need to act on.</li>
    <li><b>Calm by default, loud on purpose.</b> Nothing blinks, bounces or pulses for attention.</li>
    <li><b>One accent.</b> Indigo means "interactive / you / needs you". Status colours are only for status.</li>
    <li><b>Fast to scan.</b> Hierarchy from weight and colour, a 4-px grid, tabular numbers.</li>
    <li><b>Keyboard-first.</b> Visible focus everywhere; targets at least 24 × 24 px.</li>
    <li><b>Never colour alone.</b> Presence, unread and errors pair colour with shape or text.</li>
  </ul>
</section>

<section>
  <h2>In context</h2>
  <p class="lede">The language composed: rail, sidebar (unread, selected, muted), a reconnecting banner, a message mentioning you, code, and the composer. Switch themes above.</p>
  <div class="shell">
    <div class="rail">
      <div class="ws active" style="background:var(--accent-solid)">K</div>
      <div class="ws" style="background:#3a7d5c">D</div>
      <div class="ws" style="background:#8a5a1f">O</div>
    </div>
    <div class="side">
      <h4>Channels</h4>
      <div class="srow unread"># <span class="grow">announcements</span></div>
      <div class="srow selected"># <span class="grow">design-review</span></div>
      <div class="srow unread"># <span class="grow">engineering</span><span class="pill">3</span></div>
      <div class="srow"># <span class="grow">random</span></div>
      <div class="srow muted"># <span class="grow">ci-alerts</span></div>
      <h4>Direct messages</h4>
      <div class="srow"><svg width="10" height="10" viewBox="0 0 24 24">{PRESENCE['online']}</svg><span class="grow">Aiko Tanaka</span></div>
      <div class="srow"><svg width="10" height="10" viewBox="0 0 24 24">{PRESENCE['dnd']}</svg><span class="grow">Mei Chen</span></div>
    </div>
    <div class="mainpane">
      <div class="chead"><b># design-review</b><span>Tokens, components and screens before they ship</span></div>
      <div class="banner">Reconnecting… messages are shown from cache and will sync automatically.</div>
      <div class="msgs">
        <div class="msg"><div class="av" style="background:#5b5ee3">AT<svg class="dot" width="12" height="12" viewBox="0 0 24 24"><circle cx="12" cy="12" r="12" fill="var(--bg-app)"/>{PRESENCE['online']}</svg></div>
          <div><span class="who">Aiko Tanaka</span><span class="time">10:42 AM</span><div>Pushed the design tokens. Contrast is checked in all three themes.</div>
          <pre class="code">just doctor</pre></div></div>
        <div class="msg mention"><div class="av" style="background:#3a7d5c">MC</div>
          <div><span class="who">Mei Chen</span><span class="time">10:44 AM</span><div><span class="at">@you</span> can you review the sidebar density before Friday?</div></div></div>
      </div>
      <div class="composer">Message #design-review</div>
    </div>
  </div>
</section>

<section>
  <h2>Components</h2>
  <p class="lede">Buttons: primary, secondary, ghost, danger, disabled. Tab to see the focus ring.</p>
  <div class="row"><button class="btn btn-primary">Create channel</button><button class="btn btn-secondary">Invite people</button><button class="btn btn-ghost">Cancel</button><button class="btn btn-danger">Delete channel</button><button class="btn btn-primary" disabled>Saving…</button></div>
  <div class="row"><input class="input" placeholder="Search messages"><span><input class="input error" value="ab"><div class="err">Username must be at least 3 characters.</div></span></div>
  <div class="row"><span class="pill">3</span><span class="pill">12</span><span class="pill">99+</span>{presence}</div>
  <div class="row"><div class="toast">Couldn't send your message. <a href="#">Retry</a></div></div>
</section>

<!--EXTRA_HTML-->
<section><h2>Colour: semantic tokens</h2><p class="lede">UI uses only these names; themes swap the values. Ratios are measured (WCAG 2.2: text ≥ 4.5:1, shapes ≥ 3:1; high contrast ≥ 7:1 / 4.5:1).</p>{token_table}</section>
<section><h2>Colour: scales (OKLCH)</h2><p class="lede">Perceptually even steps; neutrals carry a faint indigo tint. Build semantic tokens from these, never use them directly in views.</p>{scale_rows}</section>
<section><h2>Typography</h2><p class="lede">Inter for UI, JetBrains Mono for code (both SIL OFL, bundled in the app). Hierarchy from weight and colour first.</p>{type_rows}</section>
<section><h2>Spacing</h2><p class="lede">{html.escape(TOKENS['spacing']['note'])}</p>{spacing_rows}</section>
<section><h2>Radius</h2><p class="lede">{html.escape(TOKENS['radius']['note'])}</p><div class="radii">{radius_rows}</div></section>
</main>
<script>
const root = document.documentElement;
const saved = localStorage.getItem('kizuna-theme') || 'auto';
function apply(theme) {{
  root.dataset.theme = theme;
  document.querySelectorAll('[data-set]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.set === theme)));
  localStorage.setItem('kizuna-theme', theme);
}}
document.querySelectorAll('[data-set]').forEach(b => b.addEventListener('click', () => apply(b.dataset.set)));
apply(saved);
</script>
</body>
</html>
"""


# ── springs: simulate GPUI SpringConfig and export as CSS linear() ─────────
def spring_curve(k, c, m, dt=1 / 600, eps=0.0015, settle_frames=60):
    x, v, t, pts, still = 0.0, 0.0, 0.0, [], 0
    while t < 3.0:
        a = (-k * (x - 1.0) - c * v) / m
        v += a * dt
        x += v * dt
        t += dt
        pts.append((t, x))
        still = still + 1 if abs(x - 1) < eps and abs(v) < eps * 10 else 0
        if still > settle_frames:
            break
    dur = pts[-1][0]
    step = max(1, len(pts) // 60)
    samples = [0.0] + [round(y, 4) for _, y in pts[step - 1::step]] + [1.0]
    return dur, samples

springs = {}
for tok in TOKENS["spring"]["tokens"]:
    k, c, m = (float(x) for x in tok["value"].split())
    dur, samples = spring_curve(k, c, m)
    springs[tok["name"]] = (dur, samples, tok["usage"], tok["value"])
spring_css = ":root { " + " ".join(
    f"--{n}: linear({', '.join(str(v) for v in s_)}); --{n}-dur: {int(d * 1000)}ms;" for n, (d, s_, _, _) in springs.items()) + " }"

def curve_svg(samples, w=160, h=64, overshoot=True):
    lo, hi = min(min(samples), 0), max(max(samples), 1)
    pad = 6
    pts = " ".join(f"{pad + i * (w - 2 * pad) / (len(samples) - 1):.1f},{h - pad - (y - lo) / (hi - lo) * (h - 2 * pad):.1f}" for i, y in enumerate(samples))
    one = h - pad - (1 - lo) / (hi - lo) * (h - 2 * pad)
    return (f"<svg width='{w}' height='{h}' viewBox='0 0 {w} {h}' class='curve'><line x1='{pad}' x2='{w - pad}' y1='{one:.1f}' y2='{one:.1f}' class='guide'/>"
            f"<polyline points='{pts}' class='trace'/></svg>")

def bezier_samples(x1, y1, x2, y2, n=60):
    out = []
    for i in range(n + 1):
        tx = i / n
        lo_, hi_ = 0.0, 1.0
        for _ in range(40):                      # solve x(t) = tx by bisection
            t = (lo_ + hi_) / 2
            x = 3 * (1 - t) ** 2 * t * x1 + 3 * (1 - t) * t ** 2 * x2 + t ** 3
            lo_, hi_ = (t, hi_) if x < tx else (lo_, t)
        out.append(3 * (1 - t) ** 2 * t * y1 + 3 * (1 - t) * t ** 2 * y2 + t ** 3)
    return out

ease_cards = ""
for tok in TOKENS["easing"]["tokens"]:
    if tok["value"] == "linear":
        smp = [i / 60 for i in range(61)]
    else:
        nums = [float(x) for x in tok["value"][tok["value"].index("(") + 1:-1].split(",")]
        smp = bezier_samples(*nums)
    ease_cards += f"<div class='curve-card'>{curve_svg(smp)}<code>{tok['name']}</code><span class='use'>{html.escape(tok['usage'])}</span></div>"
spring_cards = "".join(
    f"<div class='curve-card'>{curve_svg(s_)}<code>{n}</code><span class='mono-sm'>k,c,m = {v.replace(' ', ', ')} · settles ≈ {int(d * 1000)} ms</span><span class='use'>{html.escape(u)}</span></div>"
    for n, (d, s_, u, v) in springs.items())
dur_rows = "".join(
    f"<div class='dur-row'><code>{t['name']}</code><span class='dur-track'><span class='dur-dot' style='--d:{t['value']}'></span></span><span>{t['value']}</span><span class='use'>{html.escape(t['usage'])}</span></div>"
    for t in TOKENS["duration"]["tokens"])
levels = "".join(
    f"<div class='lvl' style='box-shadow:var(--{t['name']})'><b>Level {i}</b><code>{t['name']}</code><span class='use'>{html.escape(t['usage'].split(':', 1)[-1].strip())}</span></div>"
    for i, t in enumerate(TOKENS["shadow"]["tokens"][:6]))

EXTRA_CSS = spring_css + """
/* depth */
.levels { display: grid; grid-template-columns: repeat(6, 1fr); gap: var(--space-6); padding: var(--space-8) var(--space-6); background: var(--bg-app); border-radius: var(--radius-xl); }
.lvl { background: var(--bg-raised); border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); padding: var(--space-4); min-height: 120px; display: flex; flex-direction: column; gap: var(--space-1); }
[data-theme='dark'] .lvl:nth-child(n+2), [data-theme='high-contrast'] .lvl:nth-child(n+2) { background: var(--bg-overlay); }
.lvl:first-child { background: var(--bg-app); }
.materials { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--space-6); margin-top: var(--space-6); }
.mat { border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); padding: var(--space-4); display: flex; flex-direction: column; gap: var(--space-3); align-items: flex-start; }
.btn-primary { box-shadow: var(--shadow-button); transition: background var(--duration-instant) var(--ease-standard), box-shadow var(--duration-instant) var(--ease-standard), transform var(--spring-snappy-dur) var(--spring-snappy); }
.btn-primary:active, .btn-primary.is-pressed { box-shadow: var(--shadow-pressed); transform: translateY(1px); background: var(--accent-solid-hover); }
.input:focus, .focus-demo { outline: none; box-shadow: var(--glow-focus); }
.card { background: var(--bg-raised); border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); padding: var(--space-3) var(--space-4); box-shadow: var(--shadow-1);
  transition: box-shadow var(--duration-fast) var(--ease-standard), transform var(--duration-fast) var(--ease-standard); cursor: pointer; width: 100%; }
.card:hover { box-shadow: var(--shadow-2); transform: translateY(-1px); }
.vibrancy { position: relative; height: 120px; width: 100%; border-radius: var(--radius-lg); overflow: hidden;
  background: radial-gradient(circle at 20% 30%, #f9a8d4, transparent 55%), radial-gradient(circle at 80% 70%, #93c5fd, transparent 55%), radial-gradient(circle at 60% 20%, #fcd34d, transparent 50%), #64748b; }
.vibrancy .glass { position: absolute; inset: 0 55% 0 0; background: var(--bg-sidebar-translucent); backdrop-filter: blur(24px) saturate(160%); -webkit-backdrop-filter: blur(24px) saturate(160%); border-right: 1px solid var(--border-subtle); padding: var(--space-3); font-size: 12px; }
/* motion */
.curves { display: grid; grid-template-columns: repeat(4, 1fr); gap: var(--space-4); margin-bottom: var(--space-6); }
.curve-card { border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); padding: var(--space-3); display: flex; flex-direction: column; gap: 4px; }
.curve .guide { stroke: var(--border-strong); stroke-dasharray: 3 3; } .curve .trace { fill: none; stroke: var(--accent-solid); stroke-width: 2; }
.mono-sm { font: 400 11px/14px var(--font-mono); color: var(--text-secondary); }
.dur-row { display: grid; grid-template-columns: 150px 220px 70px 1fr; gap: var(--space-3); align-items: center; padding: 4px 0; }
.dur-track { height: 6px; background: var(--bg-hover); border-radius: 9999px; position: relative; overflow: hidden; }
.dur-dot { position: absolute; left: 0; top: 0; height: 6px; width: 24px; border-radius: 9999px; background: var(--accent-solid); animation: travel calc(var(--d) * 4) var(--ease-standard) infinite alternate; }
@keyframes travel { to { left: calc(100% - 24px); } }
.demos { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--space-4); }
.demo { border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); padding: var(--space-4); display: flex; flex-direction: column; gap: var(--space-3); min-height: 190px; position: relative; overflow: hidden; background: var(--bg-app); }
.demo h3 { margin: 0; font: 600 14px/20px var(--font-sans); } .demo .stage { flex: 1; position: relative; display: flex; flex-direction: column; justify-content: flex-end; gap: var(--space-2); }
.demo .play { align-self: flex-start; }
.bubble { background: var(--bg-raised); border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); padding: var(--space-2) var(--space-3); box-shadow: var(--shadow-1); font-size: 13px; }
.sending { opacity: .6; } .sent { opacity: 1; transition: opacity var(--duration-base) var(--ease-standard); }
.arrive { animation: arrive var(--duration-fast) var(--ease-enter) both; } @keyframes arrive { from { opacity: 0; transform: translateY(4px); } }
.reaction { display: inline-flex; align-items: center; gap: 6px; border: 1px solid var(--accent-solid); background: var(--accent-subtle); color: var(--accent-text); border-radius: 9999px; padding: 2px 10px; font-weight: 600; align-self: flex-start; }
.reaction .emoji { display: inline-block; } .pop .emoji { animation: pop var(--spring-bouncy-dur) var(--spring-bouncy) both; }
@keyframes pop { from { transform: scale(.6); } to { transform: scale(1); } }
.roll { display: inline-block; animation: roll var(--duration-fast) var(--ease-enter) both; } @keyframes roll { from { opacity: 0; transform: translateY(8px); } }
.typing { display: inline-flex; gap: 4px; align-items: center; color: var(--text-muted); font-size: 12px; }
.typing i { width: 6px; height: 6px; border-radius: 9999px; background: var(--text-muted); animation: wave var(--duration-loop) var(--ease-standard) infinite; }
.typing i:nth-child(2) { animation-delay: 150ms; } .typing i:nth-child(3) { animation-delay: 300ms; }
@keyframes wave { 0%, 60%, 100% { opacity: .3; transform: translateY(0); } 30% { opacity: 1; transform: translateY(-2px); } }
.pill.appear { animation: grow var(--spring-bouncy-dur) var(--spring-bouncy) both; } @keyframes grow { from { transform: scale(0); } to { transform: scale(1); } }
.menu { position: absolute; left: 0; bottom: 40px; width: 180px; background: var(--bg-overlay); border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); box-shadow: var(--shadow-3); padding: 4px; opacity: 0; transform: translateY(4px); pointer-events: none;
  transition: opacity var(--duration-instant) var(--ease-exit), transform var(--duration-instant) var(--ease-exit); }
.menu.open { opacity: 1; transform: none; pointer-events: auto; transition: opacity var(--duration-fast) var(--ease-enter), transform var(--duration-fast) var(--ease-enter); }
.menu div { padding: 6px 8px; border-radius: var(--radius-md); font-size: 13px; } .menu div:hover { background: var(--bg-hover); }
.toast-stage { position: absolute; right: 12px; bottom: 12px; } .toast.in { animation: toastIn var(--duration-base) var(--ease-enter) both; } .toast.out { animation: toastOut 135ms var(--ease-exit) both; }
.toast { box-shadow: var(--shadow-3); } @keyframes toastIn { from { opacity: 0; transform: translateY(16px); } } @keyframes toastOut { to { opacity: 0; transform: translateY(8px); } }
.panel { position: absolute; top: 0; right: 0; bottom: 0; width: 55%; background: var(--bg-raised); border-left: 1px solid var(--border-subtle); box-shadow: var(--shadow-3); padding: var(--space-3); transform: translateX(110%); opacity: 0;
  transition: transform var(--spring-gentle-dur) var(--spring-gentle), opacity var(--duration-fast) var(--ease-standard); }
.panel.open { transform: translateX(0); opacity: 1; }
.scrim { position: absolute; inset: 0; background: var(--scrim); opacity: 0; pointer-events: none; transition: opacity var(--duration-moderate) var(--ease-standard); }
.scrim.open { opacity: 1; pointer-events: auto; }
.dialog { position: absolute; left: 12%; right: 12%; top: 22%; background: var(--bg-raised); border: 1px solid var(--border-subtle); border-radius: var(--radius-xl); box-shadow: var(--shadow-4); padding: var(--space-4); opacity: 0; transform: translateY(8px);
  transition: opacity 180ms var(--ease-exit), transform 180ms var(--ease-exit); pointer-events: none; }
.dialog.open { opacity: 1; transform: none; transition: opacity var(--duration-moderate) var(--ease-enter), transform var(--duration-moderate) var(--ease-enter); pointer-events: auto; }
.skeleton { height: 12px; border-radius: var(--radius-sm); background: linear-gradient(90deg, var(--bg-hover) 0%, var(--bg-hover) 40%, var(--bg-raised) 50%, var(--bg-hover) 60%, var(--bg-hover) 100%); background-size: 300% 100%; animation: shimmer var(--duration-loop) linear infinite; }
@keyframes shimmer { from { background-position: 100% 0; } to { background-position: 0 0; } }
.ripple-wrap { position: relative; width: 24px; height: 24px; } .ripple { position: absolute; inset: 0; border-radius: 9999px; border: 2px solid var(--presence-online); opacity: 0; }
.ripple.go { animation: ripple 900ms var(--ease-standard) 1 both; } @keyframes ripple { from { opacity: .7; transform: scale(.6); } to { opacity: 0; transform: scale(2.2); } }
.drag-list { display: flex; flex-direction: column; gap: 6px; } .drag-item { background: var(--bg-raised); border: 1px solid var(--border-subtle); border-radius: var(--radius-md); padding: 6px 10px; font-size: 13px;
  transition: transform var(--spring-gentle-dur) var(--spring-gentle), box-shadow var(--spring-gentle-dur) var(--spring-gentle); }
.drag-item.lifted { box-shadow: var(--shadow-5); transform: scale(1.02) translateY(-2px); z-index: 2; position: relative; }
@media (prefers-reduced-motion: reduce) { *, *::before, *::after { animation-duration: 1ms !important; animation-iteration-count: 1 !important; transition-duration: 1ms !important; } }
"""

EXTRA_HTML = f"""
<section>
  <h2>Depth</h2>
  <p class="lede">{html.escape(TOKENS['shadow']['note'])} Switch to Dark: depth stays visible through lighter surfaces and the rim light.</p>
  <div class="levels">{levels}</div>
  <div class="materials">
    <div class="mat"><b>Tactile button</b><span class="use">Top highlight + contact shadow; press it: the surface sinks 1 px with an inset shadow.</span>
      <div class="row" style="margin:0"><button class="btn btn-primary">Send</button><button class="btn btn-primary is-pressed">Pressed</button></div></div>
    <div class="mat"><b>Hover lift + focus glow</b><span class="use">Cards rest at level 1 and lift to 2 on hover. Focus = ring + soft glow.</span>
      <div class="card">design-spec-v3.pdf · 2.4 MB</div><input class="input focus-demo" value="Focused input" style="width:100%"></div>
    <div class="mat"><b>Vibrancy (macOS / Win 11)</b><span class="use">Sidebar over the blurred desktop; opaque fallback on Linux or "reduce transparency".</span>
      <div class="vibrancy"><div class="glass"><b># general</b><br># design-review<br># random</div></div></div>
  </div>
</section>

<section>
  <h2>Motion</h2>
  <p class="lede">Purposeful, physical, interruptible. The spring curves below are simulated from the same <code>SpringConfig</code> values GPUI uses, so this page moves the way the app will.</p>
  <div class="curves">{ease_cards}</div>
  <div class="curves" style="grid-template-columns:repeat(3,1fr)">{spring_cards}</div>
  <div style="margin-bottom:var(--space-6)">{dur_rows}</div>
  <div class="demos">
    <div class="demo"><h3>Send a message</h3><span class="use">Optimistic at 60 %, solid on ack.</span><div class="stage" id="send-stage"></div><button class="btn btn-secondary play" data-demo="send">Play</button></div>
    <div class="demo"><h3>Incoming message</h3><span class="use">Fade + 4 px rise, ease-enter.</span><div class="stage" id="in-stage"></div><button class="btn btn-secondary play" data-demo="incoming">Play</button></div>
    <div class="demo"><h3>Reaction</h3><span class="use">Bouncy spring pop; count rolls.</span><div class="stage"><span class="reaction" id="reaction"><span class="emoji">👍</span><span id="rcount">2</span></span></div><button class="btn btn-secondary play" data-demo="react">React</button></div>
    <div class="demo"><h3>Typing</h3><span class="use">Synced wave, 1.2 s loop, 60 fps cap.</span><div class="stage"><span class="typing"><i></i><i></i><i></i>&nbsp;Aiko is typing</span></div></div>
    <div class="demo"><h3>Unread pill</h3><span class="use">Appears by growing; count rolls up.</span><div class="stage"><div class="srow unread" style="max-width:220px"># <span class="grow">engineering</span><span class="pill" id="upill" hidden>1</span></div></div><button class="btn btn-secondary play" data-demo="unread">New message</button></div>
    <div class="demo"><h3>Presence: came online</h3><span class="use">One soft ripple, never loops.</span><div class="stage"><div class="presence-item"><span class="ripple-wrap"><svg width="24" height="24" viewBox="0 0 24 24">{PRESENCE['online']}</svg><span class="ripple" id="ripple"></span></span>Mei Chen</div></div><button class="btn btn-secondary play" data-demo="online">Come online</button></div>
    <div class="demo"><h3>Menu</h3><span class="use">From its anchor, fast in, faster out.</span><div class="stage"><div class="menu" id="menu"><div>Reply in thread</div><div>Copy link</div><div>Pin message</div></div></div><button class="btn btn-secondary play" data-demo="menu">Toggle menu</button></div>
    <div class="demo"><h3>Toast</h3><span class="use">Rises 16 px from bottom-right.</span><div class="stage"><div class="toast-stage" id="toast-stage"></div></div><button class="btn btn-secondary play" data-demo="toast">Show toast</button></div>
    <div class="demo"><h3>Right panel</h3><span class="use">Gentle spring from the right; interruptible.</span><div class="stage"><div class="panel" id="panel"><b>Thread</b><div class="use">3 replies</div></div></div><button class="btn btn-secondary play" data-demo="panel">Toggle panel</button></div>
    <div class="demo"><h3>Modal</h3><span class="use">Scrim fades; dialog rises 8 px.</span><div class="stage"><div class="scrim" id="scrim"></div><div class="dialog" id="dialog"><b>Delete channel?</b><div class="use">This can't be undone.</div></div></div><button class="btn btn-secondary play" data-demo="modal" style="position:relative;z-index:3">Toggle modal</button></div>
    <div class="demo"><h3>Loading</h3><span class="use">Synced shimmer sweep.</span><div class="stage"><div class="skeleton" style="width:70%"></div><div class="skeleton" style="width:90%"></div><div class="skeleton" style="width:50%"></div></div></div>
    <div class="demo"><h3>Drag to reorder</h3><span class="use">Lift to level 5, +2 %, gentle spring.</span><div class="stage"><div class="drag-list"><div class="drag-item"># general</div><div class="drag-item" id="drag"># design-review</div><div class="drag-item"># random</div></div></div><button class="btn btn-secondary play" data-demo="drag">Lift / drop</button></div>
  </div>
</section>
"""

EXTRA_JS = """
<script>
const $ = id => document.getElementById(id);
const restart = (el, cls) => { el.classList.remove(cls); void el.offsetWidth; el.classList.add(cls); };
const demos = {
  send() { const st = $('send-stage'); const b = document.createElement('div'); b.className = 'bubble sending'; b.textContent = 'Looks great, shipping it 🚀  ·  sending…'; st.replaceChildren(b);
    setTimeout(() => { b.classList.replace('sending', 'sent'); b.textContent = 'Looks great, shipping it 🚀'; }, 700); },
  incoming() { const st = $('in-stage'); const b = document.createElement('div'); b.className = 'bubble arrive'; b.textContent = 'Mei: the build is green ✅'; st.append(b); while (st.children.length > 3) st.firstChild.remove(); },
  react() { const r = $('reaction'); restart(r, 'pop'); const c = $('rcount'); const n = document.createElement('span'); n.className = 'roll'; n.textContent = String(+c.textContent + 1); n.id = 'rcount'; c.replaceWith(n); },
  unread() { const p = $('upill'); if (p.hidden) { p.hidden = false; restart(p, 'appear'); } else { const v = document.createElement('span'); v.className = 'roll'; v.textContent = String(+p.textContent + 1); p.replaceChildren(v); } },
  online() { restart($('ripple'), 'go'); },
  menu() { $('menu').classList.toggle('open'); },
  toast() { const st = $('toast-stage'); const t = document.createElement('div'); t.className = 'toast in'; t.innerHTML = 'Message sent to #design-review'; st.replaceChildren(t);
    setTimeout(() => { t.classList.replace('in', 'out'); }, 1800); },
  panel() { $('panel').classList.toggle('open'); },
  modal() { $('scrim').classList.toggle('open'); $('dialog').classList.toggle('open'); },
  drag() { $('drag').classList.toggle('lifted'); },
};
document.querySelectorAll('[data-demo]').forEach(b => b.addEventListener('click', () => demos[b.dataset.demo]()));
</script>
"""
PAGE = PAGE.replace("/*EXTRA_CSS*/", EXTRA_CSS).replace("<!--EXTRA_HTML-->", EXTRA_HTML).replace("</body>", EXTRA_JS + "</body>")
(HERE / "design-language.html").write_text(PAGE)
print(f"wrote {HERE / 'design-language.html'}  ({len(PAGE):,} bytes, {len(semantic)} semantic tokens, {sum(len(v) for v in scales.values())} scale steps)")
