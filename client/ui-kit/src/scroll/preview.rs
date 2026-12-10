//! The Gallery pages of the scrollbar (a pane taller inside than out, with its bar) and of the
//! scroll area (a well that grows to a height, then scrolls). The scrolled lines are readable,
//! so the accessibility snapshots show what a screen reader finds inside (F-T2).

use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement as _, ParentElement as _,
    ScrollHandle, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{ContainScroll as _, ScrollArea, Scrollbar, scroll_area, scrollbar};
use crate::ActiveTheme as _;
use crate::card::well;
use crate::registry::{Component, Scope, Status};
use crate::text::{mono, secondary};

/// Lines in the previews: enough to overflow them at any text size.
const LINES: usize = 24;

/// Line `n` of the previews, readable on its own.
fn line(n: usize) -> crate::text::Text {
    secondary(format!("Line {n} of {LINES}")).readable(ElementId::named_usize("line", n))
}

impl Component for Scrollbar {
    const NAME: &'static str = "Scrollbar";
    const SCOPE: Scope = Scope::Shell;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The bar on the right edge of any pane that scrolls \
        (docs/04 §9.5): shown only while the content overflows; drag the thumb, press the \
        track to jump, or use the wheel over it.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let handle = window
            .use_keyed_state("scrollbar-preview", cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let theme = Arc::clone(cx.theme());
        let pane = div()
            .id("scrollbar-preview-pane")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&handle)
            .contain_scroll(&handle)
            .p(theme.space.s3)
            .children((1..=LINES).map(line));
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

impl Component for ScrollArea {
    const NAME: &'static str = "Scroll area";
    const SCOPE: Scope = Scope::Shell;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Content that scrolls, with its bar (docs/04 §9.5): it \
        fills its container, or grows with its content up to a height and then scrolls, as a \
        log in a well does. Inside another scroller it keeps the wheel to itself.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let log = scroll_area("scroll-area-log")
            .max_height(theme.size.attachment_max / 2.)
            .contain()
            .label("Sync log")
            .children((1..=LINES).map(|n| {
                mono(format!("12:{n:02}:00 synced page {n}"))
                    .readable(ElementId::named_usize("entry", n))
            }));
        let short = scroll_area("scroll-area-short")
            .max_height(theme.size.attachment_max / 2.)
            .child(secondary("Short enough to fit: no bar.").readable("fits"));
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .w(theme.size.dialog_sm)
            .child(well().child(log))
            .child(well().child(short))
            .into_any_element()
    }
}
