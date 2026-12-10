//! The Gallery pages of cards, and of panels and wells: every state a card takes, a choice of
//! two cards, a card with its own buttons' place (no action of its own), a panel and a well.

use std::sync::Arc;

use gpui::{
    AnyElement, App, FocusHandle, IntoElement as _, ParentElement as _, Styled as _, Window, div,
};

use super::{Card, Surface, card, panel, well};
use crate::ActiveTheme as _;
use crate::registry::{Component, Scope, Status};
use crate::text::{meta, mono, muted, secondary, strong};
use crate::traits::{Clickable as _, Disableable as _};

/// The cards that take focus in the preview.
const STOPS: usize = 4;

impl Component for Card {
    const NAME: &'static str = "Card";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "One thing you can open or act on (docs/04 §9.8): a \
        forum post, a pinned message, an integration. Hover lifts it, pressed drops it back, \
        and a choice card is a radio option drawn as a card. A card with no action is a plain \
        block with a header.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let focus = window.use_keyed_state("card-preview-focus", cx, |_, cx| {
            (0..STOPS)
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect::<Vec<FocusHandle>>()
        });
        let focus = focus.read(cx).clone();
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let width = theme.size.dialog_sm;
        let post = card("card-post", "Spacing audit for every identity")
            .focusable(&focus[0])
            .on_click(|_, _, _| {})
            .child(strong("Spacing audit for every identity"))
            .child(
                secondary(
                    "Every gap, inset and size checked on the 4-px grid in all three \
                     identities, with the half steps only inside controls and rows.",
                )
                .clamp(2),
            )
            .child(meta(["14 votes", "12 replies", "3 h ago"]));
        let disabled = card("card-disabled", "Voice calls")
            .focusable(&focus[1])
            .disabled(true)
            .header("Voice calls")
            .header_detail("Coming soon")
            .child("Talk with your team without leaving Kizuna.");
        let choices = div()
            .flex()
            .gap(s.s3)
            .child(
                card("card-create", "Create a workspace")
                    .focusable(&focus[2])
                    .choice(true)
                    .on_click(|_, _, _| {})
                    .child(strong("Create a workspace"))
                    .child(secondary("Start one for your team or community.")),
            )
            .child(
                card("card-join", "Join a workspace")
                    .focusable(&focus[3])
                    .choice(false)
                    .on_click(|_, _, _| {})
                    .child(strong("Join a workspace"))
                    .child(secondary("Use an invite someone sent you.")),
            );
        let plain = card("card-invite", "Invite to Kizuna Core")
            .header("Kizuna Core")
            .header_detail("128 members")
            .child(secondary("Aiko invited you to join."))
            .child(muted(
                "Its buttons sit here, so the card itself has no action.",
            ));
        div()
            .flex()
            .flex_col()
            .gap(s.s6)
            .w(width * 2.)
            .child(post)
            .child(disabled)
            .child(choices)
            .child(plain)
            .into_any_element()
    }
}

impl Component for Surface {
    const NAME: &'static str = "Panel and well";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Blocks that only hold others (docs/04 §9.8): a raised \
        panel of setting rows, a table or a profile section, and a recessed well for details, \
        logs and read-only text.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let row = |title: &'static str, detail: &'static str| {
            div()
                .flex()
                .flex_col()
                .py(s.s2)
                .child(strong(title))
                .child(secondary(detail))
        };
        let profile = panel()
            .named("panel-profile", "Profile")
            .child(row("Display name", "Aiko Tanaka"))
            .child(row("Username", "@aiko"));
        let logs = well()
            .named("well-logs", "Logs")
            .child(mono("12:04:31 connected to kizuna-dev"))
            .child(mono("12:04:32 synced 3 workspaces"));
        let plain = well().child(secondary(
            "A well with no name: its text stands on its own.",
        ));
        div()
            .flex()
            .flex_col()
            .gap(s.s6)
            .w(theme.size.dialog_md)
            .child(profile)
            .child(logs)
            .child(plain)
            .into_any_element()
    }
}
