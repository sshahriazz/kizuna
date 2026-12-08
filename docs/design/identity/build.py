#!/usr/bin/env python3
"""Writes the identity pages (washi.html, sumi.html, matsuri.html, index.html).

    python3 docs/design/identity/build.py

Sources live in src/: page.css (shared layout, the sample chat and the motion
stages), chat.html (the sample chat screen), <direction>.html and .css (each
direction's text, skin and motion) and index.html. Palettes come from
<direction>.json through contrast.py, so every colour on a page is the value
the contrast check passed. Standard library only; the output is plain,
self-contained HTML (fonts and Fluent emoji load from public CDNs, for preview).

Placeholders in the sources:
  {{icon:NAME}} {{icon:NAME|classes}}   an inline SVG from the direction's icon set
  {{emoji:NAME}}                         an emoji in the direction's emoji style
  {{chat:THEME}}                         the sample chat screen in one theme
  {{crop:THEME}} / {{crop:DIR:THEME}}    the top-left of the chat screen
  {{demo:NAME}} {{icondemo:NAME}}        a motion demo, standard and reduced side by side
  {{palette}} {{tokens}} {{contrast}} {{icongrid}} {{strip:DIR}} {{notice}}
"""
import html
import os
import re
import sys
from urllib.parse import quote

import contrast as C

SRC = os.path.join(C.HERE, "src")
THEME_CLASS = {"light": "t-light", "dark": "t-dark", "hc-light": "t-hcl", "hc-dark": "t-hcd"}
THEME_LABEL = {"light": "Light", "dark": "Dark", "hc-light": "High contrast, light",
               "hc-dark": "High contrast, dark"}
ICONS = ["hash", "lock", "bell", "bell-off", "search", "users", "plus", "at", "paperclip",
         "smile", "send", "inbox", "threads", "chevron", "file", "download", "compass",
         "check", "dm", "reply"]
