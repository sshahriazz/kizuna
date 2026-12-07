//! Typing (slice 8.2: `messaging.start_typing`). Ephemeral: nothing is
//! stored, and nothing reaches the database on the way in or out.
//!
//! - Needs post in the channel (the decision cache; fail closed), or to be
//!   in the DM. No channel and no permission get the same answer.
//! - At most one start per person and channel every `TYPING_THROTTLE_MS`
//!   is passed on ([`Throttle`]: in memory, on this node); the others are
//!   answered and dropped.
//! - Who hears it ([`Workspaces::typing_listeners`]): the channel's
//!   subscribers here who can see it now (decision cache), never the
//!   typer.

use std::time::Duration;

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging::CANNOT_POST;
use kizuna_contract_messaging::typing::{
    StartTyping, TYPING_EXPIRES_MS, TYPING_THROTTLE_MS, TypingStarted,
};
use kizuna_module_access::Resource;
use kizuna_module_conversation::Place;
use moka::sync::Cache;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces};

/// Who started typing where, for the throttle window.
#[derive(Clone)]
pub(super) struct Throttle(Cache<(Uuid, Uuid), ()>);

impl Default for Throttle {
    fn default() -> Self {
        Self(
            Cache::builder()
                .max_capacity(100_000)
                .time_to_live(Duration::from_millis(u64::from(TYPING_THROTTLE_MS)))
                .build(),
        )
    }
}

/// A start to pass on.
#[derive(Debug, Clone, PartialEq)]
pub struct Typing {
    pub place: Place,
    pub channel: Uuid,
    pub event: TypingStarted,
}

impl Workspaces {
    /// `principal` is typing in a channel they may post in: the event to
    /// pass on, or `None` inside the throttle window.
    ///
    /// # Errors
    /// `Forbidden` without post (or no such channel); `Invalid` for a
    /// malformed id; `Unavailable` when a channel's place can't be read.
    pub async fn start_typing(
        &self,
        principal: Uuid,
        asked: &StartTyping,
    ) -> Result<Option<Typing>, Error> {
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let place = self
            .places(&[channel])
            .await?
            .remove(&channel)
            .ok_or(Error::Forbidden(CANNOT_POST))?;
        let may = match &place {
            Place::Workspace(workspace) => self
                .access
                .authorizer()
                .decide(
                    principal,
                    Resource::Channel {
                        workspace: Some(*workspace),
                        channel: self.asked_of(channel),
                    },
                )
                .await
                .allows(ChannelPermission::Post),
            Place::Dm(people) => people.contains(&principal),
        };
        if !may {
            return Err(Error::Forbidden(CANNOT_POST));
        }
        let key = (principal, channel);
        if self.typing.0.contains_key(&key) {
            return Ok(None);
        }
        self.typing.0.insert(key, ());
        Ok(Some(Typing {
            place,
            channel,
            event: TypingStarted {
                channel_id: asked.channel_id.clone(),
                principal_id: principal.as_bytes().to_vec(),
                expires_in_ms: TYPING_EXPIRES_MS,
            },
        }))
    }

    /// Who of `subscribers` (people subscribed to the channel here) hears
    /// `typing`: those who can see the channel now, or are in the DM; not
    /// the typer.
    pub async fn typing_listeners(&self, typing: &Typing, subscribers: Vec<Uuid>) -> Vec<Uuid> {
        let typer = Uuid::from_slice(&typing.event.principal_id).unwrap_or_default();
        let others: Vec<Uuid> = subscribers.into_iter().filter(|p| *p != typer).collect();
        match &typing.place {
            Place::Workspace(ws) => {
                let asked = self.asked_of(typing.channel);
                self.who_see(others, *ws, asked, true).await
            }
            Place::Dm(people) => others.into_iter().filter(|p| people.contains(p)).collect(),
        }
    }
}

#[cfg(test)]
#[path = "typing_tests.rs"]
mod tests;
