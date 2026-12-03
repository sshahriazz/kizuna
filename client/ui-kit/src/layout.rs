//! Page scaffolding (§8 Layout): how a page's parts sit, so pages differ in
//! content, not in margins.
//!
//! - [`split`]: a [`crate::list_item::side_nav`] beside the page's content;
//! - [`page_body`]: the scrolling column a page's content reads in;
//! - [`columns`]: side-by-side blocks that wrap under each other when the
//!   window is narrow (an editor beside a list);
//! - [`grid`]: same-size cards that wrap.
//!
//! There are no breakpoints here: blocks carry a `min_w` and wrap.

use gpui::{
    Div, ElementId, InteractiveElement, IntoElement, ParentElement, Role, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};

use crate::scroll::scrollbar;
use crate::tokens::{layout, space};

/// `nav` on the left, `content` filling the rest, full height.
pub fn split(nav: impl IntoElement, content: impl IntoElement) -> Div {
    div().size_full().min_h_0().flex().child(nav).child(
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(content),
    )
}

/// A page's content: a column at most `READING_MAX` wide, `space-8` in
/// from the sides, `space-6` between its blocks, scrolling with a
/// scrollbar.
pub fn page_body(
    id: impl Into<SharedString>,
    scroll: &ScrollHandle,
    content: impl IntoElement,
) -> Div {
    let id = id.into();
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .id(ElementId::Name(id.clone()))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(
                    div()
                        .w_full()
                        .max_w(px(layout::READING_MAX))
                        .px(px(space::S8))
                        .py(px(space::S6))
                        .flex()
                        .flex_col()
                        .gap(px(space::S6))
                        .child(content),
                ),
        )
        .child(scrollbar(
            ElementId::Name(format!("{id}-scrollbar").into()),
            scroll,
        ))
}

/// Blocks side by side, `space-4` apart, wrapping when there is no room.
/// Give each block a `min_w` (and `flex_1` to share the width).
pub fn columns() -> Div {
    div().flex().flex_wrap().items_start().gap(px(space::S4))
}

/// A list of same-size cards (`List` named `label`) that wrap, `space-3`
/// apart.
pub fn grid(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::List)
        .aria_label(label)
        .flex()
        .flex_wrap()
        .gap(px(space::S3))
}
