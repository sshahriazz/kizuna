//! Reactions (slice 7.3; docs/02 §9.10, docs/03 §5.5): an emoji on a
//! message, its counts with every read, and who reacted.
//!
//! - **Who may:** adding needs `react` in the channel (participants of a
//!   DM have it); removing your own needs only `see`, as in Discord, so a
//!   reaction you can no longer add can still be taken back. No channel
//!   and no permission get the same answer (`CANNOT_REACT`).
//! - **One transaction** ([`Messaging::react`]): the message row locked,
//!   the reaction, the counts on the message, and the channel's next seq
//!   with its event, so resync carries it (`ChannelDelta.updated`). At
//!   most `REACTIONS_MAX` emoji on a message. Doing it twice changes
//!   nothing and takes no seq.
//! - **The author is told** (13.1, [`super::inbox`]) in the same
//!   transaction, once per person and emoji; taken back, the notification
//!   goes too. Never for one's own message.
//! - **After the commit** the caller delivers [`ReactionChanged`] to the
//!   channel's subscribers who may see it now, and the author's inbox
//!   change to the author.
//! - **Reading:** counts come with every message (the summary on its
//!   row); whether the reader is among them ([`Workspaces::mark_mine`])
//!   is one read of the reader's reactions for the messages that have any.
//!
//! [`Messaging::react`]: kizuna_module_messaging::Messaging::react

use std::collections::HashSet;

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::forums::VOTE_EMOJI;
use kizuna_contract_messaging::{self as contract, reactions as r};
use kizuna_module_access::Question;
use kizuna_module_conversation::Conversation;
use kizuna_module_messaging::{Messaging, Reaction};
use kizuna_module_readstate::{Notification, NotificationKind, ReadStates, notifications};
use uuid::Uuid;

use super::messages::bytes;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// A reaction just added or removed, for delivery.
#[derive(Debug, Clone, PartialEq)]
pub struct ReactionChanged {
    /// None: a DM.
    pub workspace: Option<Uuid>,
    pub channel: Uuid,
    /// The channel's seq it took.
    pub seq: u64,
    pub added: bool,
    pub event: contract::ReactionChanged,
    /// The message's author, and their inbox's change (13.1): told of it,
    /// or the notification taken away.
    pub author: Uuid,
    pub told: Option<Notification>,
    pub untold: Option<Uuid>,
    /// The author should get an OS notification for `told` (13.2): they
    /// haven't muted the channel.
    pub alert: bool,
}

