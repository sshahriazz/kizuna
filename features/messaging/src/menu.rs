//! A message's menus (docs/04 §9.6 "Hover toolbar", §9.9): its actions (the toolbar's `dots`,
//! right-click, Enter, Shift+F10 or the Menu key on the keyboard's message) and its quick
//! reactions (the toolbar's `add-reaction`, +). The sample's order: Add a reaction (the quick
//! row), Reply, Reply in thread, Edit; Pin or Unpin, Save or Remove from saved, Copy text; Copy
//! link, Mark unread and Forward, disabled until the server has them (owner decision D5); View
//! profile; Delete message. As in v1, what you can't do shows disabled saying why (Edit and
//! Delete on someone else's message, Reply where you can't post). Yours that failed to send has
//! Retry sending and Delete under "Couldn't send": it has no id on the server yet, so nothing
//! else can act on it. A choice acts once the menu has closed, focus back where it was; while
//! a message's menu is open its row keeps its toolbar.

use std::rc::Rc;

use gpui::{App, Bounds, Context, Pixels, Point, SharedString, Window, size};
use kizuna_client_view::channel::actions::{
    ADD_REACTION, CANT_DELETE, CANT_PIN, CANT_POST, COPY_LINK, COPY_TEXT, DELETE, EDIT, FORWARD,
    MARK_UNREAD, MESSAGE_ACTIONS, MORE_EMOJI, MessageActions, NOT_SENT, PIN, REPLY,
    REPLY_IN_THREAD, RETRY, SAVE, SOON, ThreadOffer, UNPIN, UNSAVE, VIEW_PROFILE,
};
use kizuna_client_view::channel::{AddReaction, RowKey};
use kizuna_session::{Intent, LocalId, MessageId};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{self, Menu, MenuEntry, heading, item, separator};
use kizuna_ui_kit::overlay::Kind;
use kizuna_ui_kit::traits::Disableable as _;

use crate::keys;
use crate::screen::ChannelScreen;

/// The quick reactions (the sample's eight), each with its name.
pub const QUICK: [(&str, &str); 8] = [
    ("👍", "Thumbs up"),
    ("❤️", "Heart"),
    ("😂", "Laughing"),
    ("🎉", "Party"),
    ("👀", "Eyes"),
    ("✅", "Done"),
    ("🙏", "Thanks"),
    ("🔥", "Fire"),
];

/// What a choice does to the screen, once the menu has closed (focus back where it was).
type Later = Rc<dyn Fn(&mut ChannelScreen, &mut Window, &mut Context<ChannelScreen>)>;