FLUENT = "https://cdn.jsdelivr.net/gh/microsoft/fluentui-emoji@main/assets/"
# name: (character, accessible name, Fluent folder, Fluent file stem, has skin tones)
EMOJI = {
    "thumbs": ("👍", "thumbs up", "Thumbs up", "thumbs_up", True),
    "party": ("🎉", "party popper", "Party popper", "party_popper", False),
    "eyes": ("👀", "eyes", "Eyes", "eyes", False),
    "heart": ("❤️", "red heart", "Red heart", "red_heart", False),
    "sparkles": ("✨", "sparkles", "Sparkles", "sparkles", False),
    "rocket": ("🚀", "rocket", "Rocket", "rocket", False),
}
GF = "https://fonts.googleapis.com/css2?"
DIRS = {
    "washi": {
        "icons": "tabler", "stroke": 1.75, "emoji": "font",
        "fonts": GF + "family=Figtree:ital,wght@0,400;0,500;0,600;0,700;1,400"
                      "&family=Fraunces:wght@500;600&family=DM+Mono:wght@400;500"
                      "&family=Noto+Color+Emoji&display=swap",
    },
    "sumi": {
        "icons": "bootstrap", "emoji": "flat",
        "fonts": GF + "family=IBM+Plex+Sans:ital,wght@0,400;0,500;0,600;1,400"
                      "&family=IBM+Plex+Mono:wght@400;500;600&display=swap",
    },
    "matsuri": {
        "icons": "phosphor", "emoji": "3d",
        "fonts": GF + "family=Plus+Jakarta+Sans:ital,wght@0,400;0,500;0,700;0,800;1,400"
                      "&family=Bricolage+Grotesque:wght@700;800&family=Space+Mono:wght@400;700"
                      "&display=swap",
    },
}
ICON_NOTICE = {
    "tabler": "Icons: Tabler Icons 3.56.0, outline, © 2020–2026 Paweł Kuna, MIT licence "
              "(src/icons/tabler/LICENSE).",
    "phosphor": "Icons: Phosphor Icons core 2.1.1, duotone, © 2023 Phosphor Icons, MIT licence "
                "(src/icons/phosphor/LICENSE).",
    "bootstrap": "Icons: Bootstrap Icons 1.13.1, © 2019–2024 The Bootstrap Authors, MIT licence "
                 "(src/icons/bootstrap/LICENSE).",
}
EMOJI_NOTICE = {
    "font": "Emoji: Noto Color Emoji, © Google, SIL Open Font License 1.1, from Google Fonts for preview.",
    "flat": "Emoji: Fluent Emoji (flat), © Microsoft Corporation, MIT licence, from jsDelivr for preview.",
    "3d": "Emoji: Fluent Emoji (3D), © Microsoft Corporation, MIT licence, from jsDelivr for preview.",
}
DEMOS = {
    "send": '<div class="mo-log"><div class="mo-msg old"><b>Mateo</b>Can we try 8 px?</div>'
            '<div class="mo-msg mine"><b>Noa</b>On it, 8 px it is.</div></div>'
            '<div class="mo-compose"><span class="mo-draft">On it, 8 px it is.</span>'
            '<span class="mo-sendbtn">{{icon:send}}</span></div>',
    "arrive": '<div class="mo-log"><div class="mo-msg old"><b>Noa</b>On it, 8 px it is.</div>'
              '<div class="mo-msg new"><b>Aiko</b>Perfect, thank you!</div></div>'
              '<div class="mo-compose"><span class="mo-draft muted">Message #design</span>'
              '<span class="mo-sendbtn">{{icon:send}}</span></div>',
    "react": '<div class="mo-center"><span class="mo-react">'
             '<svg class="mo-burst" viewBox="0 0 80 80" aria-hidden="true">'
             + "".join(f'<circle cx="{40 + 30 * c:.1f}" cy="{40 + 30 * s:.1f}" r="2.6" fill="currentColor"/>'
                       for c, s in [(1, 0), (0.707, 0.707), (0, 1), (-0.707, 0.707), (-1, 0),
                                    (-0.707, -0.707), (0, -1), (0.707, -0.707)])
             + '</svg><span class="mo-ebox">{{emoji:party}}</span>'
               '<span class="mo-count"><b class="c1">2</b><b class="c2">3</b></span></span></div>',
    "panel": '<div class="mo-win"><div class="mo-lines"><i></i><i></i><i></i><i></i><i></i></div>'
             '<div class="mo-panel"><div class="mo-pin">Thread</div>'
             '<div class="mo-lines"><i></i><i></i><i></i></div></div></div>',
    "toast": '<div class="mo-win"><div class="mo-lines"><i></i><i></i><i></i><i></i><i></i></div>'
             '<div class="mo-toast">{{icon:check}}Link copied</div></div>',
    "pill": '<div class="mo-win"><div class="mo-lines"><i></i><i></i><i></i><i></i><i></i><i></i></div>'
            '<div class="mo-pill">3 new messages</div></div>',
}
TAG = re.compile(r"\{\{([a-z]+)(?::([^}|]+))?(?:\|([^}]+))?\}\}")


def read(*parts):
    with open(os.path.join(SRC, *parts), encoding="utf-8") as f:
        return f.read()


# ---------------------------------------------------------------- icons and emoji

_icon_cache = {}


def icon(d, name, classes=""):
    meta = DIRS[d]
    key = (meta["icons"], name)
    if key not in _icon_cache:
        raw = read("icons", meta["icons"], f"{name}.svg")
        m = re.search(r'<svg[^>]*viewBox="([^"]+)"[^>]*>(.*)</svg>', raw, re.S)
        if not m:
            raise ValueError(f"no svg in {key}")
        inner = re.sub(r'<path stroke="none" d="M0 0h24v24H0z" fill="none"\s*/>', "", m.group(2))
        _icon_cache[key] = (m.group(1), re.sub(r"\s+", " ", inner).strip())
    vb, inner = _icon_cache[key]
    if meta["icons"] == "tabler":
        paint = (f'fill="none" stroke="currentColor" stroke-width="{meta["stroke"]}" '
                 'stroke-linecap="round" stroke-linejoin="round"')
    else:
        paint = 'fill="currentColor"'
    cls = f"ic ic-{name} {classes}".strip()
    return f'<svg class="{cls}" viewBox="{vb}" {paint} aria-hidden="true">{inner}</svg>'