/// What `asked` names: channel, message, emoji.
fn named<'a>(
    channel_id: &[u8],
    message_id: &[u8],
    emoji: &'a str,
) -> Result<(Uuid, Uuid, &'a str), Error> {
    let channel = Uuid::from_slice(channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
    let message = Uuid::from_slice(message_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
    let emoji = r::emoji(emoji).map_err(|why| Error::Invalid(why.into()))?;
    Ok((channel, message, emoji))
}

impl Workspaces {
    /// Whether `principal` has `permission` in `channel`; `None` for no
    /// such channel.
    pub(super) async fn may_in(
        &self,
        principal: Uuid,
        channel: Uuid,
        permission: ChannelPermission,
    ) -> Result<Option<Option<Uuid>>, Error> {
        let Some(place) = self.places(&[channel]).await?.remove(&channel) else {
            return Ok(None);
        };
        let workspace = place.workspace();
        let may = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Channel {
                    workspace,
                    channel: self.asked_of(channel),
                    permission,
                },
            )
            .await;
        Ok(may.then_some(workspace))
    }

    /// Adds `asked`'s emoji to its message for `principal`.
    ///
    /// # Errors
    /// As [`Workspaces::react`].
    pub async fn add_reaction(
        &self,
        principal: Uuid,
        asked: &contract::AddReaction,
    ) -> Result<(contract::Reacted, Option<ReactionChanged>), Error> {
        let at = named(&asked.channel_id, &asked.message_id, &asked.emoji)?;
        self.react(principal, at, true).await
    }

    /// Takes `principal`'s `asked` emoji off its message.
    ///
    /// # Errors
    /// As [`Workspaces::react`].
    pub async fn remove_reaction(
        &self,
        principal: Uuid,
        asked: &contract::RemoveReaction,
    ) -> Result<(contract::Reacted, Option<ReactionChanged>), Error> {
        let at = named(&asked.channel_id, &asked.message_id, &asked.emoji)?;
        self.react(principal, at, false).await
    }

    /// Adds (`add`) or removes `principal`'s reaction: the reply, and
    /// what to deliver if it changed anything.
    ///
    /// # Errors
    /// `Invalid` for a malformed id, not an emoji, or one emoji too many
    /// (`TOO_MANY_REACTIONS`); `Forbidden` (`CANNOT_REACT`) without the
    /// permission or for no such channel; `NotFound` (`NO_SUCH_MESSAGE`)
    /// for a message not in the channel; `Unavailable` when a module
    /// fails.
    async fn react(
        &self,
        principal: Uuid,
        (channel, message, emoji): (Uuid, Uuid, &str),
        add: bool,
    ) -> Result<(contract::Reacted, Option<ReactionChanged>), Error> {
        let permission = if add {
            ChannelPermission::React
        } else {
            ChannelPermission::View
        };
        let Some(workspace) = self.may_in(principal, channel, permission).await? else {
            return Err(Error::Forbidden(r::CANNOT_REACT));
        };
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let done = Messaging::react(
            &mut tx,
            Reaction {
                channel,
                message,
                emoji,
                principal,
            },
            add,
            r::REACTIONS_MAX,
        )
        .await
        .map_err(|e| match e {
            kizuna_module_messaging::Error::NoSuchMessage => {
                Error::NotFound(contract::NO_SUCH_MESSAGE.into())
            }
            kizuna_module_messaging::Error::TooManyReactions => {
                Error::Invalid(r::TOO_MANY_REACTIONS.into())
            }
            other => unavailable(other),
        })?;
        let Some(done) = done else {
            return Ok((contract::Reacted::default(), None));
        };
        // A forum post's votes: 👍 on its first message.
        if emoji == VOTE_EMOJI && done.message_seq == 1 {
            let votes = i32::try_from(done.count).unwrap_or(i32::MAX);
            Conversation::post_voted_in(&mut tx, channel, votes)
                .await
                .map_err(unavailable)?;
        }
        let (mut told, mut untold) = (None, None);
        if done.author != principal {
            if add {
                let new = notifications::New {
                    principal: done.author,
                    kind: NotificationKind::Reaction,
                    workspace: done.workspace,
                    channel,
                    message,
                    actor: principal,
                    emoji: Some(emoji.to_owned()),
                };
                told = ReadStates::notify_reaction_in(&mut tx, &new)
                    .await
                    .map_err(unavailable)?;
            } else {
                untold = ReadStates::unnotify_reaction_in(
                    &mut tx,
                    done.author,
                    (message, principal, emoji),
                )
                .await
                .map_err(unavailable)?;
            }
        }
        tx.commit().await.map_err(unavailable)?;
        debug_assert_eq!(done.workspace, workspace);
        let alert = match &told {
            Some(_) => {
                self.lets_about(done.author, (channel, done.workspace))
                    .await
            }
            None => false,
        };
        let seq = u64::try_from(done.seq).unwrap_or(0);
        let changed = ReactionChanged {
            workspace: done.workspace,
            channel,
            seq,
            added: add,
            event: contract::ReactionChanged {
                channel_id: bytes(channel),
                message_id: bytes(message),
                emoji: emoji.to_owned(),
                principal_id: bytes(principal),
                count: done.count,
            },
            author: done.author,
            told,
            untold,
            alert,
        };
        let reply = contract::Reacted {
            changed: true,
            seq,
            count: done.count,
        };
        Ok((reply, Some(changed)))
    }

    /// Who reacted to a message with one emoji, a page in id order.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or not an emoji; `Forbidden`
    /// (`CANNOT_READ`) without see or for no such channel; `Unavailable`
    /// when a module fails.
    pub async fn fetch_reactions(
        &self,
        principal: Uuid,
        asked: &contract::FetchReactions,
    ) -> Result<contract::Reactors, Error> {
        let (channel, message, emoji) = named(&asked.channel_id, &asked.message_id, &asked.emoji)?;
        let after = if asked.after_principal_id.is_empty() {
            None
        } else {
            Some(
                Uuid::from_slice(&asked.after_principal_id)
                    .map_err(|_| Error::Invalid(MALFORMED.into()))?,
            )
        };
        if self
            .may_in(principal, channel, ChannelPermission::View)
            .await?
            .is_none()
        {
            return Err(Error::Forbidden(contract::CANNOT_READ));
        }
        let limit = match asked.limit {
            0 => r::REACTORS_PAGE_DEFAULT,
            n => n.min(r::REACTORS_PAGE_MAX),
        };
        // One more than the page says whether there are more.
        let mut people = self
            .messaging
            .reactors((channel, message), emoji, after, i64::from(limit) + 1)
            .await
            .map_err(unavailable)?;
        let more = people.len() > limit as usize;
        people.truncate(limit as usize);
        Ok(contract::Reactors {
            principal_ids: people.into_iter().map(bytes).collect(),
            more,
        })
    }

    /// Sets `me` on `messages`' reactions that are `principal`'s: one read,
    /// only for the messages that have reactions.
    ///
    /// # Errors
    /// `Unavailable` when messaging fails.
    pub(super) async fn mark_mine(
        &self,
        principal: Uuid,
        messages: &mut [contract::ChatMessage],
    ) -> Result<(), Error> {
        let ids: Vec<Uuid> = messages
            .iter()
            .filter(|m| !m.reactions.is_empty())
            .filter_map(|m| Uuid::from_slice(&m.id).ok())
            .collect();
        if ids.is_empty() {
            return Ok(());
        }
        let mine: HashSet<(Vec<u8>, String)> = self
            .messaging
            .mine(principal, &ids)
            .await
            .map_err(unavailable)?
            .into_iter()
            .map(|(m, e)| (bytes(m), e))
            .collect();
        if mine.is_empty() {
            return Ok(());
        }
        for m in messages.iter_mut() {
            for count in &mut m.reactions {
                count.me = mine.contains(&(m.id.clone(), count.emoji.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "reactions_tests.rs"]
mod tests;
