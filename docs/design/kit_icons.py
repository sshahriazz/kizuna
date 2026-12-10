#!/usr/bin/env python3
"""The kit's icon files (docs/04 §8.5): copies the bundled icons into the UI kit.

    python3 -I docs/design/kit_icons.py           # write client/ui-kit/assets/icons/
    python3 -I docs/design/kit_icons.py --check   # fail if that folder is not what this writes

From the design's validated copies (docs/design/identity/src/icons/, checked against the
upstream hashes by `tokens.py --check`), it writes, under our names:

  <weight>/<name>.svg   every bundled icon (icons.py, not UNBUNDLED) in every weight the app
                        ships (design-tokens.json shared.icons.ships, except fill), upstream
                        bytes unchanged; fill/ holds only the active set (pin, bookmark)
  manifest.json         each file's SHA-256, where it came from and its upstream name
  README.md             our name -> Phosphor name, the version, how to add one
  LICENSE               Phosphor's MIT licence (in the app's notices)

The kit's tests (`client/ui-kit/tests/icon_files.rs`) check the same files from Rust: shape,
hashes, the upstream hashes, our own drawing, and the README against `Icon::ALL`.
Python 3.9 standard library only.
"""
import json
import os
import shutil
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import icon_files  # noqa: E402
import icons  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
KIT = os.path.join(ROOT, "client", "ui-kit", "assets", "icons")
TOKENS = os.path.join(HERE, "design-tokens.json")
LICENCE = os.path.join(icon_files.ICON_ROOT, "phosphor", "LICENSE")


def shipped_weights():
    with open(TOKENS, encoding="utf-8") as f:
        return json.load(f)["shared"]["icons"]["ships"]["weights"]


def plan():
    """-> {relative path: (source path, our name, weight)} of every icon file the kit ships."""
    out = {}
    for weight in shipped_weights():
        names = icons.ACTIVE if weight == icons.ACTIVE_WEIGHT else icons.bundled()
        for name in names:
            upstream = icons.PHOSPHOR[name]
            if upstream in icon_files.OWN:
                source = icon_files.own_path(weight, upstream)
            else:
                source = icon_files.phosphor_path(weight, upstream)
            out[f"{weight}/{name}.svg"] = (source, name, weight)
    return out


def manifest(files):
    upstream_files = icon_files.manifest()["phosphor"]["files"]
    entries = {}
    for rel, (source, name, weight) in sorted(files.items()):
        data = icon_files.read_bytes(source)
        icon_files.phosphor(data, weight, os.path.relpath(source, HERE))
        upstream = icons.PHOSPHOR[name]
        entry = {"sha256": icon_files.sha256(data), "upstream": f"{weight}/{upstream}"}
        if upstream in icon_files.OWN:
            entry["source"] = "ours"
        else:
            entry["source"] = "phosphor"
            if upstream_files[f"{weight}/{upstream}"]["sha256"] != entry["sha256"]:
                raise icon_files.IconError(f"{rel}: its source differs from upstream")
        entries[rel] = entry
    lib = icons.LIBRARY
    doc = {
        "note": "Written by docs/design/kit_icons.py; do not edit. Every icon file the kit "
                "embeds, by path under assets/icons: its SHA-256 (hex), its source "
                "(phosphor: upstream bytes, matching the upstream hash in "
                "docs/design/identity/src/icons/manifest.json; ours: drawn on Phosphor's grid "
                "by docs/design/identity/draw_icons.py) and its upstream weight/name.",
        "library": {"name": lib["name"], "version": lib["version"], "licence": lib["licence"],
                    "url": lib["url"]},
        "weights": shipped_weights(),
        "files": entries,
    }
    return json.dumps(doc, indent=2, ensure_ascii=False) + "\n"


def readme():
    lib = icons.LIBRARY
    rows = "\n".join(
        f"| `{name}` | `{icons.PHOSPHOR[name]}` |"
        + (" ours (draw_icons.py) |" if icons.PHOSPHOR[name] in icon_files.OWN else " upstream |")
        for name in icons.bundled())
    weights = ", ".join(f"`{w}/`" for w in shipped_weights())
    return f"""# Icons

Written by `docs/design/kit_icons.py`; do not edit by hand.

{lib['name']} **{lib['version']}** ({lib['licence']}, {lib['copyright']}, {lib['url']}):
one library for every identity, which picks only the weight (docs/04 §8). The files are
upstream bytes, never edited, renamed to our names; `add-reaction` is ours, drawn on Phosphor's
grid by `docs/design/identity/draw_icons.py` (approved by the owner on 2026-12-09).

Folders: {weights}. Every bundled icon ships in each outline weight a built-in identity draws
(its weight and its mark weight; regular always), because the identity switch is one redraw;
`fill/` holds only the active set (`pin`, `bookmark`). The kit embeds them
(`kizuna_ui_kit::icon::Assets`, served as `icons/<weight>/<name>.svg`). `manifest.json` holds
each file's SHA-256 and its upstream name; `LICENSE` is Phosphor's, shipped in the app's
notices.

**Adding an icon:** check that Phosphor {lib['version']} has it, add a row to
`docs/design/icons.py` (`MAPPING`) and docs/04 §8.4, fetch it in every weight
(`docs/design/identity/fetch_icons.py` records the hashes), regenerate the tokens
(`KIZUNA_UPDATE_TOKENS=1`, which adds it to `Icon`), run this folder's generator
(`python3 -I docs/design/kit_icons.py`) and the kit's tests.

| Our name | Phosphor | Source |
|---|---|---|
{rows}
"""


def expected():
    """-> {relative path: bytes} of everything the folder should hold."""
    files = plan()
    out = {rel: icon_files.read_bytes(src) for rel, (src, _, _) in files.items()}
    out["manifest.json"] = manifest(files).encode("utf-8")
    out["README.md"] = readme().encode("utf-8")
    out["LICENSE"] = icon_files.read_bytes(LICENCE)
    return out


def present():
    found = set()
    for base, _, names in os.walk(KIT):
        for n in names:
            found.add(os.path.relpath(os.path.join(base, n), KIT).replace(os.sep, "/"))
    return found


def check():
    want = expected()
    problems = []
    for rel, data in sorted(want.items()):
        path = os.path.join(KIT, rel)
        if not os.path.exists(path):
            problems.append(f"missing {rel}")
        elif icon_files.read_bytes(path) != data:
            problems.append(f"stale {rel}")
    problems += [f"not written by kit_icons.py: {rel}" for rel in sorted(present() - set(want))]
    return problems


def write():
    want = expected()
    if os.path.isdir(KIT):
        shutil.rmtree(KIT)
    for rel, data in want.items():
        path = os.path.join(KIT, rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
    return len(want)


def main(argv):
    if "--check" in argv:
        problems = check()
        for p in problems:
            print(p)
        if problems:
            print("kit icons: STALE; run python3 -I docs/design/kit_icons.py")
            return 1
        print(f"kit icons: {len(plan())} files fresh")
        return 0
    print(f"kit icons: wrote {write()} files to {os.path.relpath(KIT, ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