def emoji(d, name, classes="k-emoji"):
    char, label, folder, stem, skin = EMOJI[name]
    style = DIRS[d]["emoji"]
    if style == "font":
        return f'<span class="{classes}" role="img" aria-label="{label}">{char}</span>'
    tone = "/Default" if skin else ""
    suffix = "_default" if skin else ""
    if style == "flat":
        path = f"{folder}{tone}/Flat/{stem}_flat{suffix}.svg"
    else:
        path = f"{folder}{tone}/3D/{stem}_3d{suffix}.png"
    return f'<img class="{classes}" src="{FLUENT}{quote(path)}" alt="{char}" title="{label}" loading="lazy">'


# ---------------------------------------------------------------- colour helpers


def theme_chain(data, theme):
    chain = [data["themes"][theme]]
    while "extends" in chain[-1]:
        chain.append(data["themes"][chain[-1]["extends"]])
    return chain


def shadow(data, theme):
    for spec in theme_chain(data, theme):
        if "shadow" in spec:
            return spec["shadow"]
    return [0, 0, 0, 0.5] if theme_chain(data, theme)[-1]["base"] == "dark" else [20, 20, 30, 0.12]


def css_vars(data, theme):
    tokens, _, _ = C.resolve_theme(data, theme)
    lines = [f"--{name.replace('.', '-')}:{c.hex};" for name, c in sorted(tokens.items())]
    r, g, b, a = shadow(data, theme)
    lines.append(f"--shadow:{r} {g} {b};--shadow-a:{a};")
    lines.append(f"color-scheme:{'dark' if theme_chain(data, theme)[-1]['base'] == 'dark' else 'light'};")
    return "".join(lines)


def tokens_css(d):
    data = C.load(d)
    out = [f"/* {data['name']}: tokens generated from {d}.json */"]
    for theme, cls in THEME_CLASS.items():
        out.append(f".d-{d}.{cls},.d-{d} .{cls}{{{css_vars(data, theme)}}}")
    out.append(f".d-{d}.t-auto{{{css_vars(data, 'light')}}}")
    out.append(f"@media (prefers-color-scheme: dark){{.d-{d}.t-auto{{{css_vars(data, 'dark')}}}}}")
    out.append(f"@media (prefers-contrast: more){{.d-{d}.t-auto{{{css_vars(data, 'hc-light')}}}}}")
    out.append(f"@media (prefers-contrast: more) and (prefers-color-scheme: dark)"
               f"{{.d-{d}.t-auto{{{css_vars(data, 'hc-dark')}}}}}")
    return "\n".join(out)


def direction_css(d):
    """The direction's CSS, plus its reduced-motion block repeated under the OS setting."""
    css = read(f"{d}.css")
    blocks = re.findall(r"/\* @reduced \*/(.*?)/\* @end \*/", css, re.S)
    if blocks:
        swapped = "".join(blocks).replace(".mo-reduced", ".mo-std")
        css += "\n@media (prefers-reduced-motion: reduce) {" + swapped + "}\n"
    return css


def sw(c, small=True):
    sub = f"<small>{c.oklch}</small>" if small else ""
    return (f'<span class="swc"><i class="sw" style="background:{c.hex}"></i>'
            f'<span><code>{c.hex}</code>{sub}</span></span>')


# ---------------------------------------------------------------- generated sections


