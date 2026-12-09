"""Typography: docs/04 §3 as data (shared): the roles and their jobs, the faces' jobs,
the minimums, scaling and the density rule. Each identity gives the faces and every
role's values (identities/<id>_type.py; its part §3).

Sizes and line heights are px at 100 % text size, comfortable density. Compact
density changes only message text, to `body-compact` (§3, §6).
"""

FACE_JOBS = [("text", "All UI and message text"),
             ("title", "Names of places: workspace and channel titles, onboarding and empty-state headlines; "
                       "may be the text face"),
             ("code", "Code: blocks and inline code; a part may also set `caption` in it")]
# Roles a part may set in its code face (docs/04 §3.2): code, and caption, which is measured text.
CODE_FACE_ROLES = ("code", "caption")
ROLES = [
    ("display", "Onboarding and empty-state headlines"),
    ("title", "Channel name in the header, workspace name in the sidebar header, dialog and settings-page titles"),
    ("heading", "Section headers in settings, panels and dialogs"),
    ("body", "Message text, most UI text, inputs and the composer"),
    ("body-strong", "Author names, bold in messages"),
    ("label", "Sidebar rows, member rows, menu items"),
    ("small", "Secondary text: channel topic, file details, thread summary, the account strip, hints under inputs"),
    ("caption", "Timestamps, counts, category labels, the day divider"),
    ("micro", "Unread and mention badges, key-hint caps"),
    ("code", "Code blocks; inline code takes this role's size inside the line height of the role around it"),
    ("body-compact", "Message text in compact density"),
]
# Named variants components ask for (docs/04 §3.2): role -> {"weights" | "line_heights" | "sizes": [names]}.
# Every part gives each one a value (its §3 ramp table), so the shared text names no number.
VARIANTS = {
    "title": {"sizes": ["workspace"]},
    "body": {"weights": ["button", "mention"]},
    "body-compact": {"weights": ["mention"]},
    "label": {"weights": ["selected", "unread", "name"]},
    "small": {"weights": ["typing", "typing-name", "file-name", "thread"], "sizes": ["typing"]},
    "caption": {"weights": ["count", "reaction", "category", "day-divider"], "sizes": ["category", "day-divider"],
                "line_heights": ["day-divider"]},
    "micro": {"weights": ["gutter-time"]},
}
# The gutter time is a time: it takes caption's face, at micro's size and its gutter-time weight (docs/04 §3.2).
GUTTER_TIME = {"role": "micro", "variant": "gutter-time", "face_from": "caption"}
FIGURES_RULE = {"caption": ("tabular", "fixed"), "micro": ("tabular", "fixed")}  # tabular or monospaced figures
SCALING = {"min": 0.9, "max": 1.3, "round_line_heights": True, "applies_to": "every size and line height in the ramp"}
MINIMUMS = {"badge_key_cap_gutter": "micro", "readable": "caption", "paragraph": "small"}
DENSITY = {"compact_roles": {"body": "body-compact"},
           "rule": "body-compact is the only type size compact density uses; every other role stays"}


def shared():
    return {
        "note": "Roles and their jobs are shared; each identity gives the faces and the values (its type group). "
                "Tracking is drawn as 0: GPUI's TextStyle has no letter-spacing; tracking_wish records what the "
                "identity would set. Tabular roles turn on the face's feature (or use a fixed-width face).",
        "faces": [{"id": i, "usage": u} for i, u in FACE_JOBS],
        "roles": [{"name": n, "usage": u} for n, u in ROLES],
        "figures_rule": {k: list(v) for k, v in FIGURES_RULE.items()},
        "scaling": SCALING,
        "minimums": MINIMUMS,
        "badge_max": "99+",
        "variants": VARIANTS,
        "gutter_time": GUTTER_TIME,
        "density": DENSITY,
    }


def owned(typ):
    faces = {f["id"]: f for f in typ["FACES"]}
    tokens = []
    for name, _ in ROLES:
        face, size, lh, weight, wish, figures, extra = typ["RAMP"][name]
        t = {"name": name, "face": face, "family": faces[face]["family"], "size": size, "line_height": lh,
             "weight": weight, "tracking": 0, "tracking_wish": wish, "figures": figures}
        feat = typ["NUMERALS"].get(face, {}).get("feature")
        if figures == "tabular" and feat:
            t["features"] = [feat]
        t.update(extra)
        if name == GUTTER_TIME["role"]:
            gface = typ["RAMP"][GUTTER_TIME["face_from"]][0]
            t["variant_faces"] = {GUTTER_TIME["variant"]: {"face": gface, "family": faces[gface]["family"]}}
        tokens.append(t)
    return {"faces": typ["FACES"], "tokens": tokens, "italic": typ["ITALIC"], "avatar_initials": typ["INITIALS"],
            "title_fallback": typ["TITLE_FALLBACK"], "numerals": typ["NUMERALS"]}


RUNNING_TEXT = ("body", "small", "body-compact")  # docs/04 §3.3: proportional where the face has them


