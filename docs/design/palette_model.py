"""The shared colour contract (docs/04 §2): token names, groups and uses, the four
themes, the step roles, the pairs the kit draws and their minimums, and how an
identity's colour module (identities/<id>_colour.py) resolves into tokens.

An identity owns its values (ladders, scales, people hues, each token's recipe,
high-contrast overrides); every identity shares everything here.
"""
from oklch import Colour, contrast, hue_distance

THEMES = [("light", "Light", "light", False), ("dark", "Dark", "dark", False),
          ("high-contrast-light", "High contrast light", "light", True),
          ("high-contrast-dark", "High contrast dark", "dark", True)]
STEPS = 12
STEP_ROLES = ["App background", "Subtle background", "UI element background",
              "Hovered UI element", "Selected / active element", "Subtle border, separator",
              "UI element border", "Strong border, hovered border", "Solid fill",
              "Hovered solid fill", "Low-contrast text", "High-contrast text"]
PEOPLE_SLOTS = 16
PEOPLE_MIN_SPACING = 12  # no two people hues nearer than this many degrees (G39, owner decision 15)
PEOPLE_MIN_DISTANCE = 50  # no other person's hue within this many degrees of the accent (yours)

# (name, use). Uses name no identity's values; each identity's values are in its part (§2).
TOKENS = [
    ("bg-rail", "Workspace rail: the furthest back."),
    ("bg-sunken", "Text inputs and code blocks: set into the surface."),
    ("bg-sidebar", "Channel sidebar: one step back from bg-app."),
    ("bg-app", "Main pane and message list (surface 0)."),
    ("bg-raised", "Cards, attachments, the composer (surface 1); with border-edge and its level's shadow (§4.1)."),
    ("bg-overlay", "Menus, popovers, dialogs, toasts (surface 2)."),
    ("scrim", "Backdrop behind modals."),
    ("rim-light", "Top-edge highlight on raised surfaces where the identity has a rim (none in high contrast, §4.1)."),
    ("shadow-ink", "Colour of every drop shadow, only ever at a level's opacity (§4.1)."),
    ("bg-hover", "State layer: hovered rows, messages, items and ghost buttons."),
    ("bg-control", "Resting fill of soft buttons, chips and tags."),
    ("bg-pressed", "State layer: pressed, and hovered chips or soft buttons."),
    ("bg-selected", "Selected channel or row (opaque); text-primary sits on it."),
    ("bg-highlight", "A message you jumped to (link, search, pin, reply): a marker tint, apart from the accent, "
                     "that fades out."),
    ("text-selection", "Selected text in messages and inputs."),
    ("border-subtle", "Dividers, pane edges and the edges of sunken things (wells, fields, code blocks)."),
    ("border-edge", "Edges of raised and interactive things at rest: cards, panels, files and link cards, reaction and "
                    "filter chips, menus, popovers, toasts and dialogs (decorative; the fill marks the control)."),
    ("border-strong", "Emphasised dividers; edges of floating toolbars."),
    ("border-control", "Outlines of inputs, checkboxes, radios and switches (3:1)."),
    ("text-primary", "Body text and names on every surface."),
    ("text-secondary", "Secondary labels, channel names in the sidebar."),
    ("text-muted", "Timestamps, hints, muted channels."),
    ("text-header-glyph", "The channel kind glyph before the name in the channel header (3:1)."),
    ("text-disabled", "Disabled controls only (exempt from contrast; pair with a tooltip)."),
    ("accent-solid", "Primary buttons, active switches, the mention bar."),
    ("accent-solid-hover", "Primary hover and press: moves away from text-on-accent, so contrast only grows."),
    ("accent-subtle", "Accent-tinted fills: your reaction chip, a just-sent message."),
    ("accent-border", "Edge of accent-subtle fills: filter chips that are on, choice cards, the Today ring."),
    ("accent-edge", "Edge of your own reaction chip at rest, on its accent-subtle fill (decorative: the fill and "
                    "the count mark it)."),
    ("accent-text", "Links and accent labels."),
    ("text-on-accent", "Text and icons on accent-solid."),
    ("focus-ring", "Keyboard focus ring (line-focus), drawn inside the control over a bg-app halo (line-halo; "
                   "ring-focus, §4.1) (3:1)."),
    ("mention-bg", "Row of a message that mentions you, with an accent-solid bar on its left edge."),
    ("mention-pill-bg", "The inline @name or @here pill."),
    ("mention-pill-text", "Text of the @name pill."),
    ("unread-dot", "Unread mark: the pill on the rail and the dot (size-dot; a badge without a count)."),
    ("badge-bg", "Count badges: the mention count on rows and rail tiles (3:1)."),
    ("badge-text", "Text and numbers on badge-bg."),
    ("code-bg", "Code blocks."),
    ("code-text", "Text of code blocks, on code-bg; syntax colours sit on it too."),
    ("code-muted", "Quiet marks on code-bg: a code block's language label, its copy icon at rest and its "
                   "scroll thumb while hovered."),
    ("code-inline-bg", "Inline code: the chip behind code in running text (messages, the composer)."),
    ("code-inline-text", "Text of inline code, on code-inline-bg."),
    ("code-keyword", "Syntax: keywords."),
    ("code-string", "Syntax: strings."),
    ("code-comment", "Syntax: comments."),
]
for _s, _what in (("success", "Success"), ("warning", "Warning"), ("danger", "Danger"), ("info", "Info")):
    TOKENS += [(f"{_s}-bg", f"{_what} banner and toast fill (status triplet)."),
               (f"{_s}-border", f"{_what} banner edge (status triplet; decorative)."),
               (f"{_s}-text", f"{_what} text and icons (status triplet)."),
               (f"{_s}-solid", f"{_what} dots and filled badges (3:1).")]
    if _s == "danger":
        TOKENS += [("danger-solid-hover", "Danger button hover and press."), ("text-on-danger", "Text on danger-solid.")]
