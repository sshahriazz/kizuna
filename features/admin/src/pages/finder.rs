//! Finding members by name, a page at a time (the member list's `MemberPages`): the members
//! page's list and the dialogs that pick someone (add a person to a channel, mute someone).
//!
//! Search as you type (docs/04 §7.2.1 `delay-search`): a change of the field waits for a pause
//! (the kit's [`Debounce`]) before it asks, and Enter asks at once. While a new search's first
//! page is on its way the members found before stay (the view's [`Kept`]), so the list never
//! turns into a skeleton between keystrokes; the field's icon sways once it has waited.

use gpui::{AppContext as _, Context, Entity, Subscription};
use kizuna_client_core::backend::{Member, WorkspaceId};
use kizuna_client_engine::DirectoryIntent;
use kizuna_client_view::kept::Kept;
use kizuna_client_view::people::MemberPages;
use kizuna_session::{Intent, Outcome, Session, SessionEvent};
use kizuna_ui_kit::form::{Debounce, TextField};
use kizuna_ui_kit::text_editor::TextEditorEvent;

use super::{ask, typed};

/// A filter field and the members it found.
pub(crate) struct Finder {
    pub(crate) field: Entity<TextField>,
    /// The pages for what is typed now, and those shown before while they are on their way.
    pages: Kept<MemberPages>,
    pause: Debounce,
}

impl Finder {
    /// A field labelled `label`, nothing asked yet.
    pub(crate) fn new<V: 'static>(
        workspace: WorkspaceId,
        label: &'static str,
        cx: &mut Context<V>,
    ) -> Self {
        Self {
            field: cx.new(|cx| TextField::filter(label, cx)),
            pages: Kept::new(MemberPages::new(workspace, "")),
            pause: Debounce::default(),
        }
    }

    /// Watches the field: a change calls `find` on the owner after the pause (`delay-search`),
    /// Enter at once. `finder` reaches this finder in the owner.
    pub(crate) fn watch<V: 'static>(
        &self,
        cx: &mut Context<V>,
        finder: fn(&mut V) -> Option<&mut Self>,
        find: fn(&mut V, &mut Context<V>),
    ) -> Subscription {
        let editor = self.field.read(cx).editor().clone();
        cx.subscribe(&editor, move |owner, _, event: &TextEditorEvent, cx| {
            let Some(me) = finder(owner) else {
                return;
            };
            match event {
                TextEditorEvent::Changed => me.pause.restart(cx, find),
                TextEditorEvent::Submit => {
                    me.pause.cancel();
                    find(owner, cx);
                }
            }
        })
    }

    /// The pages to show: the new search's once its first page came (or failed), until then
    /// the ones shown before.
    pub(crate) fn shown(&self) -> &MemberPages {
        self.pages.shown()
    }

    /// The members shown.
    pub(crate) fn members(&self) -> &[Member] {
        &self.shown().page().members
    }

    /// Starts again for what is typed now (or for the same words, `again`). The pages shown
    /// stay until the new ones come.
    pub(crate) fn find<V: 'static>(
        &mut self,
        session: &Entity<Session>,
        again: bool,
        cx: &mut Context<V>,
    ) -> bool {
        self.pause.cancel();
        let words = typed(&self.field, cx);
        let now = &self.pages.now;
        if !again && words.trim() == now.query && now.loaded() {
            return false;
        }
        let new = MemberPages::new(now.workspace, &words);
        self.pages.start(new);
        self.more(session, cx);
        if self.pages.now.asking().is_some() {
            self.field
                .update(cx, |field, cx| field.search_sent(|_| {}, cx));
        }
        true
    }

    /// The next page, unless one is on its way or all came.
    pub(crate) fn more<V: 'static>(&mut self, session: &Entity<Session>, cx: &mut Context<V>) {
        let Some(query) = self.pages.now.next() else {
            return;
        };
        match ask(
            session,
            Intent::Directory(DirectoryIntent::FetchMembers { query }),
            cx,
        ) {
            Outcome::Sent(id) => self.pages.now.asked(id),
            _ => self.pages.now.refused(),
        }
    }

    /// Someone left (kicked, banned): off the list, wherever it shows them. True if they were
    /// on it.
    pub(crate) fn left(&mut self, person: kizuna_client_core::backend::PersonId) -> bool {
        let kept = self.pages.before_mut().is_some_and(|k| k.left(person));
        self.pages.now.left(person) || kept
    }

    /// `event`, if it answers our page: true if the members shown changed.
    pub(crate) fn heard<V: 'static>(&mut self, event: &SessionEvent, cx: &mut Context<V>) -> bool {
        let SessionEvent::Reply(id, result) = event else {
            return false;
        };
        if !self.pages.now.replied(*id, result) {
            return false;
        }
        self.pages.answered();
        self.field.update(cx, |field, cx| field.search_answered(cx));
        true
    }
}
