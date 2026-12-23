//! What the server pushes about messages: new ones (with the original a
//! reply quotes), each channel's head, changes to loaded ones (edits,
//! deletes, reactions, pins, link cards, threads), applied in place, and a
//! moderator's decision on a message of yours held for review.

use kizuna_client_core::backend::{
    ChannelHead, ChannelId, ChatMessage, LinkCards, MessageId, PersonId, PinChange, Push,
    ReactionChange, ThreadStart, ThreadSummary,
};

use super::{MessageKey, Messages};

impl Messages {
    /// Something the server pushed.
    pub fn pushed(&mut self, push: &Push) {
        match push {
            Push::MessagePosted(m, quoted) => {
                if let Some(original) = quoted {
                    self.authors.extend(original.people());
                    self.quoted.insert(original.id, (**original).clone());
                }
                self.live((**m).clone());
            }
            Push::ChannelHeadAdvanced(head) => self.head_advanced(head),
            Push::MessageEdited(now) => self.edited(now),
            Push::MessageDeleted(gone) => self.deleted(gone.channel, gone.message),
            Push::ReactionAdded(change) => self.reaction(change, true),
            Push::ReactionRemoved(change) => self.reaction(change, false),
            Push::MessagePinned(change) => self.pin_changed(change, true),
            Push::MessageUnpinned(change) => self.pin_changed(change, false),
            Push::ThreadStarted(start) => self.thread_started(start),
            Push::ThreadUpdated(summary) => self.thread_updated(summary),
            Push::LinkCardsUpdated(cards) => self.cards(cards),
            Push::HeldMessageUpdated(held) => self.held_decided(held),
            Push::SessionOpened(_)
            | Push::SessionRevoked { .. }
            | Push::PreferencesUpdated(_)
            | Push::WorkspaceCreated(_)
            | Push::LayoutUpdated(_)
            | Push::ProfileUpdated(_)
            | Push::PresenceChanged(_)
            | Push::WorkspaceUpdated(_)
            | Push::WorkspacesReordered(_)
            | Push::MemberLeft(_)
            | Push::InviteReceived(_)
            | Push::WorkspaceJoined(_)
            | Push::ChannelCreated(_)
            | Push::CategoryCreated(_)
            | Push::ChannelUpdated(_)
            | Push::ChannelArchived(_)
            | Push::ChannelJoined(_)
            | Push::ChannelLeft(_)
            | Push::ChannelHidden(_)
            | Push::DmUpdated(_)
            | Push::DmLeft { .. }
            | Push::ThreadFollowing(_)
            | Push::ForumPostCreated(_)
            | Push::ForumPostUpdated(_)
            | Push::ForumTagsUpdated(_)
            | Push::SavedUpdated(_)
            | Push::ScheduledUpdated(_)
            | Push::TypingStarted(_)
            | Push::DraftUpdated(_)
            | Push::ReadState(_)
            | Push::Access(_)
            | Push::Compliance(_) => {}
        }
    }

    /// A message that just arrived (pushed, or the reply to a send): added
    /// while the window reaches the newest (or before its first page),
    /// otherwise counted as unseen. A gap behind it waits: events can
    /// arrive out of order, so it is noted at once and asked for only if
    /// still open a moment later (`gaps`; the engine's `GAP_GRACE`, O1).
    pub(super) fn live(&mut self, m: ChatMessage) {
        let channel = m.channel_id;
        let Some(w) = self.windows.get_mut(&channel) else {
            return;
        };
        w.last_seq = w.last_seq.max(m.seq);
        if w.loaded && !w.at_latest {
            if m.seq > w.hi {
                w.unseen += 1;
                self.changed.entry(channel).or_default();
            }
            return;
        }
        let id = m.id;
        let people: Vec<PersonId> = m.people().collect();
        if !w.insert(m) {
            return;
        }
        w.absorb();
        self.authors.extend(people);
        self.changed
            .entry(channel)
            .or_default()
            .push(MessageKey::Server(id));
    }

    pub(super) fn head_advanced(&mut self, head: &ChannelHead) {
        let newer = self
            .heads
            .get(&head.channel_id)
            .is_none_or(|have| head.last_seq > have.last_seq);
        if newer {
            self.heads.insert(head.channel_id, head.clone());
            self.moved.insert(head.channel_id);
        }
        if let Some(w) = self.windows.get_mut(&head.channel_id) {
            w.last_seq = w.last_seq.max(head.last_seq);
        }
    }

