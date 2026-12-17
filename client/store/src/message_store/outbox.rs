//! Your messages on their way (slice 6.3): shown at once by a local id,
//! sending or queued; the reply makes each the real message, a refusal
//! keeps it failed for Retry or discarding. Its own message arriving
//! first (pushed, or in a page: the engine knows it by the send's key,
//! O7) makes it that message too, whatever its answer
//! ([`Messages::delivered`]). One held for review (10.4) waits until a
//! moderator decides: approved, it arrives as a message; rejected, it
//! stays with why until discarded. Each carries its words' render form,
//! built once when it is written (F-C31), which becomes the message's
//! when it lands. The engine keeps them across quitting (O4) and shows
//! them again ([`Messages::not_sent`] for those that can't go by
//! themselves).

use std::fmt;

use kizuna_client_core::backend::{
    BackendError, Body, ChannelId, ChatMessage, CommandId, HeldId, HeldMessage, HeldStatus,
    MessageId, MessageKind, MessagingReply, PersonId, Reply, SendOptions,
};

use super::Messages;

/// Where a message of yours is on its way to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// On its way: the server hasn't answered yet.
    Sending,
    /// Written while not connected: it goes out once the connection is
    /// back.
    Queued,
    /// The server couldn't take it (why, in its words): Retry, or discard.
    Failed(BackendError),
    /// The server holds it for review (a workspace's word filter, 10.4):
    /// nobody sees it until a moderator approves it.
    Held(HeldId),
    /// A moderator rejected it (why, if they said): discard it.
    Rejected(String),
}

/// A message of yours not in the channel yet: on its way, or failed (the
/// catalog's `Outbox`, one entry: its command, whose id is the idempotency
/// key, and its delivery).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    /// Its id here until the server gives it one; never a server id.
    pub local_id: LocalId,
    pub channel: ChannelId,
    /// As it is sent ([`Body::text`], checked with
    /// [`messages::body`](kizuna_client_core::backend::messages::body)),
    /// with its render form built once, when it was written (F-C31).
    pub body: Body,
    /// A reply, a thread copy or a new forum post (C22).
    pub options: SendOptions,
    /// The signed-in person.
    pub author: PersonId,
    /// When it was written (ms since the epoch).
    pub written_at_ms: i64,
    pub delivery: Delivery,
    /// The command carrying it: its id is the idempotency key, so Retry
    /// goes under it again. `None` while it waits to be sent
    /// ([`Messages::asked_waiting_send`]).
    pub(super) command: Option<CommandId>,
}

impl Outgoing {
    /// The command carrying it: Retry sends it again under this id (its
    /// idempotency key). `None` while it waits to be sent.
    #[must_use]
    pub fn command_id(&self) -> Option<CommandId> {
        self.command
    }
}

/// The id of a message of yours until the server gives it one: unique for
/// the run, never sent. Shown as "local-3" ([`LOCAL_PREFIX`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalId(pub(super) u64);

/// What a local id is shown with ([`LocalId`]'s `Display`).
pub const LOCAL_PREFIX: &str = "local-";

impl fmt::Display for LocalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{LOCAL_PREFIX}{}", self.0)
    }
}

/// What a message in the list is known by: your local id while it is on
/// its way (or failed), the server's id once it is in the channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MessageKey {
    Local(LocalId),
    Server(MessageId),
}

/// "Your message couldn't be sent. Retry from its actions." (heard once
/// when sends fail; not for going too fast, which says "Slow down").
pub const NOT_SENT: &str = "Your message couldn't be sent. Retry from its actions.";

impl Messages {
    /// A message of yours on its way to `channel` (sending or queued).
    #[must_use]
    pub fn sending_to(&self, channel: ChannelId) -> bool {
        self.outbox.iter().any(|o| {
            o.channel == channel && matches!(o.delivery, Delivery::Sending | Delivery::Queued)
        })
    }

    /// Your messages in `channel` the server doesn't have yet (on their
    /// way, or failed), in the order written.
    pub fn outgoing(&self, channel: ChannelId) -> impl Iterator<Item = &Outgoing> {
        self.outbox.iter().filter(move |o| o.channel == channel)
    }

    /// Your message `local_id` while the server doesn't have it.
    #[must_use]
    pub fn outgoing_message(&self, local_id: LocalId) -> Option<&Outgoing> {
        self.outbox.iter().find(|o| o.local_id == local_id)
    }

