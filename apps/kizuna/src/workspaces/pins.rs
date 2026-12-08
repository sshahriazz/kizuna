//! Pins (slice 7.5; docs/02 §9.31, docs/03 §5.5): messages kept at hand
//! in a channel's pins panel.
//!
//! - **Who may:** pin and unpin need `pin` in the channel (members by
//!   default, as in the mock; the participants of a DM); listing needs
//!   `see`. No channel and no permission get the same answer
//!   (`CANNOT_PIN`, `CANNOT_READ`).
//! - **One transaction** ([`Messaging::pin`]): the message row locked, the
//!   pin, the message's flag, the head's `pin_count` and the channel's
//!   next seq with its event, so resync carries it. At most `PINS_MAX` a
//!   channel. Doing it twice changes nothing and takes no seq.
//! - **"pinned a message":** a pin also posts the system message
//!   (`SystemEvent.pinned`) by the pinner in the same transaction, sealed
//!   with the workspace's key (a DM: the pinner's own), and the pinner has
//!   read it. Without a key just now (OpenBao down and not cached) the pin
//!   goes ahead without it (logged), as a join's "joined" does.
//! - **After the commit** the caller delivers [`PinUpdate`]: the change to
//!   the channel's subscribers who may see it now, and the system message
//!   as any message.
//!
//! [`Messaging::pin`]: kizuna_module_messaging::Messaging::pin

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging::{self as contract, pins as p};
use kizuna_module_crypto::{Owner, Prepared};
use kizuna_module_messaging::Messaging;
use sqlx::PgConnection;
use uuid::Uuid;

use super::messages::bytes;
use super::send::{Content, Posted, published, write};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// A pin or unpin just committed, for delivery.
#[derive(Debug, Clone, PartialEq)]
pub struct PinUpdate {
    /// None: a DM.
    pub workspace: Option<Uuid>,
    pub channel: Uuid,
    pub pinned: bool,
    pub event: contract::pins::PinChanged,
    /// "pinned a message", delivered as any message (a pin only, when it
    /// could be sealed).
    pub posted: Option<Box<Posted>>,
}

