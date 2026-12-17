//! Who the `@` picker offers: the people known here, found by the composer's view model
//! (`kizuna_client_view::composer::mentions`), as the editor's chips.

use gpui::{App, Entity, SharedString, WeakEntity};
use kizuna_client_view::composer::mentions;
use kizuna_rich_text::Mention;
use kizuna_session::Session;
use kizuna_ui_kit::text_editor::{MentionOption, MentionSource};

/// The editor's source of people to mention.
pub(crate) struct People {
    session: WeakEntity<Session>,
}

impl People {
    pub(crate) fn new(session: &Entity<Session>) -> Self {
        Self {
            session: session.downgrade(),
        }
    }
}

impl MentionSource for People {
    fn search(&self, query: &str, cx: &App) -> Vec<MentionOption> {
        let Some(session) = self.session.upgrade() else {
            return Vec::new();
        };
        mentions::find(session.read(cx).engine(), query)
            .into_iter()
            .map(|found| MentionOption {
                mention: Mention::user(found.id.to_string(), found.name),
                detail: (!found.username.is_empty()).then(|| SharedString::from(found.username)),
            })
            .collect()
    }
}
