"""Icon files: read and validate the SVGs the design pages and the kit use.

Three profiles, one per set:
  phosphor   @phosphor-icons/core 2.1.1: viewBox 0 0 256 256, root fill="currentColor",
             no width or height, only <path d> children, no stroke anywhere; duotone has
             two paths, the first opacity="0.2"; every other weight one path, no opacity.
  tabler     @tabler/icons 3.56.0 outline: 24 x 24, stroke="currentColor", fill="none";
             the invisible box path (M0 0h24v24H0z) is dropped; path, circle, line,
             polyline and rect children with geometry attributes only.
  bootstrap  bootstrap-icons 1.13.1: viewBox 0 0 16 16, filled with currentColor.

Downloads are untrusted: a file with a DOCTYPE or an ENTITY, or over 64 KB, is
refused before it is parsed. Python 3.9 standard library only.
"""
import hashlib
import json
import os
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
ICON_ROOT = os.path.join(HERE, "identity", "src", "icons")
MANIFEST = os.path.join(ICON_ROOT, "manifest.json")
MAX_BYTES = 64 * 1024
NS = "{http://www.w3.org/2000/svg}"
PHOSPHOR_WEIGHTS = ("thin", "light", "regular", "bold", "fill", "duotone")
TABLER_BOX = "M0 0h24v24H0z"
GEOMETRY = {"path": {"d"}, "circle": {"cx", "cy", "r"}, "line": {"x1", "y1", "x2", "y2"},
            "polyline": {"points"}, "rect": {"x", "y", "width", "height", "rx", "ry"}}


class IconError(ValueError):
    pass


def _root(data, where):
    if len(data) > MAX_BYTES:
        raise IconError(f"{where}: {len(data)} bytes, over {MAX_BYTES}")
    text = data.decode("utf-8")
    if "<!DOCTYPE" in text.upper() or "<!ENTITY" in text.upper():
        raise IconError(f"{where}: has a DOCTYPE or ENTITY")
    root = ET.fromstring(text)
    if root.tag != NS + "svg":
        raise IconError(f"{where}: root is {root.tag}, not svg")
    return root


def _no_stroke(el, where):
    for e in el.iter():
        if any(k.startswith("stroke") for k in e.attrib):
            raise IconError(f"{where}: a stroke attribute on <{e.tag.replace(NS, '')}>")


def phosphor(data, weight, where=""):
    """-> {"viewBox", "layers": [(d, opacity or None)]}."""
    root = _root(data, where)
    a = root.attrib
    if a.get("viewBox") != "0 0 256 256" or a.get("fill") != "currentColor":
        raise IconError(f"{where}: root is not viewBox 0 0 256 256, fill currentColor")
    if "width" in a or "height" in a:
        raise IconError(f"{where}: root has a width or height")
    _no_stroke(root, where)
    kids = list(root)
    layers = []
    for k in kids:
        if k.tag != NS + "path" or set(k.attrib) - {"d", "opacity"} or "d" not in k.attrib or len(k):
            raise IconError(f"{where}: child <{k.tag.replace(NS, '')}> {sorted(k.attrib)} is not a plain path")
        layers.append((k.attrib["d"], k.attrib.get("opacity")))
    if weight == "duotone":
        if len(layers) != 2 or layers[0][1] != "0.2" or layers[1][1] is not None:
            raise IconError(f"{where}: duotone is not two paths with the first at opacity 0.2")
    elif len(layers) != 1 or layers[0][1] is not None:
        raise IconError(f"{where}: {weight} is not one path without opacity")
    return {"viewBox": "0 0 256 256", "layers": layers}


def tabler(data, where=""):
    """-> {"viewBox", "elements": [(tag, attrs)]}, the box path dropped."""
    root = _root(data, where)
    a = root.attrib
    if a.get("viewBox") != "0 0 24 24" or a.get("stroke") != "currentColor" or a.get("fill") != "none":
        raise IconError(f"{where}: root is not a 24 x 24 outline (stroke currentColor, fill none)")
    els = []
    for k in root:
        tag = k.tag.replace(NS, "")
        if tag == "path" and k.attrib.get("d", "").replace(" ", "") == TABLER_BOX.replace(" ", ""):
            continue
        if tag not in GEOMETRY or set(k.attrib) - GEOMETRY[tag] or len(k):
            raise IconError(f"{where}: <{tag}> {sorted(k.attrib)} is not plain geometry")
        els.append((tag, dict(k.attrib)))
    if not els:
        raise IconError(f"{where}: no drawing")
    return {"viewBox": "0 0 24 24", "elements": els}


