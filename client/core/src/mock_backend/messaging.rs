//! Messages: subscribing, sending, each channel's log and its history
//! pages, and the mock people's profiles.

use super::MockBackend;
use super::directory::{forbidden, invalid, is_admin, may_post, sees};
use crate::backend::{
    ApiError, Channel, ChannelHead, ChannelId, ChatMessage, CommandId, ErrorCode, History,
    HistoryAnchor, Id, MessageKind, MessagingReply, PersonId, Push, Workspace, WorkspaceId,
    messages,
};
use crate::mock::{ME_ID, nth, person_id};

impl MockBackend {
    /// A channel the mock person can see, with its workspace and whether
    /// they may post in it.
    pub(super) fn visible(&self, channel: ChannelId) -> Option<(&Workspace, &Channel, bool)> {
        self.workspaces.iter().find_map(|w| {
            let (c, posters) = self
                .channels
                .get(&w.id)?
                .channels
                .iter()
                .find(|(c, _)| c.id == channel)?;
            let admin = is_admin(w);
            sees(admin, *posters).then_some((w, c, may_post(admin, *posters)))
        })
    }

    /// Receives `channels` from now on: those the mock person can see, in
    /// the order asked, each once (as the server: the limit counts what
    /// was asked).
    pub(super) fn subscribe(&mut self, channels: &[ChannelId]) -> Result<MessagingReply, ApiError> {
        if channels.len() > messages::SUBSCRIBE_MAX {
            return Err(invalid(messages::TOO_MANY_CHANNELS));
        }
        let mut once: Vec<ChannelId> = Vec::with_capacity(channels.len());
        for c in channels {
            if !once.contains(c) {
                once.push(*c);
            }
        }
        let (seen, refused): (Vec<ChannelId>, Vec<ChannelId>) =
            once.into_iter().partition(|c| self.visible(*c).is_some());
        self.subscribed.clone_from(&seen);
        Ok(MessagingReply::Subscribed {
            channels: seen,
            refused,
        })
    }

    /// Posts `text` in `channel` as the server would: once per command id,
    /// checked, sequenced, then pushed to the subscribers with the head.
    pub(super) fn send_message(
        &mut self,
        id: CommandId,
        channel: ChannelId,
        text: &str,
    ) -> Result<MessagingReply, ApiError> {
        if let Some(reply) = self.sent.get(&id) {
            return Ok(reply.clone());
        }
        // The body first, as the server checks it: an empty one is
        // refused alike wherever it was going.
        let text = messages::body(text).map_err(invalid)?;
        let Some((w, _, may_post)) = self.visible(channel) else {
            return Err(forbidden(messages::CANNOT_POST));
        };
        if !may_post {
            return Err(forbidden(messages::CANNOT_POST));
        }
        let workspace = w.id;
        let message = self.post(workspace, channel, ME_ID, MessageKind::Text(text));
        let reply = MessagingReply::MessageSent {
            id: message.id,
            seq: message.seq,
            created_at_ms: message.created_at_ms,
        };
        self.sent.insert(id, reply.clone());
        Ok(reply)
    }

