//! The mark's registry entry and preview: as the launch screen shows it, on `bg-app`, fading in
//! once each time the page opens; then on the other surfaces `accent-solid` is checked on,
//! where the gap where the cord crosses shows each one.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, Hsla, IntoElement as _, ParentElement as _, Styled as _, Window, div,
};

use super::{Mark, mark};
use crate::motion::Presence;
use crate::registry::{self, Component, Scope};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// The mark on a plate of `ground`, over its caption.
fn plate(sample: Mark, ground: Hsla, caption: &'static str, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme.space.s1_5)
        .child(
            div()
                .p(theme.space.s6)
                .bg(ground)
                .rounded(theme.radius.md)
                .child(sample),
        )
        .child(
            div()
                .type_style(&theme.text.caption)
                .text_color(theme.colors.text_muted)
                .child(caption),
        )
}

impl Component for Mark {
    const NAME: &'static str = "Kizuna mark";
    const SCOPE: Scope = Scope::Shell;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "The Kizuna mark, Tied K (docs/04 §8.1): drawn by the \
        kit from its own file at size-mark in accent-solid, never as an icon, and hidden from \
        assistive tech. The launch screen shows it on bg-app, fading in once and then still \
        (§7.3 row 69); the gap where the cord crosses shows the surface under it.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        // Made when the page opens, so the launch sample fades in once each time it does.
        let fade = window
            .use_keyed_state("kizuna-mark-fade", cx, |_, _| Presence::new())
            .read(cx)
            .clone();
        let theme = Arc::clone(cx.theme());
        let c = &theme.colors;
        let launch = plate(mark().fades_in(&fade), c.bg_app, "bg-app (launch)", &theme);
        let others = [
            (c.bg_sidebar, "bg-sidebar"),
            (c.bg_raised, "bg-raised"),
            (c.bg_rail, "bg-rail"),
        ]
        .map(|(ground, caption)| plate(mark(), ground, caption, &theme));
        div()
            .flex()
            .flex_wrap()
            .gap(theme.space.s4)
            .child(launch)
            .children(others)
            .into_any_element()
    }
}