def palette_html(d):
    data = C.load(d)
    light = C.resolve_theme(data, "light")
    dark = C.resolve_theme(data, "dark")
    out = []
    for scale, title in (("neutral", "Neutrals"), ("accent", "Accent")):
        out.append(f"<h3>{title}</h3>")
        for label, (_, scales, _) in (("light", light), ("dark", dark)):
            cells = "".join(f'<i style="background:{c.hex}" title="{scale}.{i + 1} {c.hex}"></i>'
                            for i, c in enumerate(scales[scale]))
            out.append(f'<div class="frame-label">{label.capitalize()}</div><div class="strip">{cells}</div>')
        rows = []
        for i in range(C.STEPS):
            uses = []
            for (tok, _, _), name in ((light, "light"), (dark, "dark")):
                names = sorted(t for t, c in tok.items() if c.source == f"{scale}.{i + 1}")
                uses.append(", ".join(f"<code>{t}</code>" for t in names) or '<span class="muted">–</span>')
            rows.append(f"<tr><td class='num'>{i + 1}</td><td>{C.STEP_ROLES[i]}</td>"
                        f"<td>{sw(light[1][scale][i])}</td><td>{sw(dark[1][scale][i])}</td>"
                        f"<td class='small'>{uses[0]}</td><td class='small'>{uses[1]}</td></tr>")
        out.append('<div class="scroll-x"><table class="tbl"><thead><tr><th>Step</th><th>Role</th>'
                   '<th>Light</th><th>Dark</th><th>Tokens (light)</th><th>Tokens (dark)</th></tr></thead>'
                   f"<tbody>{''.join(rows)}</tbody></table></div>")
    # status
    out.append("<h3>Status</h3><p class='muted small'>Each status is a set of four: a tinted background, "
               "a border, a solid (icons, presence, danger buttons) and a text colour. "
               "Status colours mean status only; they are never decoration.</p>")
    rows = []
    for s in ("success", "warning", "danger", "info"):
        for part in ("bg", "border", "solid", "text"):
            t = f"{s}.{part}"
            cells = "".join(f"<td>{sw(C.resolve_theme(data, th)[0][t])}</td>" for th in C.THEMES)
            first = f"<td rowspan='4'><b>{s.capitalize()}</b></td>" if part == "bg" else ""
            rows.append(f"<tr>{first}<td><code>{t}</code></td>{cells}</tr>")
    heads = "".join(f"<th>{THEME_LABEL[t]}</th>" for t in C.THEMES)
    out.append(f'<div class="scroll-x"><table class="tbl"><thead><tr><th>Status</th><th>Token</th>{heads}'
               f"</tr></thead><tbody>{''.join(rows)}</tbody></table></div>")
    cards = []
    for theme in ("light", "dark"):
        tok = C.resolve_theme(data, theme)[0]
        for s, msg in (("success", "Saved. Everyone sees the new name."),
                       ("warning", "Reconnecting. Messages will send when you are back."),
                       ("danger", "Couldn’t send. Try again."),
                       ("info", "This channel is read-only for guests.")):
            cards.append(
                f'<div class="status-card" style="background:{tok[s + ".bg"].hex};'
                f'border-color:{tok[s + ".border"].hex};color:{tok[s + ".text"].hex}">'
                f'<i class="dot" style="background:{tok[s + ".solid"].hex}"></i>'
                f'<span><b>{s.capitalize()} · {theme}</b>{msg}</span></div>')
    out.append(f'<div class="status-grid">{"".join(cards)}</div>')
    # people
    out.append("<h3>People</h3><p class='muted small'>Six hues, assigned per person (a stable hash of the "
               "account), for avatars and, where the direction uses it, names. Your own hue is fixed.</p>")
    rows = []
    for theme in C.THEMES:
        tok = C.resolve_theme(data, theme)[0]
        avs = "".join(f'<span class="k-av" style="--av:34px;--av-bg:{tok[f"avatar.{i}"].hex};'
                      f'color:{tok["text.on-avatar"].hex};border-radius:var(--av-r)">'
                      f'{"ABCDEF"[i - 1]}</span>' for i in range(1, 7))
        names = "".join(f'<b style="color:{tok[f"person.{i}"].hex}">Name {i}</b>' for i in range(1, 7))
        rows.append(f'<tr><td>{THEME_LABEL[theme]}</td><td style="background:{tok["bg.app"].hex}">'
                    f'<span style="display:flex;gap:8px">{avs}</span></td>'
                    f'<td style="background:{tok["bg.app"].hex}"><span style="display:flex;gap:12px">{names}</span></td></tr>')
    out.append('<div class="scroll-x"><table class="tbl"><thead><tr><th>Theme</th><th>Avatars</th>'
               f"<th>Names</th></tr></thead><tbody>{''.join(rows)}</tbody></table></div>")
    return "\n".join(out)