    /// `author` sent `text` (checked) to `channel` as command `command`;
    /// its local id. It shows at once, as arrived live.
    pub fn asked_send(
        &mut self,
        command: CommandId,
        channel: ChannelId,
        text: String,
        author: PersonId,
        written_at_ms: i64,
    ) -> LocalId {
        let options = SendOptions::default();
        self.asked_send_with(Some(command), channel, text, options, author, written_at_ms)
    }

    /// As [`Messages::asked_send`] (or, with no command yet,
    /// [`Messages::asked_waiting_send`]) for a send with `options` (C22):
    /// a reply, a thread reply also sent to the channel, a new forum post,
    /// files, or formatted words (shown formatted: `text` is their
    /// [`kizuna_client_core::backend::Formatted::text`]).
    pub fn asked_send_with(
        &mut self,
        command: Option<CommandId>,
        channel: ChannelId,
        text: String,
        options: SendOptions,
        author: PersonId,
        written_at_ms: i64,
    ) -> LocalId {
        self.last_local += 1;
        let local_id = LocalId(self.last_local);
        // Formatted words show formatted (F-C31); their text is the same.
        let body = match &options.formatted {
            Some(formatted) => formatted.body(),
            None => Body::plain(text),
        };
        self.outbox.push(Outgoing {
            local_id,
            channel,
            body,
            options,
            author,
            written_at_ms,
            delivery: Delivery::Sending,
            command,
        });
        self.changed
            .entry(channel)
            .or_default()
            .push(MessageKey::Local(local_id));
        local_id
    }

    /// Your message `local_id`, kept from an earlier run of the app (O4)
    /// and shown again ([`Messages::asked_send_with`] with no command),
    /// can't go by itself: it shows failed with `why`, for Retry or
    /// discarding. False if it isn't one waiting.
    pub fn not_sent(&mut self, local_id: LocalId, why: BackendError) -> bool {
        let Some(o) = self
            .outbox
            .iter_mut()
            .find(|o| o.local_id == local_id && o.command.is_none())
        else {
            return false;
        };
        o.delivery = Delivery::Failed(why);
        self.changed.entry(o.channel).or_default();
        true
    }

    /// Every message of yours the server doesn't have yet (on its way,
    /// failed, held or rejected), in the order written: what the engine
    /// keeps across quitting (O4).
    #[must_use]
    pub fn all_outgoing(&self) -> &[Outgoing] {
        &self.outbox
    }

    /// `author` wrote `text` (checked) to `channel`, and it waits to be
    /// sent (behind "Slow down", or an earlier send to the channel that
    /// failed): it shows at once, sending, as arrived live; its local id.
    /// [`Messages::sent_as`] names its command once it goes.
    pub fn asked_waiting_send(
        &mut self,
        channel: ChannelId,
        text: String,
        author: PersonId,
        written_at_ms: i64,
    ) -> LocalId {
        let options = SendOptions::default();
        self.asked_send_with(None, channel, text, options, author, written_at_ms)
    }

    /// Your message `local_id`, waiting, went as command `command`; false
    /// if it isn't one waiting.
    pub fn sent_as(&mut self, local_id: LocalId, command: CommandId) -> bool {
        let Some(o) = self
            .outbox
            .iter_mut()
            .find(|o| o.local_id == local_id && o.command.is_none())
        else {
            return false;
        };
        o.command = Some(command);
        true
    }

    /// Command `command` waits for the connection: a send of yours shows
    /// queued.
    pub fn queued(&mut self, command: CommandId) {
        if let Some(o) = self
            .outbox
            .iter_mut()
            .find(|o| o.command == Some(command) && o.delivery == Delivery::Sending)
        {
            o.delivery = Delivery::Queued;
            self.changed.entry(o.channel).or_default();
        }
    }

    /// Connected: what waited goes out now.
    pub fn connected(&mut self) {
        for o in &mut self.outbox {
            if o.delivery == Delivery::Queued {
                o.delivery = Delivery::Sending;
                self.changed.entry(o.channel).or_default();
            }
        }
    }

    /// Retry: failed message `local_id` goes again, under its command (the
    /// same idempotency key); it shows sending, and is handed back for the
    /// caller to send again ([`Outgoing::command_id`], its channel and
    /// body), or `None` if it isn't a failed one. The command itself is the
    /// caller's to build (the engine's `requests`).
    pub fn retry(&mut self, local_id: LocalId) -> Option<&Outgoing> {
        let o = self
            .outbox
            .iter_mut()
            .find(|o| o.local_id == local_id && matches!(o.delivery, Delivery::Failed(_)))?;
        o.delivery = Delivery::Sending;
        self.changed.entry(o.channel).or_default();
        Some(o)
    }

