//! A row's plate (docs/04 §9.6): what the list draws around each row the owner gives it. The
//! plate is `radius-md`, in the reading column ([`crate::layout::ReadingColumn`]: inset
//! `space-message-plate` from the list's left edge and clear of the scrollbar's track on the
//! right), spanning the pane (owner decision D1: no cap, as in the sample). It shows
//! `bg-hover` under the pointer (at once, §7.1) and at the keyboard's place while the keyboard
//! moves (§11.2), with `ring-focus` inside it (so the text never shifts). Screen readers hear
//! the row as a list item with its position in the whole set. A row's trail (a thread's
//! replies divider under its root) is part of the item, outside the plate's fill.

use gpui::{
    AnyElement, Div, InteractiveElement, IntoElement, ParentElement as _, Pixels, Role, Stateful,
    StatefulInteractiveElement as _, Styled, div, prelude::FluentBuilder,
};

use super::Row;
use crate::Theme;
use crate::layout::ReadingColumn as _;

/// How one row is drawn this frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Plate {
    /// Its position in the whole set (0 = oldest).
    pub position: usize,
    /// Rows in the whole set.
    pub total: usize,
    /// The keyboard's place, in a list the keyboard focused: the plate shows.
    pub active: bool,
    /// The keyboard's place, focused by the keyboard: the ring shows too.
    pub ringed: bool,
    /// The list's active descendant (the keyboard's place, focused or not).
    pub current: bool,
    /// Below 1 while it fades in or out.
    pub opacity: f32,
}

impl Plate {
    /// The plate around `row`'s element, before the list adds its click and its record of where
    /// the row landed. Space above the row stays outside the plate. A row with a trail
    /// ([`Row::trail`]) is one list item of both: the plate's fill and ring are around its
    /// element only, the trail under it.
    pub fn build(self, row: Row, theme: &Theme) -> Stateful<Div> {
        let Plate {
            position,
            total,
            active,
            ringed,
            current,
            opacity,
        } = self;
        let item = div()
            .id(("row", position))
            .debug_selector(move || format!("row-{position}"))
            .role(Role::ListItem)
            .aria_label(row.label)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(total)
            .when(current, |d| d.aria_active_descendant())
            .relative()
            .min_w_0()
            .reading_column(theme)
            .when(opacity < 1.0, |d| d.opacity(opacity));
        match row.trail {
            None => lit(item, active, ringed, theme).child(row.element),
            Some(trail) => item
                .flex()
                .flex_col()
                .child(
                    lit(div().relative().w_full().min_w_0(), active, ringed, theme)
                        .child(row.element),
                )
                .child(trail),
        }
    }
}

/// `plate`'s fill and ring: `radius-md`, `bg-hover` under the pointer and while `active`,
/// `ring-focus` inside it while `ringed`.
fn lit<E: InteractiveElement + Styled + FluentBuilder>(
    plate: E,
    active: bool,
    ringed: bool,
    theme: &Theme,
) -> E {
    let hover = theme.colors.bg_hover;
    plate
        .rounded(theme.radius.md)
        .hover(move |s| s.bg(hover))
        .when(active, |d| d.bg(hover))
        .when(ringed, |d| d.shadow(theme.shadow.ring_focus.clone()))
}

/// A row drawn on its own as the list draws its rows (a thread's root while no reply is
/// listed): the same plate, in the reading column and rounded, `bg-hover` under the pointer and
/// while it acts (`shown`: hovered, held by its toolbar, or the keyboard's place while the
/// keyboard moves), with `ring-focus` inside it while its focus shows (`ringed`,
/// [`crate::focus::rings_shown`]). A group named `label`; give it its focus and pointer
/// handlers, and draw its row inside [`super::while_drawing`] with the same `shown`.
#[must_use]
pub fn lone_plate(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    shown: super::RowShown,
    ringed: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let plate = div()
        .id(id)
        .role(Role::Group)
        .aria_label(label)
        .relative()
        .min_w_0()
        .reading_column(theme);
    lit(plate, shown.acting(), ringed, theme)
}

/// The row's slot in the list: the space above it, then its plate across the width.
pub(super) fn slot(space_before: Pixels, plate: impl IntoElement) -> AnyElement {
    div()
        .w_full()
        .pt(space_before)
        .child(plate)
        .into_any_element()
}
