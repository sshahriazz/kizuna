"""Static CSS for design-language.html, after docs/design/identity/src/page.css.
Colours come only from the theme variables reference.py writes (--bg-app, ...);
sizes, radii and fonts from the token variables (--space-2, --radius-md, ...)."""

# Google Fonts for preview only (the app bundles its own faces, docs/04 §3): a family named in an
# identity's faces -> (the name Google serves it under, its css2 spec). A family not listed falls
# back to the system face on this page.
GOOGLE = {
    "Figtree": ("Figtree", "Figtree:ital,wght@0,400;0,500;0,600;0,700;1,400;1,700"),
    "Fraunces 14pt": ("Fraunces", "Fraunces:wght@600"),
    "DM Mono": ("DM Mono", "DM+Mono:wght@400"),
    "Plus Jakarta Sans": ("Plus Jakarta Sans", "Plus+Jakarta+Sans:ital,wght@0,400;0,500;0,700;0,800;1,400;1,700"),
    "Bricolage Grotesque": ("Bricolage Grotesque", "Bricolage+Grotesque:wght@800"),
    "Space Mono": ("Space Mono", "Space+Mono:wght@400"),
    "IBM Plex Sans": ("IBM Plex Sans", "IBM+Plex+Sans:ital,wght@0,400;0,600;1,400;1,600"),
    "IBM Plex Mono": ("IBM Plex Mono", "IBM+Plex+Mono:wght@400"),
}
FALLBACK = {"text": "system-ui, sans-serif", "title": "Georgia, serif", "code": "ui-monospace, monospace"}
# A family far from its job's fallback above gets its own (a sans title face falls back to a sans).
FAMILY_FALLBACK = {"Bricolage Grotesque": "system-ui, sans-serif"}


def fonts_url(families):
    specs = [GOOGLE[f][1] for f in families if f in GOOGLE]
    return "https://fonts.googleapis.com/css2?" + "&".join("family=" + s for s in specs) + "&display=swap"


