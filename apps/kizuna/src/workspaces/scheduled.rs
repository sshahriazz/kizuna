//! Scheduled messages (slice 7.5; docs/02 §9.31, docs/03 §5.5): written
//! now, sent later by a durable job, once, even across restarts.
//!
//! - **Scheduling** needs post in the channel (`CANNOT_SCHEDULE`, the same
//!   for no channel). The body is checked as a send's, then sealed with
//!   the key the message will have (the author's in the workspace; a DM:
//!   their own) under `scheduled_aad`, and kept with its job
//!   ([`SEND_SCHEDULED`], args the id only), in one transaction. Nothing of
//!   the body is in the job or in the clear.
//! - **At its time** the job ([`Workspaces::send_scheduled`]) opens it and
//!   sends it through the send path as its author: checked again (without
//!   post by then it fails, `FAILED_NO_POST`), and claimed in the send's
//!   transaction, so a repeated, rescued or concurrent run finds it sent
//!   and writes nothing. OpenBao or the database down: the job tries
//!   again; on its last try it fails (`FAILED_GAVE_UP`).
//! - **The sweep** ([`SWEEP_SCHEDULED`], every 5 minutes) fails
//!   (`FAILED_GAVE_UP`) each one past its time whose job no longer waits or
//!   runs: discarded when its leases ran out on its last attempt, or by an
//!   operator. So none stays scheduled for ever, and its author is told.
//! - **Reschedule and cancel** are its author's, while it waits; each
//!   moves or ends the job in the same transaction. One being sent just
//!   now can't be moved or cancelled (`NOT_SCHEDULED`).
//! - **After the commit** the caller tells the author's other sessions;
//!   when it is sent or fails, all of them, and the message is delivered
//!   as any.

use std::time::Duration;

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging::{self as contract, Message as _, scheduled as sch};
use kizuna_module_crypto::Owner;
use kizuna_module_jobs::{Cron, Kind, New};
use kizuna_module_messaging::{Messaging, NewScheduled, Scheduled, ScheduledStatus, scheduled_aad};
use uuid::Uuid;

use super::messages::{CANT_READ_NOW, NOT_SET_UP, bytes};
use super::send::{Posted, Sent, Via, key_error};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// The job that sends one: args `{"scheduled": id}`, unique key the id.
pub const SEND_SCHEDULED: Kind = Kind {
    name: "messaging.send_scheduled",
    queue: "default",
    max_attempts: 8,
    timeout: Duration::from_secs(60),
    priority: 0,
};

/// The sweep: fails waiting messages whose job gave up (no arguments).
pub const SWEEP_SCHEDULED: Kind = Kind {
    name: "messaging.sweep_scheduled",
    queue: "default",
    max_attempts: 1,
    timeout: Duration::from_secs(60),
    priority: 0,
};

/// The sweep's cron entry: every 5 minutes.
pub const SWEEP_SCHEDULED_CRON: Cron = Cron {
    name: "messaging.sweep_scheduled",
    every: Duration::from_secs(300),
    kind: SWEEP_SCHEDULED,
};

/// The sweep looks only at messages this far past their time: a job that
/// is fine has claimed its message well before.
const SWEEP_GRACE_MS: i64 = 60_000;
/// At most this many a sweep (the next one takes the rest).
const SWEEP_BATCH: i64 = 200;

/// What a scheduled message's job did.
#[derive(Debug, Clone, PartialEq)]
pub enum Ran {
    /// Nothing to do: sent, cancelled or failed before (a repeat).
    Nothing,
    /// Sent now: deliver the message, and tell the author.
    Sent {
        posted: Box<Posted>,
        author: Uuid,
        event: sch::ScheduledUpdated,
    },
    /// Failed for good now: tell the author.
    Failed {
        author: Uuid,
        event: sch::ScheduledUpdated,
    },
}

/// The job's arguments: the id only.
#[must_use]
pub fn job_args(id: Uuid) -> String {
    serde_json::json!({ "scheduled": id.to_string() }).to_string()
}

/// The id in the job's arguments; `None` when they aren't one of these.
#[must_use]
pub fn job_id_of(args: &str) -> Option<Uuid> {
    let v: serde_json::Value = serde_json::from_str(args).ok()?;
    v.get("scheduled")?.as_str()?.parse().ok()
}

