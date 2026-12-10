"""The Kizuna mark: the drawing the kit ships, and the options page it was picked from.

The launch screen shows the Kizuna mark (docs/04 §9.5, §7.3 row 69), drawn by the kit
(§8.1: not an icon). The owner asked for one on 2026-12-11 ("draw the mark"); this script drew
four options in every identity, light and dark, and the owner chose B, Tied K, the same day.

    python3 -I docs/design/identity/mark.py          # write both files
    python3 -I docs/design/identity/mark.py --check  # fail if either is not what this writes

It writes:
  client/ui-kit/assets/mark/kizuna-mark.svg   the mark: one colour (currentColor), 64 grid; the
                                              gap where the cord crosses over is cut by a mask,
                                              so it shows the ground on any background
  docs/design/identity/mark-options.html      the four options as the owner saw them, B marked

Colours come from docs/design/palette.json (never typed here). Python 3.9 standard library only.
"""

import json
import math
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
PALETTE = json.loads((HERE.parent / "palette.json").read_text())
OUT = HERE / "mark-options.html"
KIT_MARK = HERE.parents[2] / "client" / "ui-kit" / "assets" / "mark" / "kizuna-mark.svg"
CHOSEN = "B"

IDENTITIES = ["matsuri", "washi", "sumi"]
THEMES = ["light", "dark"]
TOKENS = ["bg-app", "text-primary", "text-muted", "accent-solid", "text-on-accent", "border-subtle"]


def colours(identity, theme):
    tokens = {t["name"]: t["value"] for t in PALETTE["identities"][identity]["tokens"]}
    return {name: tokens[name][theme] for name in TOKENS}


def arc_point(cx, cy, r, deg):
    a = math.radians(deg)
    return cx + r * math.cos(a), cy + r * math.sin(a)


def arc(cx, cy, r, start, end):
    """An SVG path along a circle from `start` to `end` degrees, clockwise (y down)."""
    x0, y0 = arc_point(cx, cy, r, start)
    x1, y1 = arc_point(cx, cy, r, end)
    sweep = (end - start) % 360
    large = 1 if sweep > 180 else 0
    return f"M{x0:.2f} {y0:.2f} A{r} {r} 0 {large} 1 {x1:.2f} {y1:.2f}"


def stroke(d, colour, width):
    return (f'<path d="{d}" fill="none" stroke="{colour}" stroke-width="{width}" '
            f'stroke-linecap="round" stroke-linejoin="round"/>')


# Each mark draws on a 64 x 64 grid. `ink` is the mark's colour, `ground` what it sits on
# (used for the gaps where one strand passes over another).

def knot(ink, ground):
    """A. Knot: two rings linked, over at the top, under at the bottom. Two people, one bond."""
    w, halo = 6, 11
    left, right, r = (24, 32), (40, 32), 14

    def ring(c):
        return f'<circle cx="{c[0]}" cy="{c[1]}" r="{r}" fill="none" stroke="{ink}" stroke-width="{w}"/>'

    def over(c, start, end):
        # Butt ends, so the gap cut in the ring below stops exactly where the strand above does.
        # The strand runs a little past the gap on both sides, covering the gap's soft edges.
        gap, strand = arc(*c, r, start, end), arc(*c, r, start - 4, end + 4)
        return (f'<path d="{gap}" fill="none" stroke="{ground}" stroke-width="{halo}"/>'
                f'<path d="{strand}" fill="none" stroke="{ink}" stroke-width="{w}"/>')

    # The rings cross at x = 32: at 235 and 125 degrees on the right ring, 305 and 55 on the left.
    return ring(left) + ring(right) + over(right, 215, 255) + over(left, 35, 75)


# B, the chosen mark: a cord runs down behind the post, wraps once around it, and comes out
# in front. The front strand's gap (CORD_GAP wide) cuts the post and the wrap beneath it.
CORD_WIDTH, CORD_GAP = 6, 11
CORD_BACK = "M47 9 C38 17 31 25 22 30"
CORD_WRAP = "M22 30 C14 32 13 37 19 38"
CORD_FRONT = "M19 38 C27 39 37 46 47 55"
POST = 'x="17" y="7" width="9" height="50" rx="4.5"'


