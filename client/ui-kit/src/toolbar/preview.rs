//! The Gallery pages of toolbars and the action bar: a floating toolbar (one Tab stop, arrows
//! inside, a disabled tool still reachable), a message's hover toolbar (no Tab stops), and an
//! action bar with a note and its buttons.

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use super::{ActionBar, Toolbar, action_bar, toolbar};
use crate::ActiveTheme as _;
use crate::button::preview::{row, stops};
use crate::button::{ButtonStyle, button, icon_button};
use crate::icon::Icon;
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable as _, Disableable as _};

impl Component for Toolbar {
    const NAME: &'static str = "Toolbar";
    const SCOPE: Scope = Scope::Actions;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A small raised strip of tools (docs/04 §9.1): the \
        floating toolbar is one Tab stop with the arrows moving between its tools; a \
        message's hover toolbar has no Tab stops, as the message's own shortcuts reach its \
        tools.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let floating = toolbar("toolbar-format", "Format")
            .tool(icon_button("tool-link", Icon::Link, "Add link").on_click(|_, _, _| {}))
            .tool(icon_button("tool-copy", Icon::Copy, "Copy").on_click(|_, _, _| {}))
            .tool(icon_button("tool-pin", Icon::Pin, "Pin").on_click(|_, _, _| {}))
            .tool(icon_button("tool-delete", Icon::Trash, "Delete").disabled(true));
        let hover = [
            (Icon::AddReaction, "Add reaction"),
            (Icon::Reply, "Reply"),
            (Icon::Threads, "Reply in thread"),
            (Icon::Pencil, "Edit"),
            (Icon::Dots, "More actions"),
        ]
        .into_iter()
        .fold(
            toolbar("toolbar-message", "Message actions").hover(true),
            |bar, (glyph, label)| {
                bar.tool(icon_button(format!("hover-{label}"), glyph, label).on_click(|_, _, _| {}))
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row("Floating: one Tab stop, ← → inside", [floating], t))
            .child(row("On a message: no Tab stops", [hover], t))
            .into_any_element()
    }
}

/// Live Tab stops in the action bar preview.
const STOPS: usize = 4;

impl Component for ActionBar {
    const NAME: &'static str = "Action bar";
    const SCOPE: Scope = Scope::Actions;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The foot of a pane, page or sheet (docs/04 §9.1): a \
        rule above, an optional note on the left and the buttons right-aligned, wrapping when \
        narrow.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let mut stops = stops("action-bar-preview-focus", STOPS, window, cx);
        let mut next = || stops.next().unwrap_or_else(|| cx.focus_handle());
        let t = &theme;
        let with_note = action_bar("action-bar-settings")
            .note("Changes apply to everyone in this workspace.")
            .child(button("action-cancel", "Cancel").focusable(&next()))
            .child(
                button("action-save", "Save changes")
                    .variant(ButtonStyle::Primary)
                    .focusable(&next()),
            );
        let plain = action_bar("action-bar-delete")
            .child(button("action-keep", "Keep channel").focusable(&next()))
            .child(
                button("action-delete", "Delete channel")
                    .variant(ButtonStyle::Danger)
                    .focusable(&next()),
            );
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .w(t.size.dialog_md)
            .child(row("With a note", [with_note], t))
            .child(row("Confirming what can't be undone", [plain], t))
            .into_any_element()
    }
}
