//! Messages received live (slice 6.1), per channel, for the message list;
//! the channels this connection subscribes to; and each channel's head,
//! kept for unread (8.3).
//!
//! - **Live only:** a channel's messages are those that arrived since the
//!   app opened (history is 6.2), in the channel's order (`seq`), each
//!   once: the sender gets the reply and may get the push too, and the
//!   first to arrive stays (they are the same message).
//! - **Subscribing:** the open channel plus the [`RECENT`] most recently
//!   opened (at most [`messages::SUBSCRIBE_MAX`]), sent whenever that set
//!   changes and again on every signed-in connection (a reconnect, a
//!   sign-in). The server's answer is kept ([`Messages::subscribed`]); an
//!   answer to an older request is ignored.
//! - **Sending:** what was sent is kept until the reply, which makes it a
//!   message (the author is the signed-in person) and settles the send.
//! - Signing out or in forgets it all.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use kizuna_client_core::backend::{
    BackendError, ChannelHead, ChatMessage, CommandId, MessageKind, Push, Reply, messages,
};
use tokio::sync::oneshot;

/// How many recently opened channels stay subscribed besides the open one
/// (the catalog's `messaging.subscribe_channels`: an LRU of 20).
pub const RECENT: usize = 20;

/// A message on its way: what becomes of it once the server says.
pub(crate) struct Outgoing {
    pub(crate) channel: String,
    /// As it is kept (checked with [`messages::body`]).
    pub(crate) text: String,
    /// The signed-in person.
    pub(crate) author: String,
    pub(crate) done: oneshot::Sender<Result<ChatMessage, BackendError>>,
}

/// The messages store.
#[derive(Default)]
pub struct Messages {
    /// Each channel's messages, by `seq`.
    by_channel: HashMap<String, Vec<ChatMessage>>,
    heads: HashMap<String, ChannelHead>,
    /// Channels opened, most recent first (the first is open); at most
    /// [`RECENT`] + 1.
    opened: Vec<String>,
    /// What the server said this connection receives, and refused.
    subscribed: Vec<String>,
    refused: Vec<String>,
    /// The subscribe request on its way.
    subscribing: Option<CommandId>,
    sending: HashMap<CommandId, Outgoing>,
    /// New messages' ids per channel since [`Messages::take_added`].
    added: BTreeMap<String, Vec<String>>,
    /// Channels whose head moved since [`Messages::take_heads`].
    moved: BTreeSet<String>,
}

impl Messages {
    /// `channel`'s messages received so far, oldest first.
    #[must_use]
    pub fn get(&self, channel: &str) -> &[ChatMessage] {
        self.by_channel.get(channel).map_or(&[], Vec::as_slice)
    }

    /// Where `channel` is, as the server last said (since the app opened).
    #[must_use]
    pub fn head(&self, channel: &str) -> Option<&ChannelHead> {
        self.heads.get(channel)
    }

    /// The channel open now (the most recently opened).
    #[must_use]
    pub fn open(&self) -> Option<&str> {
        self.opened.first().map(String::as_str)
    }

    /// The channels to subscribe to: the open one, then the recently
    /// opened, most recent first.
    #[must_use]
    pub fn wanted(&self) -> Vec<String> {
        let mut out = self.opened.clone();
        out.truncate(messages::SUBSCRIBE_MAX);
        out
    }

    /// The channels this connection receives, as the server last said.
    #[must_use]
    pub fn subscribed(&self) -> &[String] {
        &self.subscribed
    }

    /// The channels the server wouldn't send (unknown, or not visible).
    #[must_use]
    pub fn refused(&self) -> &[String] {
        &self.refused
    }

    /// A message on its way to `channel`.
    #[must_use]
    pub fn sending_to(&self, channel: &str) -> bool {
        self.sending.values().any(|o| o.channel == channel)
    }

    /// `channel` is open now; true if the channels to subscribe to changed
    /// (not just their order).
    pub(crate) fn opened(&mut self, channel: &str) -> bool {
        let before: BTreeSet<String> = self.opened.iter().cloned().collect();
        self.opened.retain(|c| c != channel);
        self.opened.insert(0, channel.to_owned());
        self.opened.truncate(RECENT + 1);
        let after: BTreeSet<String> = self.opened.iter().cloned().collect();
        before != after
    }

