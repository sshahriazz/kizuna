//! The scrollbar's Gallery page: a pane taller inside than out, with its bar.

use std::sync::Arc;

use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{ContainScroll as _, Scrollbar, scrollbar};
use crate::registry::{Component, Scope, Status};
use crate::{ActiveTheme as _, TypographyExt as _};

/// Lines in the preview pane: enough to overflow it at any text size.
const LINES: usize = 40;

impl Component for Scrollbar {
    const NAME: &'static str = "Scrollbar";
    const SCOPE: Scope = Scope::Shell;
    const STATUS: Status = Status::Fixture;
    const DESCRIPTION: &'static str = "The bar on the right edge of any pane that scrolls \
        (docs/04 §9.5): shown only while the content overflows; drag the thumb, press the \
        track to jump, or use the wheel over it. Its look is restyled in K11.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let handle = window
            .use_keyed_state("scrollbar-preview", cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let theme = Arc::clone(cx.theme());
        let lines = (1..=LINES).map(|n| {
            div()
                .type_style(&theme.text.body)
                .text_color(theme.colors.text_secondary)
                .child(SharedString::from(format!("Line {n} of {LINES}")))
        });
        let pane = div()
            .id("scrollbar-preview-pane")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&handle)
            .contain_scroll(&handle)
            .p(theme.space.s3)
            .children(lines);
        div()
            .relative()
            .w(theme.size.dialog_sm)
            .h(theme.layout.panel)
            .rounded(theme.radius.md)
            .border(theme.line.edge)
            .border_color(theme.colors.border_subtle)
            .bg(theme.colors.bg_app)
            .overflow_hidden()
            .child(pane)
            .child(scrollbar("scrollbar-preview-bar", &handle))
            .into_any_element()
    }
}