TOKENS += [
    ("presence-online", "Online: filled circle."),
    ("presence-idle", "Idle: crescent."),
    ("presence-dnd", "Do not disturb: circle with a bar."),
    ("presence-offline", "Offline: hollow ring."),
    ("text-on-avatar", "Initials on avatar-1 to avatar-16 and avatar-self."),
]
PEOPLE_TOKENS = ([(f"avatar-{i}", f"Avatar fallback fill, people slot {i}: the colour chosen, or picked by account ID.")
                  for i in range(1, PEOPLE_SLOTS + 1)]
                 + [("avatar-self", "Your own avatar fallback: the accent hue, reserved for you.")]
                 + [(f"name-{i}", f"Name colour, people slot {i}, when names are coloured by person.")
                    for i in range(1, PEOPLE_SLOTS + 1)]
                 + [("name-self", "Your own name when names are coloured by person: the accent hue.")])
NAMES = [t[0] for t in TOKENS] + [t[0] for t in PEOPLE_TOKENS]
VALUE_NAMES = [t[0] for t in TOKENS]  # the tokens an identity gives a recipe (people come from its hues)
USAGE = dict(TOKENS + PEOPLE_TOKENS)

GROUP_OF = {n: "effect" for n in ("scrim", "rim-light", "shadow-ink")}
GROUP_OF.update({n: "state" for n in ("bg-hover", "bg-control", "bg-pressed", "bg-selected", "bg-highlight",
                                     "text-selection")})
GROUP_OF.update({"text-on-accent": "accent", "focus-ring": "accent", "text-on-danger": "status",
                 "text-on-avatar": "people", "badge-bg": "unread", "badge-text": "unread"})
GROUP_PREFIX = [("bg-", "surface"), ("border-", "border"), ("text-", "text"), ("accent-", "accent"),
                ("mention-", "mention"), ("unread-", "unread"), ("code-", "code"), ("presence-", "presence"),
                ("avatar-", "people"), ("name-", "people"), ("", "status")]


def group(name):
    return GROUP_OF.get(name) or next(g for p, g in GROUP_PREFIX if name.startswith(p))


# ------------------------------------------------------------------ resolving an identity

