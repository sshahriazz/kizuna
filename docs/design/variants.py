"""Structure variants: docs/04 §9.0 as data (shared). A few components are drawn in a
different structure by an identity's D0 page, not only with other values: where a message's
time sits, the day divider's label, the presence marks' shape, a hint beside the workspace
name, the typing dots' loop and the bell's moment. Each is a named choice the kit switches on;
screens read the choice, never the identity. Each identity gives its choices: the shape ones
in identities/<id>_shape.py VARIANTS, the motion ones in identities/<id>_motion.py VARIANTS.
"""

# (name, module that holds the choice, {choice: what it draws}, where docs/04 uses it)
CHOICES = [
    ("message-time", "shape", {
        "trail": "The time after the author's name, `space-2` after it on the same baseline",
        "lead": "The time first in the name line, in a column `size-time-lead` wide, then the name",
    }, "9.6 Message row"),
    ("day-divider", "shape", {
        "chip": "The label centred between two rules, in a `corner-pill` chip",
        "plain": "The label at the start of the line with no chip, then one rule to the end, `space-2` after it",
    }, "9.6 Day divider"),
    ("presence-shape", "shape", {
        "round": "Filled circle, crescent, circle with a bar, hollow ring",
        "square": "Filled square, a square with its top-left half cut away, square with a bar, hollow square; "
                  "corners `corner-presence`",
    }, "9.7 Presence"),
    ("workspace-hint", "shape", {
        "none": "The workspace name alone",
        "shortcut": "The quick switcher's shortcut as a key cap (9.7) after the workspace name, `space-2` after it",
    }, "9.4 Sidebar"),
    ("typing-dots", "motion", {
        "wave": "The opacity wave of §7.3 row 38",
        "step": "One dot lit at a time, stepping with no easing: three steps per `duration-loop`",
    }, "9.6 Typing indicator"),
    ("bell", "motion", {
        "swing": "The decaying swing of §8.6",
        "tick": "Three equal ticks of `icon-swing` (one way, back, the first way again), then rest, linear, "
                "over `duration-swing`",
    }, "8.6 Micro-animations"),
]
# The stepped typing dots: the lit dot's opacity and the others'; under reduce motion all three rest at
# the shared loop's reduced opacity (motion.LOOPS).
STEP = {"lit": 1.0, "rest": 0.3, "steps": 3}
NAMES = [n for n, _, _, _ in CHOICES]


def shared():
    return {
        "note": "Structure variants (docs/04 §9.0): each identity picks one choice per variant; screens read "
                "the choice, never the identity.",
        "variants": [{"name": n, "module": m, "choices": dict(ch), "where": w} for n, m, ch, w in CHOICES],
        "step": STEP,
    }


def choices(shape, mo):
    """{variant: choice} for one identity, in CHOICES order."""
    have = dict(shape["VARIANTS"], **mo["VARIANTS"])
    return {n: have[n] for n in NAMES}


def owned(shape, mo):
    return {"tokens": [{"name": n, "choice": c} for n, c in choices(shape, mo).items()]}


def key_problems(shape, mo, ident):
    out = []
    for part, mod in (("shape", shape), ("motion", mo)):
        want = {n for n, m, _, _ in CHOICES if m == part}
        got = set(mod["VARIANTS"] or {})
        if got != want:
            out.append(f"{ident}_{part}: VARIANTS keys differ: missing {sorted(want - got)}, extra {sorted(got - want)}")
            continue
        for n, m, ch, _ in CHOICES:
            if m == part and mod["VARIANTS"][n] not in ch:
                out.append(f"{ident}_{part}: VARIANTS {n} is {mod['VARIANTS'][n]!r}, not one of {sorted(ch)}")
    if not out:  # square presence marks need a corner limit; round ones none
        square = shape["VARIANTS"]["presence-shape"] == "square"
        if square != (shape["CORNERS"]["corner-presence"][1] is not None):
            out.append(f"{ident}_shape: corner-presence {shape['CORNERS']['corner-presence']} doesn't match "
                       f"presence-shape {shape['VARIANTS']['presence-shape']!r} (square: a limit; round: none)")
    return out


def markdown_rows(mod, part):
    """A part's table rows for the variants its shape or motion module holds: [variant, choice, what it draws]."""
    have = mod["VARIANTS"]
    return [[f"`{n}`", f"`{have[n]}`", ch[have[n]]] for n, m, ch, _ in CHOICES if m == part]