    /// Subscribe request `id` is on its way (an older one is superseded).
    pub(crate) fn asked_subscribe(&mut self, id: CommandId) {
        self.subscribing = Some(id);
    }

    /// Send `id` is on its way.
    pub(crate) fn asked_send(&mut self, id: CommandId, outgoing: Outgoing) {
        self.sending.insert(id, outgoing);
    }

    /// The server's answer to command `id`.
    pub(crate) fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) {
        if self.subscribing == Some(id) {
            self.subscribing = None;
            if let Ok(Reply::Subscribed { channels, refused }) = result {
                self.subscribed.clone_from(channels);
                self.refused.clone_from(refused);
            }
            return;
        }
        let Some(out) = self.sending.remove(&id) else {
            return;
        };
        let settled = match result {
            Ok(Reply::MessageSent {
                id,
                seq,
                created_at_ms,
            }) => {
                let message = ChatMessage {
                    channel_id: out.channel,
                    id: id.clone(),
                    seq: *seq,
                    author_id: out.author,
                    kind: MessageKind::Text(out.text),
                    created_at_ms: *created_at_ms,
                };
                self.insert(message.clone());
                Ok(message)
            }
            Ok(_) => Err(BackendError::Server(
                "The server's answer wasn't understood.".to_owned(),
            )),
            Err(e) => Err(e.clone()),
        };
        // Nobody waiting any more is fine.
        let _ = out.done.send(settled);
    }

    /// Something the server pushed.
    pub(crate) fn pushed(&mut self, push: &Push) {
        match push {
            Push::MessagePosted(m) => {
                self.insert(m.clone());
            }
            Push::ChannelHeadAdvanced(head) => {
                let newer = self
                    .heads
                    .get(&head.channel_id)
                    .is_none_or(|have| head.last_seq > have.last_seq);
                if newer {
                    self.heads.insert(head.channel_id.clone(), head.clone());
                    self.moved.insert(head.channel_id.clone());
                }
            }
            Push::SessionOpened(_)
            | Push::SessionRevoked { .. }
            | Push::WorkspaceCreated(_)
            | Push::WorkspaceJoined(_)
            | Push::ChannelCreated(_)
            | Push::CategoryCreated(_) => {}
        }
    }

    /// Adds `m` in its place; false if it is here already.
    fn insert(&mut self, m: ChatMessage) -> bool {
        let list = self.by_channel.entry(m.channel_id.clone()).or_default();
        if list.iter().any(|have| have.id == m.id) {
            return false;
        }
        let at = list.partition_point(|have| (have.seq, &have.id) < (m.seq, &m.id));
        self.added
            .entry(m.channel_id.clone())
            .or_default()
            .push(m.id.clone());
        list.insert(at, m);
        true
    }

    /// The messages added since last asked, per channel (ids).
    pub(crate) fn take_added(&mut self) -> BTreeMap<String, Vec<String>> {
        std::mem::take(&mut self.added)
    }

    /// The channels whose head moved since last asked.
    pub(crate) fn take_heads(&mut self) -> BTreeSet<String> {
        std::mem::take(&mut self.moved)
    }

    /// Forgets everything but the sends on their way (signed out, or
    /// someone else signed in); the channels that had messages.
    pub(crate) fn clear(&mut self) -> Vec<String> {
        let had: Vec<String> = self.by_channel.keys().cloned().collect();
        let sending = std::mem::take(&mut self.sending);
        *self = Self {
            sending,
            ..Self::default()
        };
        had
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(channel: &str, id: &str, seq: u64) -> ChatMessage {
        ChatMessage {
            channel_id: channel.into(),
            id: id.into(),
            seq,
            author_id: "mei".into(),
            kind: MessageKind::Text(format!("message {seq}")),
            created_at_ms: 1,
        }
    }

    fn seqs(store: &Messages, channel: &str) -> Vec<u64> {
        store.get(channel).iter().map(|m| m.seq).collect()
    }

    #[test]
    fn messages_keep_the_channel_s_order_and_arrive_once() {
        let mut s = Messages::default();
        for (id, seq) in [("c", 3), ("a", 1), ("b", 2), ("c", 3)] {
            s.pushed(&Push::MessagePosted(message("general", id, seq)));
        }
        assert_eq!(seqs(&s, "general"), [1, 2, 3]);
        assert!(s.get("random").is_empty());
        let added = s.take_added();
        assert_eq!(added["general"], ["c", "a", "b"], "each once");
        assert!(s.take_added().is_empty());

        // The reply to a send, then its push: once.
        let (tx, mut rx) = oneshot::channel();
        s.asked_send(
            7,
            Outgoing {
                channel: "general".into(),
                text: "mine".into(),
                author: "me".into(),
                done: tx,
            },
        );
        assert!(s.sending_to("general"));
        s.replied(
            7,
            &Ok(Reply::MessageSent {
                id: "d".into(),
                seq: 4,
                created_at_ms: 9,
            }),
        );
        let sent = rx.try_recv().unwrap().unwrap();
        assert_eq!((sent.author_id.as_str(), sent.text()), ("me", Some("mine")));
        s.pushed(&Push::MessagePosted(message("general", "d", 4)));
        assert_eq!(seqs(&s, "general"), [1, 2, 3, 4]);
        assert_eq!(
            s.get("general")[3].author_id,
            "me",
            "the first to arrive stays"
        );
        assert!(!s.sending_to("general"));

        // A refusal settles the send with the reason; nothing is added.
        let (tx, mut rx) = oneshot::channel();
        s.asked_send(
            8,
            Outgoing {
                channel: "general".into(),
                text: "no".into(),
                author: "me".into(),
                done: tx,
            },
        );
        s.take_added();
        s.replied(8, &Err(BackendError::Server(messages::CANNOT_POST.into())));
        assert_eq!(
            rx.try_recv().unwrap(),
            Err(BackendError::Server(messages::CANNOT_POST.into()))
        );
        assert!(s.take_added().is_empty());
    }

    #[test]
    fn the_open_channel_and_the_last_twenty_are_subscribed() {
        let mut s = Messages::default();
        assert!(s.opened("c0"));
        assert!(!s.opened("c0"), "already open");
        for n in 1..=RECENT {
            assert!(s.opened(&format!("c{n}")));
        }
        assert_eq!(s.wanted().len(), RECENT + 1);
        assert!(s.wanted().len() <= messages::SUBSCRIBE_MAX);
        // Back to one already wanted: the order changes, the set doesn't.
        assert!(!s.opened("c0"));
        assert_eq!(s.open(), Some("c0"));
        // A new one pushes out the least recently opened (c1).
        assert!(s.opened("new"));
        let wanted = s.wanted();
        assert_eq!(wanted.len(), RECENT + 1);
        assert_eq!(&wanted[..2], ["new", "c0"]);
        assert!(!wanted.contains(&"c1".to_owned()));
    }

    #[test]
    fn the_latest_subscribe_answer_and_head_win() {
        let mut s = Messages::default();
        s.asked_subscribe(1);
        s.asked_subscribe(2);
        let answer = |channels: &[&str]| {
            Ok(Reply::Subscribed {
                channels: channels.iter().map(|c| (*c).to_owned()).collect(),
                refused: vec!["gone".into()],
            })
        };
        s.replied(1, &answer(&["old"]));
        assert!(s.subscribed().is_empty(), "superseded");
        s.replied(2, &answer(&["general"]));
        assert_eq!(
            (s.subscribed(), s.refused()),
            (&["general".to_owned()][..], &["gone".to_owned()][..])
        );

        let head = |seq: u64| ChannelHead {
            workspace_id: "w".into(),
            channel_id: "general".into(),
            last_seq: seq,
            last_message_seq: seq,
            last_message_id: Some(format!("m{seq}")),
            last_message_at_ms: 1,
        };
        s.pushed(&Push::ChannelHeadAdvanced(head(5)));
        s.pushed(&Push::ChannelHeadAdvanced(head(4)));
        assert_eq!(s.head("general").map(|h| h.last_seq), Some(5), "never back");
        assert_eq!(s.take_heads().into_iter().collect::<Vec<_>>(), ["general"]);

        s.pushed(&Push::MessagePosted(message("general", "a", 1)));
        s.opened("general");
        assert_eq!(s.clear(), ["general"]);
        assert!(s.get("general").is_empty() && s.head("general").is_none());
        assert!(s.wanted().is_empty() && s.subscribed().is_empty());
    }
}
