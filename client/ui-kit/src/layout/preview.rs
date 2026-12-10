//! The Gallery pages of the page body (a settings page and an onboarding screen, each in a
//! framed pane) and of dividers (plain, down a row, labelled, strong).

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use super::{Divider, PageBody, PageKind, divider, page_body};
use crate::ActiveTheme as _;
use crate::heading::{headline, page_title, section};
use crate::registry::{Component, Scope, Status};
use crate::text::{caption, secondary};

impl Component for PageBody {
    const NAME: &'static str = "Page body";
    const SCOPE: Scope = Scope::Text;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A page's scrolling column (docs/04 §9.10): a settings \
        page, centred and at most the content width, its sections apart; or an onboarding \
        screen's narrow column under its headline.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let frame = || {
            div()
                .w(theme.size.dialog_lg)
                .h(theme.size.attachment_max)
                .border(theme.line.divider)
                .border_color(theme.colors.border_subtle)
                .overflow_hidden()
        };
        let settings = page_body("page-settings")
            .child(page_title("title", "Notifications").intro("Choose what reaches you."))
            .child(
                section("mentions", "Mentions and replies")
                    .about("When someone asks for you.")
                    .child(
                        secondary("Desktop alerts for mentions, replies and DMs.")
                            .readable("alerts"),
                    ),
            )
            .child(
                section("schedule", "Do not disturb").child(
                    secondary("Hold alerts on a schedule; urgent ones still reach you.")
                        .readable("hold"),
                ),
            );
        let onboarding = page_body("page-onboarding")
            .kind(PageKind::Onboarding)
            .child(
                headline("headline", "Choose your username")
                    .intro("It's how people find and mention you. You can't change it later."),
            )
            .child(caption("Letters, numbers, dots and dashes.").readable("rules"));
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(frame().child(settings))
            .child(frame().child(onboarding))
            .into_any_element()
    }
}

impl Component for Divider {
    const NAME: &'static str = "Divider";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A rule in border-subtle across or down its container \
        (docs/04 §9.8); a labelled one puts its label on a chip between two rules or at the \
        start, as the identity draws its day divider, and a strong one marks new messages.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let row = div()
            .flex()
            .items_center()
            .gap(theme.space.s3)
            .h(theme.size.control)
            .child(secondary("Before").readable("before"))
            .child(divider().vertical())
            .child(secondary("After").readable("after"));
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .w(theme.size.dialog_md)
            .child(divider())
            .child(row)
            .child(divider().label("today", "Today"))
            .child(divider().label("new", "New messages").strong())
            .into_any_element()
    }
}
