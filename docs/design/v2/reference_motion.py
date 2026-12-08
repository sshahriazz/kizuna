"""The motion section of design-language.html: token tables and live demos, each
beside its reduce-motion version. Numbers come from design-tokens.json."""
import html
import json
import math

SPIN = ('<svg class="mo-spin{cls}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" '
        'stroke-linecap="round"><path d="M12 3a9 9 0 1 0 9 9"/></svg>')
BURST = '<svg class="mo-burst" viewBox="-40 -40 80 80">{dots}</svg>'


def esc(s):
    return html.escape(str(s), quote=True)


def spring_path(s, ms=700, w=300.0, h=80.0):
    """x(t) of a spring from 0 to 1, as an SVG path (time across, position up)."""
    x, v, dt, pts = 0.0, 0.0, 1 / 2000, []
    for i in range(int(ms * 2) + 1):
        if i % 10 == 0:
            pts.append(f"{i / 2 / ms * w:.1f},{h - x * h / 1.2:.1f}")
        a = (-s["stiffness"] * (x - 1) - s["damping"] * v) / s["mass"]
        v += a * dt
        x += v * dt
    return "M" + " L".join(pts)


def curve(e):
    if not e["cubic_bezier"]:
        d = "M0,40 L40,0"
    else:
        x1, y1, x2, y2 = e["cubic_bezier"]
        d = f"M0,40 C{x1 * 40:g},{40 - y1 * 40:g} {x2 * 40:g},{40 - y2 * 40:g} 40,0"
    return (f'<svg class="mo-curve" viewBox="-2 -2 44 44"><rect x="0" y="0" width="40" height="40"/>'
            f'<polyline points="0,40 40,0"/><path d="{d}"/></svg>')


def card(demo, token, title, body_full, body_reduced, caption, attrs=""):
    button = '<button class="btn" type="button">Play</button>' if demo else ""
    data = f' data-demo="{demo}" data-token="{token}"' if demo else ""
    return (f'<figure class="mo-card"{data}{attrs}><div class="mo-pair">'
            f'<div class="mo-stage"><span class="mo-tag">full</span>{body_full}</div>'
            f'<div class="mo-stage"><span class="mo-tag">reduce motion</span>{body_reduced}</div></div>'
            f'<figcaption><b>{esc(title)}</b>{caption}</figcaption>{button}</figure>')


