"""Identities: the registry, the loader and each identity module's status.

Generator inputs live in docs/design/identities/ (README.md there): <id>.py is the meta,
<id>_colour.py, _type.py, _shape.py, _depth.py and _motion.py hold the values. A module is
  empty     every variable is None (a slot, waiting for its task);
  complete  every variable is set;
  partial   some are set: an error everywhere, naming the missing variables.
palette.py builds every identity whose colour module is complete; tokens.py builds an
identity only when all five are. Modules are loaded by file path, so the D0 folder
docs/design/identity/ never shadows them.
"""
import importlib.util
import os

from icons import OUTLINE_WEIGHTS  # an identity's icon weight is one of these; fill never is

HERE = os.path.dirname(os.path.abspath(__file__))
FOLDER = os.path.join(HERE, "identities")
ORDER = ["matsuri", "washi", "sumi"]
MODULES = ("colour", "type", "shape", "depth", "motion")
META = ("ID", "NAME", "KANJI", "MEANING", "DEFAULT", "TASK", "DOC", "D0_PAGE", "D0_DATA", "ICON")
# Every variable each module must define (None in a slot).
REQUIRED = {
    "colour": ("LADDERS", "SCALES", "SCALE_NOTES", "PEOPLE_HUES", "SELF_HUE", "PEOPLE_NAMES", "PEOPLE", "VALUES",
               "HC"),
    "type": ("FACES", "RAMP", "ITALIC", "INITIALS", "TITLE_FALLBACK", "NUMERALS"),
    "shape": ("RADII", "CORNERS", "LINES", "DENSITY", "VARIANTS"),
    "depth": ("DROP", "RIM", "HC_OUTLINE"),
    "motion": ("DURATIONS", "SPECIAL", "EASINGS", "SPRINGS", "BURST", "ICON_MOTION", "MOVES", "VARIANTS"),
}
_cache = {}


def _load(name):
    if name not in _cache:
        path = os.path.join(FOLDER, name + ".py")
        spec = importlib.util.spec_from_file_location("kizuna_identity_" + name, path)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        _cache[name] = mod
    return _cache[name]


def meta(ident):
    mod = _load(ident)
    return {k: getattr(mod, k) for k in META}


def module(ident, part):
    """The module's variables as a dict."""
    mod = _load(f"{ident}_{part}")
    return {k: getattr(mod, k, None) for k in REQUIRED[part]}


def status(ident, part):
    """-> ("empty" | "complete" | "partial", [missing variable names])."""
    path = os.path.join(FOLDER, f"{ident}_{part}.py")
    if not os.path.exists(path):
        return "missing", list(REQUIRED[part])
    vals = module(ident, part)
    missing = [k for k, v in vals.items() if v is None]
    if not missing:
        return "complete", []
    return ("empty" if len(missing) == len(vals) else "partial"), missing


def complete(ident, parts=MODULES):
    return all(status(ident, p)[0] == "complete" for p in parts)


def built():
    """Identities with every module complete, in ORDER."""
    return [i for i in ORDER if complete(i)]


def default():
    return next(i for i in ORDER if meta(i)["DEFAULT"])


def effective_default():
    """The default if it is complete, otherwise the first complete identity in ORDER."""
    d = default()
    if complete(d):
        return d
    done = built()
    return done[0] if done else None


def summary(ident):
    """One line: built, in progress or slot."""
    m = meta(ident)
    states = {p: status(ident, p)[0] for p in MODULES}
    if all(s == "complete" for s in states.values()):
        return f"{ident:<8} built ({m['TASK']}): every module complete"
    if all(s == "empty" for s in states.values()):
        return f"{ident:<8} slot ({m['TASK']}): not built, not checked"
    done = [p for p, s in states.items() if s == "complete"]
    rest = [p for p, s in states.items() if s != "complete"]
    return f"{ident:<8} in progress ({m['TASK']}): {', '.join(done) or 'nothing'} complete; {', '.join(rest)} not"


def problems(strict=False):
    """Registry errors (always) and, under --strict, every identity that is not complete."""
    out = []
    present = sorted(f[:-3] for f in os.listdir(FOLDER) if f.endswith(".py") and "_" not in f)
    if present != sorted(ORDER):
        out.append(f"identities: ORDER {ORDER} differs from the meta files present {present}")
    defaults = [i for i in ORDER if meta(i)["DEFAULT"]]
    if len(defaults) != 1:
        out.append(f"identities: exactly one DEFAULT is needed, found {defaults}")
    for i in ORDER:
        m = meta(i)
        missing = [k for k in META if m.get(k) is None]
        if missing:
            out.append(f"{i}: meta lacks {missing}")
        ic = m["ICON"] or {}
        if ic.get("weight") not in OUTLINE_WEIGHTS:
            out.append(f"{i}: ICON weight {ic.get('weight')!r} is not an outline weight {OUTLINE_WEIGHTS}")
        elif ic.get("mark_weight") != ("regular" if ic["weight"] == "duotone" else ic["weight"]):
            out.append(f"{i}: ICON mark_weight must be regular for duotone, else the weight itself")
        if ic.get("second_tone") is not None:
            out.append(f"{i}: ICON second_tone {ic.get('second_tone')!r}: docs/04 §8.2 fixes the duotone tone at "
                       "Phosphor's 20 % (None); another value needs the owner's approval first")
        if ic.get("status") not in ("proposed", "approved"):
            out.append(f"{i}: ICON status {ic.get('status')!r} is not proposed or approved")
        for p in MODULES:
            s, miss = status(i, p)
            if s in ("partial", "missing"):
                out.append(f"{i}_{p}: {s}; missing {', '.join(miss)}")
        if strict and not complete(i):
            out.append(f"--strict: {i} is not complete ({m['TASK']})"
                       + (" and it is the default identity" if m["DEFAULT"] else ""))
    return out
