//! A menu's surface and its quiet lines (docs/04 §9.9 "Menu", §5 "Overlay and dialog widths"):
//! `bg-overlay`, the level-3 edge (`border-edge`, `border-strong` in high contrast) at
//! `line-edge`, `radius-lg`, `shadow-3`, padded `space-2`; `layout-menu-min-width` to
//! `layout-menu-max-width` wide (a list `layout-menu-list-width`, and never narrower than its
//! select); up to `layout-menu-max-height` tall, then its rows scroll (a context menu up to the
//! window's height less `overlay-window-margin` above and below). The separator is a
//! `line-divider` rule in `border-subtle` with `space-1` above and below; a group heading is
//! `caption` in `text-muted`, inset `space-row-x`; a list with nothing matching says so in
//! `label` `text-muted`, a row's height.

use gpui::{
    AnyElement, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    ScrollHandle, SharedString, Styled as _, div,
};

use crate::scroll::{ScrollArea, scroll_area};
use crate::theme::Elevation;
use crate::{Theme, TypographyExt as _};

/// How wide a menu may be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Width {
    /// A menu of actions: its content's width, within the menu's range.
    Actions,
    /// A list of options (a select's): the list width, and at least `min` (its trigger's).
    List { min: Pixels },
}

/// The surface around `content` (its rows, scrolling: [`rows`]).
pub(crate) fn surface(content: impl IntoElement, width: Width, theme: &Theme) -> Div {
    let (c, l) = (&theme.colors, &theme.layout);
    let el = div()
        .flex()
        .flex_col()
        .p(theme.space.s2)
        .bg(c.bg_overlay)
        .border(theme.line.edge)
        .border_color(theme.edge(Elevation::Overlay).unwrap_or(c.border_edge))
        .rounded(theme.radius.lg)
        .shadow(theme.elevation(Elevation::Overlay).to_vec());
    let el = match width {
        Width::Actions => el.min_w(l.menu_min_width).max_w(l.menu_max_width),
        Width::List { min } => el.w(min.max(l.menu_list_width)),
    };
    el.child(content)
}

/// The tallest a menu's rows stand before they scroll: the menu's height less its padding.
pub(crate) fn rows_height(theme: &Theme) -> Pixels {
    theme.layout.menu_max_height - theme.space.s2 * 2.
}

/// The tallest a context menu's rows stand (one opened at the pointer, or on a row by Shift+F10
/// or the Menu key) in a window `window_height` tall: the window less `overlay-window-margin`
/// above and below, the menu's padding and its edge, so a long menu of actions shows whole
/// wherever there is room; at least one row.
pub(crate) fn context_rows_height(window_height: Pixels, theme: &Theme) -> Pixels {
    let room = window_height
        - theme.layout.overlay_window_margin * 2.
        - theme.space.s2 * 2.
        - theme.line.edge * 2.;
    room.max(theme.size.row_menu)
}

/// `rows`, scrolling through `scroll` once they are taller than `max_height`; the wheel stays
/// inside them.
pub(crate) fn rows(
    id: impl Into<ElementId>,
    rows: Vec<AnyElement>,
    max_height: Pixels,
    scroll: &ScrollHandle,
) -> ScrollArea {
    scroll_area(id)
        .track(scroll)
        .max_height(max_height)
        .contain()
        .children(rows)
}

/// A rule between groups, as wide as the rows.
pub(crate) fn separator(theme: &Theme) -> AnyElement {
    div()
        .w_full()
        .py(theme.space.s1)
        .child(
            div()
                .w_full()
                .h(theme.line.divider)
                .bg(theme.colors.border_subtle),
        )
        .into_any_element()
}

/// The line a list shows when nothing matches ("No matching commands"): a row's height and
/// inset, `label` in `text-muted`; a long one wraps (`space-1` above and below). Plain text:
/// screen readers hear it where the list is announced (the field's description, for the
/// editor's lists).
pub(crate) fn empty(text: SharedString, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .min_h(theme.size.row_menu)
        .px(theme.space.row_x)
        .py(theme.space.s1)
        .type_style(&theme.text.label)
        .text_color(theme.colors.text_muted)
        .debug_selector(|| "menu-empty".to_owned())
        .child(
            div()
                .debug_selector(|| "menu-empty-words".to_owned())
                .min_w_0()
                .child(text),
        )
        .into_any_element()
}

/// A group's heading. Plain text (not in the accessibility tree): screen readers hear the
/// items, each named in full.
pub(crate) fn heading(text: SharedString, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .min_h(theme.size.row_section)
        .px(theme.space.row_x)
        .type_style(&theme.text.caption)
        .text_color(theme.colors.text_muted)
        .child(text)
        .into_any_element()
}
