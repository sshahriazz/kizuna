//! The colour pairs of K21's grids (docs/04 §9.3, §9.4): the calendar and the date picker that
//! opens it, the time field, the data table and the permission matrix. Kept apart so
//! `pairs.rs` stays short. Read with the rest through [`super::declared`].

use super::join::concat;
use super::people::{HUES, OUTLINES};
use super::{PAGE, Pair, decor, text, ui};

/// The calendar on its popover: the month's heading, its days and their states, the paging
/// buttons, the ring, and the popover's edge.
const CALENDAR: [Pair; 20] = [
    // The heading and the days; the weekdays and the days outside the month; today.
    text("text-primary", "bg-overlay"),
    text("text-muted", "bg-overlay"),
    text("accent-text", "bg-overlay"),
    // The paging buttons at rest.
    text("text-secondary", "bg-overlay"),
    // A day or a paging button hovered and pressed; today hovered (pressed, it stays so).
    text("text-primary", "bg-hover@bg-overlay"),
    text("text-primary", "bg-pressed@bg-overlay"),
    text("text-muted", "bg-hover@bg-overlay"),
    text("text-muted", "bg-pressed@bg-overlay"),
    text("accent-text", "bg-hover@bg-overlay"),
    // The chosen day at rest and hovered, and its fill on the popover.
    text("text-on-accent", "accent-solid"),
    text("text-on-accent", "accent-solid-hover"),
    ui("accent-solid", "bg-overlay"),
    decor("accent-solid-hover", "bg-overlay"),
    // A day that can't be chosen.
    text("text-disabled", "bg-overlay"),
    // Today's ring: its accent-text day marks it, and its name says "today".
    decor("accent-border", "bg-overlay"),
    // The ring of keyboard focus.
    ui("focus-ring", "bg-overlay"),
    // The popover's edge (border-strong in high contrast), on the page and seen from inside.
    decor("border-edge", PAGE),
    decor("border-strong", PAGE),
    decor("border-edge", "bg-overlay"),
    decor("border-strong", "bg-overlay"),
];

/// A date picker's field on the page: its label, the date or the placeholder, the calendar
/// button, an error, the edges and the ring.
const DATE_FIELD: [Pair; 16] = [
    // The captions and the labels; an error line, its words and its icon.
    text("text-muted", PAGE),
    text("text-primary", PAGE),
    text("danger-text", PAGE),
    ui("danger-text", PAGE),
    // The date and the placeholder on the field's sunken fill.
    text("text-primary", "bg-sunken"),
    text("text-muted", "bg-sunken"),
    // The calendar button's icon at rest, hovered and pressed, on the field.
    text("text-secondary", "bg-sunken"),
    text("text-primary", "bg-hover@bg-sunken"),
    text("text-primary", "bg-pressed@bg-sunken"),
    // The field's edge (and in error) against the page and its own fill.
    ui("border-control", PAGE),
    ui("border-control", "bg-sunken"),
    ui("danger-solid", PAGE),
    ui("danger-solid", "bg-sunken"),
    // The rings of keyboard focus, round the field and the button.
    ui("focus-ring", PAGE),
    ui("focus-ring", "bg-sunken"),
    // The preview's frame.
    decor("border-subtle", PAGE),
];

/// The calendar's own page: the calendar on a popover's surface, the caption, and the
/// preview's frame.
const CALENDAR_PAGE: [Pair; 22] = concat(
    &CALENDAR,
    &[text("text-muted", PAGE), decor("border-subtle", PAGE)],
);

/// The date picker: its fields, and the calendar it opens.
const DATE_PICKER: [Pair; 36] = concat(&DATE_FIELD, &CALENDAR);

