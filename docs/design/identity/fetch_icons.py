#!/usr/bin/env python3
"""Fetch the icons and fonts the icon-weight comparison page needs (run once; network).

    python3 -I docs/design/identity/fetch_icons.py

Writes, after validating every file (docs/design/icon_files.py):
  src/icons/manifest.json         every mapped Phosphor name in all six weights: upstream path,
                                  size and SHA-256 (hex, converted from jsDelivr's base64)
  src/icons/phosphor/<weight>/    all bundled names plus star in regular, light and duotone;
                                  thin and bold for the comparison set; the context glyphs in
                                  each identity's weight and mark weight; fill for the active set;
                                  smiley and user-circle-plus in every weight (to draw our
                                  smiley-plus); warning-circle in five weights
  src/icons/tabler/, bootstrap/   the D0 sets' missing comparison glyphs, under our names
  src/fonts/                      400, 600 and 700 Latin woff2 of each D0 text face, IBM Plex
                                  Mono 400 and 500 (Sumi's labels), and each licence
Downloads are untrusted: nothing is executed, and a file that fails validation is not written.
Python 3.9 standard library only.
"""
import base64
import json
import os
import sys
import urllib.request

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
DESIGN = os.path.dirname(HERE)
for _p in (DESIGN, HERE):
    if _p not in sys.path:
        sys.path.insert(0, _p)

import icon_files  # noqa: E402
import icons  # noqa: E402
from icon_weights import context_weights  # noqa: E402
from icon_weights_data import COMPARISON, CONTEXT, FONTS  # noqa: E402

UA = {"User-Agent": "design-docs-fetch/1.0"}
PHOSPHOR = "https://cdn.jsdelivr.net/npm/@phosphor-icons/core@2.1.1"
FLAT = "https://data.jsdelivr.com/v1/packages/npm/@phosphor-icons/core@2.1.1?structure=flat"
TABLER = "https://cdn.jsdelivr.net/npm/@tabler/icons@3.56.0/icons/outline/{}.svg"
BOOTSTRAP = "https://cdn.jsdelivr.net/npm/bootstrap-icons@1.13.1/icons/{}.svg"
# Comparison glyphs D0 did not copy: our name -> upstream name (None: the set has no such glyph).
TABLER_EXTRA = {"wifi-off": "wifi-off", "arrow-down": "arrow-down", "alert-circle": "alert-circle",
                "add-reaction": "mood-plus"}
BOOTSTRAP_EXTRA = {"wifi-off": "wifi-off", "arrow-down": "arrow-down", "alert-circle": "exclamation-circle",
                   "add-reaction": None}


def get(url):
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=30) as r:
        return r.read()


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


def upstream_name(weight, name):
    return f"/assets/{weight}/{name}.svg" if weight == "regular" else f"/assets/{weight}/{name}-{weight}.svg"


def wanted():
    """(weight, Phosphor name) pairs to commit."""
    names = [icons.PHOSPHOR[n] for n in [r[0] for r in icons.MAPPING] if n not in icons.OURS]
    out = {(w, n) for w in ("regular", "light", "duotone") for n in names}
    comp = [icons.PHOSPHOR[n] for n in COMPARISON if n not in icons.OURS] + ["smiley"]
    out |= {(w, n) for w in ("thin", "bold") for n in comp}
    out |= {(w, icons.PHOSPHOR[n]) for w in context_weights() for n in CONTEXT}
    out |= {(icons.ACTIVE_WEIGHT, icons.PHOSPHOR[n]) for n in icons.ACTIVE}
    out |= {(w, n) for w in icons.WEIGHTS for n in ("smiley", "user-circle-plus")}
    out |= {(w, "warning-circle") for w in icons.OUTLINE_WEIGHTS}
    return out


def main():
    flat = json.loads(get(FLAT))
    by_path = {f["name"]: f for f in flat["files"]}
    mapped = [icons.PHOSPHOR[r[0]] for r in icons.MAPPING if r[0] not in icons.OURS] + ["smiley", "user-circle-plus"]
    files = {}
    for name in sorted(set(mapped)):
        for w in icons.WEIGHTS:
            f = by_path[upstream_name(w, name)]
            files[f"{w}/{name}"] = {"path": f["name"], "size": f["size"],
                                    "sha256": base64.b64decode(f["hash"]).hex()}
    count = 0
    for w, name in sorted(wanted()):
        entry = files[f"{w}/{name}"]
        data = get(PHOSPHOR + entry["path"])
        if icon_files.sha256(data) != entry["sha256"]:
            raise SystemExit(f"{w}/{name}: hash differs from the jsDelivr listing")
        icon_files.phosphor(data, w, f"{w}/{name}")
        write(icon_files.phosphor_path(w, name), data)
        count += 1
    extra = {}
    for our, up in TABLER_EXTRA.items():
        data = get(TABLER.format(up))
        icon_files.tabler(data, f"tabler {up}")
        write(os.path.join(icon_files.ICON_ROOT, "tabler", our + ".svg"), data)
        extra[f"tabler/{our}"] = {"upstream": up, "sha256": icon_files.sha256(data)}
    for our, up in BOOTSTRAP_EXTRA.items():
        if up is None:
            continue
        data = get(BOOTSTRAP.format(up))
        icon_files.bootstrap(data, f"bootstrap {up}")
        write(os.path.join(icon_files.ICON_ROOT, "bootstrap", our + ".svg"), data)
        extra[f"bootstrap/{our}"] = {"upstream": up, "sha256": icon_files.sha256(data)}
    fonts = {}
    for fam in FONTS:
        base = f"https://cdn.jsdelivr.net/npm/@fontsource/{fam['package']}@{fam['version']}"
        for wt in fam["weights"]:
            fname = f"{fam['package']}-latin-{wt}-normal.woff2"
            data = get(f"{base}/files/{fname}")
            if data[:4] != b"wOF2" or len(data) > 200 * 1024:
                raise SystemExit(f"{fname}: not a woff2 file under 200 KB")
            write(os.path.join(HERE, "src", "fonts", fname), data)
            fonts[fname] = {"url": f"{base}/files/{fname}", "sha256": icon_files.sha256(data)}
        lic = get(f"{base}/LICENSE")
        if b"SIL OPEN FONT LICENSE" not in lic.upper():
            raise SystemExit(f"{fam['package']}: LICENSE is not the OFL")
        write(os.path.join(HERE, "src", "fonts", f"{fam['package']}-OFL.txt"), lic)
    manifest = {
        "note": "Written by docs/design/identity/fetch_icons.py; do not edit. Phosphor: every mapped name in all "
                "six weights (sha256 in hex); the committed files are the subset under phosphor/<weight>/. "
                "Our own drawings (own/) are made by draw_icons.py and have no upstream hash.",
        "phosphor": {"package": "@phosphor-icons/core", "version": "2.1.1", "files": files},
        "extra": extra,
        "fonts": fonts,
    }
    with open(icon_files.MANIFEST, "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=1, sort_keys=True)
        f.write("\n")
    print(f"phosphor: {count} files written, {len(files)} in the manifest; tabler and bootstrap: {len(extra)}; "
          f"fonts: {len(fonts)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
