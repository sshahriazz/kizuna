//! A row's plate (docs/04 §9.6): what the list draws around each row the owner gives it. The
//! plate is `radius-md`, inset `space-message-plate` from the list's left edge and clear of the
//! scrollbar's track on the right, capped at `layout-reading-max` and centred. It shows
//! `bg-hover` under the pointer (at once, §7.1) and at the keyboard's place while the keyboard
//! moves (§11.2), with `ring-focus` inside it (so the text never shifts). Screen readers hear
//! the row as a list item with its position in the whole set.

use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Role,
    Stateful, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _,
};

use super::Row;
use crate::Theme;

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
    /// the row landed. Space above the row stays outside the plate.
    pub fn build(self, row: Row, theme: &Theme) -> Stateful<Div> {
        let Plate {
            position,
            total,
            active,
            ringed,
            current,
            opacity,
        } = self;
        let hover = theme.colors.bg_hover;
        let right = theme.space.message_plate.max(theme.size.scrollbar.track);
        div()
            .id(("row", position))
            .debug_selector(move || format!("row-{position}"))
            .role(Role::ListItem)
            .aria_label(row.label)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(total)
            .when(current, |d| d.aria_active_descendant())
            .relative()
            .flex_1()
            .min_w_0()
            .max_w(theme.layout.reading_max)
            .ml(theme.space.message_plate)
            .mr(right)
            .rounded(theme.radius.md)
            .hover(move |s| s.bg(hover))
            .when(active, |d| d.bg(hover))
            .when(ringed, |d| d.shadow(theme.shadow.ring_focus.clone()))
            .when(opacity < 1.0, |d| d.opacity(opacity))
            .child(row.element)
    }
}

/// The row's slot in the list: the space above it, then its plate centred in the width.
pub(super) fn slot(space_before: Pixels, plate: impl IntoElement) -> AnyElement {
    div()
        .w_full()
        .pt(space_before)
        .flex()
        .justify_center()
        .child(plate)
        .into_any_element()
}
