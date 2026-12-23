//! Changes to messages already sent, as the server makes them: edits and
//! deletes with their earlier words (slice 7.1), reactions and who
//! reacted (7.3), pins (7.5). Each change takes the channel's next seq and
//! is pushed to the subscribers (the person's own included, as the
//! server's are); the answer comes first.

use super::MockBackend;
use super::directory::{forbidden, invalid};
use super::keeping::{no_message, page_size};
use super::sending::kept_body;
use crate::backend::messaging::limits;
use crate::backend::{
    ApiError, ChannelId, ChatMessage, Formatted, MessageGone, MessageId, MessageKind,
    MessageRevision, MessagingReply, Pin, PinChange, Push, ReactionChange, Reactors, ReactorsQuery,
    Revisions, RevisionsQuery, check_emoji, messages,
};
use crate::mock::ME_ID;

impl MockBackend {
    /// A change to `channel` took its next seq: kept for resync.
    fn changed(&mut self, channel: ChannelId, message: MessageId) -> u64 {
        let seq = self.next_seq(channel);
        self.kept.changes.push((channel, seq, message));
        seq
    }

    /// `push`, if this connection subscribes to `channel`.
    fn tell(&mut self, channel: ChannelId, push: Push) {
        if self.subscribed.contains(&channel) {
            self.fresh.push(push);
        }
    }

    /// A message of `channel` that isn't deleted.
    fn standing(
        &mut self,
        channel: ChannelId,
        message: MessageId,
    ) -> Result<ChatMessage, ApiError> {
        self.message(channel, message)
            .filter(|m| m.kind != MessageKind::Deleted)
            .ok_or_else(no_message)
    }

    /// `messaging.edit_message`: the mock person's own words, checked as a
    /// send's (formatted ones too, F-C31); the same words again change
    /// nothing.
    pub(super) fn edit_message(
        &mut self,
        channel: ChannelId,
        message: MessageId,
        text: &str,
        formatted: Option<&Formatted>,
    ) -> Result<MessagingReply, ApiError> {
        if !self.place(channel).is_some_and(|p| p.may_post) {
            return Err(forbidden(limits::CANNOT_EDIT));
        }
        let was = self.standing(channel, message)?;
        let Some(before) = was.text().filter(|_| was.author_id == ME_ID) else {
            return Err(forbidden(limits::CANNOT_EDIT));
        };
        // With files, the words may be left out, as on the server.
        let body = kept_body(text, formatted, !was.attachments.is_empty())?;
        if was.body() == Some(&body) {
            // As the server: unchanged is all it says.
            return Ok(MessagingReply::Edited {
                changed: false,
                seq: 0,
                edited_at_ms: 0,
            });
        }
        let now_ms = self.now_ms;
        let earlier = self.kept.revisions.entry(message).or_default();
        let revision = u32::try_from(earlier.len()).unwrap_or(u32::MAX) + 1;
        earlier.push(MessageRevision {
            revision,
            text: Some(before.to_owned()),
            replaced_at_ms: now_ms,
        });
        let now = self.amend(channel, message, |m| {
            m.kind = MessageKind::Text(body);
            m.edited_at_ms = Some(now_ms);
        });
        let seq = self.changed(channel, message);
        if let Some(now) = now {
            self.tell(channel, Push::MessageEdited(Box::new(now)));
        }
        Ok(MessagingReply::Edited {
            changed: true,
            seq,
            edited_at_ms: now_ms,
        })
    }

    /// `messaging.delete_message`: the person's own, or any in a channel
    /// they manage; a tombstone stays in its place.
    pub(super) fn delete_message(
        &mut self,
        channel: ChannelId,
        message: MessageId,
    ) -> Result<MessagingReply, ApiError> {
        let place = self
            .place(channel)
            .ok_or_else(|| forbidden(limits::CANNOT_DELETE))?;
        let was = self.message(channel, message).ok_or_else(no_message)?;
        let own = was.author_id == ME_ID && matches!(was.kind, MessageKind::Text(_));
        let gone = was.kind == MessageKind::Deleted;
        if !own && !gone && !(place.manages && place.workspace.is_some()) {
            return Err(forbidden(limits::CANNOT_DELETE));
        }
        if gone {
            return Ok(MessagingReply::Deleted {
                changed: false,
                seq: 0,
            });
        }
        self.amend(channel, message, ChatMessage::delete);
        self.unpin(channel, message);
        self.forget_revisions(message);
        let seq = self.changed(channel, message);
        self.tell(
            channel,
            Push::MessageDeleted(MessageGone { channel, message }),
        );
        Ok(MessagingReply::Deleted { changed: true, seq })
    }

    /// `messaging.fetch_revisions`: a message's earlier words, newest
    /// first.
    pub(super) fn revisions(&mut self, query: &RevisionsQuery) -> Result<MessagingReply, ApiError> {
        if self.place(query.channel).is_none() {
            return Err(forbidden(messages::CANNOT_READ));
        }
        self.standing(query.channel, query.message)?;
        let mut earlier: Vec<MessageRevision> = self
            .kept
            .revisions
            .get(&query.message)
            .map(|r| r.iter().rev().cloned().collect())
            .unwrap_or_default();
        if let Some(before) = query.before {
            earlier.retain(|r| r.revision < before);
        }
        let limit = page_size(
            query.limit,
            limits::REVISIONS_PAGE_DEFAULT,
            limits::REVISIONS_PAGE_MAX,
        );
        let more = earlier.len() > limit;
        earlier.truncate(limit);
        Ok(MessagingReply::Revisions(Revisions {
            revisions: earlier,
            more,
        }))
    }

