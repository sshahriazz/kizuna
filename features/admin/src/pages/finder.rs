//! Finding members by name, a page at a time (the member list's `MemberPages`): the members
//! page's list and the dialogs that pick someone (add a person to a channel, mute someone).
//!
//! Search as you type (docs/04 §7.2.1 `delay-search`): a change of the field waits for a pause
//! (the kit's [`Debounce`]) before it asks, and Enter asks at once. While a new search's first
//! page is on its way the members found before stay ([`Finder::shown`]), so the list never
//! turns into a skeleton between keystrokes; the field's icon sways once it has waited.

use gpui::{AppContext as _, Context, Entity, Subscription};
use kizuna_client_core::backend::{Member, WorkspaceId};
use kizuna_client_engine::DirectoryIntent;
use kizuna_client_view::people::MemberPages;
use kizuna_session::{Intent, Outcome, Session, SessionEvent};
use kizuna_ui_kit::form::{Debounce, TextField};
use kizuna_ui_kit::text_editor::TextEditorEvent;

use super::{ask, typed};

/// A filter field and the members it found.
pub(crate) struct Finder {
    pub(crate) field: Entity<TextField>,
    /// The pages for what is typed now (the first may still be on its way).
    pub(crate) pages: MemberPages,
    /// The pages shown before, kept while the new search's first page is on its way.
    kept: Option<MemberPages>,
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
            pages: MemberPages::new(workspace, ""),
            kept: None,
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
        match &self.kept {
            Some(kept) if !self.pages.loaded() && !self.pages.failed() => kept,
            _ => &self.pages,
        }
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
        if !again && words.trim() == self.pages.query && self.pages.loaded() {
            return false;
        }
        let new = MemberPages::new(self.pages.workspace, &words);
        let old = std::mem::replace(&mut self.pages, new);
        if old.loaded() {
            self.kept = Some(old);
        }
        self.more(session, cx);
        if self.pages.asking().is_some() {
            self.field
                .update(cx, |field, cx| field.search_sent(|_| {}, cx));
        }
        true
    }

    /// The next page, unless one is on its way or all came.
    pub(crate) fn more<V: 'static>(&mut self, session: &Entity<Session>, cx: &mut Context<V>) {
        let Some(query) = self.pages.next() else {
            return;
        };
        match ask(
            session,
            Intent::Directory(DirectoryIntent::FetchMembers { query }),
            cx,
        ) {
            Outcome::Sent(id) => self.pages.asked(id),
            _ => self.pages.refused(),
        }
    }

    /// Someone left (kicked, banned): off the list, wherever it shows them. True if they were
    /// on it.
    pub(crate) fn left(&mut self, person: kizuna_client_core::backend::PersonId) -> bool {
        let kept = self.kept.as_mut().is_some_and(|k| k.left(person));
        self.pages.left(person) || kept
    }

    /// `event`, if it answers our page: true if the members shown changed.
    pub(crate) fn heard<V: 'static>(&mut self, event: &SessionEvent, cx: &mut Context<V>) -> bool {
        let SessionEvent::Reply(id, result) = event else {
            return false;
        };
        if !self.pages.replied(*id, result) {
            return false;
        }
        if self.pages.loaded() || self.pages.failed() {
            self.kept = None;
        }
        self.field.update(cx, |field, cx| field.search_answered(cx));
        true
    }
}
