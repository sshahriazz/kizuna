//! The Gallery page of links: in running text and standing alone, accent and plain, opening
//! the browser, and every state (hover, pressed and focus held still beside the live ones).

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use super::{Link, link};
use crate::button::preview::{row, stops};
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable as _, Disableable as _};
use crate::{ActiveTheme as _, TypographyExt as _};

/// Live Tab stops in the preview.
const STOPS: usize = 5;

impl Component for Link {
    const NAME: &'static str = "Link";
    const SCOPE: Scope = Scope::Actions;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Text you press to go somewhere (docs/04 §9.1), in the \
        type of the text around it: accent or plain, always underlined in running text and \
        under the pointer when it stands alone, with the external mark when it opens the \
        browser.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let mut stops = stops("link-preview-focus", STOPS, window, cx);
        let mut next = || stops.next().unwrap_or_else(|| cx.focus_handle());
        let t = &theme;
        let make = |state: &str| link(format!("link-{state}"), "Read the guide");
        let mut states: Vec<Link> = vec![make("rest").focusable(&next())];
        states.extend(Held::ALL.map(|held| make(held.name()).held(held)));
        states.push(make("disabled").disabled(true));
        let in_text = div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap(t.space.s1)
            .type_style(&t.text.body)
            .text_color(t.colors.text_primary)
            .child("New here? Start with")
            .child(
                link("link-in-text", "the welcome guide")
                    .focusable(&next())
                    .on_click(|_, _, _| {}),
            )
            .child("or ask in #help.");
        let alone = [
            link("link-profile", "View full profile")
                .standalone(true)
                .focusable(&next())
                .on_click(|_, _, _| {}),
            link("link-docs", "Open-source licences")
                .standalone(true)
                .external(true)
                .focusable(&next())
                .on_click(|_, _, _| {}),
        ];
        let plain = div()
            .type_style(&t.text.small)
            .text_color(t.colors.text_secondary)
            .child(
                link("link-plain", "Aiko Tanaka")
                    .plain(true)
                    .standalone(true)
                    .focusable(&next())
                    .on_click(|_, _, _| {}),
            );
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row("In running text: always underlined", [in_text], t))
            .child(row("Standing alone, and opening the browser", alone, t))
            .child(row("Plain: the colour of the text around it", [plain], t))
            .child(row("Rest, hover, pressed, focus, disabled", states, t))
            .into_any_element()
    }
}
