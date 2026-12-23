//! Starting a post (9.5: a post is made by its first message, sent with
//! its title and some of the forum's tags): the tags to choose from, where
//! it goes, and, once sent, where the post is on its way. The title is the
//! view's field; the first message is the composer's.

use kizuna_client_core::backend::conversation::limits::post_title;
use kizuna_client_core::backend::{ChannelId, ForumTagId, NewPost, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::LocalId;

use super::waiting::{self, WaitingPost};
use super::{POST_TAGS_MAX, TagChip};
use crate::ViewModel;

/// Which forum, the tags chosen so far (in the order chosen), and the post
/// sent, if one was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPostArgs {
    pub forum: ChannelId,
    pub workspace: Option<WorkspaceId>,
    pub chosen: Vec<ForumTagId>,
    /// The post's first message, once the engine took it (its local id
    /// until the server has it).
    pub sent: Option<LocalId>,
}

/// Where a new post is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostState {
    /// Being written: the composer shows.
    Writing,
    /// On its way: the server hasn't answered yet.
    Sending,
    /// Written offline: it goes once the connection is back.
    Queued,
    /// The server took it: the panel closes.
    Posted,
    /// The server holds it for a moderator's review: nothing to do here.
    Held,
    /// The server refused it (why, in its words): Try again, or Discard
    /// (the title and tags stay for another go).
    Failed(String),
    /// A moderator didn't approve it (why, if they said): Discard only
    /// (it can't go again).
    Rejected(String),
}

/// A new post's choices, and where it is once sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPostModel {
    /// "#ideas" (empty while the forum's name isn't known here).
    pub place: String,
    /// The forum's tags, in its order: on if chosen; the rest disabled
    /// once [`POST_TAGS_MAX`] are.
    pub tags: Vec<TagChip>,
    pub state: PostState,
    /// Why the post sent can't go back to the form if it is refused (it
    /// has files, or mentions the editor can't hold).
    pub cant_edit: Option<&'static str>,
    /// Your other posts here the server doesn't have yet (sent before, and
    /// the panel closed since), oldest first.
    pub waiting: Vec<WaitingPost>,
}

impl ViewModel for NewPostModel {
    type Args = NewPostArgs;

    fn topics(_engine: &Engine, args: &NewPostArgs) -> Vec<Topic> {
        // Messages: the posts on their way (the forum's outgoing ones).
        let mut topics = vec![Topic::Forum(args.forum), Topic::Messages(args.forum)];
        topics.extend(args.workspace.map(Topic::Channels));
        topics
    }

    fn build(engine: &Engine, args: &NewPostArgs) -> Self {
        let place = args
            .workspace
            .and_then(|ws| engine.channels().get(ws))
            .and_then(|list| list.channel(args.forum))
            .map(|c| format!("#{}", c.name))
            .unwrap_or_default();
        let sent = args
            .sent
            .and_then(|local| engine.messages().outgoing_message(local));
        let state = match (args.sent, sent) {
            (None, _) => PostState::Writing,
            (Some(_), Some(outgoing)) => waiting::state(outgoing),
            // No longer on its way: the server has it.
            (Some(_), None) => PostState::Posted,
        };
        Self {
            place,
            tags: choices(engine, args.forum, &args.chosen),
            state,
            cant_edit: sent.and_then(|o| waiting::cant_edit(engine, args.workspace, o)),
            waiting: waiting::waiting(engine, args.workspace, args.forum, args.sent),
        }
    }
}

/// `forum`'s tags to choose from for a post: `chosen` on; the rest disabled
/// once a post's [`POST_TAGS_MAX`] are.
pub(super) fn choices(engine: &Engine, forum: ChannelId, chosen: &[ForumTagId]) -> Vec<TagChip> {
    let full = there(engine, forum, chosen).len() >= POST_TAGS_MAX;
    engine
        .forums()
        .tags(forum)
        .iter()
        .map(|t| {
            let on = chosen.contains(&t.id);
            TagChip {
                id: t.id,
                emoji: t.emoji.clone(),
                name: t.name.clone(),
                on,
                disabled: full && !on,
            }
        })
        .collect()
}

/// Those `chosen` that `forum` still has: a tag deleted since it was chosen
/// takes no room.
fn there(engine: &Engine, forum: ChannelId, chosen: &[ForumTagId]) -> Vec<ForumTagId> {
    let tags = engine.forums().tags(forum);
    let there = |t: &ForumTagId| tags.iter().any(|tag| tag.id == *t);
    chosen.iter().copied().filter(there).collect()
}

/// `chosen` (those `forum` still has) with `tag` chosen too, or not any
/// more; without it if it would be one past [`POST_TAGS_MAX`].
pub(super) fn chosen_with(
    engine: &Engine,
    forum: ChannelId,
    chosen: &[ForumTagId],
    tag: ForumTagId,
) -> Vec<ForumTagId> {
    let mut chosen = there(engine, forum, chosen);
    if let Some(at) = chosen.iter().position(|t| *t == tag) {
        chosen.remove(at);
    } else if chosen.len() < POST_TAGS_MAX {
        chosen.push(tag);
    }
    chosen
}

impl NewPostArgs {
    /// A new post in `forum` (of `workspace`): no tags chosen, nothing sent.
    #[must_use]
    pub const fn new(forum: ChannelId, workspace: Option<WorkspaceId>) -> Self {
        Self {
            forum,
            workspace,
            chosen: Vec::new(),
            sent: None,
        }
    }

    /// The tags chosen with `tag` chosen too, or not any more; unchanged if
    /// it would be one past [`POST_TAGS_MAX`].
    #[must_use]
    pub fn toggled(&self, engine: &Engine, tag: ForumTagId) -> Vec<ForumTagId> {
        chosen_with(engine, self.forum, &self.chosen, tag)
    }

    /// As [`Self::new`], or the post being written there when its panel
    /// last closed: its tags, and its title (empty: none).
    #[must_use]
    pub fn again(
        engine: &Engine,
        forum: ChannelId,
        workspace: Option<WorkspaceId>,
    ) -> (Self, String) {
        let kept = engine.forums().unsent(forum);
        let mut args = Self::new(forum, workspace);
        args.chosen = kept.map(|p| p.tags.clone()).unwrap_or_default();
        (args, kept.map(|p| p.title.clone()).unwrap_or_default())
    }

    /// What to keep of the post being written, titled `title` so far, as
    /// its panel closes; `None` once it was sent (it goes as it was sent).
    #[must_use]
    pub fn kept(&self, title: &str) -> Option<NewPost> {
        self.sent.is_none().then(|| NewPost {
            title: title.to_owned(),
            tags: self.chosen.clone(),
        })
    }

    /// What the composer sends the post's first message with: `title`
    /// (trimmed) and the tags chosen, in the forum's order.
    ///
    /// # Errors
    /// The title's rule broken (empty, more than one line, or more than 100
    /// characters), in the server's words: shown on the Title field.
    pub fn post(&self, engine: &Engine, title: &str) -> Result<NewPost, &'static str> {
        let title = post_title(title)?;
        let tags = engine
            .forums()
            .tags(self.forum)
            .iter()
            .map(|t| t.id)
            .filter(|id| self.chosen.contains(id))
            .collect();
        Ok(NewPost { title, tags })
    }
}
