"""Lint docs/04-DESIGN-LANGUAGE.md (the shared document) so it never states an identity's
look: values, names and wording belong to the parts (docs/04-identity-<id>.md).

Rules (§0 is exempt from 1-3: it is the one section that names identities):
  1  no identity name, in any case (also not in a file name such as washi_shape.py);
  2  no face family of a complete identity (Figtree, Fraunces, ...);
  3  no identity-flavoured word (DOC_WORDS) in prose, as a whole word or phrase;
  4  no colour value: hex (3, 6 or 8 digits), oklch(), rgb(), rgba(), hsl() or hsla() in prose;
  5  no identity-owned token with a value beside it: `radius-md` 14, `radius-md`: 14 px,
     `duration-small` is 140 ms (up to a few words between, never across a table cell);
  6  no type value: a role with a size (`body` 15 px, `label` (14.5 / 20)), "`caption`'s 16-px
     line", a weight written as a number ("weight 600", "at 700") or "line height 20";
  7  no line width or radius written as a number (a 1-px edge, a 2px ring, a one-pixel border,
     a 2-px `accent-solid` bar, a 14 px radius): use the line and radius tokens;
  8  no stale icon vocabulary (Tabler, Lucide, stroke bands, pin-filled), except the §8.1
     history sentence and the §8.4 "Replaces" column;
  9  no number with a unit (px, ms, %, °) that is a built identity's value and no shared value,
     unless the phrase is in ALLOW (a shared fact that happens to match);
 10  in §7-§8, no frame count worked out from an identity's durations ("~20 frames") and in
     §8.6 no angle but the shared `icon-turn`.
usage_lint() applies rules 1-3 to every string the shared modules write into design-tokens.json.
"""
import os
import re
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import geometry  # noqa: E402
import identity  # noqa: E402
import motion  # noqa: E402
import type_ramp  # noqa: E402

DOC = os.path.join(os.path.dirname(HERE), "04-DESIGN-LANGUAGE.md")
DOC_WORDS = [r"tea[- ]green", r"paper", r"lamplight", r"notebook", r"warm", r"soft shadow", r"warm ink"]
ALLOWED = [r"soft buttons?", r"Microsoft"]  # "warm" is allowed in §12 (the voice)
STALE = [r"Tabler", r"Lucide", r"stroke bands?", r"icon-stroke", r"pin-filled", r"bookmark-filled", r"24 grid",
         r"24-px grid"]
LINE_WORDS = r"(?:edge|border|line|rule|ring|halo|bar|outline|divider|hairline|underline|caret|stroke|pill)"
# Rule 9: shared facts whose numbers happen to equal an identity's value (the phrase, as written).
ALLOW = [
    "at most 1 px",            # §8.3: a per-icon nudge, shared
    "v1 sank 1 px",            # §9.1: history
    "Volume, 60 %",            # §9.2: an accessible value text, an example
    "1–2 px gutter",           # §8.8.7: the emoji sheet's gutter
    "at 72 px",                # §8.8.1: a measured sheet size
]
UNIT = r"(?:px|ms|%|°)"
# Words of a family name that are ordinary words or type terms, never linted alone (the whole name still is).
GENERIC = {"plus", "space", "sans", "serif", "mono", "grotesque", "text", "display"}


def owned_tokens():
    names = [n for n, _ in geometry.RADIUS] + [n for n, _ in geometry.CORNERS] + [n for n, _, _ in geometry.LINES]
    names += geometry.d_tokens()
    names += [n for n, _, _ in motion.DURATIONS] + [n for n, _ in motion.SPECIAL] + list(motion.EASING_USES)
    names += list(motion.SPRING_USES) + list(motion.ICON_USES)
    return names


def face_families():
    out = []
    for i in identity.built():
        out += [f["family"] for f in identity.module(i, "type")["FACES"]]
        out += [w for f in identity.module(i, "type")["FACES"] for w in f["family"].split()
                if len(w) > 3 and w.isalpha() and w.lower() not in GENERIC]  # "Fraunces", "Jakarta"; never "DM"
    return sorted(set(out), key=len, reverse=True)


# ------------------------------------------------------------------ rule 9's value sets

def _numbers(obj, out):
    """Every number in a nested structure, as an absolute float."""
    if isinstance(obj, bool) or obj is None:
        return out
    if isinstance(obj, (int, float)):
        out.add(abs(float(obj)))
    elif isinstance(obj, dict):
        for v in obj.values():
            _numbers(v, out)
    elif isinstance(obj, (list, tuple)):
        for v in obj:
            _numbers(v, out)
    return out


