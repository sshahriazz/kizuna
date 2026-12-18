//! Finding members by name, a page at a time (the member list's `MemberPages`): the members
//! page's list and the dialogs that pick someone (add a person to a channel, mute someone).

use gpui::{AppContext as _, Context, Entity, Subscription};
use kizuna_client_core::backend::{Member, WorkspaceId};
use kizuna_client_engine::DirectoryIntent;
use kizuna_client_view::people::MemberPages;
use kizuna_session::{Intent, Outcome, Session, SessionEvent};
use kizuna_ui_kit::form::TextField;
use kizuna_ui_kit::text_editor::TextEditorEvent;

use super::{ask, typed};

/// A filter field and the members it found.
pub(crate) struct Finder {
    pub(crate) field: Entity<TextField>,
    pub(crate) pages: MemberPages,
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
        }
    }

    /// Calls `typed` on the owner each time the field changes.
    pub(crate) fn watch<V: 'static>(
        &self,
        cx: &mut Context<V>,
        typed: fn(&mut V, &mut Context<V>),
    ) -> Subscription {
        let editor = self.field.read(cx).editor().clone();
        cx.subscribe(&editor, move |owner, _, event: &TextEditorEvent, cx| {
            if matches!(event, TextEditorEvent::Changed) {
                typed(owner, cx);
            }
        })
    }

    /// The members found so far.
    pub(crate) fn members(&self) -> &[Member] {
        &self.pages.page().members
    }

    /// Starts again for what is typed now (or for the same words, `again`).
    pub(crate) fn find<V: 'static>(
        &mut self,
        session: &Entity<Session>,
        again: bool,
        cx: &mut Context<V>,
    ) -> bool {
        let words = typed(&self.field, cx);
        if !again && words.trim() == self.pages.query && self.pages.loaded() {
            return false;
        }
        self.pages = MemberPages::new(self.pages.workspace, &words);
        self.more(session, cx);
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

    /// `event`, if it answers our page: true if the members changed.
    pub(crate) fn heard(&mut self, event: &SessionEvent) -> bool {
        match event {
            SessionEvent::Reply(id, result) => self.pages.replied(*id, result),
            _ => false,
        }
    }
}
