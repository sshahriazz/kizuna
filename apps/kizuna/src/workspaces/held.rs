//! Held messages (slice 10.4; `messaging.fetch_held_messages`,
//! `messaging.review_held_message`): what automod's word filter kept back.
//!
//! - **Held:** sealed with the author's data key as a message is, under
//!   its own AAD (`held` ‖ id ‖ channel ‖ author ‖ key), in access's
//!   `held_messages`; never posted, delivered or counted. Its files stay
//!   the author's, unattached, until it is approved.
//! - **The queue:** a workspace's pending ones, oldest first, for those
//!   with `manage_messages` there; each moderator sees only those in
//!   channels they can see.
//! - **Approve:** posted through the send path as its author (post is
//!   asked again; slow mode and automod aren't), in the transaction that
//!   marks it approved, so it is posted once however many approve at once.
//! - **Reject:** its words are dropped; the decision is kept.
//! - **Logged** (10.5): either decision writes `held_message.reviewed` in
//!   the transaction that marks it.

use kizuna_contract_audit as audit;
use kizuna_contract_authz::{Capability, ChannelPermission};
use kizuna_contract_messaging::{self as contract, Message as _, held as h};
use kizuna_module_access::{HeldRow, Store};
use kizuna_module_crypto::{DataKey, Owner};
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::invites::workspace_id;
use super::messages::{CANT_READ_NOW, NOT_SET_UP, bytes, created_ms};
use super::send::{Posted, Sent, Via, key_error};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// The AAD a held message's body is sealed under.
fn held_aad(id: Uuid, channel: Uuid, author: Uuid, key: Uuid) -> Vec<u8> {
    let mut aad = Vec::with_capacity(4 + 64);
    aad.extend_from_slice(b"held");
    for part in [id, channel, author, key] {
        aad.extend_from_slice(part.as_bytes());
    }
    aad
}

/// A review's outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct Reviewed {
    /// The held message after it (the reply and the event).
    pub held: h::HeldMessage,
    /// Its author (told).
    pub author: Uuid,
    /// Approved: the message posted, for the caller to deliver.
    pub posted: Option<Box<Posted>>,
}

/// Who approves, for the send that posts it, and the log's entry for it
/// (10.5), written in the send's transaction.
pub(super) struct Approval<'a> {
    pub held: Uuid,
    pub by: Uuid,
    pub reason: Option<&'a str>,
    pub entry: Logged,
}

fn status(s: &str) -> h::HeldStatus {
    match s {
        "approved" => h::HeldStatus::Approved,
        "rejected" => h::HeldStatus::Rejected,
        _ => h::HeldStatus::Pending,
    }
}

fn to_contract(r: &HeldRow, body: Option<contract::Body>) -> h::HeldMessage {
    h::HeldMessage {
        id: bytes(r.id),
        workspace_id: bytes(r.workspace),
        channel_id: bytes(r.channel),
        author_id: bytes(r.author),
        body,
        reply_to_id: r.reply_to.map(bytes).unwrap_or_default(),
        attachment_ids: r.attachments.iter().map(|a| bytes(*a)).collect(),
        matched: r.matched.clone(),
        status: status(&r.status).into(),
        held_at_ms: created_ms(r.id),
        decided_by: r.decided_by.map(bytes).unwrap_or_default(),
        decided_at_ms: r.decided_at_ms.unwrap_or(0),
        reason: r.reason.clone().unwrap_or_default(),
        message_id: r.message_id.map(bytes).unwrap_or_default(),
    }
}