def build_scales(col, base):
    out, ladder = {}, col["LADDERS"][base]
    for name, (hue, chroma, over) in col["SCALES"].items():
        steps = []
        for i in range(STEPS):
            L = ladder["L"][i]
            C = chroma[i] if isinstance(chroma, list) else chroma * ladder["C"][i]
            L, C = over.get(base, {}).get(i + 1, (L, C))
            steps.append(Colour.oklch_(L, C, hue))
        out[name] = steps
    return out


def resolve(col, theme):
    """Token name -> Colour for one theme of one identity. col: the colour module as a dict."""
    _, _, base, _ = next(t for t in THEMES if t[0] == theme)
    scales = build_scales(col, base)
    raw = {name: (lv if base == "light" else dv) for name, (lv, dv) in col["VALUES"].items()}
    raw.update(col["HC"].get(theme, {}))
    (aL, aC), (nL, nC) = col["PEOPLE"][theme]
    for i, hue in enumerate(col["PEOPLE_HUES"] + [col["SELF_HUE"]], 1):
        key = "self" if i > len(col["PEOPLE_HUES"]) else i
        raw[f"avatar-{key}"] = [aL, aC, hue]
        raw[f"name-{key}"] = [nL, nC, hue]
    done = {}

    def get(name, seen=()):
        if name in done:
            return done[name]
        if name in seen:
            raise ValueError(f"token cycle at {name}")
        v = raw[name]
        if isinstance(v, list):
            c = Colour.oklch_(*v)
        elif v.startswith("#"):
            c = Colour.hex_(v)
        else:
            ref, _, alpha = v.partition("/")
            if ref.startswith("@"):
                c = get(ref[1:], seen + (name,))
            else:
                scale, step = ref.rsplit(".", 1)
                c = scales[scale][int(step) - 1]
            if alpha:
                c = c.with_alpha(float(alpha))
        done[name] = c
        return c

    return {n: get(n) for n in NAMES}, scales


# ------------------------------------------------------------------ pairs

TEXT, UI = "text", "ui"
MIN = {False: {TEXT: 4.5, UI: 3.0}, True: {TEXT: 7.0, UI: 4.5}}
SURFACES = ["bg-rail", "bg-sunken", "bg-sidebar", "bg-app", "bg-raised", "bg-overlay"]
# Every surface a message can sit on: plain, hovered, jumped-to, mentioning you, in a thread,
# and your own message's tints: pending, queued or just arrived (accent-subtle), failed (danger-bg).
MESSAGE = ["bg-app", "bg-hover@bg-app", "bg-highlight", "bg-hover@bg-highlight",
           "mention-bg", "bg-hover@mention-bg", "bg-raised", "bg-hover@bg-raised",
           "accent-subtle", "bg-hover@accent-subtle", "danger-bg", "bg-hover@danger-bg"]
ROWS = [f"{layer}@{s}" for layer in ("bg-hover", "bg-pressed") for s in ("bg-sidebar", "bg-overlay")]
# A tag (bg-control) sits beside author names and in sidebars, menus and post cards. On a hovered,
# pressed or selected row (ROWS, bg-selected) and on a hovered tinted message (jumped-to, mentioning
# you, fresh, failed) it drops its fill (§9.7), so its text is checked on those as plain text instead.
TAG_SURFACES = ["bg-sidebar", "bg-overlay"] + [m for m in MESSAGE if not (m.startswith("bg-hover@") and m not in (
    "bg-hover@bg-app", "bg-hover@bg-raised"))]
TAGS = [f"bg-control@{s}" for s in TAG_SURFACES]


