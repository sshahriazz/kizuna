"""Space, size, radius, lines, layout and density: docs/04 §4, §5 and §6 as data (shared).

Values are logical pixels (one GPUI px at 100 %). A value written D is a density token:
each identity gives its comfortable and compact values (identities/<id>_shape.py DENSITY,
its part §6), as it gives the radii and the line widths. Everything else here is shared.
Names, values and uses are copied from docs/04; `tokens.py --check` compares them back.
"""


class _Density:
    def __repr__(self):
        return "D"


D = _Density()  # the value of a density token: each identity's

# (name, px or D, use). Order: docs/04 §4, then §6.
SPACE = [
    ("space-0", 0, "No gap"),
    ("space-0-5", 2, "Gaps between nav rows; optical nudges"),
    ("space-1", 4, "Icon to a small label; padding inside the selection toolbar"),
    ("space-1-5", 6, "Inside chips and badges; label above a field"),
    ("space-2", 8, "Default gap between controls; menu and composer inner padding; message plate margin"),
    ("space-2-5", 10, "Row padding and icon gap in nav rows; sidebar inset"),
    ("space-3", 12, "Card and popover padding; gap inside cards"),
    ("space-3-5", 14, "Message plate inner padding; avatar to text"),
    ("space-4", 16, "Composer from the pane edges; section gap in the sidebar; toast from the window edges"),
    ("space-4-5", 18, "Pane header padding on the leading side"),
    ("space-5", 20, "Between groups where `space-4` is too tight"),
    ("space-6", 24, "Dialog padding; gap between form sections"),
    ("space-8", 32, "Gap between page sections (settings)"),
    ("space-10", 40, "Empty-state spacing"),
    ("space-12", 48, "Onboarding and large empty states"),
    ("space-16", 64, "Onboarding only"),
    # density spacing (§5, §6)
    ("space-rail-gap", D, "Between workspace tiles on the rail"),
    ("space-sidebar-inset", D, "Sidebar rows inset from the sidebar's edges"),
    ("space-row-x", D, "Padding in nav and menu rows"),
    ("space-row-icon", D, "Icon to label in rows"),
    ("space-row-gap", D, "Between nav rows"),
    ("space-section", D, "Above a sidebar section heading"),
    ("space-message-plate", D, "Message plate from the pane edge"),
    ("space-message-x", D, "Padding inside the message plate"),
    ("space-message-y", D, "Above and below each message; a continuation, below only"),
    ("space-message-group", D, "More above a new author's run"),
    ("space-avatar-gap", D, "Avatar to text"),
    ("space-day", D, "Above and below a day divider"),
    ("space-composer-edge", D, "Composer from the pane's bottom (its sides: the reading column)"),
    ("space-composer-field", D, "Composer field padding: top × sides × bottom"),
    ("space-typing-dot", D, "Between the typing dots"),
    ("space-button-x", D, "Button side padding"),
]

