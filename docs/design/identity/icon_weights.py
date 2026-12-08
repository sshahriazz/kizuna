#!/usr/bin/env python3
"""The icon-weight comparison page: docs/design/identity/icon-weights.html.

    python3 -I docs/design/identity/icon_weights.py          # write the page
    python3 -I docs/design/identity/icon_weights.py --check  # write nothing; exit 1 if stale or a file is wrong

Offline and deterministic: it reads only committed files (src/icons, src/fonts, <id>.json)
and the shared icon data (docs/design/icons.py). The owner sees this page before the
identities' icon weights are locked. `tokens.py --check` runs check() too.
Python 3.9 standard library only.
"""
import base64
import html
import os
import re
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
DESIGN = os.path.dirname(HERE)
for _p in (DESIGN, HERE):
    if _p not in sys.path:
        sys.path.insert(0, _p)

import contrast  # noqa: E402
import draw_icons  # noqa: E402
import icon_files  # noqa: E402
import icons  # noqa: E402
import svg_path  # noqa: E402
from icon_weights_data import COMPARISON, CONTEXT, FONTS, IDENTITIES, TABLER_BANDS  # noqa: E402

OUT = os.path.join(HERE, "icon-weights.html")
COLOURS = ["bg.app", "bg.sidebar", "bg.raised", "bg.overlay", "bg.hover", "bg.selected", "text.primary",
           "text.secondary", "text.muted", "text.disabled", "border.subtle", "border.control", "accent.solid",
           "accent.text", "text.on-accent", "danger.text", "badge.bg", "badge.text"]


def esc(s):
    return html.escape(str(s), quote=True)


def proposed():
    """Each identity's proposed weight (its generator input, identities/<id>.py ICON)."""
    import identity
    return {i: identity.meta(i)["ICON"]["weight"] for i in identity.ORDER}


def context_weights():
    """The weights the "In context" rows draw: every identity's weight and mark weight."""
    import identity
    return sorted({identity.meta(i)["ICON"][k] for i in identity.ORDER for k in ("weight", "mark_weight")})


def page_icons():
    """(weight, our name) symbols the page draws."""
    out = {(w, n) for w in icons.OUTLINE_WEIGHTS for n in COMPARISON + ["smile"]}
    out |= {(w, n) for w in ("regular", "light", "duotone") for n in [r[0] for r in icons.MAPPING]}
    out |= {(w, n) for w in context_weights() for n in CONTEXT}
    out |= {(icons.ACTIVE_WEIGHT, n) for n in icons.ACTIVE}
    return out


def required():
    return {(w, icons.PHOSPHOR[n]) for w, n in page_icons()}


# ------------------------------------------------------------------ symbols

def _num(v):
    return f"{v:g}"


def symbols():
    out = []
    for w, n in sorted(page_icons()):
        glyph = icon_files.load_phosphor(w, icons.PHOSPHOR[n])
        tone = ' class="tone"'
        paths = "".join(f'<path{tone if o else ""} d="{esc(d)}"/>' for d, o in glyph["layers"])
        out.append(f'<symbol id="p-{w}-{n}" viewBox="0 0 256 256" fill="currentColor">{paths}</symbol>')
    for n in COMPARISON:
        t = icon_files.load_tabler(n)
        if t:
            body = "".join(f"<{tag} " + " ".join(f'{k}="{esc(v)}"' for k, v in sorted(a.items())) + "/>"
                           for tag, a in t["elements"])
            for band in sorted(set(TABLER_BANDS.values())):
                out.append(f'<symbol id="t-{_num(band).replace(".", "_")}-{n}" viewBox="0 0 24 24" fill="none" '
                           f'stroke="currentColor" stroke-width="{_num(band)}" stroke-linecap="round" '
                           f'stroke-linejoin="round">{body}</symbol>')
        b = icon_files.load_bootstrap(n)
        if b:
            body = "".join(f"<{tag} " + " ".join(f'{k}="{esc(v)}"' for k, v in sorted(a.items())) + "/>"
                           for tag, a in b["elements"])
            out.append(f'<symbol id="b-{n}" viewBox="0 0 16 16" fill="currentColor">{body}</symbol>')
    return '<svg width="0" height="0" style="position:absolute" aria-hidden="true">' + "".join(out) + "</svg>"


