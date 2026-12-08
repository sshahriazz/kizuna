"""Space, size, radius, borders, layout and density: docs/04 §4, §5 and §6 as data.

Values are logical pixels (one GPUI px at 100 %). A token with a compact value is
a density token: its comfortable value is the default, and §6 lists both. Names,
values and uses are copied from docs/04; `tokens.py --check` compares them back.
"""

# (name, comfortable px, compact px or None, use). Order: docs/04 §4, then §6.
SPACE = [
    ("space-0", 0, None, "No gap"),
    ("space-0-5", 2, None, "Gaps between nav rows; optical nudges"),
    ("space-1", 4, None, "Icon to a small label; padding inside the selection toolbar"),
    ("space-1-5", 6, None, "Inside chips and badges; label above a field"),
    ("space-2", 8, None, "Default gap between controls; menu and composer inner padding; message plate margin"),
    ("space-2-5", 10, None, "Row padding and icon gap in nav rows; sidebar inset"),
    ("space-3", 12, None, "Card and popover padding; gap inside cards"),
    ("space-3-5", 14, None, "Message plate inner padding; avatar to text"),
    ("space-4", 16, None, "Composer from the pane edges; section gap in the sidebar; toast from the window edges"),
    ("space-5", 20, None, "Pane header padding"),
    ("space-6", 24, None, "Dialog padding; gap between form sections"),
    ("space-8", 32, None, "Gap between page sections (settings)"),
    ("space-10", 40, None, "Empty-state spacing"),
    ("space-12", 48, None, "Onboarding and large empty states"),
    ("space-16", 64, None, "Onboarding only"),
    # density spacing (§5, §6)
    ("space-rail-gap", 10, 6, "Between workspace tiles on the rail"),
    ("space-sidebar-inset", 10, 6, "Sidebar rows inset from the sidebar's edges"),
    ("space-row-x", 10, 8, "Padding in nav and menu rows"),
    ("space-row-icon", 10, 8, "Icon to label in rows"),
    ("space-row-gap", 2, 0, "Between nav rows"),
    ("space-section", 16, 12, "Above a sidebar section heading"),
    ("space-message-plate", 8, 4, "Message plate from the pane edge"),
    ("space-message-x", 14, 12, "Padding inside the message plate"),
    ("space-message-y", 6, 4, "Above and below each message"),
    ("space-message-group", 8, 4, "More above a new author's run"),
    ("space-avatar-gap", 14, 10, "Avatar to text"),
    ("space-day", 14, 10, "Above and below a day divider"),
    ("space-composer-edge", 16, 12, "Composer from the pane's sides and bottom"),
    ("space-composer-field", {"y": 12, "x": 14}, {"y": 8, "x": 12}, "Composer field padding, vertical × horizontal"),
    ("space-button-x", 16, 12, "Button side padding"),
]

SIZE = [
    # controls and rows (§4)
    ("size-control", 38, 30, "Buttons, inputs, selects, segmented controls, field triggers"),
    ("size-control-sm", 30, 26, "Compact buttons (banners, toasts, the \"N new messages\" pill), composer tool buttons"),
    ("size-icon-button", 34, 28, "Icon buttons in headers and toolbars"),
    ("size-tool", 28, None, "Floating and selection toolbar tools"),
    ("size-row-nav", 34, 26, "Sidebar and side-navigation rows"),
    ("size-row-menu", 32, 26, "Menu, list-box and mention-picker rows"),
    ("size-row-line", 40, 32, "One-line list rows with an avatar (members, people, search results)"),
    ("size-row-table", 48, None, "Table rows"),
    ("size-tab", 38, None, "Tabs"),
    ("size-chip", 32, 26, "Filter and removable chips"),
    ("size-reaction", 28, 24, "Reaction chips"),
    ("size-check", 18, 16, "Checkbox box and radio circle"),
    ("size-switch", {"width": 36, "height": 22, "knob": 16, "inset": 3}, None, "Switch track (knob 16, 3 px inset)"),
    ("size-badge", 18, None, "Count badge height and minimum width"),
    ("size-dot", 8, None, "Unread dot, badge without a count"),
    ("size-progress", 4, None, "Progress bar track"),
    ("size-scrollbar", {"thumb": 6, "thumb_hovered": 8, "track": 12}, None, "Scroll thumb; its track is 12"),
    # icons (§4)
    ("size-icon-xs", 12, None, "Section chevrons, the × in a chip"),
    ("size-icon-sm", 14, None, "Inline with small text: reply quote, read check, toned text"),
    ("size-icon-md", 16, None, "Rows, menus, buttons with a label, inputs"),
    ("size-icon-control", 18, 16, "Icon buttons, header actions, composer tools"),
    ("size-icon-lg", 20, None, "Rail tiles, file tiles, toolbar emphasis"),
    ("size-icon-xl", 24, None, "A spinner on its own"),
    ("size-icon-empty", 32, None, "Empty and error states"),
    # media in messages (§4)
    ("size-attachment-max", 360, None,
     "The box every attachment, image and link card in a message fits within: at most 360 wide and 360 tall"),
    # emoji (§8.8.2): drawn by the kit (Noto), never font glyphs; inline emoji take the text role's size
    ("size-emoji-reaction", 18, 16, "Emoji in a reaction chip, in a fixed box of this size"),
    ("size-emoji-jumbo", 48, 40, "Emoji in a message that is only emoji (jumbo)"),
    ("size-emoji-menu", 20, None, "Emoji in menu rows (emoji autocomplete, status suggestions) and on the skin-tone button"),
    ("size-emoji-picker", 24, None, "Emoji in the picker's grid and the skin-tone choices"),
    ("size-emoji-cell", 36, None, "A cell of the picker's grid (and of the skin-tone choices)"),
    ("size-emoji-preview", 32, None, "The emoji in the picker's preview footer"),
    ("size-emoji-picker-width", 348, None, "The emoji picker's width: 9 cells and 12 each side (the right side holds the scrollbar track)"),
    ("size-emoji-picker-height", 420, None, "The emoji picker's height; in short windows, the window's height less 16"),
    # avatars (§4) and the rail tile (§5)
    *[(f"size-avatar-{n}", n, None, "Avatar, round") for n in (16, 20, 24, 28, 32, 38, 44, 64, 96)],
    ("size-avatar-message", 38, 28, "Avatar in the message column"),
    ("size-avatar-row", 24, 20, "DMs in the sidebar, avatar stacks"),
    ("size-rail-tile", 44, 34, "Round workspace tiles on the rail"),
    # overlays and forms (§5)
    ("size-dialog-sm", 400, None, "Alert dialog (a question)"),
    ("size-dialog-md", 480, None, "Dialog (a form, a setting)"),
    ("size-dialog-lg", 640, None, "Wide dialog (pickers, invites, the quick switcher)"),
    ("size-sheet", 400, None, "Sheet, full height"),
    ("size-label-column", 200, None, "Settings label column, wide windows"),
    ("size-label-column-medium", 160, None, "Settings label column, medium windows"),
    ("size-field-max", 360, None, "Widest settings field"),
]

