#!/usr/bin/env python3
"""Kizuna design tokens v2: generate design-tokens.json (shared, then one block per
identity), the contrast report and the HTML reference, and check them against docs/04
and the identity parts.

    python3 docs/design/tokens.py              # write design-tokens.json, contrast-report.txt, design-language.html
    python3 docs/design/tokens.py --check      # write nothing; exit 1 if any output is stale or a doc differs
    python3 docs/design/tokens.py --strict     # with --check, also fail while any identity is a slot
    python3 docs/design/tokens.py --markdown ID  # print an identity part's value tables (§2-§8) to paste

Sources: docs/design/palette.json (colour, from palette.py), the shared modules here
(type_ramp.py §3, geometry.py §4-§6, depth.py §4.1, motion.py §7, icons.py §8, variants.py §9.0; docs/04)
and docs/design/identities/ (each identity's values; its part docs/04-identity-<id>.md).
Only identities whose five modules are complete are built; slots are listed.
Python 3.9 standard library only.
"""
import importlib.util
import json
import os
import sys

sys.dont_write_bytecode = True  # keep docs/design free of __pycache__
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import colour  # noqa: E402
import depth  # noqa: E402
import doc_check  # noqa: E402
import doc_part  # noqa: E402
import geometry  # noqa: E402
import identity  # noqa: E402
import motion  # noqa: E402
import palette  # noqa: E402
import palette_model  # noqa: E402
import reference  # noqa: E402
import tokens_build  # noqa: E402
import type_ramp  # noqa: E402
import variants  # noqa: E402

OUT_JSON = os.path.join(HERE, "design-tokens.json")
OUT_REPORT = os.path.join(HERE, "contrast-report.txt")
OUT_HTML = os.path.join(HERE, "design-language.html")


def dumps(data):
    return json.dumps(data, indent=1, ensure_ascii=False) + "\n"


def outputs():
    data = tokens_build.build()
    built = identity.built()
    report, fails = colour.contrast_report(built, {i: identity.module(i, "colour") for i in built})
    return data, {OUT_JSON: dumps(data), OUT_REPORT: report, OUT_HTML: reference.render(data)}, fails


def _read(path):
    try:
        with open(path, encoding="utf-8") as f:
            return f.read()
    except FileNotFoundError:
        return None


def module_problems(data):
    """Keys, limits and rules of every built identity's modules."""
    out = []
    for ident in identity.built():
        out += palette_model.key_problems(identity.module(ident, "colour"), ident)
        out += type_ramp.key_problems(identity.module(ident, "type"), ident)
        shape = identity.module(ident, "shape")
        out += geometry.key_problems(shape, ident)
        if not geometry.key_problems(shape, ident) and not type_ramp.key_problems(identity.module(ident, "type"), ident):
            out += geometry.limit_problems(shape, identity.module(ident, "type"), ident)
        out += depth.limit_problems(identity.module(ident, "depth"), shape["LINES"], ident)
        out += motion.key_problems(identity.module(ident, "motion"), ident)
        out += variants.key_problems(shape, identity.module(ident, "motion"), ident)
    out += motion.offset_problems()
    out += tokens_build.partition_problems(data)
    return out


def icon_weights_check():
    spec = importlib.util.spec_from_file_location("icon_weights", os.path.join(HERE, "identity", "icon_weights.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.check()


def registry_blocks():
    """Registry errors that would stop the build itself (meta, ICON, ORDER, DEFAULT): reported, not raised."""
    return [p for p in identity.problems(False) if "_" not in p.split(":")[0]]


def check(strict):
    blocking = registry_blocks()
    if blocking:
        print("FAIL (the identities registry is broken; nothing was built)\n" + "\n".join("  " + p for p in blocking))
        return 1
    data, files, fails = outputs()
    problems = identity.problems(strict)
    for path, text in files.items():
        if _read(path) != text:
            problems.append(f"stale: {os.path.relpath(path)} (run python3 docs/design/tokens.py)")
    if _read(colour.PALETTE_JSON) != palette.dumps(palette.build()[0]):
        problems.append("stale: docs/design/palette.json (run python3 docs/design/palette.py)")
    if fails:
        problems.append(f"contrast: {fails} pairs fail (see contrast-report.txt)")
    keys = module_problems(data)
    problems += keys
    shadows, shadow_problems = reference.shadow_problems(data, files[OUT_HTML])
    problems += shadow_problems
    doc_counts, diffs = doc_check.run(data)
    problems += diffs
    icon_counts, icon_problems = icon_weights_check()
    problems += icon_problems
    print("identities: " + "; ".join(identity.summary(i).strip() for i in identity.ORDER))
    print(f"effective default: {data['effective_default']} (default {data['default_identity']})")
    print("tokens: " + ", ".join(f"{k} {v}" for k, v in tokens_build.counts(data).items()))
    print(f"modules: {len(keys)} key or limit problems; page shadows {shadows} lists, {len(shadow_problems)} reversed wrong")
    print("docs: " + ", ".join(f"{k} {v}" for k, v in doc_counts.items()))
    print(f"docs: {sum(v for k, v in doc_counts.items() if not k.startswith('lint'))} values compared "
          f"(floors add up to {doc_check.floor()}); {len(diffs)} differ")
    print("icons: " + ", ".join(f"{k} {v}" for k, v in icon_counts.items()))
    if problems:
        print("FAIL\n" + "\n".join("  " + p for p in problems))
        return 1
    print("OK: design-tokens.json, contrast-report.txt and design-language.html are fresh; palette.json is fresh; "
          "docs/04 and every identity part match.")
    return 0


def main(argv):
    if "--markdown" in argv:
        rest = [a for a in argv if not a.startswith("--")]
        if not rest or not identity.complete(rest[0]):
            print("--markdown needs a complete identity: " + ", ".join(identity.built()))
            return 1
        print(doc_part.markdown(rest[0]))
        return 0
    if "--check" in argv or "--strict" in argv:
        return check("--strict" in argv)
    blocking = registry_blocks()
    if blocking:
        print("the identities registry is broken; nothing was written:\n" + "\n".join("  " + p for p in blocking))
        return 1
    data, files, fails = outputs()
    for path, text in files.items():
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
        print(f"wrote {os.path.relpath(path)}")
    print("tokens: " + ", ".join(f"{k} {v}" for k, v in tokens_build.counts(data).items()))
    for ident in identity.ORDER:
        print(identity.summary(ident))
    registry = identity.problems(False)  # a partial module fails here too, not only in --check
    print("\n".join(registry))
    if fails:
        print(f"contrast: {fails} pairs fail")
    return 1 if fails or registry else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
