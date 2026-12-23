//! Setting a forum's tags (batch 9). The server takes the list whole and
//! deletes every tag it leaves out, so a list made from tags that may have
//! changed since deletes someone else's. It goes only while the app is
//! connected and this connection has said what the tags are:
//!
//! - a page of the forum answered on it, with every change since heard: the
//!   forum is subscribed to, and no catch-up began since; or
//! - the session was resumed, and its replay (every change missed) is all
//!   in.
//!
//! Else it is refused, saying why, and never queued: the dialog keeps what
//! was typed. A drop the engine hasn't heard of yet is the live backend's
//! to refuse ([`crate::retry::waits_for_a_connection`]).

use kizuna_client_core::backend::conversation::check_tags;
use kizuna_client_core::backend::conversation::limits::NO_SUCH_FORUM;
use kizuna_client_core::backend::{ChannelId, Moment, Refusal, TagDraft};

use crate::{Engine, Outcome, Topic, requests};

/// Not connected: the tags can't be set.
pub const TAGS_OFFLINE: &str = "You're offline, so the tags aren't saved. Your changes stay here: save again once you're back.";
/// Connected, and what the tags are now isn't known yet.
pub const TAGS_UNSURE: &str = "The tags aren't saved yet: someone may have changed them while you were away. Checking now; save again in a moment.";

impl Engine {
    /// Whether `forum`'s tags can be set now: they are known as they are
    /// on the server, so a list made from them undoes nobody's change.
    ///
    /// # Errors
    /// Why not, in words for people.
    pub fn can_set_forum_tags(&self, forum: ChannelId) -> Result<(), Refusal> {
        let why = if !self.status.is_connected() {
            TAGS_OFFLINE
        } else if self.forums.query(forum).is_none() {
            NO_SUCH_FORUM
        } else if self.replaying() || !self.forums.tags_current(forum) {
            TAGS_UNSURE
        } else {
            return Ok(());
        };
        Err(Refusal::Invalid(why.to_owned()))
    }

    /// [`crate::ConversationIntent::SetForumTags`].
    pub(crate) fn set_forum_tags(
        &mut self,
        forum: ChannelId,
        tags: Vec<TagDraft>,
        now: Moment,
    ) -> Outcome {
        let checked = check_tags(&tags).map_err(|why| Refusal::Invalid(why.to_owned()));
        match checked.and_then(|()| self.can_set_forum_tags(forum)) {
            Err(why) => Outcome::Refused(why),
            Ok(()) => self.ask(requests::set_forum_tags(forum, tags), now),
        }
    }

    /// A resumed session's replay is all in: the tags that stood can be set
    /// again, which a dialog waiting to save them hears.
    pub(crate) fn tags_known_again(&mut self) {
        for forum in self.forums.forums() {
            if self.forums.tags_current(forum) {
                self.topics.mark(Topic::Forum(forum));
            }
        }
    }

    /// The channels heard may have changed, or a page of a forum came: a
    /// forum not among them hears no change to its tags.
    pub(crate) fn tags_heard(&mut self) {
        self.forums.tags_missed(&self.messages.wanted());
    }
}