def cord(ink, ground):
    """B. Tied K: a cord wrapped once around a post makes a K. A bond tied, not drawn."""
    return "".join([
        stroke(CORD_BACK, ink, CORD_WIDTH),
        stroke(CORD_WRAP, ink, CORD_WIDTH),
        f'<rect {POST} fill="{ink}"/>',
        stroke(CORD_FRONT, ground, CORD_GAP),
        stroke(CORD_FRONT, ink, CORD_WIDTH),
    ])


def kit_mark():
    """The chosen mark as the kit draws it: one colour, the gap a mask, so no ground is needed."""
    line = 'fill="none" stroke-linecap="round" stroke-linejoin="round"'
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">
<!-- The Kizuna mark (B, Tied K; owner 2026-12-11). Made by docs/design/identity/mark.py: edit that, not this. -->
<defs><mask id="gap" maskUnits="userSpaceOnUse" x="0" y="0" width="64" height="64">
<rect width="64" height="64" fill="#fff"/>
<path d="{CORD_FRONT}" {line} stroke="#000" stroke-width="{CORD_GAP}"/>
</mask></defs>
<g mask="url(#gap)">
<path d="{CORD_BACK}" {line} stroke="currentColor" stroke-width="{CORD_WIDTH}"/>
<path d="{CORD_WRAP}" {line} stroke="currentColor" stroke-width="{CORD_WIDTH}"/>
<rect {POST} fill="currentColor"/>
</g>
<path d="{CORD_FRONT}" {line} stroke="currentColor" stroke-width="{CORD_WIDTH}"/>
</svg>
"""


def bubbles(ink, ground):
    """C. Two voices: two speech bubbles meeting; where they overlap, the bond fills in."""
    w = 5
    a = "M24 10 a15 15 0 1 1 -9.6 26.5 L9 41 L11.5 33.2 A15 15 0 0 1 24 10 Z"
    b = "M40 22 a15 15 0 1 0 9.6 26.5 L55 53 L52.5 45.2 A15 15 0 0 0 40 22 Z"
    clip = '<clipPath id="CLIP"><path d="{}"/></clipPath>'.format(a)
    return "".join([
        f"<defs>{clip}</defs>",
        f'<path d="{b}" fill="{ink}" clip-path="url(#CLIP)"/>',
        f'<path d="{a}" fill="none" stroke="{ink}" stroke-width="{w}" stroke-linejoin="round"/>',
        f'<path d="{b}" fill="none" stroke="{ink}" stroke-width="{w}" stroke-linejoin="round"/>',
    ])


def thread(ink, ground):
    """D. Thread: one thread with a loop tied in it. A bond is something you tie."""
    w, halo = 6, 12
    rise = "M6 46 C18 46 28 42 34 32 C40 22 37 10 29 10 C21 10 18 22 24 32"
    fall = "M24 32 C30 42 44 46 58 46"
    return "".join([
        stroke(rise, ink, w),
        stroke(fall, ground, halo),
        stroke(fall, ink, w),
    ])


MARKS = [
    ("A", "Knot", "Two rings linked: two people, one bond. Simple and quiet; holds at 16 px.", knot),
    ("B", "Tied K", "A cord wrapped once around a post makes the K: a bond that's tied, not drawn.", cord),
    ("C", "Two voices", "Two speech bubbles meeting; the overlap fills in. Says “chat” first, “bond” second.", bubbles),
    ("D", "Thread", "One thread with a loop tied in it: a bond is something you tie. Lightest of the four.", thread),
]


def svg(mark, ink, ground, size, uid):
    body = mark(ink, ground).replace("CLIP", f"clip{uid}")
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 64 64" aria-hidden="true">'
            f"{body}</svg>")


def cell(mark, identity, theme, uid):
    c = colours(identity, theme)
    launch = svg(mark, c["accent-solid"], c["bg-app"], 88, f"{uid}a")
    small = "".join(
        f'<span class="sz">{svg(mark, c["text-primary"], c["bg-app"], s, f"{uid}s{s}")}<i>{s}</i></span>'
        for s in (48, 32, 24, 16)
    )
    tile = svg(mark, c["text-on-accent"], c["accent-solid"], 60, f"{uid}t")
    return f"""