    /// Message `message` of `channel`, if loaded, changed by `change`: in
    /// its window, and its copy kept as an original (a reply's quote, a
    /// thread's root fetched on its own) too, so a root over its replies
    /// shows its reactions, edits and pins as they come. True if either
    /// was (their readers show the change).
    pub(super) fn amend(
        &mut self,
        channel: ChannelId,
        message: MessageId,
        change: impl Fn(&mut ChatMessage),
    ) -> bool {
        let kept = self.quoted.get_mut(&message).map(&change).is_some();
        let shown = self
            .windows
            .get_mut(&channel)
            .and_then(|w| w.messages.iter_mut().find(|m| m.id == message))
            .map(&change)
            .is_some();
        if kept || shown {
            self.changed.entry(channel).or_default();
        }
        kept || shown
    }

    /// A change to `channel` took `seq`: no message will come there.
    pub(super) fn covered(&mut self, channel: ChannelId, seq: u64) {
        if let Some(w) = self.windows.get_mut(&channel) {
            w.covered(seq);
        }
    }

    /// The message as it is now (its reactions' "me" as they were: events
    /// don't say).
    fn edited(&mut self, now: &ChatMessage) {
        let replace = |have: &mut ChatMessage| {
            let mine: Vec<String> = have
                .reactions
                .iter()
                .filter(|r| r.me)
                .map(|r| r.emoji.clone())
                .collect();
            *have = now.clone();
            for r in &mut have.reactions {
                r.me = mine.contains(&r.emoji);
            }
        };
        if self.amend(now.channel_id, now.id, replace) {
            // An edit can mention someone new: their name is wanted too.
            self.authors.extend(now.people());
        }
    }

    /// Deleted: its tombstone keeps its place.
    pub(super) fn deleted(&mut self, channel: ChannelId, message: MessageId) {
        self.amend(channel, message, ChatMessage::delete);
    }

    /// A reaction added (`added`) or taken back: the count now, and "me"
    /// when the signed-in person is who changed it.
    fn reaction(&mut self, change: &ReactionChange, added: bool) {
        let me = (self.me == Some(change.person)).then_some(added);
        self.amend(change.channel, change.message, |m| {
            m.set_reaction(&change.emoji, change.count, me);
        });
    }

    /// Pinned (`pinned`) or unpinned: the message says so, the channel's
    /// head counts it, and the change's seq is accounted for.
    pub(super) fn pin_changed(&mut self, change: &PinChange, pinned: bool) {
        self.amend(change.channel, change.message, |m| m.pinned = pinned);
        self.pin_count_now(change.channel, change.pin_count);
        self.covered(change.channel, change.seq);
    }

    /// `channel` has `count` pins now (its head, if known).
    pub(super) fn pin_count_now(&mut self, channel: ChannelId, count: u32) {
        if let Some(head) = self.heads.get_mut(&channel)
            && head.pin_count != count
        {
            head.pin_count = count;
            self.moved.insert(channel);
        }
    }

    /// A thread was made under a message: the message has it, with no
    /// replies yet.
    fn thread_started(&mut self, start: &ThreadStart) {
        self.amend(start.channel, start.message, |m| {
            m.thread = Some(start.thread)
        });
        self.threads
            .entry(start.message)
            .or_insert_with(|| ThreadSummary {
                thread: start.thread,
                channel: start.channel,
                root: start.message,
                reply_count: 0,
                last_reply_at_ms: 0,
                recent_authors: Vec::new(),
                last_message_seq: 0,
            });
        self.changed.entry(start.channel).or_default();
        self.covered(start.channel, start.seq);
    }

    /// A reply moved a thread on: its summary now.
    fn thread_updated(&mut self, summary: &ThreadSummary) {
        self.authors.extend(summary.recent_authors.iter().copied());
        self.amend(summary.channel, summary.root, |m| {
            m.thread = Some(summary.thread);
        });
        self.threads.insert(summary.root, summary.clone());
        self.changed.entry(summary.channel).or_default();
    }

    /// A message's link cards, all of them now.
    fn cards(&mut self, cards: &LinkCards) {
        self.amend(cards.channel, cards.message, |m| {
            m.link_cards.clone_from(&cards.cards);
        });
        self.covered(cards.channel, cards.seq);
    }
}