def bootstrap(data, where=""):
    """-> {"viewBox", "elements": [(tag, attrs)]}."""
    root = _root(data, where)
    a = root.attrib
    if a.get("viewBox") != "0 0 16 16" or a.get("fill") != "currentColor":
        raise IconError(f"{where}: root is not viewBox 0 0 16 16, fill currentColor")
    _no_stroke(root, where)
    els = []
    for k in root:
        tag = k.tag.replace(NS, "")
        if tag not in ("path", "circle", "rect") or len(k):
            raise IconError(f"{where}: <{tag}> is not a plain shape")
        attrs = {n: v for n, v in k.attrib.items() if n in GEOMETRY.get(tag, set()) | {"fill-rule"}}
        els.append((tag, attrs))
    return {"viewBox": "0 0 16 16", "elements": els}


# ------------------------------------------------------------------ files on disk

def phosphor_path(weight, name):
    """Where the comparison copies live: phosphor/<weight>/<name>-<weight>.svg (regular: <name>.svg)."""
    stem = name if weight == "regular" else f"{name}-{weight}"
    return os.path.join(ICON_ROOT, "phosphor", weight, stem + ".svg")


def own_path(weight, name):
    """Our own drawings on Phosphor's grid (draw_icons.py)."""
    return os.path.join(ICON_ROOT, "own", weight, name + ".svg")


def read_bytes(path):
    with open(path, "rb") as f:
        return f.read()


def load_phosphor(weight, name):
    path = own_path(weight, name) if name in OWN else phosphor_path(weight, name)
    return phosphor(read_bytes(path), weight, os.path.relpath(path, HERE))


def load_tabler(our_name):
    path = os.path.join(ICON_ROOT, "tabler", our_name + ".svg")
    return tabler(read_bytes(path), os.path.relpath(path, HERE)) if os.path.exists(path) else None


def load_bootstrap(our_name):
    path = os.path.join(ICON_ROOT, "bootstrap", our_name + ".svg")
    return bootstrap(read_bytes(path), os.path.relpath(path, HERE)) if os.path.exists(path) else None


OWN = {"smiley-plus"}  # drawn by us (draw_icons.py); not in the manifest's upstream hashes


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def manifest():
    with open(MANIFEST, encoding="utf-8") as f:
        return json.load(f)


def verify(required):
    """Check every committed Phosphor file (phosphor/<weight>/) against the manifest.

    required: {(weight, name)} that must be present; files beyond it are checked too.
    -> (files checked, [problems])."""
    m, problems, checked = manifest(), [], 0
    files = m["phosphor"]["files"]
    for weight, name in sorted(required):
        if name in OWN:
            path = own_path(weight, name)
            if not os.path.exists(path):
                problems.append(f"missing our drawing {os.path.relpath(path, HERE)} (run draw_icons.py)")
                continue
            try:
                phosphor(read_bytes(path), weight, path)
            except IconError as e:
                problems.append(str(e))
            checked += 1
            continue
        key = f"{weight}/{name}"
        path = phosphor_path(weight, name)
        if key not in files:
            problems.append(f"manifest has no {key}")
            continue
        if not os.path.exists(path):
            problems.append(f"missing {os.path.relpath(path, HERE)} (run identity/fetch_icons.py)")
            continue
        data = read_bytes(path)
        if sha256(data) != files[key]["sha256"]:
            problems.append(f"{os.path.relpath(path, HERE)} differs from upstream (manifest hash)")
        try:
            phosphor(data, weight, os.path.relpath(path, HERE))
        except IconError as e:
            problems.append(str(e))
        checked += 1
    names = {}  # file name -> (weight, upstream name), for the files no page requires
    for key in files:
        w, n = key.split("/", 1)
        names[os.path.basename(phosphor_path(w, n))] = (w, n)
    for weight in PHOSPHOR_WEIGHTS:
        folder = os.path.join(ICON_ROOT, "phosphor", weight)
        for fname in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
            w_n = names.get(fname)
            if w_n is None or w_n[0] != weight:
                problems.append(f"phosphor/{weight}/{fname}: not a manifest file of this weight")
                continue
            if w_n in required:
                continue
            data = read_bytes(os.path.join(folder, fname))
            if sha256(data) != files[f"{weight}/{w_n[1]}"]["sha256"]:
                problems.append(f"phosphor/{weight}/{fname} differs from upstream (manifest hash)")
            try:
                phosphor(data, weight, fname)
            except IconError as e:
                problems.append(str(e))
            checked += 1
    return checked, problems