SIZE = [
    # controls and rows (§4)
    ("size-control", D, "Buttons, inputs, selects, segmented controls, field triggers"),
    ("size-control-sm", D, "Compact buttons (banners, toasts, the \"N new messages\" pill), composer tool buttons"),
    ("size-icon-button", D, "Icon buttons in headers and toolbars"),
    ("size-send", D, "The composer's send button"),
    ("size-tool", 28, "Floating and selection toolbar tools"),
    ("size-row-nav", D, "Sidebar and side-navigation rows"),
    ("size-row-menu", D, "Menu, list-box and mention-picker rows"),
    ("size-row-line", D, "One-line list rows with an avatar (members, people, search results)"),
    ("size-row-section", 22, "Section header and group label rows (a section header's hit area is 24 tall)"),
    ("size-row-table", 48, "Table rows"),
    ("size-tab", 38, "Tabs"),
    ("size-chip", D, "Filter and removable chips"),
    ("size-reaction", D, "Reaction chips"),
    ("size-check", D, "Checkbox box and radio circle"),
    ("size-switch", {"width": 36, "height": 22, "knob": 16, "inset": 3}, "Switch track (knob 16, 3 px inset)"),
    ("size-badge", 18, "Count badge height and minimum width"),
    ("size-dot", 8, "Unread dot, badge without a count"),
    ("size-typing-dot", D, "A typing dot"),
    ("size-presence-row", D, "Presence badge on size-avatar-row avatars: sidebar DMs, the account strip"),
    ("size-time-lead", 34, "The time column at the start of a message's name line, where message-time is lead"),
    ("size-progress", 4, "Progress bar track"),
    ("size-scrollbar", {"thumb": 6, "thumb_hovered": 8, "track": 12}, "Scroll thumb; its track is 12"),
    # icons (§4)
    ("size-icon-xs", 12, "Section chevrons, the × in a chip"),
    ("size-icon-sm", 14, "Inline with small text: reply quote, read check, toned text"),
    ("size-icon-md", 16, "Rows, menus, buttons with a label, inputs"),
    ("size-icon-control", D, "Icon buttons, header actions, composer tools"),
    ("size-icon-send", D, "The send glyph in the send button"),
    ("size-icon-lg", 20, "Rail tiles, file tiles, toolbar emphasis"),
    ("size-icon-xl", 24, "A spinner on its own"),
    ("size-icon-empty", 32, "Empty and error states"),
    # the Kizuna mark (§4, §8.1): drawn by the kit from its own file, never an icon
    ("size-mark", 88, "The Kizuna mark on the launch screen"),
    # media in messages (§4)
    ("size-attachment-max", 360,
     "The box every attachment, image and link card in a message fits within: at most 360 wide and 360 tall"),
    # emoji (§8.8.2): drawn by the kit (Noto), never font glyphs; inline emoji take the text role's size
    ("size-emoji-reaction", D, "Emoji in a reaction chip, in a fixed box of this size"),
    ("size-emoji-jumbo", D, "Emoji in a message that is only emoji (jumbo)"),
    ("size-emoji-menu", 20, "Emoji in menu rows (emoji autocomplete, status suggestions) and on the skin-tone button"),
    ("size-emoji-picker", 24, "Emoji in the picker's grid and the skin-tone choices"),
    ("size-emoji-cell", 36, "A cell of the picker's grid (and of the skin-tone choices)"),
    ("size-emoji-preview", 32, "The emoji in the picker's preview footer"),
    ("size-emoji-picker-width", 348, "The emoji picker's width: 9 cells and 12 each side (the right side holds the scrollbar track)"),
    ("size-emoji-picker-height", 420, "The emoji picker's height; in short windows, the window's height less 16"),
    # avatars (§4) and the rail tile (§5)
    *[(f"size-avatar-{n}", n, "Avatar") for n in (16, 20, 24, 28, 32, 38, 44, 64, 96)],
    ("size-avatar-message", D, "Avatar in the message column"),
    ("size-avatar-row", D, "DMs in the sidebar, avatar stacks"),
    ("size-rail-tile", D, "Workspace tiles on the rail"),
    # overlays and forms (§5)
    ("size-dialog-sm", 400, "Alert dialog (a question)"),
    ("size-dialog-md", 480, "Dialog (a form, a setting)"),
    ("size-dialog-lg", 640, "Wide dialog (pickers, invites, the quick switcher)"),
    ("size-sheet", 400, "Sheet, full height"),
    ("size-label-column", 200, "Settings label column, wide windows"),
    ("size-label-column-medium", 160, "Settings label column, medium windows"),
    ("size-field-max", 360, "Widest settings field"),
    ("size-matrix-column", 96, "Narrowest role column of the permission matrix; more roles than fit scroll sideways"),
]

# Presence badge and ring (in the surface colour) per avatar size (§4).
PRESENCE = [
    {"avatars": [16], "badge": 8, "ring": 2},
    {"avatars": [20, 24], "badge": "size-presence-row", "ring": 2},
    {"avatars": [28, 32, 38, 44], "badge": 12, "ring": 2},
    {"avatars": [64], "badge": 14, "ring": 3},
    {"avatars": [96], "badge": 18, "ring": 3},
]
MIN_TARGET = 24  # every pointer target, both densities, every size class (WCAG 2.5.8)