def checks():
    """(foreground, background, kind). "a@b@c" is a laid over b laid over c."""
    c = []
    text_bgs = SURFACES + ROWS + MESSAGE[1:6] + ["bg-selected", "bg-control@bg-app", "bg-control@bg-raised"]
    for fg in ("text-primary", "text-secondary", "text-muted"):
        c += [(fg, bg, TEXT) for bg in dict.fromkeys(text_bgs + MESSAGE)]
    for fg in ("text-secondary", "text-muted"):
        c += [(fg, bg, TEXT) for bg in TAGS if bg not in text_bgs]
    c += [("text-primary", f"text-selection@{s}", TEXT) for s in ("bg-app", "bg-sunken", "bg-raised")]
    # A pressed plate, button or card on a raised surface (the press core's pressed layer, §10):
    # a card's title, excerpt and meta line. A pressed choice card (its chosen accent-subtle under
    # the layer, §9.8) holds a title and a description only, never muted text.
    c += [(fg, "bg-pressed@bg-raised", TEXT) for fg in ("text-primary", "text-secondary", "text-muted")]
    c += [(fg, "bg-pressed@accent-subtle", TEXT) for fg in ("text-primary", "text-secondary")]
    # A link pressed on a raised surface: a file card's name or Open (§9.6 "Attachments"), its
    # accent-text on the card's pressed layer.
    c += [("accent-text", "bg-pressed@bg-raised", TEXT)]
    # Buttons, icon buttons and links (§9.1, §10.3): a ghost or icon button pressed on the page
    # (text-primary), a link pressed on it (its accent behind bg-pressed); a soft button hovered
    # (bg-pressed where its bg-control was) and pressed (bg-hover over that), on the page and on
    # raised surfaces, and in a well (a picture that couldn't load, its "Try again", K22); a
    # toggle button that is on, hovered and pressed (text-primary over the selected fill).
    c += [("text-primary", "bg-pressed@bg-app", TEXT), ("accent-text", "bg-pressed@bg-app", TEXT)]
    c += [("text-primary", f"bg-hover@bg-pressed@{s}", TEXT) for s in ("bg-app", "bg-raised", "bg-sunken")]
    c += [("text-primary", f"{layer}@bg-selected", TEXT) for layer in ("bg-hover", "bg-pressed")]
    # A text field's clear button or show toggle (§9.3), hovered and pressed on the field.
    c += [("text-primary", f"{layer}@bg-sunken", TEXT) for layer in ("bg-hover", "bg-pressed")]
    c += [("accent-text", bg, TEXT) for bg in dict.fromkeys(MESSAGE + SURFACES + ["accent-subtle", "bg-selected"])]
    # Choices (§9.2, §10.3): a segmented control's unchosen option hovered and pressed (the state
    # layer over its bg-control track; the label turns text-primary) and its keyboard ring on the
    # track; a switch's off knob (border-control) on its hovered track (pressed is as hover). The
    # off track's hover is bg-hover where its bg-sunken was, laid on the page: over bg-sunken the
    # knob falls under 3:1 in one light theme (K13, as K12's soft button: contrast decides).
    c += [("text-primary", f"{layer}@bg-control@bg-app", TEXT) for layer in ("bg-hover", "bg-pressed")]
    c += [("focus-ring", "bg-control@bg-app", UI), ("border-control", "bg-hover@bg-app", UI)]
    c += [("text-on-accent", "accent-solid", TEXT), ("text-on-accent", "accent-solid-hover", TEXT),
          ("mention-pill-text", "mention-pill-bg", TEXT),
          ("text-on-danger", "danger-solid", TEXT), ("text-on-danger", "danger-solid-hover", TEXT)]
    for s in ("success", "warning", "danger", "info"):
        c += [(f"{s}-text", bg, TEXT) for bg in (f"{s}-bg", "bg-app", "bg-raised", "bg-overlay")]
        if s == "danger":  # a failed message: "Couldn't send." on its hovered tint
            c += [("danger-text", "bg-hover@danger-bg", TEXT)]
            # A destructive menu row, highlighted or pressed: it keeps bg-hover while pressed, as
            # danger-text on bg-pressed misses 7:1 in high-contrast dark (§9.9 Menu). A
            # destructive ghost button ("Remove link", K8b) does the same, hovered and pressed,
            # in a popover (bg-overlay) and on the page.
            c += [("danger-text", "bg-hover@bg-overlay", TEXT), ("danger-text", "bg-hover@bg-app", TEXT)]
        c += [(f"{s}-solid", bg, UI) for bg in ("bg-app", "bg-sidebar", "bg-raised")]
        if s == "danger":  # a text field's error edge, on the field's own surface (§10.3)
            c += [("danger-solid", "bg-sunken", UI)]
    # Status and feedback (§9.8, K19): a banner or toned panel on each status fill, on accent's
    # accent-subtle, and neutral on bg-sunken: the message; its icon in the tone's text
    # (neutral text-secondary); its Small soft action at rest (bg-control) and hovered or
    # pressed (bg-pressed in its place: on a status fill it keeps its hover fill pressed,
    # `Button::on_tone`); the focus ring. A toned panel's bar (the tone's solid; neutral
    # text-muted) beside the page or a raised surface. A progress bar's fill (accent-solid, or
    # danger-text when it failed) on its bg-control track, on the page and on raised surfaces:
    # danger-solid on the track misses 3:1 in dark (K19, contrast decides).
    status = []
    tones = {"bg-sunken": "text-secondary", "accent-subtle": "accent-text", "success-bg": "success-text",
             "warning-bg": "warning-text", "danger-bg": "danger-text", "info-bg": "info-text"}
    for s, icon in tones.items():
        status += [("text-primary", bg, TEXT) for bg in (s, f"bg-control@{s}", f"bg-pressed@{s}")]
        status += [(icon, s, UI), ("focus-ring", s, UI)]
    status += [(bar, s, UI) for bar in ("text-muted", "accent-solid", "success-solid", "warning-solid",
                                        "danger-solid", "info-solid") for s in ("bg-app", "bg-raised")]
    status += [(fill, f"bg-control@{s}", UI) for fill in ("accent-solid", "danger-text")
               for s in ("bg-app", "bg-raised")]
    # The composer's upload tile (§9.3, S5), set into the frame on bg-sunken: the failed line
    # ("Couldn't upload.", danger-text) and the failed bar's fill (danger-text on the bg-control
    # track); the uploading bar's fill, accent-text there (accent-solid on the track falls to
    # 2.86 in one light theme, §10.3); "Try again" (accent-text) hovered, and pressed too, as it
    # keeps bg-hover pressed (on bg-pressed it falls to 4.29 in one light theme).
    status += [("danger-text", "bg-control@bg-sunken", UI), ("danger-text", "bg-sunken", TEXT),
               ("accent-text", "bg-control@bg-sunken", UI), ("accent-text", "bg-hover@bg-sunken", TEXT)]
    # A pair already held to the text minimum needs no UI row.
    have = set(c)
    c += [p for p in dict.fromkeys(status) if p not in have and (p[0], p[1], TEXT) not in have]
    c += [(f"code-{k}", "code-bg", TEXT) for k in ("keyword", "string", "comment")]
    c += [("code-text", "code-bg", TEXT), ("code-text", "text-selection@code-bg", TEXT)]
    c += [("code-muted", "code-bg", TEXT), ("code-text", "bg-hover@code-bg", UI), ("code-text", "bg-pressed@code-bg", UI)]
    c += [("code-inline-text", "code-inline-bg", TEXT), ("code-inline-text", "text-selection@code-inline-bg", TEXT)]
    # Toasts (§9.9 Toast, K16), neutral (bg-overlay) and on each status fill: the message; the
    # Small soft action at rest (bg-control) and hovered (bg-pressed in its place); the close
    # button at rest, hovered and pressed; the focus ring. Pressed, the soft action lays bg-hover
    # over its hover on bg-overlay only: on a status fill that falls under 7:1 in high-contrast
    # dark, so there it keeps its hover fill (`Button::on_tone`).
    toasts = [("text-primary", "bg-hover@bg-pressed@bg-overlay", TEXT)]
    for s in ("bg-overlay", "success-bg", "warning-bg", "danger-bg", "info-bg"):
        toasts += [("text-primary", bg, TEXT) for bg in (s, f"bg-control@{s}", f"bg-pressed@{s}", f"bg-hover@{s}")]
        toasts += [("text-secondary", s, TEXT), ("focus-ring", s, UI)]
    c += [p for p in dict.fromkeys(toasts) if p not in c]
    keys = [str(i) for i in range(1, PEOPLE_SLOTS + 1)] + ["self"]
    c += [("text-on-avatar", f"avatar-{k}", TEXT) for k in keys]
    # Rail tiles (§9.5, K18): the DM, Discover and Add tiles' glyph (text-primary under the
    # pointer, as an icon button's) on the rail's hovered and pressed layers. A workspace tile's
    # monogram takes no layer: over its hue it falls under 7:1 in high-contrast dark (K18).
    c += [("text-primary", f"{layer}@bg-rail", UI) for layer in ("bg-hover", "bg-pressed")]
    # A workspace in its chosen grey (icon colour 0, G39): its initials in text-secondary on
    # bg-control, on the rail as on the page and on its settings' panel.
    c += [("text-secondary", "bg-control@bg-rail", TEXT)]
    # Chips (§9.7, K18) in the search overlay and the new-DM dialog: a chosen person's chip at
    # rest (text-primary on bg-control) and pressed (bg-hover over bg-pressed, the soft button's
    # rule). Hovered is a row's pressed layer, checked with the rows.
    c += [("text-primary", f"{bg}@bg-overlay", TEXT) for bg in ("bg-control", "bg-hover@bg-pressed")]
    c += [(f"name-{k}", bg, TEXT) for k in keys for bg in MESSAGE]
    c += [("border-control", bg, UI) for bg in SURFACES] + [("text-header-glyph", "bg-app", UI)]
    c += [("focus-ring", bg, UI) for bg in SURFACES + ["bg-selected", "mention-bg"]]
    # The ring inside a menu's or list box's highlighted row (§9.9 Menu, §10.3 Rows).
    c += [("focus-ring", "bg-hover@bg-overlay", UI)]
    c += [("accent-solid", bg, UI) for bg in ("bg-app", "bg-rail", "bg-sidebar", "bg-raised", "mention-bg")]
    # The emoji picker's category tabs (§9.9, K20): the chosen tab's bar on the picker's surface.
    c += [("accent-solid", "bg-overlay", UI)]
    # A chosen choice card's edge seen from inside, on its own accent-subtle fill (§9.8 Card,
    # K25): GPUI paints an edge over the fill, and the chosen edge tells the choice apart.
    c += [("accent-solid", "accent-subtle", UI)]
    # The unread dot also ends unread rows on the page (the inbox's tall rows, §9.4); a row's
    # detail and time stay text-muted while it is pressed there.
    c += [("unread-dot", bg, UI) for bg in ("bg-rail", "bg-sidebar", "bg-selected", "bg-app")]
    c += [("text-muted", "bg-pressed@bg-app", TEXT)]
    # A row's actions (icon buttons) under the pointer, on the row's own hover layer (the inbox).
    c += [("text-primary", f"{layer}@bg-hover@bg-app", TEXT) for layer in ("bg-hover", "bg-pressed")]
    c += [("badge-text", "badge-bg", TEXT)] + [("badge-bg", bg, UI) for bg in ("bg-rail", "bg-sidebar", "bg-selected")]
    # The quick switcher's rows (§9.9, S15): the unread dot and the mention badge at a row's end
    # on the panel, at rest and as the keyboard's current row.
    c += [(mark, bg, UI) for mark in ("unread-dot", "badge-bg") for bg in ("bg-overlay", "bg-hover@bg-overlay")]
    # Presence marks (§9.7, K18; contrast decides): each shape on every ground its ring is cut
    # into, plain and under the row's hover and pressed layers (the ring follows the row's state
    # through the press core's group), so a mark on a hovered, pressed or selected row holds too.
    grounds = ["bg-app", "bg-sidebar", "bg-raised", "bg-overlay", "bg-selected"]
    c += [(f"presence-{p}", f"{layer}{g}", UI) for p in ("online", "idle", "dnd", "offline")
          for layer in ("", "bg-hover@", "bg-pressed@") for g in grounds]
    # The calendar (§9.3, K21): the chosen day's fill on the popover, and today's day (in
    # accent-text) hovered there; pressed, today keeps bg-hover, as accent-text on bg-pressed
    # misses 7:1 in high-contrast dark (the destructive menu row's rule). The permission matrix
    # (§9.4): its cursor cell (bg-hover) holds the focus ring and a ticked box.
    calendar = [("accent-solid", "bg-overlay", UI), ("accent-text", "bg-hover@bg-overlay", TEXT),
                ("focus-ring", "bg-hover@bg-app", UI), ("accent-solid", "bg-hover@bg-app", UI)]
    c += [p for p in calendar if p not in c]
    return c