def tokens_html(d):
    data = C.load(d)
    res = {t: C.resolve_theme(data, t)[0] for t in C.THEMES}
    heads = "".join(f"<th>{THEME_LABEL[t]}</th>" for t in C.THEMES)
    rows = "".join(f"<tr><td><code>{name}</code></td>"
                   + "".join(f"<td>{sw(res[t][name])}</td>" for t in C.THEMES) + "</tr>"
                   for name in sorted(res["light"]))
    return (f"<details><summary>All {len(res['light'])} semantic tokens in four themes</summary>"
            f'<div class="scroll-x"><table class="tbl"><thead><tr><th>Token</th>{heads}</tr></thead>'
            f"<tbody>{rows}</tbody></table></div></details>")


def contrast_html(d):
    data = C.load(d)
    rows = []
    for theme in C.THEMES:
        tok = C.resolve_theme(data, theme)[0]
        hc = data["themes"][theme].get("high_contrast", False)
        n = ok = 0
        worst_t = worst_u = 99.0
        for fg, bg, kind in C.checks():
            r = C.contrast(tok[fg].hex, tok[bg].hex)
            n += 1
            ok += r >= C.MIN[hc][kind] - 1e-9
            if kind == C.TEXT:
                worst_t = min(worst_t, r)
            else:
                worst_u = min(worst_u, r)
        rows.append(f"<tr><td>{THEME_LABEL[theme]}</td><td class='num'><span class='pass'>{ok} of {n}</span></td>"
                    f"<td class='num'>{C.MIN[hc][C.TEXT]}:1 · lowest {worst_t:.2f}</td>"
                    f"<td class='num'>{C.MIN[hc][C.UI]}:1 · lowest {worst_u:.2f}</td></tr>")
    return ('<table class="tbl"><thead><tr><th>Theme</th><th>Pairs passing</th><th>Text (min · lowest)</th>'
            f"<th>UI parts (min · lowest)</th></tr></thead><tbody>{''.join(rows)}</tbody></table>")


def icongrid_html(d):
    cells = "".join(f"<figure>{icon(d, n)}<figcaption>{n}</figcaption></figure>" for n in ICONS)
    return f'<div class="icon-grid">{cells}</div>'


def strip_html(d):
    data = C.load(d)
    out = []
    for theme in ("light", "dark"):
        _, scales, _ = C.resolve_theme(data, theme)
        cells = "".join(f'<i style="background:{c.hex}"></i>' for c in scales["neutral"])
        acc = "".join(f'<i style="background:{c.hex}"></i>' for c in scales["accent"])
        out.append(f'<div class="strip mini">{cells}</div><div class="strip mini">{acc}</div>')
    tok = C.resolve_theme(data, "light")[0]
    st = "".join(f'<i style="background:{tok[s + ".solid"].hex}" title="{s}"></i>'
                 for s in ("success", "warning", "danger", "info"))
    out.append(f'<div class="strip mini status">{st}</div>')
    return "".join(out)


def pair(d, inner):
    return ('<div class="mo-pair">'
            f'<div class="mo-stage mo-std {inner[0]}"><span class="mo-tag">Standard</span>{inner[1]}</div>'
            f'<div class="mo-stage mo-reduced {inner[0]}"><span class="mo-tag">Reduce motion</span>{inner[1]}</div>'
            "</div>")