# Presence badge and ring (in the surface colour) per avatar size (§4).
PRESENCE = [
    {"avatars": [16, 20, 24], "badge": 8, "ring": 2},
    {"avatars": [28, 32, 38, 44], "badge": 12, "ring": 2},
    {"avatars": [64], "badge": 14, "ring": 3},
    {"avatars": [96], "badge": 18, "ring": 3},
]
MIN_TARGET = 24  # every pointer target, both densities, every size class (WCAG 2.5.8)

RADIUS = [
    ("radius-xs", 6, "Badges with square ends (labels, tags), inline code, mention chips in text, key caps, tooltips, checkboxes, skeleton blocks"),
    ("radius-sm", 10, "Buttons, inputs, selects, icon buttons, nav and menu rows, segmented options, toolbar tools, file and icon tiles under 40 px"),
    ("radius-md", 14, "Cards, files and link previews, code blocks, message plates (hover, mention, keyboard place), images in messages, icon tiles from 40 px"),
    ("radius-lg", 18, "The composer, menus, popovers, toasts, the floating toolbar"),
    ("radius-xl", 20, "Dialogs, sheets (inner corners only), the quick switcher"),
    ("radius-full", 9999, "Avatars, presence, workspace tiles, chips, reactions, count badges, pills, switches, progress bars, the day-divider label"),
]

# Borders and lines (§4): width, colour token ("tone" = a status tone), use.
BORDERS = [
    (1, "border-subtle", "Every edge of a raised surface, dividers, pane edges, splitters at rest, table rules"),
    (1, "border-strong", "Hovered cards and chips, the floating toolbar's edge, every raised edge in high contrast, the splitter on hover"),
    (1, "border-control", "Inputs, checkboxes, radios, switch tracks, the composer (≥ 3:1 against their surface)"),
    (2, "focus-ring", "The keyboard focus ring (over a 2-px halo in bg-app, drawn inside the control); the splitter while focused or dragged"),
    (2, "accent-solid", "The selected tab's bar, the drop line while dragging"),
    (3, "accent-solid", "The mention bar on a message that mentions you"),
    (3, "tone", "The left bar of a toast or a toned panel"),
]

# (name, comfortable, compact or None, range or None, use)
LAYOUT = [
    ("layout-rail", 72, 56, None, "Workspace rail"),
    ("layout-titlebar", 40, None, None, "Title bar: native traffic lights on macOS; the search field centred"),
    ("layout-sidebar", 248, 236, {"min": 220, "max": 360}, "Sidebar default width; collapsible"),
    ("layout-header", 58, 44, None, "Pane header height (also the sidebar head)"),
    ("layout-main-min", 480, None, None, "Narrowest main pane before the panes beside it give way"),
    ("layout-reading-max", 860, None, None, "Message list cap, centred in wide windows"),
    ("layout-panel", 360, None, {"min": 320, "max": 520}, "Right panel default width; closable"),
    ("layout-typing-line", 24, None, None, "Typing line between the message list and the composer; always reserved"),
    ("layout-statusbar", 24, None, None, "Status bar along the window's bottom"),
    ("layout-content-max", 720, None, None, "Widest settings page, centred"),
    ("layout-breakpoint-medium", 700, None, None, "Width where the medium size class starts"),
    ("layout-breakpoint-wide", 900, None, None, "Width where the wide size class starts"),
    ("layout-breakpoint-short", 560, None, None, "Height below which the short class applies"),
    ("layout-window-min-width", 360, None, None, "Window minimum width"),
    ("layout-window-min-height", 480, None, None, "Window minimum height"),
]