<div class="cell" style="background:{c['bg-app']};color:{c['text-muted']};border-color:{c['border-subtle']}">
  <div class="tag" style="color:{c['text-muted']}">{identity.title()} · {theme}</div>
  <div class="launch">{launch}<div class="loading">Connecting to your server…</div></div>
  <div class="row">{small}
    <span class="tile" style="background:{c['accent-solid']}">{tile}</span>
  </div>
</div>"""


def page():
    sections = []
    for letter, name, note, mark in MARKS:
        cells = "".join(
            cell(mark, identity, theme, f"{letter}{i}{j}")
            for i, identity in enumerate(IDENTITIES)
            for j, theme in enumerate(THEMES)
        )
        chosen = ' <span class="chosen">Chosen</span>' if letter == CHOSEN else ""
        sections.append(f"""
<section>
  <h2><b>{letter}</b> {name}{chosen}</h2>
  <p>{note}</p>
  <div class="grid">{cells}</div>
</section>""")
    return f"""<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8">
<title>Kizuna mark: options</title>
<style>
  body {{ margin: 0; padding: 32px 40px 64px; font: 15px/1.5 -apple-system, system-ui, sans-serif;
         background: #f4f3f5; color: #222; }}
  h1 {{ font-size: 26px; margin: 0 0 4px; }}
  .lede {{ max-width: 80ch; color: #555; margin: 0 0 28px; }}
  section {{ margin: 0 0 40px; }}
  h2 {{ font-size: 20px; margin: 0; }}
  h2 b {{ display: inline-block; width: 28px; }}
  section > p {{ margin: 2px 0 12px 28px; color: #555; }}
  .grid {{ display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }}
  .cell {{ border: 1px solid; border-radius: 12px; padding: 14px 16px 16px; }}
  .tag {{ font-size: 12px; }}
  .launch {{ display: flex; flex-direction: column; align-items: center; gap: 14px; padding: 18px 0 20px; }}
  .loading {{ font-size: 13px; }}
  .row {{ display: flex; align-items: flex-end; gap: 16px; justify-content: center; }}
  .sz {{ display: flex; flex-direction: column; align-items: center; gap: 4px; font-size: 11px; }}
  .sz i {{ font-style: normal; }}
  .chosen {{ font-size: 13px; font-weight: 600; color: #fff; background: #1f7a3a; border-radius: 6px;
             padding: 2px 8px; margin-left: 8px; vertical-align: 3px; }}
  .tile {{ width: 84px; height: 84px; border-radius: 20px; display: grid; place-items: center; margin-left: 8px; }}
</style></head><body>
<h1>The Kizuna mark: four options</h1>
<p class="lede">The launch screen shows the mark in the middle of the window while the app loads
(docs/04 §9.5); it fades in once and stays still. Each option is shown in every identity, light and
dark: on the launch screen in the identity's accent, at 48, 32, 24 and 16 px in the text colour, and
as an app icon tile. <b>The owner chose B, Tied K, on 2026-12-11.</b> The kit draws it from
client/ui-kit/assets/mark/kizuna-mark.svg, which this page's script writes.</p>
{''.join(sections)}
</body></html>
"""


def main():
    root = HERE.parents[2]
    files = [(OUT, page()), (KIT_MARK, kit_mark())]
    if "--check" in sys.argv[1:]:
        stale = [str(f.relative_to(root)) for f, text in files
                 if not f.exists() or f.read_text() != text]
        if stale:
            sys.exit("not what mark.py writes (run it): " + ", ".join(stale))
        print("mark: up to date")
        return
    for f, text in files:
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text(text)
        print(f"wrote {f.relative_to(root)}")


if __name__ == "__main__":
    main()