    /// Writes a message by `author` in `channel` of `workspace`: the next
    /// in the channel, pushed to the subscribers (if this connection is
    /// one) and the head to the members.
    pub(super) fn post(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        author: PersonId,
        kind: MessageKind,
    ) -> ChatMessage {
        let message = self.write(channel, author, kind);
        if self.subscribed.contains(&channel) {
            self.fresh.push(Push::MessagePosted(message.clone()));
        }
        self.fresh.push(Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: Some(workspace),
            channel_id: channel,
            last_seq: message.seq,
            last_message_seq: message.seq,
            last_message_id: Some(message.id),
            last_message_at_ms: message.created_at_ms,
        }));
        message
    }

    /// `channel`'s messages, oldest first (made with its starting history
    /// the first time they're needed).
    pub(super) fn log(&mut self, channel: ChannelId) -> &mut Vec<ChatMessage> {
        let (n, now_ms) = (self.history, self.now_ms);
        self.log
            .entry(channel)
            .or_insert_with(|| seeded(channel, n, now_ms, &mut self.rng))
    }

    /// Adds a message by `author` to `channel`'s, the next in order.
    pub(super) fn write(
        &mut self,
        channel: ChannelId,
        author: PersonId,
        kind: MessageKind,
    ) -> ChatMessage {
        let id = new_id(&mut self.rng);
        let created_at_ms = self.now_ms;
        let log = self.log(channel);
        let message = ChatMessage {
            channel_id: channel,
            id,
            seq: log.len() as u64 + 1,
            author_id: author,
            kind,
            created_at_ms,
        };
        log.push(message.clone());
        message
    }

    /// A page of `channel`'s messages, as the server reads them.
    pub(super) fn fetch_history(
        &mut self,
        channel: ChannelId,
        anchor: &HistoryAnchor,
        limit: u32,
    ) -> Result<MessagingReply, ApiError> {
        if self.visible(channel).is_none() {
            return Err(forbidden(messages::CANNOT_READ));
        }
        let max = messages::HISTORY_PAGE_MAX;
        let limit = if limit == 0 { max } else { limit.min(max) } as usize;
        let log = self.log(channel);
        let len = log.len();
        let index = |seq: u64| usize::try_from(seq).unwrap_or(usize::MAX).min(len);
        let around = |at: usize| {
            let end = (at.saturating_sub(limit / 2) + limit).min(len);
            (end.saturating_sub(limit), end)
        };
        let gone = || ApiError::new(ErrorCode::NotFound, messages::NO_SUCH_MESSAGE);
        if len == 0 && !matches!(anchor, HistoryAnchor::AroundId(_)) {
            // Nothing yet: an empty page, whatever the anchor (a message
            // id is looked for first, so that one isn't found).
            return Ok(MessagingReply::History(History {
                messages: Vec::new(),
                more_before: false,
                more_after: false,
                last_seq: 0,
            }));
        }
        // Indexes: seq n is at n - 1.
        let (lo, hi) = match anchor {
            HistoryAnchor::Latest => (len.saturating_sub(limit), len),
            HistoryAnchor::Before(seq) => {
                let end = index(seq.saturating_sub(1));
                (end.saturating_sub(limit), end)
            }
            HistoryAnchor::After(seq) => {
                let start = index(*seq);
                (start, (start + limit).min(len))
            }
            // As the server: a seq past either end is the nearest one.
            HistoryAnchor::AroundSeq(seq) => around(index((*seq).max(1)).saturating_sub(1)),
            HistoryAnchor::AroundId(id) => {
                around(log.iter().position(|m| m.id == *id).ok_or_else(gone)?)
            }
        };
        Ok(MessagingReply::History(History {
            // lo ≤ hi ≤ len by construction; empty if that ever broke.
            messages: log.get(lo..hi).unwrap_or_default().to_vec(),
            more_before: lo > 0,
            more_after: hi < len,
            last_seq: len as u64,
        }))
    }
}

/// What the mock people say in a channel's starting history.
const SAID: [&str; 8] = [
    "Morning! Picking up the release notes today.",
    "The build is green again; it was the cache.",
    "Can someone look at the new invite screen before lunch?",
    "Looks right to me. Ship it.",
    "I moved the standup to 10:30 so the late folks can join.",
    "Reminder: the dev server restarts at six.",
    "Thanks, that fixed it.",
    "Does anyone have the notes from Tuesday's call?",
];

/// `n` messages in `channel` by the mock people, seven minutes apart, the
/// last a minute before `now_ms`; their ids drawn from `rng`.
fn seeded(channel: ChannelId, n: u64, now_ms: i64, rng: &mut fastrand::Rng) -> Vec<ChatMessage> {
    const STEP: i64 = 7 * 60_000;
    let people = &crate::mock::PEOPLE[..6];
    (1..=n)
        .map(|seq| {
            let i = usize::try_from(seq).unwrap_or(0);
            let back = i64::try_from(n - seq).unwrap_or(i64::MAX / STEP);
            ChatMessage {
                channel_id: channel,
                id: new_id(rng),
                seq,
                // `nth` is `None` only for an empty list (these are fixed).
                author_id: person_id(nth(people, i).map_or(crate::mock::ME, |p| p.id)),
                kind: MessageKind::Text(nth(&SAID, i * 5).unwrap_or_default().to_owned()),
                created_at_ms: now_ms - 60_000 - back * STEP,
            }
        })
        .collect()
}

/// A new id for something the mock makes, drawn from `rng` (two draws,
/// the first the high half).
pub(super) fn new_id<T>(rng: &mut fastrand::Rng) -> Id<T> {
    let (a, b) = (rng.u64(..), rng.u64(..));
    Id::from_u128((u128::from(a) << 64) | u128::from(b))
}
