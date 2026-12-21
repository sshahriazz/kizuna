//! The Gallery pages of the screen-state frame and the connection banner (docs/04 §9.5,
//! §9.8): a small screen in each of its seven states, and the banner offline and reconnecting.

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement, ParentElement as _, Styled as _, Window, div};

use super::preview::{framed, next};
use super::{
    Connection, ConnectionBanner, Placement, ScreenFrame, ScreenState, SkeletonShape,
    connection_banner, empty_state, permission_denied, screen_error, screen_frame, skeleton,
};
use crate::ActiveTheme as _;
use crate::button::preview::{row, stops};
use crate::icon::Icon;
use crate::registry::{Component, Scope, Status};
use crate::text::{secondary, strong};

/// What each state is called on the page.
const fn caption(state: ScreenState) -> &'static str {
    match state {
        ScreenState::Loading => "Loading",
        ScreenState::Empty => "Empty",
        ScreenState::Populated => "Populated",
        ScreenState::Error => "Error",
        ScreenState::Offline => "Offline: the cache, under the banner",
        ScreenState::Reconnecting => "Reconnecting",
        ScreenState::PermissionDenied => "Permission denied",
    }
}

impl Component for ScreenFrame {
    const NAME: &'static str = "Screen-state frame";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The seven states every screen draws (docs/04 §9.8): \
        loading, empty, populated, error, offline, reconnecting and permission denied. The \
        screen gives the state as a value and what each one shows.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let screens = ScreenState::ALL.map(|state| {
            let id = format!("frame-{state:?}");
            let frame = screen_frame(id.clone(), state)
                .loading(
                    skeleton(
                        format!("{id}-skeleton"),
                        "Loading messages",
                        SkeletonShape::Messages(2),
                    )
                    .at_once(true),
                )
                .empty(
                    empty_state(format!("{id}-empty"), Icon::Threads, "No threads yet")
                        .sentence("Reply to a message to start one.")
                        .placement(Placement::Panel),
                )
                .error(
                    screen_error(
                        format!("{id}-error"),
                        "Couldn't load this channel",
                        "Check your connection and try again.",
                    )
                    .placement(Placement::Panel),
                )
                .denied(
                    permission_denied(
                        format!("{id}-denied"),
                        "You don't have access to #design",
                        "Ask a workspace admin to add you.",
                    )
                    .placement(Placement::Panel),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(t.space.s1)
                        .p(t.space.s3)
                        .child(strong("Aiko Tanaka"))
                        .child(secondary("The spacing audit is done for every identity."))
                        .child(strong("Ren Mori"))
                        .child(secondary("Lovely. I'll check the dark themes next.")),
                );
            let screen = framed(
                div()
                    .w(t.size.dialog_md)
                    .h(t.size.dialog_sm)
                    .overflow_hidden()
                    .child(frame),
                t,
            );
            row(caption(state), [screen], t)
        });
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .children(screens)
            .into_any_element()
    }
}

impl Component for ConnectionBanner {
    const NAME: &'static str = "Connection banner";
    const SCOPE: Scope = Scope::Shell;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The banner under the title bar while the connection is \
        lost (docs/04 §9.5): offline with \"Reconnect now\", then reconnecting; can't connect \
        with \"Retry\" once it stopped trying. It grows in and shrinks out, pushing the content \
        below it, and is read out politely.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut focus = stops("status-connection-preview", 2, window, cx);
        let reconnect = next(&mut focus, cx);
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let offline = connection_banner("connection-offline", Connection::Offline)
            .focusable(&reconnect)
            .on_reconnect(|_, _, _| {});
        let reconnecting = connection_banner("connection-reconnecting", Connection::Reconnecting);
        let retry = next(&mut focus, cx);
        let cant = connection_banner("connection-cant-connect", Connection::CantConnect)
            .focusable(&retry)
            .on_reconnect(|_, _, _| {});
        let pane = |banner: ConnectionBanner| {
            framed(
                div()
                    .w(t.size.dialog_lg)
                    .flex()
                    .flex_col()
                    .child(banner)
                    .child(div().p(t.space.s3).child(secondary(
                        "The channel's messages, from the cache, pushed down under it.",
                    ))),
                t,
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(t.space.s4)
            .child(row("Offline", [pane(offline)], t))
            .child(row("Reconnecting", [pane(reconnecting)], t))
            .child(row("Can't connect", [pane(cant)], t))
            .into_any_element()
    }
}
