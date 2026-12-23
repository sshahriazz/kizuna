//! The `@` picker's people: where they come from ([`MentionSource`]) and how each is an
//! option of the list ([`super::popup`] opens and drives it).

use std::rc::Rc;

use gpui::{App, Context, SharedString};
use kizuna_rich_text::{Mention, TriggerKind};

use super::popup::Popup;
use super::suggest::Choice;
use crate::text_editor::TextEditor;

/// Who can be mentioned: the app answers a query with people (or channels).
pub trait MentionSource {
    fn search(&self, query: &str, cx: &App) -> Vec<MentionOption>;

    /// What the list says when nothing matches `query` (default: "No one matches"): that the
    /// rest is still being asked for, or can't be.
    fn nothing(&self, query: &str, cx: &App) -> Option<SharedString> {
        let _ = (query, cx);
        None
    }

    /// Whether who matches `query` is still being asked for (default: no). While it is and the
    /// list has no one to pick yet, Enter and Tab wait: a name half found is never sent as
    /// plain words. Answer no once the asking failed or takes too long, so a key never stays
    /// dead.
    fn searching(&self, query: &str, cx: &App) -> bool {
        let _ = (query, cx);
        false
    }
}

/// One answer: the chip it inserts and the line under the name (a username, a title).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionOption {
    pub mention: Mention,
    pub detail: Option<SharedString>,
}

impl TextEditor {
    /// People (and channels) for the `@` picker. Without a source `@` is just a character.
    #[must_use]
    pub fn mentions(mut self, source: impl MentionSource + 'static) -> Self {
        self.menus.people = Some(Rc::new(source));
        self
    }

    /// The `@` list's source has more to say (an answer came): asks it again, keeping the
    /// highlight on the same person. Nothing when no `@` list is open.
    pub fn refresh_mentions(&mut self, cx: &mut Context<Self>) {
        let open = |p: &Popup| p.trigger.kind == TriggerKind::Mention;
        if self.menus.popup.as_ref().is_some_and(open) {
            self.sync_popup(cx);
        }
    }

    /// What is typed after `@` now, while a mention is being typed (its list may be closed).
    #[must_use]
    pub fn mention_query(&self) -> Option<String> {
        let trigger = self.editor.trigger()?;
        (trigger.kind == TriggerKind::Mention).then_some(trigger.query)
    }
}

/// An `@` option: its id names the person (or role, or channel), so the highlight follows it.
pub(super) fn mention_choice(o: &MentionOption) -> Choice {
    Choice {
        detail: o.detail.clone(),
        ..Choice::new(mention_key(&o.mention), label_of(&o.mention))
    }
}

/// What an `@` option is called: the name; "@here" and "@channel" with their `@`, as they are
/// written.
fn label_of(m: &Mention) -> String {
    if m.kind.has_id() {
        m.label.clone()
    } else {
        m.display()
    }
}

/// A mention's id in the `@` list: its kind and id.
pub(super) fn mention_key(m: &Mention) -> SharedString {
    format!("{}:{}", m.kind.key(), m.id).into()
}
