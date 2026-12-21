//! A message's hover toolbar (docs/04 §9.1 "Hover toolbar (on a message)", §9.6 "Row variants
//! and states"): `add-reaction`, `reply`, `threads` (not in a thread), `pencil` (yours) and
//! `dots`, drawn at once while the row is hovered or is the keyboard's place in the focused
//! list (§7.3 row 39), over the plate's top edge, centred on it, its right edge `space-4` in
//! from the plate's. Its tools aren't Tab stops: each names the message's shortcut that does
//! the same (+, R, T, E, Enter), and the keyboard uses those (`keys`).
//!
//! Not on a tombstone, a message that can't be read, or yours on its way.

use gpui::{
    AnyElement, App, ClickEvent, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div,
};
use kizuna_client_view::channel::AddReaction;
use kizuna_client_view::channel::actions::{
    ADD_REACTION, EDIT, MESSAGE_ACTIONS, MORE, REPLY, REPLY_IN_THREAD,
};
use kizuna_session::MessageId;
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::button::{IconButton, Popup, icon_button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::toolbar::toolbar;
use kizuna_ui_kit::traits::{Clickable as _, Disableable as _};
use kizuna_ui_kit::virtual_list::drawing;

use super::cache::PreparedMessage;
use super::{Act, Acts};
use crate::keys;

/// The selector tests find the toolbar by.
pub const TOOLBAR: &str = "message-toolbar";

/// The toolbar over message `m`, if it shows now.
pub fn toolbar_for(m: &PreparedMessage, acts: &Acts, cx: &App) -> Option<AnyElement> {
    let row = &m.row;
    let message = row.id.filter(|_| row.actions)?;
    if !drawing().is_some_and(|shown| shown.acting()) {
        return None;
    }
    let tool = |name: &'static str,
                glyph: Icon,
                label: &'static str,
                act: fn(MessageId, ClickEvent) -> Act|
     -> IconButton {
        let acts = acts.clone();
        icon_button(name, glyph, label).on_click(move |event, window, cx| {
            acts.run(act(message, event.clone()), window, cx);
        })
    };
    let mut bar = toolbar("toolbar", MESSAGE_ACTIONS).hover(true);
    match &row.react {
        AddReaction::NotAllowed => {}
        AddReaction::Offered => {
            bar = bar.tool(
                tool("tool-react", Icon::AddReaction, ADD_REACTION, |m, e| {
                    Act::Quick(m, e.position())
                })
                .popup(Popup::Menu)
                .shortcut(keys::REACT),
            );
        }
        AddReaction::Full { why } => {
            bar = bar.tool(
                icon_button("tool-react", Icon::AddReaction, ADD_REACTION)
                    .shortcut(keys::REACT)
                    .disabled(true)
                    .reason(why.clone()),
            );
        }
    }
    bar = bar
        .tool(tool("tool-reply", Icon::Reply, REPLY, |m, _| Act::Reply(m)).shortcut(keys::REPLY));
    if !acts.in_thread {
        bar = bar.tool(
            tool("tool-thread", Icon::Threads, REPLY_IN_THREAD, |m, _| {
                Act::Thread(m)
            })
            .shortcut(keys::THREAD),
        );
    }
    if row.author.you {
        bar = bar
            .tool(tool("tool-edit", Icon::Pencil, EDIT, |m, _| Act::Edit(m)).shortcut(keys::EDIT));
    }
    bar = bar.tool(
        tool("tool-more", Icon::Dots, MORE, |m, e| {
            Act::More(m, e.position())
        })
        .popup(Popup::Menu)
        .shortcut(keys::ACTIONS),
    );
    let theme = cx.theme();
    // Centred on the plate's top edge: half the bar's height above it, over the row above, so
    // the pointer on it keeps this row hovered (and the row above, under it, isn't).
    let height = theme.size.tool + theme.space.s0_5 * 2.0 + theme.line.strong * 2.0;
    let (hold, key) = (acts.clone(), row.key);
    Some(
        div()
            .id("toolbar-place")
            .debug_selector(|| TOOLBAR.into())
            .occlude()
            .on_hover(move |over, window, cx| hold.run(Act::Hold(key, *over), window, cx))
            .absolute()
            .top(-(height / 2.0))
            .right(theme.space.s4)
            .child(bar)
            .into_any_element(),
    )
}