fn status_of(s: ScheduledStatus) -> sch::ScheduledStatus {
    match s {
        ScheduledStatus::Scheduled => sch::ScheduledStatus::Scheduled,
        ScheduledStatus::Sent => sch::ScheduledStatus::Sent,
        ScheduledStatus::Cancelled => sch::ScheduledStatus::Cancelled,
        ScheduledStatus::Failed => sch::ScheduledStatus::Failed,
    }
}

/// `s` as the contract carries it, with its body if opened.
fn shown(s: &Scheduled, body: Option<contract::Body>) -> sch::ScheduledMessage {
    sch::ScheduledMessage {
        id: bytes(s.id),
        channel_id: bytes(s.channel),
        body,
        send_at_ms: s.send_at_ms,
        status: status_of(s.status).into(),
        message_id: s.message.map(bytes).unwrap_or_default(),
        failure: s.failure.clone().unwrap_or_default(),
        created_at_ms: s.created_at_ms,
    }
}

fn updated(s: &Scheduled, body: Option<contract::Body>) -> sch::ScheduledUpdated {
    sch::ScheduledUpdated {
        scheduled: Some(shown(s, body)),
    }
}

fn id_of(raw: &[u8]) -> Result<Uuid, Error> {
    Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))
}

fn not_waiting() -> Error {
    Error::NotFound(sch::NOT_SCHEDULED.into())
}

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl Workspaces {
    /// Keeps `asked` to be sent at its time as `principal`'s message.
    ///
    /// # Errors
    /// `Invalid` for a bad body, id or time (`BAD_SEND_AT`), or one too
    /// many waiting (`TOO_MANY_SCHEDULED`); `Forbidden`
    /// (`CANNOT_SCHEDULE`) without post or for no such channel; `Down` when
    /// it can't be sealed now; `Unavailable` when a module fails.
    pub async fn schedule_message(
        &self,
        principal: Uuid,
        asked: &sch::ScheduleMessage,
    ) -> Result<sch::ScheduledUpdated, Error> {
        let channel = id_of(&asked.channel_id)?;
        let body = contract::formatting::checked(asked.body.as_ref(), false)
            .map_err(|why| Error::Invalid(why.into()))?;
        contract::mentions(&body.text).map_err(|why| Error::Invalid(why.into()))?;
        let send_at =
            sch::send_at(asked.send_at_ms, now_ms()).map_err(|why| Error::Invalid(why.into()))?;
        let Some(workspace) = self
            .may_in(principal, channel, ChannelPermission::Post)
            .await?
        else {
            return Err(Error::Forbidden(sch::CANNOT_SCHEDULE));
        };
        // A forum takes posts only (9.5); a post can't be scheduled.
        self.check_forum(channel, false)?;
        let keys = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(NOT_SET_UP, "no [openbao] transit_key".into()))?;
        // The key the message will have; got ready before the transaction.
        let owner = workspace.map_or(Owner::Personal(principal), |workspace| Owner::Author {
            workspace,
            principal,
        });
        let key = keys.prepare(owner).await.map_err(key_error)?;
        let id = Uuid::now_v7();
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let key = keys.settle(&mut tx, key).await.map_err(key_error)?;
        let sealed = key
            .seal(
                &body.encode_to_vec(),
                &scheduled_aad(id, principal, channel, key.id()),
            )
            .map_err(unavailable)?;
        let job = kizuna_module_jobs::enqueue_in(
            &mut tx,
            &New::of(SEND_SCHEDULED)
                .args(job_args(id))
                .at_ms(send_at)
                .unique(id.to_string()),
        )
        .await
        .map_err(unavailable)?
        .ok_or_else(|| unavailable("a new scheduled message's job already existed"))?;
        let kept = Messaging::schedule(
            &mut tx,
            &NewScheduled {
                id,
                author: principal,
                channel,
                key_id: key.id(),
                body_ct: &sealed.ciphertext,
                body_nonce: &sealed.nonce,
                send_at_ms: send_at,
                job_id: job.id,
                max: sch::SCHEDULED_MAX,
            },
        )
        .await
        .map_err(|e| match e {
            kizuna_module_messaging::Error::TooManyScheduled => {
                Error::Invalid(sch::TOO_MANY_SCHEDULED.into())
            }
            other => unavailable(other),
        })?;
        tx.commit().await.map_err(unavailable)?;
        Ok(updated(&kept, Some(body)))
    }

    /// Moves `principal`'s waiting message to another time.
    ///
    /// # Errors
    /// `Invalid` for a bad id or time; `NotFound` (`NOT_SCHEDULED`) if it
    /// isn't theirs or isn't waiting (or is being sent now); `Unavailable`
    /// when a module fails.
    pub async fn reschedule_message(
        &self,
        principal: Uuid,
        asked: &sch::RescheduleMessage,
    ) -> Result<sch::ScheduledUpdated, Error> {
        let id = id_of(&asked.id)?;
        let send_at =
            sch::send_at(asked.send_at_ms, now_ms()).map_err(|why| Error::Invalid(why.into()))?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let moved = Messaging::reschedule(&mut tx, (id, principal), send_at)
            .await
            .map_err(unavailable)?
            .ok_or_else(not_waiting)?;
        // A job running now is sending it: too late to move.
        if !kizuna_module_jobs::reschedule_in(
            &mut tx,
            SEND_SCHEDULED.name,
            &id.to_string(),
            send_at,
        )
        .await
        .map_err(unavailable)?
        {
            return Err(not_waiting());
        }
        tx.commit().await.map_err(unavailable)?;
        let body = self.open_scheduled(&moved).await.unwrap_or_default();
        Ok(updated(&moved, body))
    }

    /// Cancels `principal`'s waiting message.
    ///
    /// # Errors
    /// `Invalid` for a bad id; `NotFound` (`NOT_SCHEDULED`) if it isn't
    /// theirs or isn't waiting; `Unavailable` when a module fails.
    pub async fn cancel_scheduled_message(
        &self,
        principal: Uuid,
        asked: &sch::CancelScheduledMessage,
    ) -> Result<sch::ScheduledUpdated, Error> {
        let id = id_of(&asked.id)?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let ended = Messaging::end_scheduled(
            &mut tx,
            (id, Some(principal)),
            ScheduledStatus::Cancelled,
            None,
        )
        .await
        .map_err(unavailable)?
        .ok_or_else(not_waiting)?;
        kizuna_module_jobs::cancel_in(&mut tx, SEND_SCHEDULED.name, &id.to_string())
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        let body = self.open_scheduled(&ended).await.unwrap_or_default();
        Ok(updated(&ended, body))
    }

    /// `principal`'s messages waiting to be sent, soonest first, opened.
    ///
    /// # Errors
    /// `Down` when keys can't be had; `Unavailable` when a module fails.
    pub async fn fetch_scheduled(&self, principal: Uuid) -> Result<sch::ScheduledMessages, Error> {
        let waiting = self
            .messaging
            .waiting(principal, sch::SCHEDULED_MAX)
            .await
            .map_err(unavailable)?;
        let mut out = Vec::with_capacity(waiting.len());
        for s in &waiting {
            // Keys are cached after the first: one person's few keys.
            out.push(shown(s, self.open_scheduled(s).await?));
        }
        Ok(sch::ScheduledMessages { scheduled: out })
    }

    /// `s`'s body opened; `None` when its key is gone or it doesn't open
    /// (logged).
    ///
    /// # Errors
    /// `Down` when keys can't be had now; `Unavailable` when crypto fails.
    pub(super) async fn open_scheduled(
        &self,
        s: &Scheduled,
    ) -> Result<Option<contract::Body>, Error> {
        if s.body_ct.is_empty() {
            return Ok(None);
        }
        let vault = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(CANT_READ_NOW, "no [openbao] transit_key".into()))?;
        let keys = vault.load(&[s.key_id]).await.map_err(|e| match e {
            kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_READ_NOW, why),
            other => unavailable(other),
        })?;
        let aad = scheduled_aad(s.id, s.author, s.channel, s.key_id);
        let body = keys
            .get(&s.key_id)
            .and_then(|k| k.open(&s.body_ct, &s.body_nonce, &aad).ok())
            .and_then(|plain| contract::Body::decode(plain.as_slice()).ok());
        if body.is_none() {
            tracing::warn!(scheduled = %s.id, "a scheduled message didn't open");
        }
        Ok(body)
    }

    /// The job of scheduled message `id`: sends it if it still waits.
    /// `last` is the job's last try: a failure that would be tried again
    /// fails it for good instead.
    ///
    /// # Errors
    /// `Down` or `Unavailable` when it should be tried again (OpenBao or
    /// the database down).
    pub async fn send_scheduled(&self, id: Uuid, last: bool) -> Result<Ran, Error> {
        let Some(s) = self.messaging.scheduled(id).await.map_err(unavailable)? else {
            return Ok(Ran::Nothing);
        };
        if s.status != ScheduledStatus::Scheduled {
            return Ok(Ran::Nothing);
        }
        let body = match self.open_scheduled(&s).await {
            Ok(Some(body)) => body,
            // Its key is gone (or it was altered): it can never be sent.
            Ok(None) => return self.fail_scheduled(&s, sch::FAILED_GAVE_UP).await,
            Err(e) if last => {
                tracing::warn!(scheduled = %id, error = %e, "a scheduled message gave up");
                return self.fail_scheduled(&s, sch::FAILED_GAVE_UP).await;
            }
            Err(e) => return Err(e),
        };
        let asked = contract::SendMessage {
            channel_id: bytes(s.channel),
            body: Some(body.clone()),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        };
        match self
            .send_via(s.author, &asked, Via::Scheduled(id), None)
            .await
        {
            Ok(Sent::New(posted)) => {
                let message = Uuid::from_slice(&posted.message.id).ok();
                let sent = Scheduled {
                    status: ScheduledStatus::Sent,
                    message,
                    ..s
                };
                Ok(Ran::Sent {
                    author: sent.author,
                    event: updated(&sent, Some(body)),
                    posted,
                })
            }
            // Without a key there is nothing to replay; never here.
            Ok(Sent::Again(_) | Sent::Held(_)) => Ok(Ran::Nothing),
            Err(Error::NotFound(why)) if why == sch::NOT_SCHEDULED => Ok(Ran::Nothing),
            Err(Error::Forbidden(_)) => self.fail_scheduled(&s, sch::FAILED_NO_POST).await,
            Err(Error::Invalid(_) | Error::NotFound(_)) => {
                self.fail_scheduled(&s, sch::FAILED_GAVE_UP).await
            }
            Err(e) if last => {
                tracing::warn!(scheduled = %id, error = %e, "a scheduled message gave up");
                self.fail_scheduled(&s, sch::FAILED_GAVE_UP).await
            }
            Err(e) => Err(e),
        }
    }

    /// The sweep: fails each message past its time (by a minute) whose
    /// job no longer waits or runs, and says whom to tell what. A message
    /// whose job sends it meanwhile is sent, not failed (the end is
    /// guarded by its status).
    ///
    /// # Errors
    /// `Unavailable`: the database failed (the next sweep tries again).
    pub async fn sweep_scheduled(&self) -> Result<Vec<(Uuid, sch::ScheduledUpdated)>, Error> {
        let due = self
            .messaging
            .overdue_scheduled(now_ms() - SWEEP_GRACE_MS, SWEEP_BATCH)
            .await
            .map_err(unavailable)?;
        if due.is_empty() {
            return Ok(Vec::new());
        }
        let jobs: Vec<Uuid> = due.iter().map(|s| s.job_id).collect();
        let pending = kizuna_module_jobs::pending(&self.pool, &jobs)
            .await
            .map_err(unavailable)?;
        let mut tell = Vec::new();
        for s in due.iter().filter(|s| !pending.contains(&s.job_id)) {
            if let Ran::Failed { author, event } =
                self.fail_scheduled(s, sch::FAILED_GAVE_UP).await?
            {
                tracing::warn!(scheduled = %s.id, "a scheduled message's job gave up");
                tell.push((author, event));
            }
        }
        Ok(tell)
    }

    /// Ends `s` as failed for `why`, if it still waits.
    async fn fail_scheduled(&self, s: &Scheduled, why: &str) -> Result<Ran, Error> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let ended =
            Messaging::end_scheduled(&mut tx, (s.id, None), ScheduledStatus::Failed, Some(why))
                .await
                .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(match ended {
            Some(ended) => Ran::Failed {
                author: ended.author,
                event: updated(&ended, None),
            },
            None => Ran::Nothing,
        })
    }
}

#[cfg(test)]
#[path = "scheduled_tests.rs"]
mod tests;