# ---------------------------------------------------------------- rendering


def render(text, d):
    def sub(m):
        kind, arg, extra = m.group(1), m.group(2), m.group(3)
        if kind == "icon":
            return icon(d, arg, extra or "")
        if kind == "emoji":
            return emoji(d, arg, extra or "k-emoji")
        if kind == "chat":
            return f'<div class="{THEME_CLASS[arg]}">{render(read("chat.html"), d)}</div>'
        if kind == "crop":
            parts = arg.split(":")
            dd, theme = (parts[0], parts[1]) if len(parts) == 2 else (d, parts[0])
            return f'<div class="crop {THEME_CLASS[theme]}">{render(read("chat.html"), dd)}</div>'
        if kind == "demo":
            return pair(d, (f"demo-{arg}", render(DEMOS[arg], d)))
        if kind == "icondemo":
            return pair(d, (f"wide idemo-{arg}", icon(d, arg, f"mo-icon ib-{arg}")))
        if kind == "palette":
            return palette_html(d)
        if kind == "tokens":
            return tokens_html(d)
        if kind == "contrast":
            return contrast_html(d)
        if kind == "icongrid":
            return icongrid_html(d)
        if kind == "strip":
            return strip_html(arg)
        if kind == "notice":
            meta = DIRS[arg or d]
            text = read("icons", meta["icons"], "LICENSE")
            return (html.escape(ICON_NOTICE[meta["icons"]] + " " + EMOJI_NOTICE[meta["emoji"]])
                    + f"<details><summary>Icon licence text</summary><pre class=\"small\">{html.escape(text)}</pre></details>")
        raise KeyError(f"unknown placeholder {m.group(0)}")
    return TAG.sub(sub, text)


def head(title, fonts, css):
    links = "".join(f'<link rel="stylesheet" href="{html.escape(u)}">' for u in fonts)
    return ("<!DOCTYPE html>\n<html lang=\"en-GB\">\n<head>\n<meta charset=\"utf-8\">\n"
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n"
            f"<title>{html.escape(title)}</title>\n"
            "<!-- Generated by build.py from src/ and the palettes; edit those, not this file. -->\n"
            '<link rel="preconnect" href="https://fonts.googleapis.com">'
            '<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>\n'
            f"{links}\n<style>\n{css}\n</style>\n</head>\n")


def build_direction(d):
    data = C.load(d)
    css = "\n".join([tokens_css(d), read("page.css"), direction_css(d)])
    body = render(read(f"{d}.html"), d)
    page = head(f"Kizuna v2 identity: {data['name']}", [DIRS[d]["fonts"]], css)
    page += f'<body class="d-{d} t-auto">\n{body}\n</body>\n</html>\n'
    return page


def build_index():
    css = "\n".join([tokens_css(d) for d in C.DIRECTIONS] + [read("page.css")]
                    + [direction_css(d) for d in C.DIRECTIONS] + [read("index.css")])
    body = TAG.sub(lambda m: render(m.group(0), m.group(2).split(":")[0])
                   if m.group(1) in ("crop", "strip") else m.group(0), read("index.html"))
    page = head("Kizuna v2 identity: three directions", [DIRS[d]["fonts"] for d in C.DIRECTIONS], css)
    page += f'<body class="d-index t-auto">\n{body}\n</body>\n</html>\n'
    return page


def main():
    outputs = {f"{d}.html": build_direction(d) for d in C.DIRECTIONS}
    outputs["index.html"] = build_index()
    for name, text in outputs.items():
        leftover = TAG.search(text)
        if leftover:
            raise SystemExit(f"{name}: unresolved placeholder {leftover.group(0)}")
        with open(os.path.join(C.HERE, name), "w", encoding="utf-8") as f:
            f.write(text)
        print(f"wrote {name} ({len(text) // 1024} KiB)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
