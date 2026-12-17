//! A message just committed, as the contract carries it (slice 6.1):
//! what a send, a join's "joined" or a pin's "pinned a message" hands its
//! caller to reply with and deliver ([`published`]). Split from
//! [`super::send`].

use kizuna_contract_messaging as contract;
use kizuna_module_messaging::Mentions;
use uuid::Uuid;

use super::messages::{bytes, created_ms};
use super::send::{Content, Written};

/// A message just committed, as the contract carries it, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Posted {
    pub message: contract::ChatMessage,
    /// A reply's original, opened (7.2); `None` for a message that isn't a
    /// reply, or whose original couldn't be opened just now (the app then
    /// reads it by `reply_to_id`).
    pub quoted: Option<contract::ChatMessage>,
    pub head: contract::ChannelHeadAdvanced,
    /// None: a DM (9.1).
    pub workspace: Option<Uuid>,
    pub channel: Uuid,
    /// The people it mentions or replies to directly whose count went up
    /// (8.3), with their state now: told on every session, if they can
    /// still see the channel.
    pub mentioned: Vec<(Uuid, kizuna_contract_readstate::ReadState)>,
    /// Who was told in the inbox (13.1), and what: told live if they can
    /// still see the channel.
    pub told: Vec<(Uuid, kizuna_contract_readstate::Notification)>,
    /// Who should get an OS notification (13.2), not muted: alerted if
    /// they can still see the channel and aren't in do not disturb.
    pub alerts: Vec<(Uuid, kizuna_contract_readstate::Alert)>,
    /// A broad mention (13.3): an `@here` / `@everyone` kept (its author
    /// may mention everyone there); alerts those it reaches at delivery,
    /// as a mention ([`super::Workspaces::broad_alerts`]).
    pub broad: bool,
    /// An urgent mention (13.3): a broad one from someone who may manage
    /// the workspace; it also passes the schedule of those whose urgent
    /// bypass is on.
    pub urgent: bool,
    /// A reply in a thread (9.3): the thread's summary after it, for its
    /// channel's subscribers; its head goes only to the thread's
    /// followers.
    pub thread: Option<contract::threads::ThreadSummary>,
    /// Its copy in the thread's channel (`also_to_channel`, 9.3).
    pub also: Option<Box<Posted>>,
    /// The forum post it made (9.5), for the forum's subscribers.
    pub created: Option<kizuna_contract_conversation::forums::ThreadCreated>,
    /// Slow mode (10.4): when the sender may post here again (Unix ms; 0:
    /// no wait).
    pub next_post_at_ms: i64,
    /// The idempotency key of the send that wrote it (6.3), for its
    /// author's copy only (O7: `Message.idempotency_key` on what their
    /// sessions hear); `None` without one, and for what no command of
    /// theirs wrote (a join's, a pin's, a thread reply's copy).
    pub key: Option<Uuid>,
}

impl Posted {
    /// The sender's reply.
    #[must_use]
    pub fn sent(&self) -> contract::MessageSent {
        contract::MessageSent {
            id: self.message.id.clone(),
            seq: self.message.seq,
            created_at_ms: self.message.created_at_ms,
            channel_id: self.channel.as_bytes().to_vec(),
            next_post_at_ms: self.next_post_at_ms,
            held: false,
        }
    }
}

/// A committed message as the contract carries it (its quote, if a reply,
/// is the caller's to add, and a send's key:
/// [`super::Workspaces::send_message_once`]).
pub(super) fn published(w: Written) -> Posted {
    let created_at_ms = created_ms(w.id);
    let sent_from_thread_id = match &w.content {
        Content::Body { from_thread, .. } => from_thread.map(bytes).unwrap_or_default(),
        Content::System(_) => Vec::new(),
    };
    let (kind, body, system, reply_to_id, mentions) = match w.content {
        Content::Body {
            body,
            reply_to,
            mentions,
            ..
        } => (
            if reply_to.is_some() {
                contract::MessageKind::Reply
            } else {
                contract::MessageKind::Default
            },
            Some(body),
            None,
            reply_to.map(bytes).unwrap_or_default(),
            mentions,
        ),
        Content::System(e) => (
            contract::MessageKind::System,
            None,
            Some(e),
            Vec::new(),
            Mentions::default(),
        ),
    };
    let seq = u64::try_from(w.head.last_seq).unwrap_or(0);
    let mut message = contract::ChatMessage {
        channel_id: bytes(w.channel),
        id: bytes(w.id),
        seq,
        author_id: bytes(w.author),
        kind: kind.into(),
        body,
        system,
        created_at_ms,
        unreadable: false,
        reply_to_id,
        sent_from_thread_id,
        ..contract::ChatMessage::default()
    };
    super::mentions::set(&mut message, &mentions);
    let head = contract::ChannelHeadAdvanced {
        workspace_id: w.workspace.map(bytes).unwrap_or_default(),
        channel_id: bytes(w.channel),
        last_seq: seq,
        last_message_seq: u64::try_from(w.head.last_message_seq).unwrap_or(0),
        last_message_id: bytes(w.id),
        last_message_at_ms: created_at_ms,
        pin_count: u32::try_from(w.head.pin_count).unwrap_or(0),
    };
    Posted {
        message,
        quoted: None,
        head,
        workspace: w.workspace,
        channel: w.channel,
        mentioned: Vec::new(),
        told: Vec::new(),
        alerts: Vec::new(),
        broad: false,
        urgent: false,
        thread: None,
        also: None,
        created: None,
        next_post_at_ms: 0,
        key: None,
    }
}
