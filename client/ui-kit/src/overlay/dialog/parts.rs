//! A dialog's panel: header, body and footer on the level-4 surface. The live dialog and the
//! Gallery's still draw the same.

use gpui::{
    AnyElement, Div, IntoElement, ParentElement as _, Pixels, ScrollHandle, SharedString,
    Styled as _, div, prelude::FluentBuilder as _,
};

use crate::overlay::Kind;
use crate::overlay::surface::{rule, surface};
use crate::scroll::in_sight::Sight;
use crate::scroll::scroll_area;
use crate::{Theme, TypographyExt as _};

/// What a dialog's panel holds.
pub(super) struct Parts {
    pub title: SharedString,
    /// The × (none on alert dialogs).
    pub close: Option<AnyElement>,
    /// Stays over the body while it scrolls.
    pub pinned: Option<AnyElement>,
    pub body: Option<AnyElement>,
    /// Stays under the body, over the actions: why the dialog is still open.
    pub notice: Option<AnyElement>,
    pub buttons: Vec<AnyElement>,
    pub width: Pixels,
    pub max_height: Pixels,
    /// The body scrolls through this (a still's doesn't scroll).
    pub scroll: Option<(ScrollHandle, Sight)>,
    /// The body is taller than its room: the rules show.
    pub scrolls: bool,
}

/// The panel: the title and the ×, the body (scrolling between rules while it overflows),
/// and the actions right-aligned.
pub(super) fn panel(p: Parts, theme: &Theme) -> Div {
    let (c, s) = (&theme.colors, &theme.space);
    let header = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(s.s2)
        .px(s.s6)
        .pt(s.s6)
        .pb(s.s4)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .type_style(&theme.text.title)
                .text_color(c.text_primary)
                .child(p.title),
        )
        .children(p.close);
    let pinned = p.pinned.map(|pinned| {
        div()
            .flex_none()
            .px(s.s6)
            .pb(s.s4)
            .type_style(&theme.text.body)
            .text_color(c.text_secondary)
            .child(pinned)
    });
    let content = div()
        .flex()
        .flex_col()
        .gap(s.s6)
        .px(s.s6)
        .type_style(&theme.text.body)
        .text_color(c.text_secondary)
        .children(p.body);
    // The body takes what room is left (a flex item that shrinks), and scrolls in it.
    let body = match p.scroll {
        Some((handle, sight)) => div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                sight.around(
                    &handle,
                    scroll_area("dialog-body")
                        .track(&handle)
                        .contain()
                        .child(content),
                ),
            )
            .into_any_element(),
        None => content.into_any_element(),
    };
    let notice = p.notice.map(|notice| {
        div()
            .flex_none()
            .px(s.s6)
            .pt(s.s4)
            .type_style(&theme.text.body)
            .text_color(c.text_secondary)
            .child(notice)
    });
    let footer = div()
        .flex_none()
        .flex()
        .justify_end()
        .gap(s.s2)
        .px(s.s6)
        .pt(s.s4)
        .pb(s.s6)
        .children(p.buttons);
    surface(Kind::Dialog, theme)
        .flex()
        .flex_col()
        .w(p.width)
        .max_h(p.max_height)
        .rounded(theme.radius.xl)
        .child(header)
        .children(pinned)
        .when(p.scrolls, |d| d.child(rule(theme)))
        .child(body)
        .when(p.scrolls, |d| d.child(rule(theme)))
        .children(notice)
        .child(footer)
}