def shared_numbers():
    """{unit: values} the shared modules hold: every number for px, ms and degrees (whatever its unit
    there), and for % the fractions as percentages plus the font-size range."""
    nums = _numbers([geometry.shared(), motion.shared()], set())
    pct = {round(v * 100, 6) for v in _numbers([geometry.shared(), motion.shared()], set()) if 0 < v <= 1}
    pct |= {round(type_ramp.SCALING[k] * 100, 6) for k in ("min", "max")}
    return {"px": nums, "ms": nums, "°": nums, "%": pct}


def owned_numbers():
    """{unit: values} a built identity gives: px (shape, ramp, burst, icon), ms, % (scales), degrees."""
    out = {"px": set(), "ms": set(), "%": set(), "°": set()}
    for i in identity.built():
        sh, ty, mo = (identity.module(i, p) for p in ("shape", "type", "motion"))
        _numbers([sh["RADII"], sh["LINES"], sh["DENSITY"]], out["px"])
        _numbers([[r[1], r[2]] + list(r[6].get("line_heights", {}).values()) for r in ty["RAMP"].values()], out["px"])
        b = mo["BURST"]
        _numbers([b["radius_px"], b["emoji_max_px"]], out["px"])
        out["%"] |= {round(abs(v) * 100, 6) for v in b["scale"] + [b["emoji_from_scale"]]}
        _numbers([mo["DURATIONS"], mo["SPECIAL"]], out["ms"])
        units = {"px": "px", "ms": "ms", "deg": "°"}
        for v, u in mo["ICON_MOTION"].values():
            if u == "scale":
                out["%"].add(round(abs(v) * 100, 6))
            else:
                out[units[u]].add(abs(float(v)))
    return out


# ------------------------------------------------------------------ the lint

def _sections(doc):
    """[(section number, text)] split at '## ' headings."""
    parts = re.split(r"(?m)^(?=## )", doc)
    out = []
    for p in parts:
        m = re.match(r"## (\d+)\.", p)
        out.append((int(m.group(1)) if m else None, p))
    return out


def _strip_allowed(text, section):
    for a in ALLOWED:
        text = re.sub(a, "", text)
    if section == 12:
        text = re.sub(r"\bwarm\b", "", text)
    return text


def _history(text, section):
    """Drop the places stale icon words may stay: §8.1's history sentence, §8.4's Replaces column."""
    if section != 8:
        return text
    text = re.sub(r"\*\*History\.\*\*[^\n]*", "", text)
    lines = []
    for line in text.split("\n"):
        if line.startswith("| `") and line.count("|") >= 6:
            cells = line.split("|")
            cells[4] = ""  # Our name | Phosphor | Fit | Replaces | Where used
            line = "|".join(cells)
        lines.append(line)
    return "\n".join(lines)


def _subsection(text, line_no):
    """The '### ' heading a line sits under (for rule 10's §8.6 test)."""
    heads = [m.group(1) for m in re.finditer(r"(?m)^### (\S+)", "\n".join(text.split("\n")[:line_no + 1]))]
    return heads[-1] if heads else ""


def _value_hits(prose, owned, shared):
    out = []
    clean = prose
    for a in ALLOW:
        clean = clean.replace(a, "")
    for m in re.finditer(rf"(?<![\w.−-])(\d+(?:\.\d+)?)[- ]?({UNIT})", clean):
        v = float(m.group(1))
        if v in owned[m.group(2)] and v not in shared[m.group(2)]:
            out.append(m.group(0))
    return out


