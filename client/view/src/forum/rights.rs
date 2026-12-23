//! What you may do with a forum and its posts (the server's rules, slice
//! 9.5): its author, or who manages the forum, changes a post's title and
//! tags; who manages it pins posts and sets its tags. Offered only when
//! known for sure: never on a guess.

use kizuna_client_core::backend::{ChannelId, ForumPost, WorkspaceId};
use kizuna_client_engine::Engine;

/// The channel permission managing a forum takes (`CHANNEL_PERMISSIONS`).
const MANAGE: &str = "manage";

/// What you may do with a post.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PostRights {
    /// Change its title and tags.
    pub edit: bool,
    /// Pin it, or unpin it.
    pub pin: bool,
}

/// Whether you manage `forum` (of `workspace`).
#[must_use]
pub fn manages(engine: &Engine, workspace: Option<WorkspaceId>, forum: ChannelId) -> bool {
    workspace.is_some_and(|ws| engine.access().may_in(ws, forum, MANAGE).is_yes())
}

impl PostRights {
    /// Yours on `post`, of a forum you manage or not (`manages`).
    #[must_use]
    pub fn on(engine: &Engine, manages: bool, post: &ForumPost) -> Self {
        let yours = engine
            .me()
            .is_some_and(|me| post.thread.created_by == Some(me));
        Self {
            edit: manages || yours,
            pin: manages,
        }
    }
}
