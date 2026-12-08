"""Lint docs/04-DESIGN-LANGUAGE.md (the shared document) so it never states an identity's
look: values, names and wording belong to the parts (docs/04-identity-<id>.md).

Rules (§0 is exempt from 1-3: it is the one section that names identities):
  1  no identity name (also in the token uses of palette.py and the shared modules);
  2  no face family of a complete identity (Figtree, Fraunces, ...);
  3  no identity-flavoured word (DOC_WORDS) in prose, as a whole word or phrase;
  4  no hex colour;
  5  no identity-owned token followed by a value (`radius-md` 14, `duration-small` 140 ms);
  6  no type role followed by a size (`body` 15 px, `label` (14.5 / 20));
  7  no line width written as a number (a 1-px edge, a 2 px ring): use the line tokens;
  8  no stale icon vocabulary (Tabler, Lucide, stroke bands, pin-filled), except the §8.1
     history sentence and the §8.4 "Replaces" column.
`python3 docs/design/doc_lint.py --suspects` also prints softer hits (bare numbers beside
owned tokens) for a person to read; they never fail.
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
import palette_model  # noqa: E402
import type_ramp  # noqa: E402

DOC = os.path.join(os.path.dirname(HERE), "04-DESIGN-LANGUAGE.md")
DOC_WORDS = ["tea-green", "paper", "lamplight", "notebook", "warm", "soft shadow", "warm ink"]
ALLOWED = [r"soft buttons?", r"Microsoft"]  # "warm" is allowed in §12 (the voice)
STALE = [r"Tabler", r"Lucide", r"stroke bands?", r"icon-stroke", r"pin-filled", r"bookmark-filled", r"24 grid",
         r"24-px grid"]
LINE_WORDS = r"(?:edge|border|line|rule|ring|halo|bar|outline|divider|hairline|underline|caret|stroke|pill)"


def owned_tokens():
    names = [n for n, _ in geometry.RADIUS] + [n for n, _, _ in geometry.LINES] + geometry.d_tokens()
    names += [n for n, _, _ in motion.DURATIONS] + [n for n, _ in motion.SPECIAL] + list(motion.EASING_USES)
    names += list(motion.SPRING_USES) + list(motion.ICON_USES)
    return names


def face_families():
    out = []
    for i in identity.built():
        out += [f["family"] for f in identity.module(i, "type")["FACES"]]
        out += [f["family"].split()[0] for f in identity.module(i, "type")["FACES"]
                if len(f["family"].split()[0]) > 3]  # "Fraunces" alone, but never "DM" (DM rows)
    return sorted(set(out), key=len, reverse=True)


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


def lint(doc):
    out = []
    names = [identity.meta(i)["NAME"] for i in identity.ORDER]
    faces = face_families()
    owned = owned_tokens()
    roles = [n for n, _ in type_ramp.ROLES]
    for sec, text in _sections(doc):
        where = f"docs/04 §{sec}" if sec is not None else "docs/04 (head)"
        for raw in text.split("\n"):
            line = _strip_allowed(raw, sec)
            prose = re.sub(r"`[^`]*`", "", line)  # code spans (glyph and file names) are not prose
            if sec != 0:
                for name in names:
                    if re.search(rf"\b{name}\b", line):
                        out.append(f"{where}: rule 1, names the identity {name}: {raw.strip()[:90]}")
                for fam in faces:
                    if re.search(rf"\b{re.escape(fam)}\b", line):
                        out.append(f"{where}: rule 2, names the face {fam}: {raw.strip()[:90]}")
                        break
                for w in DOC_WORDS:
                    if re.search(rf"\b{re.escape(w)}\b", prose, re.I):
                        out.append(f"{where}: rule 3, the word {w!r}: {raw.strip()[:90]}")
            if re.search(r"#[0-9a-fA-F]{6}\b", line):
                out.append(f"{where}: rule 4, a hex colour: {raw.strip()[:90]}")
            for t in owned:
                if re.search(rf"`{re.escape(t)}` \(?(?:−|-)?\d", line):
                    out.append(f"{where}: rule 5, `{t}` followed by a value: {raw.strip()[:90]}")
            for r in roles:
                if re.search(rf"`{r}` \(?\d+(?:\.\d+)? ?(?:px|/)", line):
                    out.append(f"{where}: rule 6, `{r}` followed by a size: {raw.strip()[:90]}")
            if re.search(rf"\b[1-4][- ]px (?:dashed )?(?:`[a-z-]+` )?{LINE_WORDS}s?\b", line):
                out.append(f"{where}: rule 7, a line width as a number: {raw.strip()[:90]}")
        hist = _history(text, sec)
        for pat in STALE:
            for m in re.finditer(pat, hist):
                out.append(f"{where}: rule 8, stale icon word {m.group(0)!r}")
    return out


def usage_lint():
    """Rule 1 and 3 over the token uses the shared modules write into design-tokens.json."""
    out = []
    names = [identity.meta(i)["NAME"] for i in identity.ORDER]
    texts = list(palette_model.USAGE.items()) + [(n, u) for n, _, u in geometry.LINES]
    texts += [(n, u) for n, u in geometry.RADIUS] + list(geometry.uses().items())
    for tok, use in texts:
        for name in names:
            if re.search(rf"\b{name}\b", use):
                out.append(f"usage of {tok}: rule 1, names {name}")
        for w in DOC_WORDS:
            if re.search(rf"\b{re.escape(w)}\b", use, re.I):
                out.append(f"usage of {tok}: rule 3, the word {w!r}")
    return out


def suspects(doc):
    """Bare numbers within a few words after an owned token: for a person to read."""
    out = []
    for t in owned_tokens():
        for m in re.finditer(rf"`{re.escape(t)}`[^`\n]{{0,24}}?\b(\d+(?:\.\d+)?) ?(px|ms|%)", doc):
            out.append(f"suspect: `{t}` … {m.group(1)} {m.group(2)}")
    return out


def run():
    with open(DOC, encoding="utf-8") as f:
        doc = f.read()
    lines = doc.count("\n")
    return lines, lint(doc) + usage_lint()


def main(argv):
    lines, problems = run()
    print("\n".join(problems))
    if "--suspects" in argv:
        with open(DOC, encoding="utf-8") as f:
            print("\n".join(suspects(f.read())))
    print(f"doc_lint: {lines} lines read; {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
