//! The Gallery pages of the marks: the unread dot, count badges, the rail's pills (each named,
//! as they are on their own), and the jump pill, still in its three offers and live over a
//! list.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Div, Entity, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Window, div,
};

use super::{
    CountBadge, JumpPill, Offer, RailPill, RailPillKind, UnreadDot, count_badge, rail_pill,
    unread_dot,
};
use crate::button::preview::{row, stops};
use crate::button::{ButtonStyle, button};
use crate::registry::{Component, Scope, Status};
use crate::traits::Clickable as _;
use crate::virtual_list::{Row, VirtualList};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A strip of `fill` holding marks.
fn strip(fill: gpui::Hsla, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme.space.s4)
        .p(theme.space.s3)
        .rounded(theme.radius.md)
        .bg(fill)
}

impl Component for UnreadDot {
    const NAME: &'static str = "Unread dot";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Something new, without a count (docs/04 §9.7): a small \
        round dot at a row's end or on a tile. Inside a row the row's name says unread; on its \
        own it is an image named so.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let c = &t.colors;
        let surfaces = [
            ("dot-sidebar", c.bg_sidebar),
            ("dot-rail", c.bg_rail),
            ("dot-selected", c.bg_selected),
        ]
        .map(|(id, fill)| strip(fill, t).child(unread_dot().label(id, "Unread")));
        row("On the sidebar, the rail and a selected row", surfaces, t).into_any_element()
    }
}

impl Component for CountBadge {
    const NAME: &'static str = "Count badge";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Mentions and anything waiting on you (docs/04 §9.7): \
        one badge tone everywhere, tabular figures, 99+ above 99 while screen readers hear the \
        exact count. It fades in when it appears and cross-fades its number.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let c = &t.colors;
        let badges = |surface: &str| -> Vec<AnyElement> {
            [1_u32, 9, 12, 99, 1_204]
                .into_iter()
                .map(|n| {
                    let name = if n == 1 {
                        SharedString::new_static("1 mention")
                    } else {
                        SharedString::from(format!("{n} mentions"))
                    };
                    count_badge(n)
                        .label(SharedString::from(format!("badge-{surface}-{n}")), name)
                        .into_any_element()
                })
                .collect()
        };
        let surfaces = [
            ("sidebar", c.bg_sidebar),
            ("rail", c.bg_rail),
            ("selected", c.bg_selected),
        ]
        .map(|(id, fill)| strip(fill, t).children(badges(id)));
        row("On the sidebar, the rail and a selected row", surfaces, t).into_any_element()
    }
}

impl Component for RailPill {
    const NAME: &'static str = "Rail pill";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The bar on the rail's left edge beside a workspace's \
        tile (docs/04 §9.5): tall and accent for the open workspace, short for one with \
        something unread.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let tile = |id: &'static str, kind: RailPillKind, name: &'static str| {
            div()
                .flex()
                .items_center()
                .h(t.size.rail_tile)
                .child(rail_pill(kind).label(id, name))
        };
        let rail = strip(t.colors.bg_rail, t)
            .flex_col()
            .items_start()
            .child(tile("pill-active", RailPillKind::Active, "Open workspace"))
            .child(tile("pill-unread", RailPillKind::Unread, "Unread"));
        row("Active and unread", [rail], t).into_any_element()
    }
}

/// Rows in the live jump pill preview.
const ROWS: usize = 200;

/// A plain made-up message for the live preview.
fn message(position: usize, cx: &App) -> Row {
    let theme = cx.theme();
    let text = SharedString::from(format!("Message {}", position + 1));
    let element = div()
        .px(theme.space.message_x)
        .py(theme.space.message_y)
        .type_style(&theme.text.body)
        .text_color(theme.colors.text_primary)
        .child(text.clone());
    Row::new(text, element)
}

/// The live preview's list and its pill.
struct Live {
    list: Entity<VirtualList>,
    pill: Entity<JumpPill>,
}

impl Component for JumpPill {
    const NAME: &'static str = "Jump pill";
    const SCOPE: Scope = Scope::Messages;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Over the message list (docs/04 §9.6): \"12 new \
        messages\" while you are scrolled up and messages arrive, \"Jump to present\" far up \
        with nothing new, \"Jump to first unread\" at the top. It fades in moving to its place \
        and counts in place.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let frame = || {
            div()
                .relative()
                .w(t.layout.sidebar)
                .h(t.size.control_sm + t.space.s4 * 2.0)
        };
        let still = [
            ("jump-pill-new", Offer::New(12)),
            ("jump-pill-present", Offer::Present),
            ("jump-pill-unread", Offer::FirstUnread),
        ]
        .map(|(key, offer)| {
            let pill = window.use_keyed_state(key, cx, move |_, cx| JumpPill::showing(offer, cx));
            frame().child(pill)
        });
        let live = window.use_keyed_state("jump-pill-live", cx, |_, cx| {
            let list = cx
                .new(|cx| VirtualList::new("Messages", ROWS, ROWS, |p, _, cx| message(p, cx), cx));
            let pill = cx.new(|cx| JumpPill::new(&list, cx));
            Live { list, pill }
        });
        let (list, pill) = {
            let live = live.read(cx);
            (live.list.clone(), live.pill.clone())
        };
        let focus = stops("jump-pill-preview-focus", 1, window, cx)
            .next()
            .unwrap_or_else(|| cx.focus_handle());
        let add = button("jump-pill-add", "Add a message")
            .variant(ButtonStyle::Secondary)
            .focusable(&focus)
            .on_click(move |_, _, cx| list.update(cx, |list, cx| list.push(1, cx)));
        let over = div()
            .relative()
            .w(t.layout.sidebar)
            .h(t.layout.panel)
            .rounded(t.radius.md)
            .border(t.line.edge)
            .border_color(t.colors.border_subtle)
            .overflow_hidden()
            .child(live.read(cx).list.clone())
            .child(pill);
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row(
                "New messages, far up, the first unread above",
                still,
                t,
            ))
            .child(row(
                "Live: scroll up, then add a message",
                [over.into_any_element(), add.into_any_element()],
                t,
            ))
            .into_any_element()
    }
}