def symbol_problems(text):
    """Every filled symbol (Phosphor, Bootstrap) paints in the text colour; Tabler strokes in it."""
    out = []
    for sid, attrs in re.findall(r'<symbol id="([^"]+)"([^>]*)>', text):
        want = 'stroke="currentColor"' if sid.startswith("t-") else 'fill="currentColor"'
        if want not in attrs:
            out.append(f"icon-weights.html: symbol {sid} lacks {want} (it would draw in black)")
    return out


def use(ref, size):
    return f'<svg class="i" width="{size}" height="{size}" aria-hidden="true"><use href="#{ref}"/></svg>'


# ------------------------------------------------------------------ fonts and colours

def font_faces():
    out = []
    for fam in FONTS:
        for wt in fam["weights"]:
            path = os.path.join(HERE, "src", "fonts", f"{fam['package']}-latin-{wt}-normal.woff2")
            data = base64.b64encode(icon_files.read_bytes(path)).decode()
            out.append(f"@font-face{{font-family:\"KZ {fam['family']}\";font-weight:{wt};font-style:normal;"
                       f"src:url(data:font/woff2;base64,{data}) format(\"woff2\");}}")
    return "\n".join(out)


def theme_css():
    out = []
    for ident in IDENTITIES:
        data = contrast.load(ident["id"])
        for theme in ("light", "dark"):
            toks, _, _ = contrast.resolve_theme(data, theme)
            vs = ";".join(f"--{k.replace('.', '-')}:{toks[k].hex}" for k in COLOURS)
            out.append(f".c-{ident['id']}-{theme}{{{vs};font-family:\"KZ {ident['face']}\",system-ui,sans-serif}}")
    return "\n".join(out)


# ------------------------------------------------------------------ measurements

def live_area():
    """Mean fraction of the 256 box the regular comparison glyphs cover (bounds, larger side)."""
    fr = []
    for n in COMPARISON:
        x0, y0, x1, y1 = svg_path.bounds(icon_files.load_phosphor("regular", icons.PHOSPHOR[n])["layers"][-1][0])
        fr.append(max(x1 - x0, y1 - y0) / 256)
    return sum(fr) / len(fr)


def duotone_flags():
    """Our name -> "same" or "own": the duotone foreground against the regular file (rasterised)."""
    out = {}
    for n, p, *_ in icons.MAPPING:
        if n in icons.OURS:
            continue
        reg = icon_files.load_phosphor("regular", p)["layers"][0][0]
        fg = icon_files.load_phosphor("duotone", p)["layers"][1][0]
        if reg == fg:
            out[n] = "same"
            continue
        a, b = svg_path.raster([reg], 128), svg_path.raster([fg], 128)
        out[n] = "same" if len(a ^ b) / max(1, len(a | b)) < 0.03 else "own"
    return out


def render():
    import icon_weights_html as H
    return H.page(symbols(), font_faces(), theme_css(), proposed(), live_area())


def check():
    """-> (counts, [problems]). Files against the manifest, our drawings, duotone flags, the page."""
    problems = []
    checked, probs = icon_files.verify(required())
    problems += probs
    problems += draw_icons.check()
    if probs:  # a missing or wrong file: the page can't be built until fetch_icons.py has run
        return {"icon files": checked}, problems
    problems += symbol_problems(symbols())
    flags = duotone_flags()
    own = {n for n, f in flags.items() if f == "own"}
    if own != icons.DUOTONE_OWN:
        problems.append(f"icons.DUOTONE_OWN is {sorted(icons.DUOTONE_OWN)}; the files say {sorted(own)}")
    try:
        with open(OUT, encoding="utf-8") as f:
            fresh = f.read() == render()
    except FileNotFoundError:
        fresh = False
    if not fresh:
        problems.append("stale: docs/design/identity/icon-weights.html (run identity/icon_weights.py)")
    counts = {"icon files": checked, "duotone flags": len(flags), "differ from regular": sum(
        1 for n, p, *_ in icons.MAPPING if n not in icons.OURS and icon_files.load_phosphor("regular", p)["layers"][0][0]
        != icon_files.load_phosphor("duotone", p)["layers"][1][0]), "own glyphs": len(own)}
    return counts, problems


def main(argv):
    if "--check" in argv:
        counts, problems = check()
        print("icons: " + ", ".join(f"{k} {v}" for k, v in counts.items()))
        print("\n".join(problems) or "OK: icon files, our drawings and icon-weights.html are fresh")
        return 1 if problems else 0
    text = render()
    with open(OUT, "w", encoding="utf-8") as f:
        f.write(text)
    print(f"wrote {os.path.relpath(OUT, DESIGN)} ({len(text) // 1024} KB)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
