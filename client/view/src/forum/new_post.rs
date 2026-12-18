//! Starting a post (9.5: a post is made by its first message, sent with
//! its title and some of the forum's tags): the tags to choose from, where
//! it goes, and, once sent, where the post is on its way. The title is the
//! view's field; the first message is the composer's.

use kizuna_client_core::backend::conversation::limits::post_title;
use kizuna_client_core::backend::{ChannelId, ForumTagId, NewPost, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::{Delivery, LocalId};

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
}

impl ViewModel for NewPostModel {
    type Args = NewPostArgs;

    fn topics(_engine: &Engine, args: &NewPostArgs) -> Vec<Topic> {
        let mut topics = vec![Topic::Forum(args.forum)];
        topics.extend(args.workspace.map(Topic::Channels));
        // The post on its way: the forum's outgoing messages.
        if args.sent.is_some() {
            topics.push(Topic::Messages(args.forum));
        }
        topics
    }

    fn build(engine: &Engine, args: &NewPostArgs) -> Self {
        let place = args
            .workspace
            .and_then(|ws| engine.channels().get(ws))
            .and_then(|list| list.channel(args.forum))
            .map(|c| format!("#{}", c.name))
            .unwrap_or_default();
        let full = args.chosen.len() >= POST_TAGS_MAX;
        let tags = engine
            .forums()
            .tags(args.forum)
            .iter()
            .map(|t| {
                let on = args.chosen.contains(&t.id);
                TagChip {
                    id: t.id,
                    emoji: t.emoji.clone(),
                    name: t.name.clone(),
                    on,
                    disabled: full && !on,
                }
            })
            .collect();
        let state = args.sent.map_or(PostState::Writing, |local| {
            // No longer on its way: the server has it.
            engine
                .messages()
                .outgoing_message(local)
                .map_or(PostState::Posted, |o| match &o.delivery {
                    Delivery::Sending => PostState::Sending,
                    Delivery::Queued => PostState::Queued,
                    Delivery::Held(_) => PostState::Held,
                    Delivery::Failed(why) => PostState::Failed(why.message().to_owned()),
                    Delivery::Rejected(why) => PostState::Rejected(why.clone()),
                })
        });
        Self { place, tags, state }
    }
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
    pub fn toggled(&self, tag: ForumTagId) -> Vec<ForumTagId> {
        let mut chosen = self.chosen.clone();
        if let Some(at) = chosen.iter().position(|t| *t == tag) {
            chosen.remove(at);
        } else if chosen.len() < POST_TAGS_MAX {
            chosen.push(tag);
        }
        chosen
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