    /// `messaging.add_reaction` (`add`) or `messaging.remove_reaction`:
    /// the emoji's count after; the same again changes nothing.
    pub(super) fn react(
        &mut self,
        add: bool,
        channel: ChannelId,
        message: MessageId,
        emoji: &str,
    ) -> Result<MessagingReply, ApiError> {
        let emoji = check_emoji(emoji).map_err(invalid)?.to_owned();
        let allowed = self.place(channel).is_some_and(|p| p.may_post || !add);
        if !allowed {
            return Err(forbidden(limits::CANNOT_REACT));
        }
        let was = self.standing(channel, message)?;
        let new_emoji = !was.reactions.iter().any(|r| r.emoji == emoji);
        if add && new_emoji && was.reactions.len() >= limits::REACTIONS_MAX {
            return Err(invalid(limits::TOO_MANY_REACTIONS));
        }
        let who = self
            .kept
            .reactors
            .entry((message, emoji.clone()))
            .or_default();
        let mine = who.contains(&ME_ID);
        let changed = add != mine;
        if add && !mine {
            who.push(ME_ID);
            who.sort();
        } else if !add {
            who.retain(|p| *p != ME_ID);
        }
        let count = u32::try_from(who.len()).unwrap_or(u32::MAX);
        if !changed {
            return Ok(MessagingReply::Reacted {
                changed,
                seq: 0,
                count: 0,
            });
        }
        self.amend(channel, message, |m| {
            m.set_reaction(&emoji, count, Some(add))
        });
        let seq = self.changed(channel, message);
        let change = ReactionChange {
            channel,
            message,
            emoji,
            person: ME_ID,
            count,
        };
        let push = if add {
            Push::ReactionAdded(change)
        } else {
            Push::ReactionRemoved(change)
        };
        self.tell(channel, push);
        Ok(MessagingReply::Reacted {
            changed,
            seq,
            count,
        })
    }

    /// `messaging.fetch_reactions`: who reacted with one emoji, in id
    /// order (none for a message the channel hasn't).
    pub(super) fn reactors(&mut self, query: &ReactorsQuery) -> Result<MessagingReply, ApiError> {
        check_emoji(&query.emoji).map_err(invalid)?;
        if self.place(query.channel).is_none() {
            return Err(forbidden(messages::CANNOT_READ));
        }
        let mut people: Vec<_> = self
            .kept
            .reactors
            .get(&(query.message, query.emoji.clone()))
            .cloned()
            .unwrap_or_default();
        if let Some(after) = query.after {
            people.retain(|p| *p > after);
        }
        let limit = page_size(
            query.limit,
            limits::REACTORS_PAGE_DEFAULT,
            limits::REACTORS_PAGE_MAX,
        );
        let more = people.len() > limit;
        people.truncate(limit);
        Ok(MessagingReply::Reactors(Reactors { people, more }))
    }

    /// `messaging.pin_message` (`pin`) or `messaging.unpin_message`: by
    /// those who manage the channel (anyone in a DM); a pin is said in the
    /// channel ("pinned a message").
    pub(super) fn pin_message(
        &mut self,
        pin: bool,
        channel: ChannelId,
        message: MessageId,
    ) -> Result<MessagingReply, ApiError> {
        let place = self
            .place(channel)
            .filter(|p| p.manages || p.workspace.is_none());
        let Some(place) = place else {
            return Err(forbidden(limits::CANNOT_PIN));
        };
        self.standing(channel, message)?;
        let pins = self.kept.pins.entry(channel).or_default();
        let pinned = pins.iter().any(|(m, _, _)| *m == message);
        if pinned == pin {
            return Ok(MessagingReply::Pinned {
                changed: false,
                seq: 0,
                pin_count: 0,
            });
        }
        if pin {
            if pins.len() >= usize::try_from(limits::PINS_MAX).unwrap_or(0) {
                return Err(invalid(limits::TOO_MANY_PINS));
            }
            pins.insert(0, (message, ME_ID, self.now_ms));
        } else {
            self.unpin(channel, message);
        }
        let pin_count = self.head(channel, place.workspace).pin_count;
        self.amend(channel, message, |m| m.pinned = pin);
        let seq = self.changed(channel, message);
        let change = PinChange {
            channel,
            message,
            person: ME_ID,
            pin_count,
            seq,
        };
        let push = if pin {
            Push::MessagePinned(change)
        } else {
            Push::MessageUnpinned(change)
        };
        self.tell(channel, push);
        if pin {
            let said = self.post(
                channel,
                place.workspace,
                MessageKind::Pinned { message },
                |_| {},
            );
            self.deliver(&said, place.workspace, None);
        }
        Ok(MessagingReply::Pinned {
            changed: true,
            seq,
            pin_count,
        })
    }

    /// `messaging.fetch_pins`: newest pin first.
    pub(super) fn pins(&mut self, channel: ChannelId) -> Result<MessagingReply, ApiError> {
        if self.place(channel).is_none() {
            return Err(forbidden(messages::CANNOT_READ));
        }
        let listed = self.kept.pins.get(&channel).cloned().unwrap_or_default();
        let pins = listed
            .into_iter()
            .filter_map(|(message, by, at)| {
                Some(Pin {
                    message: self.message(channel, message)?,
                    pinned_by: Some(by),
                    pinned_at_ms: at,
                })
            })
            .collect();
        Ok(MessagingReply::Pins(pins))
    }
}