RADIUS = [
    ("radius-xs", "Badges with square ends (labels, tags), inline code, key caps, tooltips, checkboxes, skeleton blocks"),
    ("radius-sm", "Inputs, selects, segmented options, icon tiles under 40 px, images in link cards and upload tiles"),
    ("radius-md", "Cards, files and link previews, message plates (hover, mention, keyboard place), images in messages, icon tiles from 40 px"),
    ("radius-lg", "Menus, popovers, the floating and selection toolbars"),
    ("radius-xl", "Dialogs, sheets (inner corners only), the quick switcher"),
    ("radius-full", "Presence, unread dots, radios, switches and their knobs, progress bars, scrollbar thumbs, "
                    "the date picker's day cells"),
    # Component radii (2026-12-09): each D0 page gives some components a corner of their own. A part that draws
    # them at its ladder's radius sets the same value (a no-op); a value of radius-full or more draws it round.
    ("radius-button", "Buttons with a label, in every style, and the select trigger; joined buttons' outer corners"),
    ("radius-icon-button", "Icon buttons: headers, panes, toasts, toolbars and the composer's tools"),
    ("radius-send", "The send button (`radius-full` or more: round)"),
    ("radius-row", "Nav, menu and line rows"),
    ("radius-file-tile", "The file tile in an attachment card"),
    ("radius-composer", "The composer and its read-only strip"),
    ("radius-toast", "Toasts (`radius-full` or more: a pill)"),
    ("radius-code", "Code blocks"),
    ("radius-mention", "Mention chips in text"),
]

# Corners (§4): (token, use). Things drawn at many sizes take a corner, not a radius: a fraction of
# the size (a pill's height) with an optional limit in px, corner = min(fraction x size, at most).
# 0.5 with no limit is round. The two numbers are each identity's (§4 of its part).
CORNERS = [
    ("corner-avatar", "Avatars at every size, in stacks too, and the skeleton block that stands for one"),
    ("corner-tile", "Workspace tiles on the rail, the DM tile and the add tile"),
    ("corner-pill", "Chips, reactions, pills (the jump pill), the day-divider label"),
    ("corner-badge", "Count badges"),
    ("corner-presence", "Presence marks (round where the limit is none; square with this corner where presence-shape is square)"),
    ("corner-dot", "Typing dots"),
]