CSS = r"""
*, *::before, *::after { box-sizing: border-box; }
html { -webkit-text-size-adjust: 100%; }
body { margin: 0; background: var(--bg-app); color: var(--text-primary);
  font: 400 15px/1.5 var(--font-text); -webkit-font-smoothing: antialiased; }
a { color: var(--accent-text); }
code, kbd, pre { font-family: var(--font-code); font-size: 0.92em; }
.wrap { max-width: 1480px; margin: 0 auto; padding: 0 40px 120px; }
.topbar { position: sticky; top: 0; z-index: 10; background: var(--bg-app); border-bottom: 1px solid var(--border-subtle); }
.topbar .wrap { display: flex; align-items: center; gap: 18px; height: 52px; padding-bottom: 0; }
.brand { font: 600 17px var(--font-title); color: var(--text-primary); text-decoration: none; white-space: nowrap; }
.topbar nav { display: flex; gap: 2px; flex-wrap: wrap; font-size: 13.5px; }
.topbar nav a { color: var(--text-secondary); text-decoration: none; padding: 5px 9px; border-radius: var(--radius-sm); }
.topbar nav a:hover { background: var(--bg-hover); color: var(--text-primary); }
.themes { margin-left: auto; display: flex; gap: 4px; }
.themes button, .btn { font: 600 13px var(--font-text); height: 30px; padding: 0 12px; border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong); background: var(--bg-raised); color: var(--text-primary); cursor: pointer; }
.themes button[aria-pressed="true"] { background: var(--accent-solid); border-color: var(--accent-solid); color: var(--text-on-accent); }
.btn:hover, .themes button:hover { background: var(--bg-hover); }
.idents { display: flex; gap: 4px; }
.idents button { font: 600 13px var(--font-text); height: 30px; padding: 0 12px; border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong); background: var(--bg-raised); color: var(--text-primary); cursor: pointer; }
.idents button[aria-pressed="true"] { background: var(--accent-solid); border-color: var(--accent-solid); color: var(--text-on-accent); }
.idents button:disabled { cursor: default; color: var(--text-muted); background: transparent; border-style: dashed; }
.ico-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(112px, 1fr)); gap: 8px; }
.ico-grid figure { margin: 0; padding: 12px 8px; border: 1px solid var(--border-subtle); border-radius: var(--radius-sm);
  display: flex; flex-direction: column; align-items: center; gap: 8px; font-size: 12px; color: var(--text-secondary); }
.ico-grid svg { color: var(--text-primary); }
.ico-grid .tone, .ico-row .tone { opacity: 0.2; }
.ico-row { display: flex; gap: 16px; align-items: center; flex-wrap: wrap; }
:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
header.hero { padding: 56px 0 8px; }
header.hero h1 { margin: 0; font: 600 52px/1.05 var(--font-title); }
header.hero p { max-width: 80ch; color: var(--text-secondary); font-size: 17px; }
section { padding-top: 64px; scroll-margin-top: 56px; }
section > h2 { margin: 0 0 6px; font: 600 32px/1.15 var(--font-title); }
.lead { margin: 0 0 24px; max-width: 86ch; color: var(--text-secondary); font-size: 16px; }
h3 { margin: 32px 0 12px; font: 700 17px/1.3 var(--font-text); }
p { max-width: 86ch; }
.muted { color: var(--text-muted); }
.small { font-size: 13px; }
.scroll-x { overflow-x: auto; }
.frame-label { margin: 0 0 8px; font-size: 14px; }
.tbl { width: 100%; border-collapse: collapse; font-size: 13px; }
.tbl th { text-align: left; font-weight: 600; color: var(--text-muted); padding: 8px 10px; border-bottom: 1px solid var(--border-strong); white-space: nowrap; }
.tbl td { padding: 7px 10px; border-bottom: 1px solid var(--border-subtle); vertical-align: middle; }
.tbl td.num { font-variant-numeric: tabular-nums; text-align: right; white-space: nowrap; }
.tbl td.use { color: var(--text-secondary); min-width: 240px; }
.tbl code { font-size: 12px; }
.grp td { font: 600 12.5px var(--font-text); color: var(--text-muted); padding-top: 18px; text-transform: capitalize; }
.sw { width: 132px; padding: 4px; }
.sw div { height: 30px; border-radius: var(--radius-xs); display: flex; align-items: flex-end; }
.sw i { display: block; width: 100%; height: 100%; border-radius: var(--radius-xs); box-shadow: inset 0 0 0 1px rgb(127 127 127 / 0.22); }
.sw small { display: block; margin-top: 3px; font: 11px var(--font-code); color: var(--text-muted); }
.strip { display: grid; grid-template-columns: 90px repeat(12, 1fr); gap: 2px; margin: 2px 0; font: 11px var(--font-code); align-items: center; }
.strip i { display: block; height: 30px; border-radius: 3px; }
.cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 620px), 1fr)); gap: 24px; }
.card { background: var(--bg-raised); border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); padding: 20px 22px; }
.card > :first-child { margin-top: 0; }
.ramp-row { display: grid; grid-template-columns: 220px 1fr; gap: 24px; align-items: baseline; padding: 14px 0; border-bottom: 1px solid var(--border-subtle); }
.ramp-row .spec { font: 12px/1.5 var(--font-code); color: var(--text-muted); }
.ramp-row .spec b { display: block; font: 600 14px var(--font-text); color: var(--text-primary); }
.scale { display: flex; gap: 10px; align-items: flex-end; flex-wrap: wrap; }
.scale figure { margin: 0; font: 11px/1.4 var(--font-code); color: var(--text-muted); text-align: center; min-width: 44px; }
.scale i { display: block; }
.scale .bar { background: var(--accent-solid); margin: 0 auto 6px; border-radius: 1px; }
.scale .box { background: var(--accent-subtle); border: 1px solid var(--accent-border); margin: 0 auto 6px; }
.scale .av { background: var(--avatar-4); border-radius: min(calc(var(--corner-avatar-f) * 100%), var(--corner-avatar-max)); margin: 0 auto 6px; }
.levels { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 560px), 1fr)); gap: 20px; }
.stage { border-radius: var(--radius-lg); padding: 22px; background: var(--bg-app); color: var(--text-primary); border: 1px solid var(--border-subtle); }
.stage h4 { margin: 0 0 14px; font: 600 13px var(--font-text); color: var(--text-muted); }
.elev { display: flex; flex-wrap: wrap; gap: 22px; }
.elev figure { margin: 0; width: 140px; height: 100px; border-radius: var(--radius-md); padding: 12px; font-size: 12px; color: var(--text-secondary); }
.elev figure b { display: block; color: var(--text-primary); font-size: 13px; }
.dens { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 560px), 1fr)); gap: 20px; }
.dens .stage { display: grid; grid-template-columns: auto 1fr; gap: 0; padding: 0; overflow: hidden; }
.d-side { background: var(--bg-sidebar); border-right: 1px solid var(--border-subtle); width: 220px; padding: var(--d-sidebar-inset); }
.d-row { display: flex; align-items: center; gap: var(--d-row-icon); height: var(--d-row-nav); padding: 0 var(--d-row-x);
  border-radius: var(--radius-sm); margin-bottom: var(--d-row-gap); font: 400 14.5px/20px var(--font-text); color: var(--text-secondary); }
.d-row.sel { background: var(--bg-selected); color: var(--text-primary); font-weight: 600; }
.d-row.unread { color: var(--text-primary); font-weight: 700; }
.d-row svg { width: var(--d-icon-control); height: var(--d-icon-control); flex: none; }
.d-head { margin: var(--d-section) var(--d-row-x) 4px; font: 600 12.5px/16px var(--font-text); color: var(--text-muted); }
.d-main { padding: var(--d-message-y) 0; }
.d-msg { display: grid; grid-template-columns: var(--d-avatar-message) 1fr; gap: var(--d-avatar-gap); margin: 0 var(--d-message-plate);
  padding: var(--d-message-y) var(--d-message-x); border-radius: var(--radius-md); }
.d-msg.hover { background: var(--bg-hover); }
.d-msg.new { margin-top: var(--d-message-group); }
.d-av { width: var(--d-avatar-message); height: var(--d-avatar-message); border-radius: min(calc(var(--corner-avatar-f) * 100%), var(--corner-avatar-max)); background: var(--avatar-2); color: var(--text-on-avatar);
  display: grid; place-items: center; font: 700 calc(var(--d-avatar-message) * 0.38) var(--font-text); }
.d-name { font: 700 15px/22px var(--font-text); }
.d-name time { font: 600 12.5px/16px var(--font-text); color: var(--text-muted); font-feature-settings: "tnum" 1; margin-left: 6px; }
.d-text { font: 400 var(--d-body-size)/var(--d-body-lh) var(--font-text); }
.d-ctrls { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; padding: 12px var(--d-message-plate) 16px calc(var(--d-message-plate) + var(--d-message-x)); }
.d-btn { height: var(--d-control); padding: 0 var(--d-button-x); border-radius: var(--radius-sm); background: var(--accent-solid); color: var(--text-on-accent);
  display: inline-flex; align-items: center; font: 600 15px var(--font-text); }
.d-chip { height: var(--d-chip); padding: 0 12px; border-radius: min(calc(var(--d-chip) * var(--corner-pill-f)), var(--corner-pill-max)); background: var(--bg-control); display: inline-flex; align-items: center; font-size: 13.5px; }
.d-react { height: var(--d-reaction); padding: 0 8px; border-radius: min(calc(var(--d-reaction) * var(--corner-pill-f)), var(--corner-pill-max)); border: 1px solid var(--accent-border); background: var(--accent-subtle);
  display: inline-flex; gap: 4px; align-items: center; font: 600 12.5px var(--font-text); font-feature-settings: "tnum" 1; }
.mo-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 440px), 1fr)); gap: 18px; }
.mo-card { margin: 0; background: var(--bg-raised); border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); padding: 14px; }
.mo-card figcaption { margin-top: 10px; font-size: 13.5px; color: var(--text-secondary); }
.mo-card figcaption b { color: var(--text-primary); display: block; font-size: 15px; }
.mo-card figcaption code { font-size: 11.5px; color: var(--text-muted); }
.mo-pair { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.mo-stage { position: relative; height: 120px; overflow: hidden; background: var(--bg-app); border: 1px solid var(--border-subtle); border-radius: var(--radius-md); }
.mo-tag { position: absolute; top: 6px; left: 9px; z-index: 3; font: 600 10px var(--font-code); letter-spacing: 0.06em; text-transform: uppercase; color: var(--text-muted); }
.mo-obj { position: absolute; left: 50%; top: 58%; width: 96px; height: 34px; margin: -17px 0 0 -48px; border-radius: var(--radius-sm);
  background: var(--bg-overlay); border: 1px solid var(--border-subtle); font: 600 12.5px/32px var(--font-text); text-align: center; color: var(--text-primary); }
.mo-pane { position: absolute; top: 24px; bottom: 0; right: 0; width: 45%; background: var(--bg-raised); border-left: 1px solid var(--border-strong); }
.mo-track { position: absolute; left: 18px; right: 18px; top: 88px; height: 2px; background: var(--border-subtle); }
.mo-dot { position: absolute; left: 18px; top: 80px; width: 18px; height: 18px; margin-left: -9px; border-radius: 50%; background: var(--accent-solid); }
.mo-curve { position: absolute; right: 10px; top: 8px; width: 56px; height: 56px; }
.mo-curve path { fill: none; stroke: var(--accent-solid); stroke-width: 2; }
.mo-curve rect { fill: none; stroke: var(--border-subtle); }
.mo-curve polyline { fill: none; stroke: var(--text-muted); stroke-dasharray: 2 2; }
.mo-tint { position: absolute; left: 14px; right: 14px; top: 40px; height: 52px; border-radius: var(--radius-md); padding: 8px 12px; font-size: 13px; }
.mo-typing { position: absolute; left: 50%; top: 56%; display: flex; gap: 5px; margin-left: -22px; }
.mo-typing i { width: 8px; height: 8px; border-radius: 50%; background: var(--text-muted); }
.mo-skel { position: absolute; left: 18px; right: 18px; top: 40px; display: grid; gap: 8px; }
.mo-skel i { height: 10px; border-radius: var(--radius-xs); background: var(--bg-control); }
.mo-skel i:nth-child(2) { width: 70%; } .mo-skel i:nth-child(3) { width: 45%; }
.mo-spin { position: absolute; left: 50%; top: 56%; width: 24px; height: 24px; margin: -12px 0 0 -12px; color: var(--text-secondary); }
.mo-spinlabel { position: absolute; left: 0; right: 0; top: 76%; text-align: center; font-size: 12px; color: var(--text-muted); }
.mo-react { position: absolute; left: 50%; top: 58%; height: 30px; margin: -15px 0 0 -34px; width: 68px; border-radius: min(calc(30px * var(--corner-pill-f)), var(--corner-pill-max)); border: 1px solid var(--accent-border);
  background: var(--accent-subtle); display: flex; align-items: center; justify-content: center; gap: 6px; font: 700 13px var(--font-text); }
.mo-ebox { position: relative; width: 20px; height: 20px; display: grid; place-items: center; }
.mo-ebox span { display: block; font-size: 17px; line-height: 1; }
.mo-burst { position: absolute; left: 50%; top: 50%; width: 80px; height: 80px; margin: -40px 0 0 -40px; color: var(--accent-solid); pointer-events: none; overflow: visible; opacity: 0; }
.mo-knob-track { position: absolute; left: 50%; top: 58%; width: 140px; height: 22px; margin: -11px 0 0 -70px; border-radius: 999px; background: var(--border-control); }
.mo-knob { position: absolute; left: 3px; top: 3px; width: 16px; height: 16px; border-radius: 50%; background: var(--bg-app); }
.mo-plot { position: absolute; left: 10px; top: 22px; width: calc(100% - 20px); height: 56px; }
.mo-knob-track.lo { top: 84%; }
.mo-plot path { fill: none; stroke: var(--accent-solid); stroke-width: 2; }
.mo-plot line { stroke: var(--border-subtle); }
.controls { display: flex; gap: 8px; margin: 0 0 16px; align-items: center; }
@media (max-width: 720px) { .wrap { padding: 0 16px 80px; } .ramp-row { grid-template-columns: 1fr; } }
"""