def section(data):
    m = data["motion"]
    dur = {d["name"]: d for d in m["durations"]}
    cards = []
    dist = {"duration-micro": 4, "duration-small": 8, "duration-medium": 16}
    for d in m["durations"][:6]:
        name = d["name"]
        obj = '<div class="mo-obj">' + ("scrim" if name == "duration-large" else "page" if name == "duration-page"
                                         else "menu" if name == "duration-small" else "toast" if name == "duration-medium"
                                         else "badge" if name == "duration-micro" else "hover") + "</div>"
        move = dist.get(name, 0)
        rise = f"rises {move} px (the most it carries)" if move else "fade only"
        cap = (f"<code>{d['in']} ms in, {d['exit']} ms exit; {rise}, ease-enter; exit fades in place, "
               f"ease-exit</code><br>{esc(d['usage'])}") if d["in"] else f"<code>0 ms</code><br>{esc(d['usage'])}"
        cards.append(card("duration", name, name, obj, obj, cap, f' data-dist="{move}"'))
    red = dur["duration-reduced"]
    for e in m["easings"]:
        body = '<div class="mo-track"></div><div class="mo-dot"></div>' + curve(e)
        cap = (f"<code>{esc(e['css'])} · SVG Easing::{esc(e['svg_easing'])} · shown over duration-page "
               f"({dur['duration-page']['in']} ms)</code><br>{esc(e['usage'])}. Under reduce motion, movement is instant.")
        cards.append(card("ease", e["name"], e["name"], body, '<div class="mo-track"></div><div class="mo-dot"></div>', cap))
    for s in m["springs"]:
        plot = (f'<svg class="mo-plot" viewBox="0 0 300 80" preserveAspectRatio="none"><line x1="0" x2="300" '
                f'y1="{80 - 80 / 1.2:.1f}" y2="{80 - 80 / 1.2:.1f}"/><path d="{spring_path(s)}"/></svg>')
        cap = (f"<code>stiffness {s['stiffness']}, damping {s['damping']}, mass {s['mass']} · ζ {s['damping_ratio']:.2f}"
               f" · overshoot {esc(s['overshoot'])} · epsilon {m['spring_epsilon']['offset_px']} px</code><br>"
               f"{esc(s['usage'])}.")
        if s["name"] != "spring-lift":
            cap += " The plot is 700 ms of travel; press Play again mid-way to retarget."
        else:
            mv = next(x for x in m["movement"] if x["what"] == "reaction-burst")
            ring = mv["radius_px"][1] / mv["scale"][1]  # radius at scale 1, so the scales give 15 -> 35 px
            dots = "".join(f'<circle cx="{ring * math.cos(i * math.pi / 4):.2f}" '
                           f'cy="{ring * math.sin(i * math.pi / 4):.2f}" r="2.6" fill="currentColor"/>'
                           for i in range(mv["dots"]))
            react = ('<div class="mo-react"><span class="mo-ebox"><span>👍</span>' + BURST.format(dots=dots)
                     + '</span><b>2</b></div>')
            cap += (f"<br>Burst: <code>duration-burst {dur['duration-burst']['in']} ms, ease-enter, ring "
                    f"{mv['radius_px'][0]} → {mv['radius_px'][1]} px, alpha 1 → 0</code>. Reduce motion: no growth, "
                    f"no burst; the count changes at once.")
            cards.append(card("reaction", s["name"], "spring-lift: the reaction you add", react,
                              '<div class="mo-react"><span class="mo-ebox"><span>👍</span></span><b>2</b></div>', cap))
            continue
        knob = '<div class="mo-knob-track"><div class="mo-knob"></div></div>'
        cards.append(card("spring", s["name"], s["name"], knob.replace("mo-knob-track", "mo-knob-track lo") + plot,
                          knob.replace("mo-knob-track", "mo-knob-track lo"), cap))
    settle = dur["duration-settle"]
    hold = next(r for r in m["reduce_motion"]["rules"] if r["becomes"] == "hold")["hold_ms"]
    for tint, label, mode, note in (
            ("bg-highlight", "Jumped-to message", "hold", f"reduce motion: tint held {hold} ms, then removed at once"),
            ("accent-subtle", "Sent or arrived message", "none", "reduce motion: no tint (it only decorates)")):
        body = '<div class="mo-tint">A message settles back to its surface</div>'
        cap = f"<code>{tint} → bg-app, duration-settle {settle['in']} ms, ease-settle</code><br>{esc(note)}."
        cards.append(card("tint", "duration-settle", f"duration-settle: {label}", body, body, cap,
                          f' data-tint="{tint}" data-reduced="{mode}"'))
    loops = {lp["name"]: lp for lp in m["loops"]}
    dots = loops["typing-dots"]
    cards.append(card("", "", "duration-loop: typing dots", '<div class="mo-typing run"><i></i><i></i><i></i></div>',
                      '<div class="mo-typing still"><i></i><i></i><i></i></div>',
                      f"<code>{dur['duration-loop']['in']} ms, ease-settle, opacity {dots['opacity'][0]} → "
                      f"{dots['opacity'][1]}, {dots['stagger_ms']} ms stagger, ≤ {dots['max_fps']} fps</code><br>"
                      f"Reduce motion: still at {dots['reduced']['opacity']:.0%}."))
    sk = loops["skeleton"]
    cards.append(card("", "", "duration-pulse: skeleton", '<div class="mo-skel run"><i></i><i></i><i></i></div>',
                      '<div class="mo-skel"><i></i><i></i><i></i></div>',
                      f"<code>{dur['duration-pulse']['in']} ms there and back, ease-settle, alpha {sk['alpha'][0]} → "
                      f"{sk['alpha'][1]}</code><br>Reduce motion: still at full opacity."))
    cards.append(card("", "", "duration-spin: spinner", SPIN.format(cls=" run"),
                      SPIN.format(cls="") + '<div class="mo-spinlabel">Loading…</div>',
                      f"<code>{dur['duration-spin']['in']} ms a turn, ease-linear, ≤ 60 fps</code><br>"
                      "Reduce motion: a still icon with its text label."))
    rows = "".join(f"<tr><td><code>{esc(d['name'])}</code></td><td class=\"num\">{d['in']}</td>"
                   f"<td class=\"num\">{d['exit']}</td><td class=\"use\">{esc(d['usage'])}</td></tr>" for d in m["durations"])
    rows += "".join(f"<tr><td><code>{esc(d['name'])}</code></td><td class=\"num\">{d['value']}</td><td></td>"
                    f"<td class=\"use\">{esc(d['usage'])}</td></tr>" for d in m["delays"])
    blob = json.dumps(m, ensure_ascii=False).replace("</", "<\\/")
    return f"""<section id="motion"><h2>Motion</h2>
<p class="lead">Soft and settling; frequent actions are instant (§7). Each demo plays the token as the kit will, beside
its reduce-motion version (§7.2.5: the reduced fade is opacity only, {red['in']} ms in and {red['exit']} ms out,
linear; springs snap; loops stand still).</p>
<div class="controls"><button class="btn" id="play-all" type="button">Play all</button>
<label class="small"><input type="checkbox" id="slow"> Slow motion (× 4)</label></div>
<div class="mo-grid">{''.join(cards)}</div>
<h3>Durations and delays (ms)</h3><div class="scroll-x"><table class="tbl"><thead><tr><th>Token</th><th>In</th>
<th>Exit</th><th>Use</th></tr></thead><tbody>{rows}</tbody></table></div>
<script type="application/json" id="motion-data">{blob}</script>
</section>"""