/// The data table: its header, its rows' cells in every row state, the actions buttons, the
/// people's faces (and their outline on every hue), the ring, the rules, the resize line and
/// the scrollbar.
const DATA_TABLE: [Pair; 54] = concat(
    &concat::<34>(&HUES, &OUTLINES),
    &[
        // The header's names and the sort icons at rest; the sorted column's icon.
        text("text-muted", PAGE),
        text("text-primary", PAGE),
        // Cells on a row hovered and pressed; selected, and the layers over it.
        text("text-primary", "bg-hover@bg-app"),
        text("text-primary", "bg-pressed@bg-app"),
        text("text-primary", "bg-selected"),
        text("text-primary", "bg-hover@bg-selected"),
        text("text-primary", "bg-pressed@bg-selected"),
        // A row's actions button at rest, on a hovered and on the selected row; itself hovered
        // and pressed.
        text("text-secondary", PAGE),
        text("text-secondary", "bg-hover@bg-app"),
        text("text-secondary", "bg-selected"),
        text("text-primary", "bg-hover@bg-hover@bg-app"),
        text("text-primary", "bg-pressed@bg-hover@bg-app"),
        // The ring of keyboard focus in the cursor's cell, and the resize line while dragged.
        ui("focus-ring", PAGE),
        ui("focus-ring", "bg-selected"),
        // The rules and the frame; an avatar's outline (where the identity has one), the
        // resize line hovered and the scrollbar's thumb at rest; the thumb hovered.
        decor("border-subtle", PAGE),
        decor("border-strong", PAGE),
        decor("border-strong", "bg-selected"),
        ui("text-muted", PAGE),
        // The selected row's rules, and a row's rule where it crosses a column's.
        decor("border-subtle", "bg-selected"),
        decor("border-subtle", "border-subtle"),
    ],
);

/// The permission matrix: the roles' and permissions' names and the lock, the boxes as the
/// checkbox draws them (an empty one keeps its fill under the pointer, the cell's layer shows
/// it, K25), the cursor's cell, the rules, the roles' dots, and the permissions' names kept in
/// place on their own fill while the roles scroll sideways.
const MATRIX: [Pair; 19] = [
    // The roles' names and the lock; the permissions' names.
    text("text-muted", PAGE),
    text("text-primary", PAGE),
    // A box's edge on the page and its fill, its mark at rest and hovered (a ticked box's
    // edge is its own fill).
    ui("border-control", PAGE),
    ui("border-control", "bg-sunken"),
    ui("text-on-accent", "accent-solid"),
    ui("text-on-accent", "accent-solid-hover"),
    ui("accent-solid", PAGE),
    decor("accent-solid-hover", PAGE),
    decor("accent-solid", "accent-solid"),
    decor("accent-solid-hover", "accent-solid-hover"),
    // A locked role's boxes, disabled (their edge on their fill); the rules (and a disabled
    // box's edge).
    ui("text-disabled", "bg-control@bg-app"),
    decor("border-subtle", "bg-control@bg-app"),
    decor("border-subtle", PAGE),
    // The cursor's cell (bg-hover, also under the pointer): a box's edge, a ticked box, and
    // the ring.
    ui("border-control", "bg-hover@bg-app"),
    ui("accent-solid", "bg-hover@bg-app"),
    ui("focus-ring", "bg-hover@bg-app"),
    // The dot before a role's name (the preview's roles have no colour, so `border-strong`).
    decor("border-strong", PAGE),
    // The names' column over the scrolling cells: its fill, the names and the rules on it.
    text("text-primary", "bg-raised"),
    decor("border-subtle", "bg-raised"),
];

pub const PAIRS: &[(&str, &[Pair])] = &[
    ("Calendar", &CALENDAR_PAGE),
    ("Date picker", &DATE_PICKER),
    (
        "Time field",
        &[
            // The captions and the labels.
            text("text-muted", PAGE),
            text("text-primary", PAGE),
            // The segments on the field, and the keyboard's segment on the selection colour.
            text("text-primary", "bg-sunken"),
            text("text-primary", "text-selection@bg-sunken"),
            // The preview's frame.
            decor("border-subtle", PAGE),
            // The field's edge against the page and its own fill, and the ring.
            ui("border-control", PAGE),
            ui("border-control", "bg-sunken"),
            ui("focus-ring", PAGE),
        ],
    ),
    ("Data table", &DATA_TABLE),
    ("Permission matrix", &MATRIX),
];
