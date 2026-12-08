//! The email digest (slice 13.4; docs/02 §9.51): never, daily or weekly,
//! at 08:00 in the person's time zone, of what is new and unread since the
//! last one: mentions and replies to them, and direct messages.
//!
//! - **Due** ([`DIGESTS_DUE`], every 10 minutes): one durable job per
//!   person due ([`EMAIL_DIGEST`]), keyed by the person; its arguments are
//!   the person and the time it was due, never anything they were sent.
//! - **The job** ([`Workspaces::send_digest`]) gathers when it runs: the
//!   inbox's unread mentions and replies told since the last digest, in
//!   channels the person can still see, and the DMs with unread messages
//!   that came since. Nothing new: nothing sent. It names who and where
//!   ([`super::digest_text`]); message text never goes in mail.
//! - **To** the verified address the identity server has, asked for at
//!   send time; none (or no identity server to ask): nothing sent.
//! - **Done once:** the schedule moves on after the mail went (a failed
//!   send is retried by the job); a job for a time no longer due does
//!   nothing. A crash between sending and moving on sends it again on
//!   the retry (never lost), as the same message: its `Message-ID` is
//!   fixed by the person and the time it was due ([`digest_message_id`]),
//!   so mailboxes that collapse repeats show it once.
//! - **Unsubscribe:** a signed link in every mail ([`crate::mail`]).

use std::collections::HashMap;
use std::time::Duration;

use aws_lc_rs::digest;
use kizuna_contract_readstate as contract;
use kizuna_module_jobs::{Cron, Kind, New, enqueue_in};
use kizuna_module_readstate::{Digest, Due};
use uuid::Uuid;

use super::digest_text::{DmLine, Gathered, MentionLine, compose};
use super::{Error, Workspaces, unavailable};
use crate::mail::Outgoing;

/// Enqueues the digests due (no arguments).
pub const DIGESTS_DUE: Kind = Kind {
    name: "notifications.digests_due",
    queue: "default",
    max_attempts: 1,
    timeout: Duration::from_secs(60),
    priority: 0,
};

/// Every 10 minutes.
pub const DIGESTS_DUE_CRON: Cron = Cron {
    name: "notifications.digests_due",
    every: Duration::from_secs(600),
    kind: DIGESTS_DUE,
};

/// One person's digest: args `{"principal": id, "due_ms": n}`, unique key
/// the person (one at a time).
pub const EMAIL_DIGEST: Kind = Kind {
    name: "notifications.email_digest",
    queue: "default",
    max_attempts: 6,
    timeout: Duration::from_secs(60),
    priority: 0,
};

/// Digests enqueued per run (the next run takes the rest).
const DUE_BATCH: i64 = 500;
/// The most mentions a digest reads.
const MENTIONS_MAX: i64 = 100;

/// What a digest job did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Digested {
    Sent,
    /// Nothing new since the last one.
    NothingNew,
    /// No verified address to send to (or no identity server to ask).
    NoAddress,
    /// Not due at that time any more (done, moved or turned off).
    NotDue,
    /// No mail configured.
    Off,
}

/// The person and due time in a digest job's arguments.
#[must_use]
pub fn digest_job_of(args: &str) -> Option<(Uuid, i64)> {
    let v: serde_json::Value = serde_json::from_str(args).ok()?;
    Some((
        v.get("principal")?.as_str()?.parse().ok()?,
        v.get("due_ms")?.as_i64()?,
    ))
}

/// The left part of the `Message-ID` of `principal`'s digest due at
/// `due_ms`: the same for every try of it, different for every other
/// (a hash, so the person's id isn't spelled out in a header).
#[must_use]
pub fn digest_message_id(principal: Uuid, due_ms: i64) -> String {
    let mut ctx = digest::Context::new(&digest::SHA256);
    ctx.update(b"kizuna.digest.message-id.v1\0");
    ctx.update(principal.as_bytes());
    ctx.update(&due_ms.to_be_bytes());
    let hash = ctx.finish();
    let hex: String = hash.as_ref()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("digest.{hex}")
}

