//! Saved for later, and reminders (slice 7.5; docs/02 §9.31, docs/03
//! §5.5): a person's own list of messages.
//!
//! - **Who may:** saving needs `see` in the channel (`CANNOT_SAVE`, the
//!   same for no channel); unsaving is one's own, without a check. The
//!   list shows only messages in channels the person still sees.
//! - **A reminder is a durable job** ([`REMINDER`]) enqueued in the save's
//!   transaction, its arguments ids and the time only (nothing of the
//!   message). A new time takes the old job back and makes another; unsave
//!   takes it back. When it runs, [`Workspaces::remind`] sets
//!   `reminded_at` once, only if the reminder is still that one, so a
//!   stale, repeated or concurrent job does nothing, and the app tells
//!   every session of the person ([`Reminded`]).
//! - **After the commit** the caller sends the change to the person's
//!   other sessions.

use std::time::Duration;

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging::{self as contract, saved as s};
use kizuna_module_jobs::{Kind, New};
use kizuna_module_messaging::{Messaging, Saved, SavedPut};
use uuid::Uuid;

use super::messages::bytes;
use super::scheduled::now_ms;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// The reminder job: args `{"principal", "channel", "message",
/// "remind_at_ms"}`, unique per person and message.
pub const REMINDER: Kind = Kind {
    name: "messaging.saved_reminder",
    queue: "default",
    max_attempts: 5,
    timeout: Duration::from_secs(30),
    priority: 0,
};

/// A reminder that went off, for every session of its person.
#[derive(Debug, Clone, PartialEq)]
pub struct Reminded {
    pub principal: Uuid,
    pub event: s::SavedUpdated,
}

/// The reminder job's arguments: ids and the time, nothing of the
/// message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReminderArgs {
    pub principal: Uuid,
    pub channel: Uuid,
    pub message: Uuid,
    pub remind_at_ms: i64,
}

impl ReminderArgs {
    /// As the job's JSON object.
    #[must_use]
    pub fn to_json(self) -> String {
        serde_json::json!({
            "principal": self.principal.to_string(),
            "channel": self.channel.to_string(),
            "message": self.message.to_string(),
            "remind_at_ms": self.remind_at_ms,
        })
        .to_string()
    }

    /// From the job's JSON object; `None` when it isn't one of these.
    #[must_use]
    pub fn from_json(json: &str) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        let id = |k: &str| v.get(k)?.as_str()?.parse::<Uuid>().ok();
        Some(Self {
            principal: id("principal")?,
            channel: id("channel")?,
            message: id("message")?,
            remind_at_ms: v.get("remind_at_ms")?.as_i64()?,
        })
    }
}

fn reminder_key(principal: Uuid, message: Uuid) -> String {
    format!("{principal}:{message}")
}

fn millis(ms: Option<i64>) -> i64 {
    ms.unwrap_or(0)
}

/// `saved` as the contract carries it.
pub(super) fn item_of(saved: &Saved) -> s::SavedItem {
    s::SavedItem {
        channel_id: bytes(saved.channel),
        message_id: bytes(saved.message),
        remind_at_ms: millis(saved.remind_at_ms),
        reminded_at_ms: millis(saved.reminded_at_ms),
        done_at_ms: millis(saved.done_at_ms),
        saved_at_ms: saved.saved_at_ms,
    }
}

impl Workspaces {
    /// Saves, changes or unsaves `asked`'s message for `principal`: the
    /// reply, and whether it changed anything (the caller then tells the
    /// person's other sessions the same).
    ///
    /// # Errors
    /// `Invalid` for a malformed id, a bad reminder time
    /// (`BAD_REMIND_AT`) or one save too many (`TOO_MANY_SAVED`);
    /// `Forbidden` (`CANNOT_SAVE`) without see or for no such channel;
    /// `NotFound` (`NO_SUCH_MESSAGE`) for a message not in the channel;
    /// `Unavailable` when a module fails.
    pub async fn set_saved(
        &self,
        principal: Uuid,
        asked: &s::SetSaved,
    ) -> Result<(s::SavedUpdated, bool), Error> {
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let message =
            Uuid::from_slice(&asked.message_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        if !asked.saved {
            return self.unsave(principal, (channel, message)).await;
        }
        let remind_at =
            s::remind_at(asked.remind_at_ms, now_ms()).map_err(|why| Error::Invalid(why.into()))?;
        if self
            .may_in(principal, channel, ChannelPermission::View)
            .await?
            .is_none()
        {
            return Err(Error::Forbidden(s::CANNOT_SAVE));
        }
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let change = Messaging::put_saved(
            &mut tx,
            &SavedPut {
                principal,
                channel,
                message,
                remind_at_ms: remind_at,
                done: asked.done,
                max: s::SAVED_MAX,
            },
        )
        .await
        .map_err(|e| match e {
            kizuna_module_messaging::Error::NoSuchMessage => {
                Error::NotFound(contract::NO_SUCH_MESSAGE.into())
            }
            kizuna_module_messaging::Error::TooManySaved => {
                Error::Invalid(s::TOO_MANY_SAVED.into())
            }
            other => unavailable(other),
        })?;
        if change.reminder_was != remind_at {
            let key = reminder_key(principal, message);
            if change.reminder_was.is_some() {
                kizuna_module_jobs::cancel_in(&mut tx, REMINDER.name, &key)
                    .await
                    .map_err(unavailable)?;
            }
            if let Some(at) = remind_at {
                let args = ReminderArgs {
                    principal,
                    channel,
                    message,
                    remind_at_ms: at,
                }
                .to_json();
                kizuna_module_jobs::enqueue_in(
                    &mut tx,
                    &New::of(REMINDER).args(args).at_ms(at).unique(key),
                )
                .await
                .map_err(unavailable)?;
            }
        }
        tx.commit().await.map_err(unavailable)?;
        let reply = s::SavedUpdated {
            item: Some(item_of(&change.saved)),
            removed: false,
            reminder: false,
        };
        Ok((reply, true))
    }

    /// Unsaves `message` for `principal`, and takes its reminder back.
    async fn unsave(
        &self,
        principal: Uuid,
        (channel, message): (Uuid, Uuid),
    ) -> Result<(s::SavedUpdated, bool), Error> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let was = Messaging::unsave(&mut tx, principal, (channel, message))
            .await
            .map_err(unavailable)?;
        if let Some(Some(_)) = was {
            kizuna_module_jobs::cancel_in(
                &mut tx,
                REMINDER.name,
                &reminder_key(principal, message),
            )
            .await
            .map_err(unavailable)?;
        }
        tx.commit().await.map_err(unavailable)?;
        let reply = s::SavedUpdated {
            item: Some(s::SavedItem {
                channel_id: bytes(channel),
                message_id: bytes(message),
                ..s::SavedItem::default()
            }),
            removed: true,
            reminder: false,
        };
        Ok((reply, was.is_some()))
    }

