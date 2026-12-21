//! The Gallery pages of skeletons, spinners, empty states and errors (docs/04 §9.8). The
//! skeletons and spinners show at once here: the Gallery's tests don't wait for
//! `delay-pending`.

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement, ParentElement as _, Styled as _, Window, div};

use super::preview::{framed, next};
use super::{
    EmptyState, InlineError, Placement, ScreenError, Skeleton, SkeletonShape, Spinner, empty_state,
    inline_empty, inline_error, permission_denied, screen_error, skeleton, spinner,
};
use crate::ActiveTheme as _;
use crate::button::button;
use crate::button::preview::{row, stops};
use crate::icon::{Icon, IconColor};
use crate::registry::{Component, Scope, Status};
use crate::traits::Clickable as _;

impl Component for Skeleton {
    const NAME: &'static str = "Skeleton";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Blocks shaped like the content that is loading (docs/04 \
        §9.8): messages, rows, lines or a chart's bars, pulsing together, shown only after delay-pending. One \
        group named for what is loading, marked busy.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let messages = skeleton(
            "skeleton-messages",
            "Loading messages",
            SkeletonShape::Messages(2),
        )
        .at_once(true);
        let rows =
            skeleton("skeleton-rows", "Loading channels", SkeletonShape::Rows(3)).at_once(true);
        let lines = skeleton(
            "skeleton-lines",
            "Loading the topic",
            SkeletonShape::Lines(3),
        )
        .at_once(true);
        let chart = skeleton(
            "skeleton-chart",
            "Loading members by role",
            SkeletonShape::Chart(3),
        )
        .at_once(true);
        div()
            .flex()
            .flex_col()
            .gap(t.space.s4)
            .w(t.size.dialog_md)
            .child(row("Messages", [framed(messages, t).w_full()], t))
            .child(row("A chart's bars", [framed(chart, t).w_full()], t))
            .child(row("Rows", [framed(rows, t).w_full()], t))
            .child(row("Lines of text", [framed(lines, t).w_full()], t))
            .into_any_element()
    }
}

impl Component for Spinner {
    const NAME: &'static str = "Spinner";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A wait of unknown length (docs/04 §9.8): the turning \
        loader with its label, beside it in a row or under it alone, shown only after \
        delay-pending and read out politely. Never full-screen.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let inline = spinner("spinner-row", "Searching…").at_once(true);
        let secondary = spinner("spinner-secondary", "Loading members…")
            .color(IconColor::Secondary)
            .at_once(true);
        let alone = spinner("spinner-alone", "Loading files…")
            .alone(true)
            .at_once(true);
        let narrow = spinner("spinner-narrow", "Loading workspaces…")
            .narrow(true)
            .at_once(true);
        div()
            .flex()
            .flex_col()
            .gap(t.space.s4)
            .child(row(
                "In a row, field or the status bar",
                [framed(inline, t), framed(secondary, t)],
                t,
            ))
            .child(row("Alone, its label under it", [framed(alone, t)], t))
            .child(row(
                "Narrow, as in the rail: the glyph alone, its words its name",
                [framed(narrow, t)],
                t,
            ))
            .into_any_element()
    }
}

impl Component for EmptyState {
    const NAME: &'static str = "Empty state";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "What a pane, panel or window shows when there is \
        nothing in it (docs/04 §9.8): an icon, a headline, one sentence and one primary \
        action, centred. Inside a list or card, one muted line is enough.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut focus = stops("status-empty-preview", 3, window, cx);
        let (invite, browse, start) = (
            next(&mut focus, cx),
            next(&mut focus, cx),
            next(&mut focus, cx),
        );
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let pane = empty_state("empty-pane", Icon::Users, "Bring your team in")
            .sentence("Invite people by email or share a link to this workspace.")
            .action(
                button("empty-invite", "Invite people")
                    .focusable(&invite)
                    .on_click(|_, _, _| {}),
            )
            .secondary(
                button("empty-browse", "Browse channels")
                    .focusable(&browse)
                    .on_click(|_, _, _| {}),
            );
        let panel = empty_state("empty-panel", Icon::Bookmark, "Nothing saved yet")
            .sentence("Save a message to find it here later.")
            .placement(Placement::Panel)
            .action(
                button("empty-start", "Find messages")
                    .focusable(&start)
                    .on_click(|_, _, _| {}),
            );
        let inline = inline_empty("empty-inline", "No pinned messages yet.", t);
        div()
            .flex()
            .flex_col()
            .gap(t.space.s4)
            .w(t.size.dialog_lg)
            .child(row("Filling a pane", [framed(pane, t).w_full()], t))
            .child(row("In a panel", [framed(panel, t).w_full()], t))
            .child(row("Inline, in a list", [framed(inline, t).w_full()], t))
            .into_any_element()
    }
}

impl Component for InlineError {
    const NAME: &'static str = "Inline error";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "An error next to what failed (docs/04 §9.8): what \
        happened and what to do in danger text, then \"Try again\" when a retry can work. \
        Read out at once.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut focus = stops("status-inline-error-preview", 1, window, cx);
        let retry = next(&mut focus, cx);
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let with_retry = inline_error(
            "error-load",
            "Couldn't load messages. Check your connection and try again.",
        )
        .focusable(&retry)
        .on_retry(|_, _, _| {});
        let alone = inline_error(
            "error-size",
            "This file is over 100 MB. Choose a smaller one.",
        );
        div()
            .flex()
            .flex_col()
            .gap(t.space.s4)
            .w(t.size.dialog_md)
            .child(row("With a retry", [with_retry], t))
            .child(row("When a retry can't work", [alone], t))
            .into_any_element()
    }
}

impl Component for ScreenError {
    const NAME: &'static str = "Screen error";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A pane that couldn't load, or that you may not see \
        (docs/04 §9.8): the empty state's frame saying what happened and what to do, \"Try \
        again\" and an expandable row with the error's ID.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut focus = stops("status-screen-error-preview", 1, window, cx);
        let retry = next(&mut focus, cx);
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let failed = screen_error(
            "screen-failed",
            "Couldn't load this channel",
            "Check your connection and try again.",
        )
        .error_id("ERR-7F3A-2291")
        .focusable(&retry)
        .on_retry(|_, _, _| {});
        let denied = permission_denied(
            "screen-denied",
            "You don't have access to #design",
            "Ask a workspace admin, or the person who shared the link, to add you.",
        );
        div()
            .flex()
            .flex_col()
            .gap(t.space.s4)
            .w(t.size.dialog_lg)
            .child(row("Couldn't load", [framed(failed, t).w_full()], t))
            .child(row("Permission denied", [framed(denied, t).w_full()], t))
            .into_any_element()
    }
}