/// What `(channel_id, message_id)` name.
fn named(channel_id: &[u8], message_id: &[u8]) -> Result<(Uuid, Uuid), Error> {
    let channel = Uuid::from_slice(channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
    let message = Uuid::from_slice(message_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
    Ok((channel, message))
}

impl Workspaces {
    /// Pins `asked`'s message for everyone in its channel.
    ///
    /// # Errors
    /// As [`Workspaces::pin`].
    pub async fn pin_message(
        &self,
        principal: Uuid,
        asked: &p::PinMessage,
    ) -> Result<(p::Pinned, Option<PinUpdate>), Error> {
        let at = named(&asked.channel_id, &asked.message_id)?;
        self.pin(principal, at, true).await
    }

    /// Unpins `asked`'s message.
    ///
    /// # Errors
    /// As [`Workspaces::pin`].
    pub async fn unpin_message(
        &self,
        principal: Uuid,
        asked: &p::UnpinMessage,
    ) -> Result<(p::Pinned, Option<PinUpdate>), Error> {
        let at = named(&asked.channel_id, &asked.message_id)?;
        self.pin(principal, at, false).await
    }

    /// Pins (`pin`) or unpins: the reply, and what to deliver if it changed
    /// anything.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or a pin past `PINS_MAX`
    /// (`TOO_MANY_PINS`); `Forbidden` (`CANNOT_PIN`) without the permission
    /// or for no such channel; `NotFound` (`NO_SUCH_MESSAGE`) for a message
    /// not in the channel (or deleted); `Unavailable` when a module fails.
    async fn pin(
        &self,
        principal: Uuid,
        (channel, message): (Uuid, Uuid),
        pin: bool,
    ) -> Result<(p::Pinned, Option<PinUpdate>), Error> {
        let Some(workspace) = self
            .may_in(principal, channel, ChannelPermission::Pin)
            .await?
        else {
            return Err(Error::Forbidden(p::CANNOT_PIN));
        };
        // Before the transaction: OpenBao is never waited on with a
        // connection held.
        let key = if pin {
            self.system_key(workspace, principal).await
        } else {
            None
        };
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let done = Messaging::pin(&mut tx, (channel, message), principal, pin, p::PINS_MAX)
            .await
            .map_err(|e| match e {
                kizuna_module_messaging::Error::NoSuchMessage => {
                    Error::NotFound(contract::NO_SUCH_MESSAGE.into())
                }
                kizuna_module_messaging::Error::TooManyPins => {
                    Error::Invalid(p::TOO_MANY_PINS.into())
                }
                other => unavailable(other),
            })?;
        let Some(done) = done else {
            return Ok((p::Pinned::default(), None));
        };
        super::search_events::message_changed(
            &mut tx,
            super::search_events::Changed {
                workspace: done.workspace,
                channel,
                message,
                seq: done.seq,
                change: if pin {
                    kizuna_contract_events::MessageChange::Pinned
                } else {
                    kizuna_contract_events::MessageChange::Unpinned
                },
                actor: principal,
            },
        )
        .await?;
        let posted = match key {
            Some(key) => {
                self.write_pinned(&mut tx, key, (workspace, channel, message), principal)
                    .await?
            }
            None => None,
        };
        tx.commit().await.map_err(unavailable)?;
        self.relay.committed();
        let seq = u64::try_from(done.seq).unwrap_or(0);
        let pin_count = u32::try_from(done.pin_count).unwrap_or(0);
        let update = PinUpdate {
            workspace: done.workspace,
            channel,
            pinned: pin,
            event: p::PinChanged {
                channel_id: bytes(channel),
                message_id: bytes(message),
                principal_id: bytes(principal),
                pin_count,
                seq,
            },
            posted,
        };
        let reply = p::Pinned {
            changed: true,
            seq,
            pin_count,
        };
        Ok((reply, Some(update)))
    }

    /// The key a system message in `workspace`'s channel is sealed with
    /// (the workspace's; a DM: `principal`'s own), if it can be had now;
    /// `None` (logged) when not.
    async fn system_key(&self, workspace: Option<Uuid>, principal: Uuid) -> Option<Prepared> {
        let Some(keys) = &self.keys else {
            tracing::warn!("no data keys: pinning without a message");
            return None;
        };
        let owner = workspace.map_or(Owner::Personal(principal), Owner::Workspace);
        match keys.prepare(owner).await {
            Ok(key) => Some(key),
            Err(e) => {
                tracing::warn!(error = %e, "no data key: pinning without a message");
                None
            }
        }
    }

    /// In the pin's transaction: "pinned a message" by `pinner`, read by
    /// them already; `None` (logged) when the key can't be settled now.
    ///
    /// # Errors
    /// `Unavailable` when the database fails (the pin fails with it).
    async fn write_pinned(
        &self,
        conn: &mut PgConnection,
        key: Prepared,
        (workspace, channel, message): (Option<Uuid>, Uuid, Uuid),
        pinner: Uuid,
    ) -> Result<Option<Box<Posted>>, Error> {
        let Some(keys) = &self.keys else {
            return Ok(None);
        };
        let event = contract::SystemEvent {
            event: Some(contract::system_event::Event::Pinned(
                contract::SystemPinned {
                    message_id: bytes(message),
                },
            )),
        };
        let id = Uuid::now_v7();
        let written = match write(
            keys,
            conn,
            key,
            (workspace, channel, id),
            pinner,
            Content::System(event),
        )
        .await
        {
            Ok(written) => written,
            Err(Error::Down(_, why)) => {
                tracing::warn!(%channel, error = %why, "OpenBao down: pinned without a message");
                return Ok(None);
            }
            Err(e) => return Err(e),
        };
        let (seq, id) = written.at();
        kizuna_module_readstate::ReadStates::mark_in(
            conn,
            pinner,
            &[kizuna_module_readstate::Mark {
                channel,
                workspace,
                seq,
                message_id: Some(id),
            }],
        )
        .await
        .map_err(unavailable)?;
        Ok(Some(Box::new(published(written))))
    }

    /// `asked`'s channel's pins, newest pin first, each with its message
    /// opened for `principal`.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`CANNOT_READ`) without
    /// see or for no such channel; `Down` when keys can't be had;
    /// `Unavailable` when a module fails.
    pub async fn fetch_pins(
        &self,
        principal: Uuid,
        asked: &p::FetchPins,
    ) -> Result<p::Pins, Error> {
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        if self
            .may_in(principal, channel, ChannelPermission::View)
            .await?
            .is_none()
        {
            return Err(Error::Forbidden(contract::CANNOT_READ));
        }
        let stored = self
            .messaging
            .pins(channel, i64::from(p::PINS_MAX))
            .await
            .map_err(unavailable)?;
        let by: Vec<(Uuid, i64)> = stored
            .iter()
            .map(|s| (s.pinned_by, s.pinned_at_ms))
            .collect();
        let mut opened = self
            .open_all(stored.into_iter().map(|s| s.message).collect())
            .await?;
        self.mark_mine(principal, &mut opened).await?;
        Ok(p::Pins {
            pins: opened
                .into_iter()
                .zip(by)
                .map(|(message, (pinned_by, pinned_at_ms))| p::Pin {
                    message: Some(message),
                    pinned_by: bytes(pinned_by),
                    pinned_at_ms,
                })
                .collect(),
        })
    }
}

#[cfg(test)]
#[path = "pins_tests.rs"]
mod tests;
