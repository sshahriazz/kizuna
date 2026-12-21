//! A message's hover toolbar (docs/04 §9.1 "Hover toolbar (on a message)", §9.6 "Row variants
//! and states"): `add-reaction`, `reply`, `threads` (not in a thread), `pencil` (yours) and
//! `dots`, drawn at once while the row is hovered, is the keyboard's place in the focused list
//! (§7.3 row 39), or has its menu open; placed by the kit over the plate's top edge
//! ([`over_row`]), blocking the pointer from the row above (the wheel still scrolls). Where you
//! can't post, Reply, Reply in thread (unless it opens one already there) and Edit show disabled
//! saying why, as the menu does. Its tools aren't Tab stops: each names the message's shortcut
//! that does the same (+, R, T, E, Enter), and the keyboard uses those (`keys`).
//!
//! Not on a tombstone, a message that can't be read, or yours on its way.

use gpui::{AnyElement, App, ClickEvent, InteractiveElement as _, IntoElement as _};
use kizuna_client_view::channel::AddReaction;
use kizuna_client_view::channel::actions::{
    ADD_REACTION, CANT_POST, EDIT, MESSAGE_ACTIONS, MORE, REPLY, REPLY_IN_THREAD,
};
use kizuna_session::MessageId;
use kizuna_ui_kit::button::{IconButton, Popup, icon_button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::toolbar::{over_row, toolbar};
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
    let menu_open = acts.tips.borrow().menu == Some(row.key);
    if !menu_open && !drawing().is_some_and(|shown| shown.acting()) {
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
    // Where you can't post: shown disabled, saying why.
    let posting = |button: IconButton, may: bool| {
        if may {
            button
        } else {
            button.disabled(true).reason(CANT_POST)
        }
    };
    // The pointer on it keeps this row hovered (and the row above, under it, isn't).
    let (hold, key) = (acts.clone(), row.key);
    let mut bar = toolbar("toolbar", MESSAGE_ACTIONS)
        .hover(true)
        .on_hover(move |over, window, cx| hold.run(Act::Hold(key, *over), window, cx));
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
    bar = bar.tool(posting(
        tool("tool-reply", Icon::Reply, REPLY, |m, _| Act::Reply(m)).shortcut(keys::REPLY),
        row.post,
    ));
    if !acts.in_thread {
        let opens = row.thread.is_some();
        bar = bar.tool(posting(
            tool("tool-thread", Icon::Threads, REPLY_IN_THREAD, |m, _| {
                Act::Thread(m)
            })
            .shortcut(keys::THREAD),
            row.post || opens,
        ));
    }
    if row.author.you {
        bar = bar.tool(posting(
            tool("tool-edit", Icon::Pencil, EDIT, |m, _| Act::Edit(m)).shortcut(keys::EDIT),
            row.post,
        ));
    }
    bar = bar.tool(
        tool("tool-more", Icon::Dots, MORE, |m, e| {
            Act::More(m, e.position())
        })
        .popup(Popup::Menu)
        .shortcut(keys::ACTIONS),
    );
    Some(
        over_row("toolbar-place", bar, cx)
            .debug_selector(|| TOOLBAR.into())
            .into_any_element(),
    )
}