impl Workspaces {
    /// Enqueues a job for each digest due now (none without mail).
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn queue_digests(&self) -> Result<usize, Error> {
        if self.mail.is_none() {
            return Ok(0);
        }
        let due = self
            .readstate
            .due_digests(DUE_BATCH)
            .await
            .map_err(unavailable)?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let mut queued = 0;
        for (principal, due_ms) in due {
            let args = serde_json::json!({ "principal": principal.to_string(), "due_ms": due_ms });
            let job = New::of(EMAIL_DIGEST)
                .args(args.to_string())
                .unique(format!("digest:{principal}"));
            if enqueue_in(&mut tx, &job)
                .await
                .map_err(unavailable)?
                .is_some()
            {
                queued += 1;
            }
        }
        tx.commit().await.map_err(unavailable)?;
        Ok(queued)
    }

    /// Sends `principal`'s digest due at `due_ms`, if it still is, and
    /// moves their schedule on.
    ///
    /// # Errors
    /// `Unavailable`: a module, the identity server or the relay failed
    /// (the job tries again; nothing moved on).
    pub async fn send_digest(&self, principal: Uuid, due_ms: i64) -> Result<Digested, Error> {
        let Some(mail) = &self.mail else {
            return Ok(Digested::Off);
        };
        let Some(due) = self
            .readstate
            .digest_due(principal, due_ms)
            .await
            .map_err(unavailable)?
        else {
            return Ok(Digested::NotDue);
        };
        let gathered = self.gather(principal, due).await?;
        let result = if gathered.is_empty() {
            Digested::NothingNew
        } else {
            match self
                .identity
                .emails(&[principal])
                .await
                .map_err(unavailable)?
            {
                Some(mut found) => match found.remove(&principal) {
                    Some(to) => {
                        let link = mail.links.unsubscribe_url(principal);
                        let (subject, text) = compose(&gathered, &link);
                        let outgoing = Outgoing {
                            to,
                            subject,
                            text,
                            unsubscribe: Some(link),
                            message_id: Some(digest_message_id(principal, due_ms)),
                        };
                        mail.mailer
                            .send(&outgoing)
                            .await
                            .map_err(Error::Unavailable)?;
                        Digested::Sent
                    }
                    None => Digested::NoAddress,
                },
                None => {
                    tracing::warn!("no identity server to ask for addresses: digest not sent");
                    Digested::NoAddress
                }
            }
        };
        self.readstate
            .digest_done(principal, due_ms)
            .await
            .map_err(unavailable)?;
        Ok(result)
    }