# Lines (§4): (token, colour token, use). "a tone" is a status's -solid; "the surface" is the
# colour of the surface underneath. Widths are each identity's (§4 of its part).
LINES = [
    ("line-edge", "border-edge", "Every edge of a raised surface, and of chips and reactions at rest"),
    ("line-divider", "border-subtle", "Dividers, pane edges, splitters at rest, table and header rules"),
    ("line-text", "the text's colour", "Lines on text: a link's underline, a strikethrough, the input method's composition underline; also a key cap's edge, in border-subtle. Thin in every identity"),
    ("line-strong", "border-strong", "Hovered cards and chips, the floating toolbar's edge, every raised edge in high contrast, the splitter on hover"),
    ("line-control", "border-control", "Inputs, checkboxes, radios, switch tracks, the composer (≥ 3:1 against their surface)"),
    ("line-focus", "focus-ring", "The keyboard focus ring, drawn inside the control; the splitter while focused or dragged"),
    ("line-halo", "bg-app", "The halo between the focus ring and the control's edge, inside the control"),
    ("line-selected", "accent-solid", "The selected tab's bar, the drop line while dragging, the drop zone's dashed edge"),
    ("line-mention", "accent-solid", "The mention bar on a message that mentions you"),
    ("line-tone", "a tone", "The left bar of a toast or toned panel; a banner has none (its fill and rule carry its tone)"),
    ("line-quote", "border-strong", "The bar beside a block quote"),
    ("line-rail-pill", "accent-solid", "The rail's active pill (the unread pill: the same width in unread-dot)"),
    ("line-badge-ring", "the surface", "The ring round a count badge over a tile or avatar"),
    ("line-stack", "the surface", "The ring round each avatar in a stack"),
    ("line-swatch", "text-primary", "The ring round the chosen colour swatch"),
    ("line-caret", "text-primary", "The text caret"),
    ("line-avatar", "border-strong", "The outline around avatars of size-avatar-24 and up and workspace tiles, drawn inside the size, where the identity has one (0: none); never on smaller avatars or in a stack, where line-stack is the ring"),
    ("line-row-ring", "accent-border", "The ring inside a selected nav row, where the identity has one (0: none)"),
    ("line-code", "border-subtle", "The edge of a code block, where the identity has one (0: none)"),
    ("line-sent", "accent-solid", "The edge on the left of every message you sent, in place of the fresh tint: accent-solid as you send it, settling to border-subtle and staying, where the identity has one (0: none)"),
    ("line-code-lead", "border-strong", "A code block's leading edge, drawn over its line-code edge, where the identity has one (0: none)"),
    ("line-rail-edge", "border-subtle", "The rule between the workspace rail and the sidebar, where the identity has one (0: none)"),
]
OPTIONAL_LINES = ("line-avatar", "line-row-ring", "line-code", "line-sent", "line-code-lead", "line-rail-edge")  # lines an identity may set to 0 (none)
TEXT_LINE_MAX = 1  # line-text: text decorations stay thin in every identity (owner, 2026-12-09)

# (name, px or D, range or None, use)
LAYOUT = [
    ("layout-rail", D, None, "Workspace rail"),
    ("layout-titlebar", 40, None, "Title bar: native traffic lights on macOS; the search field centred"),
    ("layout-sidebar", D, {"min": 220, "max": 360}, "Sidebar default width; collapsible"),
    ("layout-header", D, None, "Pane header height (also the sidebar head)"),
    ("layout-main-min", 480, None, "Narrowest main pane before the panes beside it give way"),
    ("layout-reading-max", 860, None, "Reading cap of the threads inbox, forum grid and Gallery specimens (the message list spans the pane, D1)"),
    ("layout-panel", 360, {"min": 320, "max": 520}, "Right panel default width; closable"),
    ("layout-typing-line", 24, None, "Typing line between the message list and the composer; always reserved"),
    ("layout-statusbar", 24, None, "Status bar along the window's bottom"),
    ("layout-content-max", 720, None, "Widest settings page, centred"),
    ("layout-breakpoint-medium", 700, None, "Width where the medium size class starts"),
    ("layout-breakpoint-wide", 900, None, "Width where the wide size class starts"),
    ("layout-breakpoint-short", 560, None, "Height below which the short class applies"),
    ("layout-window-min-width", 360, None, "Window minimum width"),
    ("layout-window-min-height", 480, None, "Window minimum height"),
]

SIZE_CLASSES = [
    {"id": "compact", "axis": "width", "below": 700, "min": 360},
    {"id": "medium", "axis": "width", "from": 700, "below": 900},
    {"id": "wide", "axis": "width", "from": 900},
    {"id": "short", "axis": "height", "below": 560,
     "rules": {"header": {"token": "layout-header", "density": "compact"}, "composer_max_fraction": 0.30,
               "banners": "one line"}},
]