    /// Discards failed (or rejected) message `local_id`, never sent; false
    /// if it isn't one.
    pub fn discard(&mut self, local_id: LocalId) -> bool {
        let Some(at) = self.outbox.iter().position(|o| {
            o.local_id == local_id
                && matches!(o.delivery, Delivery::Failed(_) | Delivery::Rejected(_))
        }) else {
            return false;
        };
        let o = self.outbox.remove(at);
        self.changed.entry(o.channel).or_default();
        true
    }

    /// Your message `local_id` is message `id`, which arrived pushed or
    /// in a page before its answer, or with none to come (every answer
    /// lost): the engine knew it by the key its send went with (O7). It
    /// leaves the outbox (sending, queued or failed: "Not sent" goes too)
    /// as if its answer had come; the message itself shows as it arrived,
    /// and the answer, if one comes, finds nothing. False if it isn't one
    /// on its way or failed (one held waits for review).
    pub fn delivered(&mut self, local_id: LocalId, id: MessageId) -> bool {
        let Some(at) = self.outbox.iter().position(|o| {
            o.local_id == local_id
                && matches!(
                    o.delivery,
                    Delivery::Sending | Delivery::Queued | Delivery::Failed(_)
                )
        }) else {
            return false;
        };
        let out = self.outbox.remove(at);
        self.sent.push((out.channel, out.local_id, id));
        self.changed.entry(out.channel).or_default();
        true
    }

    /// Sends that reached the server since last asked: (channel, local
    /// id, the message's id).
    pub fn take_sent(&mut self) -> Vec<(ChannelId, LocalId, MessageId)> {
        std::mem::take(&mut self.sent)
    }

    /// Why sends failed since last asked.
    pub fn take_failed(&mut self) -> Vec<BackendError> {
        std::mem::take(&mut self.failed)
    }

    /// The answer to command `id`, if it carried a message of yours on
    /// its way (one already failed waits for Retry).
    pub(super) fn send_answered(&mut self, id: CommandId, result: &Result<Reply, BackendError>) {
        let Some(at) = self.outbox.iter().position(|o| {
            o.command == Some(id) && matches!(o.delivery, Delivery::Sending | Delivery::Queued)
        }) else {
            return;
        };
        let why = match result {
            Ok(Reply::Messaging(MessagingReply::MessageSent {
                id,
                seq,
                created_at_ms,
                channel,
                next_post_at_ms: _,
            })) => {
                let out = self.outbox.remove(at);
                self.sent.push((out.channel, out.local_id, *id));
                // Shown in its place now (its push, if it came first,
                // already is: kept once). A new forum post's is in the
                // post (`channel`), not the forum.
                self.changed.entry(out.channel).or_default();
                let mut m = ChatMessage::new(
                    *channel,
                    *id,
                    *seq,
                    out.author,
                    // The form built when it was written, shared.
                    MessageKind::Text(out.body),
                    *created_at_ms,
                );
                m.reply_to = out.options.reply_to;
                self.live(m);
                return;
            }
            Ok(Reply::Messaging(MessagingReply::MessageHeld { id, .. })) => {
                if let Some(o) = self.outbox.get_mut(at) {
                    o.delivery = Delivery::Held(*id);
                    self.changed.entry(o.channel).or_default();
                }
                return;
            }
            Ok(_) => BackendError::NotUnderstood,
            Err(e) => e.clone(),
        };
        // `at` was found above and nothing was removed on this path.
        if let Some(o) = self.outbox.get_mut(at) {
            o.delivery = Delivery::Failed(why.clone());
            self.changed.entry(o.channel).or_default();
        }
        self.failed.push(why);
    }

    /// A moderator decided on a message held for review: approved, it
    /// arrives as a message (pushed) and leaves the outbox; rejected, it
    /// stays with why until discarded.
    pub(super) fn held_decided(&mut self, held: &HeldMessage) {
        let Some(at) = self
            .outbox
            .iter()
            .position(|o| o.delivery == Delivery::Held(held.id))
        else {
            return;
        };
        let channel = match held.status {
            HeldStatus::Pending => return,
            HeldStatus::Approved => self.outbox.remove(at).channel,
            HeldStatus::Rejected => match self.outbox.get_mut(at) {
                Some(o) => {
                    o.delivery = Delivery::Rejected(held.reason.clone());
                    o.channel
                }
                None => return,
            },
        };
        self.changed.entry(channel).or_default();
    }
}