    /// What is new and unread for `principal` since `due.since_ms`.
    async fn gather(&self, principal: Uuid, due: Due) -> Result<Gathered, Error> {
        let mentions = self
            .readstate
            .unread_since(principal, due.since_ms, MENTIONS_MAX)
            .await
            .map_err(unavailable)?;
        let mut channels: Vec<Uuid> = mentions.iter().map(|m| m.channel).collect();
        channels.sort_unstable();
        channels.dedup();
        let seen = self.can_see(principal, &channels).await?;
        let visible: Vec<Uuid> = channels
            .iter()
            .zip(seen)
            .filter_map(|(c, ok)| ok.then_some(*c))
            .collect();
        let mentions: Vec<_> = mentions
            .into_iter()
            .filter(|m| visible.contains(&m.channel))
            .collect();
        let dms = self.unread_dms(principal, (due.since_ms, i64::MAX)).await?;

        // Names: people, channels, workspaces.
        let mut people: Vec<Uuid> = mentions.iter().map(|m| m.actor).collect();
        people.push(principal);
        people.extend(dms.iter().flat_map(|(d, _)| d.others.iter().copied()));
        people.sort_unstable();
        people.dedup();
        let (profiles, channel_names, workspaces) = tokio::join!(
            self.identity.store().profiles(&people),
            self.conversation.names(&visible),
            self.directory.my_workspaces(principal),
        );
        let names: HashMap<Uuid, String> = profiles
            .map_err(unavailable)?
            .into_iter()
            .filter_map(|p| Some((Uuid::from_slice(&p.principal_id).ok()?, p.display_name)))
            .collect();
        let channel_names = channel_names.map_err(unavailable)?;
        let workspace_names: HashMap<Uuid, String> = workspaces
            .map_err(unavailable)?
            .into_iter()
            .map(|w| (w.id, w.name))
            .collect();
        let name_of = |p: &Uuid| names.get(p).cloned().unwrap_or_else(|| "Someone".into());
        Ok(Gathered {
            name: name_of(&principal),
            every: due.every,
            mentions: mentions
                .iter()
                .map(|m| {
                    let place = match (channel_names.get(&m.channel), m.workspace) {
                        (Some(c), Some(w)) => match workspace_names.get(&w) {
                            Some(w) => format!("#{c} ({w})"),
                            None => format!("#{c}"),
                        },
                        (Some(c), None) => format!("#{c}"),
                        (None, _) => "a direct message".to_owned(),
                    };
                    MentionLine {
                        actor: name_of(&m.actor),
                        place,
                        reply: m.reply,
                    }
                })
                .collect(),
            dms: dms
                .iter()
                .map(|(d, unread)| DmLine {
                    with: d.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| {
                        d.others.iter().map(&name_of).collect::<Vec<_>>().join(", ")
                    }),
                    unread: *unread,
                })
                .collect(),
        })
    }

    /// `principal`'s DMs with unread messages, the newest of which came
    /// after `since_ms` and before `until_ms`, with how many are unread.
    pub(super) async fn unread_dms(
        &self,
        principal: Uuid,
        (since_ms, until_ms): (i64, i64),
    ) -> Result<Vec<(kizuna_module_conversation::Dm, i64)>, Error> {
        let dms = self
            .conversation
            .dms_of(principal)
            .await
            .map_err(unavailable)?;
        let ids: Vec<Uuid> = dms.iter().map(|d| d.channel).collect();
        let (heads, stored) = tokio::join!(
            self.messaging.unread_heads(&ids),
            self.readstate.states(principal, &ids),
        );
        let newest: HashMap<Uuid, super::unread::Newest> = heads
            .map_err(unavailable)?
            .into_iter()
            .map(|h| (h.channel_id, (h.last_message_seq, h.last_message_id)))
            .collect();
        let stored = stored
            .map_err(unavailable)?
            .into_iter()
            .map(|s| (s.channel_id, s))
            .collect();
        let joined: Vec<(Uuid, i64)> = dms.iter().map(|d| (d.channel, d.joined_at_ms)).collect();
        let read = self.read_positions(&joined, &newest, &stored).await?;
        Ok(dms
            .into_iter()
            .filter_map(|d| {
                let (head, last) = *newest.get(&d.channel)?;
                let unread = head - read.get(&d.channel).copied().unwrap_or(head);
                let at = last.map(super::messages::created_ms)?;
                let fresh = at > since_ms && at < until_ms;
                (unread > 0 && fresh).then_some((d, unread))
            })
            .collect())
    }

    /// Whether `token` is a digest unsubscribe token this server signed.
    #[must_use]
    pub fn digest_token_ok(&self, token: &str) -> bool {
        self.mail
            .as_ref()
            .and_then(|m| m.links.verify(token))
            .is_some()
    }

    /// Turns the digest off for whoever `token` names; their preferences
    /// after, to tell their sessions. `None`: not a token this server
    /// signed.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn unsubscribe_digest(
        &self,
        token: &str,
    ) -> Result<Option<(Uuid, contract::NotificationPrefs)>, Error> {
        let Some(principal) = self.mail.as_ref().and_then(|m| m.links.verify(token)) else {
            return Ok(None);
        };
        self.readstate
            .set_digest(principal, Digest::Never, super::notify_levels::UTC)
            .await
            .map_err(unavailable)?;
        tracing::info!(%principal, "email digest unsubscribed by link");
        Ok(Some((
            principal,
            self.fetch_notification_prefs(principal).await?,
        )))
    }
}

#[cfg(test)]
#[path = "digest_tests.rs"]
mod tests;