# Overlay and dialog widths (§5). Padding is as docs/04 writes it.
OVERLAYS = [
    {"surface": "tooltip", "width": {"max": 280}, "height": "content", "padding": "4 × 8"},
    {"surface": "menu", "width": {"min": 220, "max": 320, "list": 280}, "height": {"max": 320}, "padding": "8"},
    {"surface": "popover", "width": {"min": 220, "max": 360}, "height": {"max_fraction": 0.85}, "padding": "12"},
    {"surface": "toast", "width": 360, "height": "content", "padding": "12 × 16"},
    {"surface": "alert-dialog", "width": "size-dialog-sm", "height": "content", "padding": "24"},
    {"surface": "dialog", "width": "size-dialog-md", "height": {"max_fraction": 0.85}, "padding": "24"},
    {"surface": "wide-dialog", "width": "size-dialog-lg", "height": {"max_fraction": 0.85}, "padding": "24"},
    {"surface": "sheet", "width": "size-sheet", "height": "full", "padding": "24"},
]
_MENU = next(o for o in OVERLAYS if o["surface"] == "menu")
LAYOUT_RULES = {
    "composer_max_fraction": 0.40, "overlay_window_margin": 8,
    # A menu's width and height (§5, OVERLAYS above): lists (a select's options) are one width.
    "menu_min_width": _MENU["width"]["min"], "menu_max_width": _MENU["width"]["max"],
    "menu_list_width": _MENU["width"]["list"], "menu_max_height": _MENU["height"]["max"],
    "toast_window_margin": 16, "compact_dialog_margin": 16, "compact_sheet_height_fraction": 0.85,
    "splitter_grab": 8, "splitter_key_step": 8, "splitter_collapse_fraction": 0.5, "rail_top": 12,
    "list_overdraw": 800,  # laid out above and below a virtual list's viewport (§9.6 Message list)
    "rail_active_pill": {"width": "line-rail-pill", "height_fraction": 0.62},
    "rail_unread_pill": {"width": "line-rail-pill", "height": 8, "color": "unread-dot"},
}
# K16: the tooltip's, popover's and toast's widths, and how tall a popover or dialog stands
# before it scrolls (§5, OVERLAYS above).
_OVERLAY = {o["surface"]: o for o in OVERLAYS}
LAYOUT_RULES.update({
    "tooltip_max_width": _OVERLAY["tooltip"]["width"]["max"],
    "popover_min_width": _OVERLAY["popover"]["width"]["min"],
    "popover_max_width": _OVERLAY["popover"]["width"]["max"],
    "toast_width": _OVERLAY["toast"]["width"],
    "overlay_max_height_fraction": _OVERLAY["popover"]["height"]["max_fraction"],
})
assert _OVERLAY["dialog"]["height"]["max_fraction"] == LAYOUT_RULES["overlay_max_height_fraction"]
GROUPS = ("space", "size", "layout")


def _all():
    """(group, name, value or D, range or None, use) in docs/04 order."""
    out = [("space", n, v, None, u) for n, v, u in SPACE] + [("size", n, v, None, u) for n, v, u in SIZE]
    return out + [("layout", n, v, r, u) for n, v, r, u in LAYOUT]


def d_tokens():
    """Every density token, in docs/04 §6 order (sizes, layout, space)."""
    rows = _all()
    order = [r for r in rows if r[0] == "size"] + [r for r in rows if r[0] == "layout"] + [r for r in rows if r[0] == "space"]
    return [r[1] for r in order if r[2] is D]


def uses():
    return {n: u for _, n, _, _, u in _all()}


def _entry(name, value, use, rng=None, density=False):
    e = {"name": name, "value": value, "usage": use}
    if density:
        e["density"] = True
    if rng:
        e["range"] = rng
    return e


