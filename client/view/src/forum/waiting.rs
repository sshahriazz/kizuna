//! Your posts the server doesn't have yet: where each is on its way, and
//! taking a refused one back to write it again.

use kizuna_client_core::backend::{ChannelId, PersonId, WorkspaceId};
use kizuna_client_engine::Engine;
use kizuna_client_store::{Delivery, LocalId, Outgoing};

use super::{PostState, words};
use crate::composer::wire::{self, Names};

/// How many posts on their way show at once, oldest first (the rest as
/// those go).
pub const WAITING_MAX: usize = 20;

/// A post of yours on its way, or refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingPost {
    pub local: LocalId,
    pub title: String,
    pub state: PostState,
    /// Why it can't go back to the form to be edited ([`cant_edit`]).
    pub cant_edit: Option<&'static str>,
}

/// Where `outgoing` is.
pub(super) fn state(outgoing: &Outgoing) -> PostState {
    match &outgoing.delivery {
        Delivery::Sending => PostState::Sending,
        Delivery::Queued => PostState::Queued,
        Delivery::Held(_) => PostState::Held,
        Delivery::Failed(why) => PostState::Failed(why.message().to_owned()),
        Delivery::Rejected(why) => PostState::Rejected(why.clone()),
    }
}

/// Your posts in `forum` on their way, but not `sent` (the one the form
/// follows).
pub(super) fn waiting(
    engine: &Engine,
    workspace: Option<WorkspaceId>,
    forum: ChannelId,
    sent: Option<LocalId>,
) -> Vec<WaitingPost> {
    engine
        .messages()
        .outgoing(forum)
        .filter(|o| Some(o.local_id) != sent)
        .filter_map(|o| {
            Some(WaitingPost {
                local: o.local_id,
                title: o.options.new_post.as_ref()?.title.clone(),
                state: state(o),
                cant_edit: cant_edit(engine, workspace, o),
            })
        })
        .take(WAITING_MAX)
        .collect()
}

/// Why `outgoing`'s words can't go back to the form as they are: it has
/// files, or mentions the editor can't hold (a role, @here, a channel not
/// known here).
pub(super) fn cant_edit(
    engine: &Engine,
    workspace: Option<WorkspaceId>,
    outgoing: &Outgoing,
) -> Option<&'static str> {
    let names = Known { engine, workspace };
    let whole = outgoing.options.files.is_empty() && wire::editable(outgoing.body.form(), &names);
    (!whole).then_some(words::CANT_EDIT)
}

/// The names a post's mentions show, as the engine knows them.
pub struct Known<'e> {
    pub engine: &'e Engine,
    pub workspace: Option<WorkspaceId>,
}

impl Names for Known<'_> {
    fn person(&self, id: PersonId) -> String {
        self.engine.people().name(id)
    }

    fn channel(&self, id: ChannelId) -> Option<String> {
        let list = self.engine.channels().get(self.workspace?)?;
        list.channel(id).map(|c| c.name.clone())
    }
}