SIZE_CLASSES = [
    {"id": "compact", "axis": "width", "below": 700, "min": 360},
    {"id": "medium", "axis": "width", "from": 700, "below": 900},
    {"id": "wide", "axis": "width", "from": 900},
    {"id": "short", "axis": "height", "below": 560,
     "rules": {"header": 44, "composer_max_fraction": 0.30, "banners": "one line"}},
]

# Overlay and dialog widths (§5). Padding is as docs/04 writes it.
OVERLAYS = [
    {"surface": "tooltip", "width": {"max": 280}, "height": "content", "padding": "8 × 4"},
    {"surface": "menu", "width": {"min": 220, "max": 320, "list": 280}, "height": {"max": 320}, "padding": "8"},
    {"surface": "popover", "width": {"min": 220, "max": 360}, "height": {"max_fraction": 0.85}, "padding": "12"},
    {"surface": "toast", "width": 360, "height": "content", "padding": "12 × 16"},
    {"surface": "alert-dialog", "width": "size-dialog-sm", "height": "content", "padding": "24"},
    {"surface": "dialog", "width": "size-dialog-md", "height": {"max_fraction": 0.85}, "padding": "24"},
    {"surface": "wide-dialog", "width": "size-dialog-lg", "height": {"max_fraction": 0.85}, "padding": "24"},
    {"surface": "sheet", "width": "size-sheet", "height": "full", "padding": "24"},
]
LAYOUT_RULES = {
    "composer_max_fraction": 0.40, "overlay_window_margin": 8,
    "toast_window_margin": 16, "compact_dialog_margin": 16, "compact_sheet_height_fraction": 0.85,
    "splitter_grab": 8, "splitter_key_step": 8, "rail_top": 12, "rail_active_pill": {"width": 4, "height_fraction": 0.62},
    "rail_unread_pill": {"width": 4, "height": 8, "color": "unread-dot"},
}


def _entry(name, value, compact, use, **extra):
    e = {"name": name, "value": value, "usage": use}
    if compact is not None:
        e["density"] = True
    e.update(extra)
    return e


def density_tokens():
    """Every token with a compact value, in docs/04 §6 order (sizes, layout, space)."""
    out = []
    order = [*SIZE, *[(n, c, k, u) for n, c, k, _, u in LAYOUT], *SPACE]
    for name, comfortable, compact, use in order:
        if compact is not None:
            out.append({"name": name, "comfortable": comfortable, "compact": compact, "usage": use})
    return out


def build():
    return {
        "space": {
            "note": "Base unit 4 px; rhythm 8 px. Half steps (2, 6, 10, 14) only inside controls and rows. "
                    "Values are px; density: true means §6 gives a compact value (see density).",
            "tokens": [_entry(*t) for t in SPACE],
        },
        "size": {
            "note": "Every fixed size is a token, in px. Controls side by side share a height. "
                    "An object value has named parts (switch, scrollbar, composer padding).",
            "tokens": [_entry(*t) for t in SIZE],
            "presence": PRESENCE,
            "min_target": MIN_TARGET,
        },
        "radius": {
            "note": "Round and soft; the radius grows with the size of the thing. Concentric corners: "
                    "outer = inner + gap when a child sits 8 px or less from the edge.",
            "tokens": [{"name": n, "value": v, "usage": u} for n, v, u in RADIUS],
        },
        "border": {
            "note": "Borders are drawn inside an element's bounds; a state change never changes a width.",
            "lines": [{"width": w, "color": c, "usage": u} for w, c, u in BORDERS],
        },
        "layout": {
            "note": "Regions left to right: rail, sidebar, main pane, right panel. Layout adapts by size "
                    "class, never by scaling; size class and density are separate.",
            "tokens": [_entry(n, v, c, u, **({"range": r} if r else {})) for n, v, c, r, u in LAYOUT],
            "size_classes": SIZE_CLASSES,
            "overlays": OVERLAYS,
            "rules": LAYOUT_RULES,
        },
        "density": {
            "note": "Only space and size change. The theme carries the density; every density token "
                    "resolves through it. Comfortable is the default.",
            "modes": [{"id": "comfortable", "name": "Comfortable", "default": True},
                      {"id": "compact", "name": "Compact", "default": False}],
            "tokens": density_tokens(),
            "type": [{"what": "message-text", "comfortable": "body", "compact": "body-compact"},
                     {"what": "sidebar-row-text", "comfortable": "label", "compact": "label"}],
            "grouping_window_minutes": 5,
        },
    }
