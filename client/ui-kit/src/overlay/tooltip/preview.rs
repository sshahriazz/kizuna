//! The Gallery page of tooltips: live controls with theirs (an icon button's name, a button's
//! keys, a disabled button's reason, a label cut short), and the tooltip held still.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::view::{Tooltip, panel};
use super::{Tip, tip, truncated};
use crate::ActiveTheme as _;
use crate::button::preview::{row, stops};
use crate::button::{ButtonStyle, button, icon_button};
use crate::icon::Icon;
use crate::registry::{Component, Scope, Status};
use crate::shortcuts::actions::SHOW_SHORTCUTS;
use crate::traits::Disableable as _;

const TOPIC: &str = "Design reviews every Thursday at three: bring the week's screens and one \
    question you couldn't settle alone";
const REASON: &str = "Only admins can invite people.";

/// `tip` held still, as a tooltip node named by its text.
fn still(id: &'static str, tip: &Tip, cx: &App) -> AnyElement {
    div()
        .id(id)
        .role(Role::Tooltip)
        .aria_label(tip.text().clone())
        .flex_none()
        .child(panel(tip, cx))
        .into_any_element()
}

impl Component for Tooltip {
    const NAME: &'static str = "Tooltip";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A control's name, its keys as key caps and, when it is \
        disabled, why. It shows after a moment under the pointer and at once with keyboard \
        focus, swaps at once to a neighbour, hides on Esc or a press, and never takes the \
        pointer or focus. A label cut short shows its full text.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let focus: Vec<_> = stops("tooltip-preview-stops", 3, window, cx).collect();
        let live: Vec<AnyElement> = vec![
            icon_button("tooltip-members", Icon::Users, "Members")
                .focusable(&focus[0])
                .into_any_element(),
            icon_button("tooltip-pin", Icon::Pin, "Pin message")
                .focusable(&focus[1])
                .into_any_element(),
            button("tooltip-shortcuts", "Keyboard shortcuts")
                .variant(ButtonStyle::Ghost)
                .icon(Icon::Keyboard)
                .shortcut(SHOW_SHORTCUTS)
                .focusable(&focus[2])
                .into_any_element(),
            icon_button("tooltip-invite", Icon::UserPlus, "Invite people")
                .reason(REASON)
                .disabled(true)
                .into_any_element(),
        ];
        let topic_id = ElementId::Name("tooltip-topic".into());
        let topic = div()
            .id(topic_id.clone())
            .role(Role::Label)
            .aria_label(TOPIC)
            .w(theme.layout.tooltip_max_width)
            .truncate()
            .text_color(theme.colors.text_secondary)
            .child(TOPIC);
        let topic = truncated(topic, &topic_id, SharedString::from(TOPIC), window, cx);
        let stills = [
            still("tooltip-still-name", &tip("Members"), cx),
            still(
                "tooltip-still-keys",
                &tip("Keyboard shortcuts").shortcut(SHOW_SHORTCUTS),
                cx,
            ),
            still(
                "tooltip-still-reason",
                &tip("Invite people").reason(REASON),
                cx,
            ),
            still("tooltip-still-long", &tip(TOPIC), cx),
        ];
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "Live: under the pointer after a moment, with keyboard focus at once; Esc hides it",
                live,
                &theme,
            ))
            .child(row(
                "A label cut short: its full text on hover",
                [topic],
                &theme,
            ))
            .child(row(
                "Held still: a name, keys, why it is disabled, a long text that wraps",
                stills,
                &theme,
            ))
            .into_any_element()
    }
}