def figure_problems(typ, ident):
    """Each role's figures are backed by its face (docs/04 §3.3): tabular through a feature, default
    tabular digits or a fixed-width face; fixed only in a fixed-width face; running text proportional
    unless the text face has no proportional figures (its NUMERALS entry says "proportional": False)."""
    out, num = [], typ["NUMERALS"]
    for name, row in typ["RAMP"].items():
        face, figures = row[0], row[5]
        n = num.get(face, {})
        if figures == "tabular" and not (n.get("feature") or n.get("default_tabular") or n.get("fixed_width")):
            out.append(f"{ident}_type: role {name} asks for tabular figures, but the {face} face has no tnum "
                       f"feature, default tabular digits or fixed width")
        if figures == "fixed" and not n.get("fixed_width"):
            out.append(f"{ident}_type: role {name} asks for fixed figures, but the {face} face isn't fixed width")
        if name in RUNNING_TEXT and figures != "proportional" and n.get("proportional", True):
            out.append(f"{ident}_type: role {name} is running text: its figures stay proportional while the "
                       f"{face} face has proportional figures (docs/04 §3.3)")
    return out


def key_problems(typ, ident):
    out = []
    got, want = set(typ["RAMP"]), {n for n, _ in ROLES}
    if got != want:
        out.append(f"{ident}_type: RAMP roles differ: missing {sorted(want - got)}, extra {sorted(got - want)}")
    faces = {f["id"] for f in typ["FACES"]}
    if faces != {i for i, _ in FACE_JOBS}:
        out.append(f"{ident}_type: FACES ids {sorted(faces)} are not text, title and code")
    out += reserved_name_problems(typ, ident)
    for name, row in typ["RAMP"].items():
        if row[0] not in faces:
            out.append(f"{ident}_type: role {name} uses unknown face {row[0]}")
    if typ["RAMP"].get("code", ("code",))[0] != "code":
        out.append(f"{ident}_type: the code role must use the code face")
    if typ["INITIALS"]["tile"]["face"] == "code" and typ["RAMP"]["caption"][0] != "code":
        out.append(f"{ident}_type: the rail tile monogram is in the code face, which only a part that sets caption "
                   f"in it may use (docs/04 §3.2)")
    for name, row in typ["RAMP"].items():
        if name not in CODE_FACE_ROLES and row[0] == "code":
            out.append(f"{ident}_type: role {name} uses the code face, which is for code and caption only "
                       f"(docs/04 §3.2)")
        extra = {k: sorted(v) for k, v in row[6].items()}
        want = {k: sorted(v) for k, v in VARIANTS.get(name, {}).items()}
        if extra != want:
            out.append(f"{ident}_type: role {name} variants {extra} differ from docs/04 §3.2's {want}")
    for role, allowed in FIGURES_RULE.items():
        if role in typ["RAMP"] and typ["RAMP"][role][5] not in allowed:
            out.append(f"{ident}_type: {role} must use tabular or monospaced figures")
    out += figure_problems(typ, ident)
    return out + weight_problems(typ, ident)


def weight_problems(typ, ident):
    """Every weight a part asks for is a style its face bundles (docs/04 §3: all bundled, static files)."""
    styles = {f["id"]: {(s["weight"], bool(s.get("italic"))) for s in f["styles"]} for f in typ["FACES"]}
    asks = []
    for name, row in typ["RAMP"].items():
        asks.append((f"role {name}", row[0], row[3], False))
        asks += [(f"role {name} variant {v}", gutter_face(typ, name, v) or row[0], w, False)
                 for v, w in row[6].get("weights", {}).items()]
    asks += [(f"italic {k}", v["face"], v["weight"], True) for k, v in typ["ITALIC"].items() if isinstance(v, dict)]
    asks += [(what, typ[key]["face"], typ[key]["weight"], False)
             for what, key in (("avatar initials", "INITIALS"), ("title fallback", "TITLE_FALLBACK"))]
    tile = typ["INITIALS"].get("tile", {})
    asks += [("rail tile monogram", tile.get("face"), tile.get("weight"), False)]
    return [f"{ident}_type: {what} asks for {face} {'italic ' if it else ''}{w}, which that face doesn't bundle"
            for what, face, w, it in asks if (w, it) not in styles.get(face, set())]


def gutter_face(typ, role, variant):
    """The face a variant is set in when it isn't its role's: the gutter time takes caption's face."""
    if (role, variant) == (GUTTER_TIME["role"], GUTTER_TIME["variant"]):
        return typ["RAMP"][GUTTER_TIME["face_from"]][0]
    return None


def reserved_name_problems(typ, ident):
    """A face whose licence reserves its name ships unmodified (docs/04 §3.6): no cut instance, no subset."""
    return [f"{ident}_type: face {f['id']} reserves the name {f['reserved_name']!r}, so it ships unmodified; "
            f"it may not carry {k!r}" for f in typ["FACES"] if f.get("reserved_name")
            for k in ("instance", "subset") if k in f]