def colour_of(tokens, spec):
    """A surface spec as GPUI paints it: each translucent layer composited (8-bit alpha) onto the next."""
    parts = spec.split("@")
    c = tokens[parts[-1]]
    for layer in reversed(parts[:-1]):
        c = tokens[layer].over(c)
    return c


def run_checks(col, full=False):
    """-> (pairs checked, [failure lines], [report lines]) for one identity."""
    failures, total, lines = [], 0, []
    pairs = checks()
    for theme, label, _, hc in THEMES:
        tokens, _ = resolve(col, theme)
        bad = 0
        if full:
            lines.append(f"\n== {label} ({'7:1 text, 4.5:1 UI' if hc else '4.5:1 text, 3:1 UI'})")
        for fg, bg, kind in pairs:
            f, b = colour_of(tokens, fg), colour_of(tokens, bg)
            if f.alpha < 1 or b.alpha < 1:
                raise ValueError(f"{theme}: {fg} on {bg} is translucent; name the surface under it")
            r, need = contrast(f, b), MIN[hc][kind]
            total += 1
            ok = r >= need - 1e-9
            if not ok:
                bad += 1
                failures.append(f"  FAIL {theme}: {fg} on {bg} = {r:.2f} (min {need})")
            if full:
                lines.append(f" {'PASS' if ok else 'FAIL'} {fg:<20} {bg:<34} {f.hex} {b.hex} {r:6.2f}  {need}")
        if not hc:  # surfaces must be distinct values (high contrast relies on borders instead)
            hexes = [tokens[s].hex for s in SURFACES]
            if len(set(hexes)) != len(hexes):
                failures.append(f"  FAIL {theme}: surfaces share a value: {dict(zip(SURFACES, hexes))}")
                bad += 1
        lines.append(f"{label:<22} {len(pairs) - bad:>3} of {len(pairs)} pass")
    near = [h for h in col["PEOPLE_HUES"] if hue_distance(h, col["SELF_HUE"]) < PEOPLE_MIN_DISTANCE]
    if near:
        failures.append(f"  FAIL people hues {near} are within {PEOPLE_MIN_DISTANCE}° of the accent "
                        f"({col['SELF_HUE']})")
    hues = [col["PEOPLE_HUES"][i] for i in people_order(col)]
    close = [(a, b) for a, b in zip(hues, hues[1:]) if hue_distance(a, b) < PEOPLE_MIN_SPACING]
    if close:
        failures.append(f"  FAIL people hues {close} are nearer than {PEOPLE_MIN_SPACING}° to each other")
    return total, failures, lines