def shared():
    """The shared groups: every non-D value; D tokens carry density: true and no value."""
    out = {g: [] for g in GROUPS}
    for g, n, v, r, u in _all():
        out[g].append(_entry(n, None if v is D else v, u, r, v is D))
    return {
        "space": {"note": "Base unit 4 px; rhythm 8 px. Half steps (2, 6, 10, 14) only inside controls and rows. "
                          "density: true means each identity gives both values (its density group).",
                  "tokens": out["space"]},
        "size": {"note": "Every fixed size is a token, in px. Controls side by side share a height. An object "
                         "value has named parts (switch, scrollbar, composer padding).",
                 "tokens": out["size"], "presence": PRESENCE, "min_target": MIN_TARGET},
        "radius": {"note": "The radius grows with the size of the thing. Concentric corners: outer = inner + gap "
                           "when a child sits 8 px or less from the edge; a part whose corners are sharp may "
                           "keep them instead. Values are each identity's.",
                   "tokens": [{"name": n, "usage": u} for n, u in RADIUS]},
        "corner": {"note": "The corner of an avatar, a workspace tile or a pill: min(fraction x size, max), the "
                           "size being a pill's height; max null is no limit, and 0.5 with no limit is round. "
                           "Both numbers are each identity's.",
                   "tokens": [{"name": n, "usage": u} for n, u in CORNERS]},
        "line": {"note": "Lines are drawn inside an element's bounds; a state change never changes a width. "
                         "Widths are each identity's.",
                 "tokens": [{"name": n, "color": c, "usage": u} for n, c, u in LINES]},
        "layout": {"note": "Regions left to right: rail, sidebar, main pane, right panel. Layout adapts by size "
                           "class, never by scaling; size class and density are separate.",
                   "tokens": out["layout"], "size_classes": SIZE_CLASSES, "overlays": OVERLAYS,
                   "rules": LAYOUT_RULES},
        "density": {"note": "Only space and size change. The theme carries the density; every density token "
                            "resolves through it. Comfortable is the default.",
                    "modes": [{"id": "comfortable", "name": "Comfortable", "default": True},
                              {"id": "compact", "name": "Compact", "default": False}],
                    "tokens": d_tokens(),
                    "type": [{"what": "message-text", "comfortable": "body", "compact": "body-compact"},
                             {"what": "sidebar-row-text", "comfortable": "label", "compact": "label"}],
                    "grouping_window_minutes": 5},
    }


def owned(shape):
    """An identity's groups: radii, line widths and both values of every density token."""
    u = uses()
    return {
        "radius": {"tokens": [{"name": n, "value": shape["RADII"][n]} for n, _ in RADIUS]},
        "corner": {"tokens": [{"name": n, "fraction": shape["CORNERS"][n][0], "max": shape["CORNERS"][n][1]}
                              for n, _ in CORNERS]},
        "line": {"tokens": [{"name": n, "width": shape["LINES"][n]} for n, _, _ in LINES]},
        "density": {"tokens": [{"name": n, "comfortable": shape["DENSITY"][n][0], "compact": shape["DENSITY"][n][1],
                                "usage": u[n]} for n in d_tokens()]},
    }


def key_problems(shape, ident):
    out = []
    for var, want in (("RADII", [n for n, _ in RADIUS]), ("CORNERS", [n for n, _ in CORNERS]),
                      ("LINES", [n for n, _, _ in LINES]), ("DENSITY", d_tokens())):
        got = set(shape[var])
        if got != set(want):
            out.append(f"{ident}_shape: {var} keys differ: missing {sorted(set(want) - got)}, extra {sorted(got - set(want))}")
    return out


# Shared rules every part's values must meet (docs/04 §4, §6, §8.3, §8.8.2, §9.4, §11).
TARGETS = ["size-control", "size-control-sm", "size-icon-button", "size-row-nav", "size-row-menu", "size-row-line",
           "size-chip", "size-reaction", "size-rail-tile", "size-send"]  # pointer targets drawn at their own size
# Heights of controls and rows, and icon boxes. Marks drawn at a corner or in a row of their own (a presence
# badge, a typing dot) are not centred in anything, so the pages' odd sizes are allowed.
MARKS = ("size-presence-row", "size-typing-dot")
EVEN = [n for n, v, _ in SIZE if v is D and n not in MARKS] + ["layout-header"]
CENTRED = [("size-icon-button", "size-icon-control"), ("size-reaction", "size-emoji-reaction"),
           ("size-row-nav", "size-icon-md"), ("size-row-nav", "size-avatar-row"), ("size-row-nav", "size-badge"),
           ("size-row-menu", "size-icon-md"), ("size-send", "size-icon-send")]  # (box, what is centred in it): whole pixels each side
# Bars caption's line must fit, centred on whole pixels, with at least this space above and below.
CAPTION_BARS = [("size-row-section", "space-0-5", "docs/04 §9.4 section header"),
                ("layout-statusbar", "space-1", "docs/04 §9.5 status bar")]