/// A menu item's handler doing `act` on `screen` after the menu closes.
fn later(
    screen: &gpui::WeakEntity<ChannelScreen>,
    act: impl Fn(&mut ChannelScreen, &mut Window, &mut Context<ChannelScreen>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let screen = screen.clone();
    let act: Later = Rc::new(act);
    move |window, cx| {
        let (screen, act) = (screen.clone(), Rc::clone(&act));
        window.defer(cx, move |window, cx| {
            let _ = screen.update(cx, |s, cx| act(s, window, cx));
        });
    }
}

/// A disabled item saying why.
fn disabled(entry: kizuna_ui_kit::menu::MenuItem, why: &'static str) -> MenuEntry {
    entry.disabled(true).reason(why).entry()
}

impl ChannelScreen {
    /// The quick reactions for `message` as menu entries, then More emoji… (the picker, by
    /// `at`).
    fn quick_entries(
        &self,
        message: MessageId,
        at: Point<Pixels>,
        cx: &Context<Self>,
    ) -> Vec<MenuEntry> {
        let me = cx.weak_entity();
        let mut entries: Vec<MenuEntry> = QUICK
            .iter()
            .enumerate()
            .map(|(i, (emoji, name))| {
                let emoji = *emoji;
                item(format!("quick-{i}"), *name)
                    .emoji(emoji)
                    .on_choose(later(&me, move |s, _, cx| {
                        s.quick_react(message, emoji, cx)
                    }))
                    .entry()
            })
            .collect();
        entries.push(separator());
        entries.push(
            item("quick-more", MORE_EMOJI)
                .icon(Icon::Smile)
                .on_choose(later(&me, move |s, window, cx| {
                    s.pick(
                        message,
                        Bounds::new(at, size(Pixels::ZERO, Pixels::ZERO)),
                        window,
                        cx,
                    );
                }))
                .entry(),
        );
        entries
    }

    /// Opens the quick reactions for `message` at `at` (the toolbar's tool, +).
    pub(crate) fn open_quick(
        &mut self,
        message: MessageId,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = self.quick_entries(message, at, cx);
        self.menu_on(Some(self.key_of(message)), cx);
        let place = menu::at_pointer(at);
        self.menu.open(
            Kind::Menu,
            |s: &mut Self| &mut s.menu,
            move |window, cx| Menu::new(ADD_REACTION, entries, place, window, cx),
            window,
            cx,
        );
        cx.notify();
    }

    /// Opens `actions`' menu at `at`.
    pub(crate) fn open_actions(
        &mut self,
        actions: &MessageActions,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = self.action_entries(actions, at, cx);
        self.menu_on(Some(self.key_of(actions.message)), cx);
        let place = menu::at_pointer(at);
        self.menu.open(
            Kind::Menu,
            |s: &mut Self| &mut s.menu,
            move |window, cx| Menu::new(MESSAGE_ACTIONS, entries, place, window, cx),
            window,
            cx,
        );
        cx.notify();
    }

    /// The menu of yours that failed to send (`local`): Retry sending (unless the server
    /// turned it down) and Delete.
    pub(crate) fn open_failed(
        &mut self,
        local: LocalId,
        retry: bool,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu_on(None, cx);
        let me = cx.weak_entity();
        let mut entries = vec![heading(NOT_SENT)];
        if retry {
            entries.push(
                item("message-retry", RETRY)
                    .icon(Icon::Refresh)
                    .on_choose(later(&me, move |s, _, cx| {
                        s.intent(Intent::RetryMessage { local }, cx);
                    }))
                    .entry(),
            );
        }
        entries.push(
            item("message-discard", DELETE)
                .icon(Icon::Trash)
                .destructive()
                .on_choose(later(&me, move |s, _, cx| {
                    s.intent(Intent::DiscardMessage { local }, cx);
                }))
                .entry(),
        );
        let place = menu::at_pointer(at);
        self.menu.open(
            Kind::Menu,
            |s: &mut Self| &mut s.menu,
            move |window, cx| Menu::new(MESSAGE_ACTIONS, entries, place, window, cx),
            window,
            cx,
        );
        cx.notify();
    }

    /// The row whose menu is open now (`None`: no message's), keeping its toolbar; the rows
    /// that change are drawn again.
    pub(crate) fn menu_on(&mut self, key: Option<RowKey>, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.tips.borrow_mut().menu, key);
        if was != key {
            let views = self.views.borrow();
            for key in [was, key].into_iter().flatten() {
                views.refresh(key, cx);
            }
            // The thread's root draws with the screen.
            cx.notify();
        }
    }

    /// After a draw: the message menu closed (chosen, Esc, a click away), so its row lets go of
    /// its toolbar.
    pub(crate) fn menu_closed(&self, cx: &mut Context<Self>) {
        if self.tips.borrow().menu.is_none() || self.menu.view().is_some() {
            return;
        }
        let me = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = me.update(cx, |s, cx| s.menu_on(None, cx));
        });
    }

    /// The entries of `a`'s menu.
    fn action_entries(
        &self,
        a: &MessageActions,
        at: Point<Pixels>,
        cx: &Context<Self>,
    ) -> Vec<MenuEntry> {
        let me = cx.weak_entity();
        let message = a.message;
        let mut entries = Vec::new();
        let react = item("message-react", ADD_REACTION).icon(Icon::AddReaction);
        match &a.react {
            AddReaction::Offered => {
                entries.push(react.submenu(self.quick_entries(message, at, cx)).entry());
            }
            AddReaction::Full { why } => {
                entries.push(
                    react
                        .disabled(true)
                        .reason(SharedString::from(why.clone()))
                        .entry(),
                );
            }
            AddReaction::NotAllowed => {}
        }
        let reply = item("message-reply", REPLY)
            .icon(Icon::Reply)
            .shortcut(keys::REPLY)
            .on_choose(later(&me, move |s, _, cx| s.reply(message, cx)));
        entries.push(if a.reply {
            reply.entry()
        } else {
            disabled(reply, CANT_POST)
        });
        if a.thread != ThreadOffer::None {
            let thread = item("message-thread", REPLY_IN_THREAD)
                .icon(Icon::Threads)
                .shortcut(keys::THREAD)
                .on_choose(later(&me, move |s, _, cx| s.reply_in_thread(message, cx)));
            entries.push(if a.reply || matches!(a.thread, ThreadOffer::Open(_)) {
                thread.entry()
            } else {
                disabled(thread, CANT_POST)
            });
        }
        let edit = item("message-edit", EDIT)
            .icon(Icon::Pencil)
            .shortcut(keys::EDIT)
            .on_choose(later(&me, move |s, _, cx| s.edit(message, cx)));
        entries.push(match a.edit_refusal() {
            None => edit.entry(),
            Some(why) => disabled(edit, why),
        });
        entries.push(separator());
        let pin = item("message-pin", if a.pinned { UNPIN } else { PIN })
            .icon(Icon::Pin)
            .shortcut(keys::PIN)
            .on_choose(later(&me, move |s, _, cx| s.pin(message, cx)));
        entries.push(if a.pin {
            pin.entry()
        } else {
            disabled(pin, CANT_PIN)
        });
        entries.push(
            item("message-save", if a.saved { UNSAVE } else { SAVE })
                .icon(Icon::Bookmark)
                .on_choose(later(&me, move |s, _, cx| s.save(message, cx)))
                .entry(),
        );
        entries.push(
            item("message-copy", COPY_TEXT)
                .icon(Icon::Copy)
                .on_choose(later(&me, move |s, _, cx| s.copy(message, cx)))
                .entry(),
        );
        // Owner decision D5: built once the server has them.
        entries.push(disabled(
            item("message-copy-link", COPY_LINK).icon(Icon::Link),
            SOON,
        ));
        entries.push(disabled(
            item("message-mark-unread", MARK_UNREAD).icon(Icon::Mail),
            SOON,
        ));
        entries.push(disabled(
            item("message-forward", FORWARD).icon(Icon::Send),
            SOON,
        ));
        entries.push(separator());
        entries.push(
            item("message-profile", VIEW_PROFILE)
                .icon(Icon::User)
                .detail(a.author_name.clone())
                .on_choose(later(&me, move |s, window, cx| {
                    s.profile_of(message, window, cx)
                }))
                .entry(),
        );
        entries.push(separator());
        let delete = item("message-delete", DELETE)
            .icon(Icon::Trash)
            .shortcut(keys::DELETE)
            .destructive()
            .on_choose(later(&me, move |s, window, cx| {
                s.ask_delete(message, window, cx)
            }));
        entries.push(if a.delete {
            delete.entry()
        } else {
            disabled(delete, CANT_DELETE)
        });
        entries
    }
}