def lint_line(raw, sec, ctx):
    """Every rule but 8 on one line. ctx: names, faces, owned tokens, roles, owned and shared numbers."""
    out = []
    where = f"docs/04 §{sec}" if sec is not None else "docs/04 (head)"
    line = _strip_allowed(raw, sec)
    prose = re.sub(r"`[^`]*`", "", line)  # code spans (glyph and file names) are not prose
    short = raw.strip()[:90]

    def hit(rule, what):
        out.append(f"{where}: rule {rule}, {what}: {short}")

    if sec != 0:
        for name in ctx["names"]:
            if re.search(rf"(?<![A-Za-z]){name}(?![A-Za-z])", line, re.I):
                hit(1, f"names the identity {name}")
        for fam in ctx["faces"]:
            if re.search(rf"\b{re.escape(fam)}\b", line, re.I):
                hit(2, f"names the face {fam}")
                break
        for w in DOC_WORDS:
            if re.search(rf"\b{w}\b", prose, re.I):
                hit(3, f"the word {w!r}")
    if re.search(r"#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3})\b", line) or \
            re.search(r"\b(?:oklch|rgba?|hsla?)\(", prose):
        hit(4, "a colour value")
    for t in ctx["owned"]:
        if re.search(rf"`{re.escape(t)}` \(?(?:−|-)?\d", line) or \
                re.search(rf"`{re.escape(t)}`[^`|\n\d]{{0,24}}?(?:−|-)?\d+(?:\.\d+)? ?(?:{UNIT}|deg)", line):
            hit(5, f"`{t}` with a value")
    for r in ctx["roles"]:
        if re.search(rf"`{r}`[^`|\n\d]{{0,16}}?\(?\d+(?:\.\d+)? ?(?:px|/)", line) or \
                re.search(rf"`{r}`'s \d+(?:\.\d+)?[- ]px", line):
            hit(6, f"`{r}` with a size")
    if re.search(r"\bweights? [1-9]00\b|\bat [1-9]00\b(?! ?(?:ms|px|%|×|lines))|\bline heights? (?:of )?\d", prose):
        hit(6, "a type value written as a number")
    if re.search(rf"\b(?:[1-4](?:\.\d+)?[- ]?px|one-pixel|two-pixel)\s+(?:dashed\s+)?(?:`[a-z-]+`\s+)?{LINE_WORDS}s?\b",
                 line, re.I) or re.search(r"\b[1-4][- ]?px `[a-z-]+`", line):
        hit(7, "a line width as a number")
    if re.search(r"\b\d+(?:\.\d+)?[- ]?px (?:radius|radii|corners?)\b|\b(?:radius|corners?) of \d", prose, re.I):
        hit(7, "a radius as a number (use the radius tokens)")
    if sec not in (None, 0):
        for v in _value_hits(prose, ctx["owned_n"], ctx["shared_n"]):
            hit(9, f"{v!r} is an identity's value")
        if sec in (7, 8) and re.search(r"~?\b\d+ frames\b", prose):
            hit(10, "a frame count from an identity's durations")
        if sec == 8 and ctx.get("sub") == "8.6" and "`icon-turn`" not in line and \
                re.search(r"[+−-]?\d+(?:\.\d+)?°", prose):
            hit(10, "an angle in §8.6")
    return out


def lint(doc):
    out = []
    ctx = {"names": [identity.meta(i)["NAME"] for i in identity.ORDER], "faces": face_families(),
           "owned": owned_tokens(), "roles": [n for n, _ in type_ramp.ROLES],
           "owned_n": owned_numbers(), "shared_n": shared_numbers()}
    for sec, text in _sections(doc):
        for i, raw in enumerate(text.split("\n")):
            ctx["sub"] = _subsection(text, i) if sec == 8 else ""
            out += lint_line(raw, sec, ctx)
        hist = _history(text, sec)
        where = f"docs/04 §{sec}" if sec is not None else "docs/04 (head)"
        for pat in STALE:
            for m in re.finditer(pat, hist):
                out.append(f"{where}: rule 8, stale icon word {m.group(0)!r}")
    return out


def _strings(obj, path, out):
    if isinstance(obj, str):
        out.append((path, obj))
    elif isinstance(obj, dict):
        for k, v in obj.items():
            _strings(v, f"{path}.{k}", out)
    elif isinstance(obj, list):
        for i, v in enumerate(obj):
            _strings(v, f"{path}[{i}]", out)
    return out


def usage_lint(data=None):
    """Rules 1-3 over every string the shared modules write into design-tokens.json (shared)."""
    out = []
    names = [identity.meta(i)["NAME"] for i in identity.ORDER]
    faces = face_families()
    texts = [(p, t) for p, t in (_strings(data["shared"], "shared", []) if data else [])
             if not p.endswith((".phosphor", ".tabler", ".v1", ".name"))]  # glyph names, not prose
    texts += [(f"geometry {n}", u) for n, u in geometry.uses().items()]
    for where, text in texts:
        for name in names:
            if re.search(rf"(?<![A-Za-z]){name}(?![A-Za-z])", text, re.I):
                out.append(f"{where}: rule 1, names {name}")
        for fam in faces:
            if re.search(rf"\b{re.escape(fam)}\b", text, re.I):
                out.append(f"{where}: rule 2, names the face {fam}")
                break
        for w in DOC_WORDS:
            if re.search(rf"\b{w}\b", text, re.I):
                out.append(f"{where}: rule 3, the word {w!r}")
    return out


def run(data=None):
    with open(DOC, encoding="utf-8") as f:
        doc = f.read()
    lines = doc.count("\n")
    return lines, lint(doc) + usage_lint(data)


def main(argv):
    data = None
    if "--with-tokens" in argv:
        import json
        with open(os.path.join(HERE, "design-tokens.json"), encoding="utf-8") as f:
            data = json.load(f)
    lines, problems = run(data)
    print("\n".join(problems))
    print(f"doc_lint: {lines} lines read; {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