def limit_problems(shape, typ, ident):
    """The shared rules a part's shape (and its row text) must meet, both densities. -> [problems]."""
    out = []
    fixed = {n: v for n, v, _ in SIZE}
    dens = shape["DENSITY"]

    def both(name):
        return dens[name] if name in dens else (fixed[name], fixed[name])

    for n in d_tokens():
        c, k = dens[n]
        pairs = [(c[x], k[x], f"{n}.{x}") for x in c] if isinstance(c, dict) else [(c, k, n)]
        for cv, kv, what in pairs:
            if kv > cv:
                out.append(f"{ident}_shape: {what} compact {kv:g} is larger than comfortable {cv:g} (docs/04 §6)")
    for n in EVEN:
        if any(v % 2 for v in dens[n]):
            out.append(f"{ident}_shape: {n} {dens[n]} must be even in both densities (docs/04 §4: whole pixels)")
    for n in TARGETS:
        if min(both(n)) < MIN_TARGET:
            out.append(f"{ident}_shape: {n} {both(n)} is below the {MIN_TARGET}-px target (docs/04 §4, §11)")
    for box, inner in CENTRED:
        for b, i in zip(both(box), both(inner)):
            if b < i or (b - i) % 2:
                out.append(f"{ident}_shape: {inner} {i:g} does not centre on whole pixels in {box} {b:g} (docs/04 §8.3)")
    label = typ["RAMP"]["label"][2]
    for n in ("size-row-nav", "size-row-menu"):
        for b in both(n):
            if b < label or (b - label) % 2:
                out.append(f"{ident}_shape: label's {label:g}-px line does not centre in {n} {b:g} (docs/04 §9.4)")
    cap = typ["RAMP"]["caption"][2]
    spaces = {n: v for n, v, _ in SPACE}
    bars = dict(fixed, **{n: v for n, v, _, _ in LAYOUT})
    for bar, gap, where in CAPTION_BARS:
        if bars[bar] - cap < 2 * spaces[gap] or (bars[bar] - cap) % 2:
            out.append(f"{ident}_type: caption's {cap:g}-px line with {gap} above and below must fit {bar} "
                       f"{bars[bar]:g}, centred ({where})")
    for n, w in shape["LINES"].items():
        if n in OPTIONAL_LINES and w < 0:
            out.append(f"{ident}_shape: {n} is {w:g}, below 0 (0 means none; docs/04 §4)")
        elif w < 1 and not (n in OPTIONAL_LINES and w == 0):
            out.append(f"{ident}_shape: {n} is {w:g}, under 1 px (docs/04 §4)")
    if shape["LINES"].get("line-text", 0) > TEXT_LINE_MAX:
        out.append(f"{ident}_shape: line-text is {shape['LINES']['line-text']:g}; text decorations stay thin, at most "
                   f"{TEXT_LINE_MAX} px (docs/04 §4)")
    for n, (f, most) in shape["CORNERS"].items():
        if not 0 < f <= 0.5:
            out.append(f"{ident}_shape: {n} is {f:g}; a corner is above 0 and at most 0.5 of the size (docs/04 §4)")
        if most is not None and not 1 <= most < 999:
            out.append(f"{ident}_shape: {n} at most {most:g}; a limit is at least 1 px, or none (docs/04 §4)")
    if shape["RADII"]["radius-full"] < 999:
        out.append(f"{ident}_shape: radius-full {shape['RADII']['radius-full']} is not a full round (≥ 999)")
    return out


def merged(shape):
    """Every space, size and layout token with its comfortable value, for checks and pages."""
    toks = {}
    for g, n, v, r, u in _all():
        val = shape["DENSITY"][n][0] if v is D else v
        toks[n] = dict(_entry(n, val, u, r, v is D), group=g)
    for n, _ in RADIUS:
        toks[n] = {"name": n, "value": shape["RADII"][n], "group": "radius"}
    return toks
