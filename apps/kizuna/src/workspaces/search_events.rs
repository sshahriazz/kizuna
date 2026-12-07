//! Messaging's domain event (slice 12.2; docs/03 §9): every message
//! posted, edited, deleted, pinned, unpinned or given link cards writes a
//! `messaging.message_changed` event to the outbox in the same
//! transaction, so a rolled-back change has none and a committed one is
//! never missed. The relay (2.5) takes it to `EVT_MESSAGING`; the search
//! indexer reads it.
//!
//! The event carries ids and the change's channel seq only (data class
//! internal): whoever reads it reads the message as it is now.

use kizuna_contract_events::{
    self as events, DataClass, EventEnvelope, Message as _, MessageChange, MessageChanged,
};
use kizuna_module_infra::{NewEvent, Outbox};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Error, unavailable};

/// The envelope's `type`.
pub const MESSAGE_CHANGED_TYPE: &str = "messaging.message_changed";

/// One change to a message.
#[derive(Debug, Clone, Copy)]
pub(super) struct Changed {
    pub workspace: Option<Uuid>,
    /// The channel its row is in (a thread's id for a thread message).
    pub channel: Uuid,
    pub message: Uuid,
    /// The change's channel seq.
    pub seq: i64,
    pub change: MessageChange,
    /// Who changed it (a delete or link cards: its author).
    pub actor: Uuid,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The event's envelope.
pub(super) fn envelope(id: Uuid, c: &Changed) -> EventEnvelope {
    let ws = c
        .workspace
        .map(|w| w.as_bytes().to_vec())
        .unwrap_or_default();
    EventEnvelope {
        event_id: id.as_bytes().to_vec(),
        r#type: MESSAGE_CHANGED_TYPE.into(),
        version: 1,
        occurred_at_ms: now_ms(),
        context: "messaging".into(),
        aggregate_id: c.channel.as_bytes().to_vec(),
        workspace_id: ws.clone(),
        actor_id: c.actor.as_bytes().to_vec(),
        data_class: DataClass::Internal.into(),
        payload: MessageChanged {
            channel_id: c.channel.as_bytes().to_vec(),
            message_id: c.message.as_bytes().to_vec(),
            seq: c.seq,
            change: c.change.into(),
            workspace_id: ws,
        }
        .encode_to_vec(),
        aggregate_seq: u64::try_from(c.seq).unwrap_or(0),
        ..EventEnvelope::default()
    }
}

/// Writes `c`'s event in the caller's transaction.
///
/// # Errors
/// `Unavailable` when the database fails.
pub(super) async fn message_changed(conn: &mut PgConnection, c: Changed) -> Result<(), Error> {
    let id = Uuid::now_v7();
    let payload = envelope(id, &c).encode_to_vec();
    let subject = events::messaging_subject(c.channel.as_bytes(), events::MESSAGE_CHANGED);
    Outbox::record_in(
        conn,
        &[NewEvent {
            id,
            aggregate: c.channel,
            aggregate_seq: Some(c.seq),
            subject: &subject,
            payload: &payload,
        }],
    )
    .await
    .map_err(unavailable)
}