impl Workspaces {
    /// Holds `principal`'s message (it has `matched`, a listed word)
    /// instead of posting it: the answer says so.
    ///
    /// # Errors
    /// `Down` when it can't be sealed now; `Unavailable` when a module
    /// fails.
    pub(super) async fn hold(
        &self,
        principal: Uuid,
        (workspace, channel): (Uuid, Uuid),
        (body, reply_to, attachments): (&contract::Body, Option<Uuid>, &[Uuid]),
        matched: String,
    ) -> Result<Sent, Error> {
        let keys = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(NOT_SET_UP, "no [openbao] transit_key".into()))?;
        let key = keys
            .prepare(Owner::Author {
                workspace,
                principal,
            })
            .await
            .map_err(key_error)?;
        let id = Uuid::now_v7();
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let key: DataKey = keys.settle(&mut tx, key).await.map_err(key_error)?;
        let sealed = key
            .seal(
                &body.encode_to_vec(),
                &held_aad(id, channel, principal, key.id()),
            )
            .map_err(unavailable)?;
        Store::hold_in(
            &mut tx,
            &HeldRow {
                id,
                workspace,
                channel,
                author: principal,
                key_id: key.id(),
                body_ct: sealed.ciphertext,
                body_nonce: sealed.nonce.to_vec(),
                reply_to,
                attachments: attachments.to_vec(),
                matched,
                status: "pending".into(),
                decided_by: None,
                decided_at_ms: None,
                reason: None,
                message_id: None,
            },
        )
        .await
        .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        tracing::info!(%workspace, %channel, held = %id, "a message was held by automod");
        Ok(Sent::Held(contract::MessageSent {
            id: bytes(id),
            seq: 0,
            created_at_ms: created_ms(id),
            next_post_at_ms: 0,
            held: true,
            channel_id: bytes(channel),
        }))
    }

    /// `rows` with their words opened (`None` for one that doesn't open
    /// now, or was rejected).
    pub(super) async fn opened_held(&self, rows: &[HeldRow]) -> Result<Vec<h::HeldMessage>, Error> {
        let keys = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(CANT_READ_NOW, "no [openbao] transit_key".into()))?;
        let mut ids: Vec<Uuid> = rows
            .iter()
            .filter(|r| !r.body_ct.is_empty())
            .map(|r| r.key_id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let loaded = keys.load(&ids).await.map_err(|err| match err {
            kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_READ_NOW, why),
            other => unavailable(other),
        })?;
        Ok(rows
            .iter()
            .map(|r| {
                let body = loaded
                    .get(&r.key_id)
                    .filter(|_| !r.body_ct.is_empty())
                    .and_then(|k| {
                        k.open(
                            &r.body_ct,
                            &r.body_nonce,
                            &held_aad(r.id, r.channel, r.author, r.key_id),
                        )
                        .ok()
                    })
                    .and_then(|plain| contract::Body::decode(plain.as_slice()).ok());
                to_contract(r, body)
            })
            .collect())
    }

    /// A page of `asked`'s workspace's pending held messages, for a
    /// moderator: only those in channels they can see.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`NO_REVIEW`) without
    /// manage_messages; `Down` when keys can't be had now; `Unavailable`
    /// when a module fails.
    pub async fn fetch_held_messages(
        &self,
        principal: Uuid,
        asked: &h::FetchHeldMessages,
    ) -> Result<h::HeldMessages, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        if !self
            .may(principal, workspace, Capability::ManageMessages)
            .await
        {
            return Err(Error::Forbidden(h::NO_REVIEW));
        }
        let after = if asked.after_id.is_empty() {
            None
        } else {
            Some(Uuid::from_slice(&asked.after_id).map_err(|_| Error::Invalid(MALFORMED.into()))?)
        };
        let limit = match asked.limit {
            0 => h::HELD_PAGE_DEFAULT,
            n => n.min(h::HELD_PAGE_MAX),
        };
        let (rows, total) = self
            .access
            .store()
            .held_messages(workspace, after, i64::from(limit) + 1)
            .await
            .map_err(unavailable)?;
        let more = rows.len() > limit as usize;
        let mut rows = rows;
        rows.truncate(limit as usize);
        let channels: Vec<Uuid> = rows.iter().map(|r| r.channel).collect();
        let seen = self.can_see(principal, &channels).await?;
        let rows: Vec<HeldRow> = rows
            .into_iter()
            .zip(seen)
            .filter_map(|(r, s)| s.then_some(r))
            .collect();
        Ok(h::HeldMessages {
            held: self.opened_held(&rows).await?,
            more,
            total: u32::try_from(total).unwrap_or(u32::MAX),
        })
    }

    /// Approves or rejects a held message (manage_messages in its
    /// channel).
    ///
    /// # Errors
    /// `Invalid` for a malformed id, a long reason or one reviewed
    /// already; `Forbidden` (`NO_REVIEW`) without manage_messages there,
    /// or for no such held message; an approval as a send (the author may
    /// no longer post, a file no longer ready); `Unavailable` when a
    /// module fails.
    pub async fn review_held_message(
        &self,
        principal: Uuid,
        asked: &h::ReviewHeldMessage,
    ) -> Result<Reviewed, Error> {
        let id = Uuid::from_slice(&asked.id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let reason = asked.reason.trim();
        if reason.chars().count() > kizuna_contract_access::moderation::REASON_MAX {
            return Err(Error::Invalid(
                kizuna_contract_access::moderation::REASON_TOO_LONG.into(),
            ));
        }
        let reason = (!reason.is_empty()).then_some(reason);
        let row = {
            let mut conn = self.pool.acquire().await.map_err(unavailable)?;
            Store::held_one_in(&mut conn, id)
                .await
                .map_err(unavailable)?
                .ok_or(Error::Forbidden(h::NO_REVIEW))?
        };
        if self
            .may_in(principal, row.channel, ChannelPermission::ManageMessages)
            .await?
            .is_none()
        {
            return Err(Error::Forbidden(h::NO_REVIEW));
        }
        if row.status != "pending" {
            return Err(Error::Invalid(h::REVIEWED_ALREADY.into()));
        }
        let entry = Logged::new(row.workspace, principal, audit::HELD_MESSAGE_REVIEWED)
            .on(
                audit_log::PERSON,
                row.author,
                self.person_label(row.author).await,
            )
            .set("channel", "", self.channel_label(row.channel).await)
            .set(
                "decision",
                "",
                if asked.approve {
                    "approved"
                } else {
                    "rejected"
                },
            )
            .because(reason.unwrap_or_default());
        let posted = if asked.approve {
            let opened = self.opened_held(std::slice::from_ref(&row)).await?;
            let body = opened
                .into_iter()
                .next()
                .and_then(|m| m.body)
                .ok_or(Error::Down(
                    CANT_READ_NOW,
                    "a held message didn't open".into(),
                ))?;
            let send = contract::SendMessage {
                channel_id: bytes(row.channel),
                body: Some(body),
                reply_to_id: row.reply_to.map(bytes).unwrap_or_default(),
                attachment_ids: row.attachments.iter().map(|a| bytes(*a)).collect(),
                also_to_channel: false,
                new_post: None,
            };
            let approval = Approval {
                held: id,
                by: principal,
                reason,
                entry,
            };
            match self
                .send_via(row.author, &send, Via::Command(None), Some(approval))
                .await?
            {
                Sent::New(posted) => Some(posted),
                Sent::Again(_) | Sent::Held(_) => None,
            }
        } else {
            let mut tx = self.pool.begin().await.map_err(unavailable)?;
            if !Store::decide_held_in(&mut tx, id, None, reason, principal)
                .await
                .map_err(unavailable)?
            {
                return Err(Error::Invalid(h::REVIEWED_ALREADY.into()));
            }
            entry.write(&mut tx).await?;
            tx.commit().await.map_err(unavailable)?;
            None
        };
        let after = {
            let mut conn = self.pool.acquire().await.map_err(unavailable)?;
            Store::held_one_in(&mut conn, id)
                .await
                .map_err(unavailable)?
                .ok_or(Error::Forbidden(h::NO_REVIEW))?
        };
        tracing::info!(held = %id, by = %principal, approved = asked.approve, "a held message was reviewed");
        Ok(Reviewed {
            held: to_contract(&after, None),
            author: row.author,
            posted,
        })
    }
}