    /// The reminder job's work: marks it gone off once, if it is still
    /// the person's reminder for that time; what to tell them then, else
    /// `None` (unsaved, moved, or done already: nothing to do).
    ///
    /// # Errors
    /// `Unavailable` when messaging fails (the job is tried again).
    pub async fn remind(&self, args: &ReminderArgs) -> Result<Option<Reminded>, Error> {
        let saved = self
            .messaging
            .remind(
                args.principal,
                (args.channel, args.message),
                args.remind_at_ms,
            )
            .await
            .map_err(unavailable)?;
        Ok(saved.map(|saved| Reminded {
            principal: args.principal,
            event: s::SavedUpdated {
                item: Some(item_of(&saved)),
                removed: false,
                reminder: true,
            },
        }))
    }

    /// Which of `messages` (a page of history, a resync's) `principal`
    /// saved, done ones too, each once: `History.saved` and
    /// `ChannelDelta.saved`. One read, none for an empty page.
    ///
    /// # Errors
    /// `Unavailable` when messaging fails.
    pub(super) async fn saved_marks(
        &self,
        principal: Uuid,
        messages: &[&contract::ChatMessage],
    ) -> Result<Vec<s::SavedItem>, Error> {
        let mut wanted: Vec<(Uuid, Uuid)> = messages
            .iter()
            .filter(|m| !m.deleted)
            .filter_map(|m| {
                Some((
                    Uuid::from_slice(&m.channel_id).ok()?,
                    Uuid::from_slice(&m.id).ok()?,
                ))
            })
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        Ok(self
            .messaging
            .saved_among(principal, &wanted)
            .await
            .map_err(unavailable)?
            .iter()
            .map(item_of)
            .collect())
    }

    /// `principal`'s saved messages, open or done, newest first, each with
    /// its message opened; only those in channels they still see.
    ///
    /// # Errors
    /// `Invalid` for a malformed cursor; `Down` when keys can't be had;
    /// `Unavailable` when a module fails.
    pub async fn fetch_saved(
        &self,
        principal: Uuid,
        asked: &s::FetchSaved,
    ) -> Result<s::SavedItems, Error> {
        let before = match (asked.before_saved_at_ms, asked.before_message_id.is_empty()) {
            (0, true) => None,
            (ms, false) => Some((
                ms,
                Uuid::from_slice(&asked.before_message_id)
                    .map_err(|_| Error::Invalid(MALFORMED.into()))?,
            )),
            (_, true) => return Err(Error::Invalid(MALFORMED.into())),
        };
        let limit = match asked.limit {
            0 => s::SAVED_PAGE_DEFAULT,
            n => n.min(s::SAVED_PAGE_MAX),
        };
        // One more than the page says whether there are more.
        let mut rows = self
            .messaging
            .saved(principal, asked.done, before, i64::from(limit) + 1)
            .await
            .map_err(unavailable)?;
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        let mut channels: Vec<Uuid> = rows.iter().map(|r| r.channel).collect();
        channels.sort_unstable();
        channels.dedup();
        let seen = self.can_see(principal, &channels).await?;
        let visible: std::collections::HashSet<Uuid> = channels
            .into_iter()
            .zip(seen)
            .filter_map(|(c, ok)| ok.then_some(c))
            .collect();
        rows.retain(|r| visible.contains(&r.channel));
        let wanted: Vec<(Uuid, Uuid)> = rows.iter().map(|r| (r.channel, r.message)).collect();
        let stored = self.messaging.quoted(&wanted).await.map_err(unavailable)?;
        let mut opened = self.open_all(stored).await?;
        self.mark_mine(principal, &mut opened).await?;
        let mut opened: std::collections::HashMap<Vec<u8>, contract::ChatMessage> =
            opened.into_iter().map(|m| (m.id.clone(), m)).collect();
        let entries = rows
            .iter()
            .map(|r| s::SavedEntry {
                item: Some(item_of(r)),
                message: opened.remove(&bytes(r.message)),
            })
            .collect();
        Ok(s::SavedItems { entries, more })
    }
}

#[cfg(test)]
#[path = "saved_tests.rs"]
mod tests;