def people_order(col):
    """The people slots (0-based) in hue order, going round from the accent: how a colour choice
    lists them (G39). Slots keep their number (a chosen colour is stored by it); only the order
    shown is by hue."""
    def along(i):
        return (col["PEOPLE_HUES"][i] - col["SELF_HUE"]) % 360
    return sorted(range(len(col["PEOPLE_HUES"])), key=along)


def key_problems(col, ident):
    """The identity's recipe keys must equal the shared token set."""
    out = []
    got, want = set(col["VALUES"]), set(VALUE_NAMES)
    if got != want:
        out.append(f"{ident}_colour: VALUES keys differ from the shared tokens: missing {sorted(want - got)}, "
                   f"extra {sorted(got - want)}")
    if len(col["PEOPLE_HUES"]) != PEOPLE_SLOTS:
        out.append(f"{ident}_colour: {len(col['PEOPLE_HUES'])} people hues, not {PEOPLE_SLOTS}")
    if len(col["PEOPLE_NAMES"]) != PEOPLE_SLOTS + 1:
        out.append(f"{ident}_colour: {len(col['PEOPLE_NAMES'])} people names, not {PEOPLE_SLOTS + 1} (yours last)")
    if len(set(col["PEOPLE_HUES"])) != len(col["PEOPLE_HUES"]) or len(set(col["PEOPLE_NAMES"])) != len(col["PEOPLE_NAMES"]):
        out.append(f"{ident}_colour: two people hues share a hue or a name")
    for theme, over in col["HC"].items():
        extra = set(over) - set(VALUE_NAMES)
        if extra:
            out.append(f"{ident}_colour: HC {theme} names unknown tokens {sorted(extra)}")
    return out
