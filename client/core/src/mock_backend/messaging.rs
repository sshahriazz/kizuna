//! Messages: subscribing, sending, each channel's log and its history
//! pages, and the mock people's profiles.

use kizuna_contract_conversation::Posters;

use super::MockBackend;
use super::directory::is_admin;
use crate::backend::{
    BackendError, Channel, ChannelHead, ChatMessage, CommandId, History, HistoryAnchor,
    MessageKind, Profile, Push, Reply, Workspace, messages, profiles,
};

impl MockBackend {
    /// The next id for something the mock makes.
    pub(super) fn next_uuid(&mut self) -> String {
        uuid(&mut self.rng)
    }

    /// A channel the mock person can see, with its workspace and whether
    /// they may post in it.
    fn visible(&self, channel: &str) -> Option<(&Workspace, &Channel, bool)> {
        self.workspaces.iter().find_map(|w| {
            let (c, posters) = self
                .channels
                .get(&w.id)?
                .channels
                .iter()
                .find(|(c, _)| c.id == channel)?;
            Some((w, c, is_admin(w) || *posters == Posters::Everyone))
        })
    }

    /// Receives `channels` from now on: those the mock person can see.
    pub(super) fn subscribe(&mut self, channels: &[String]) -> Result<Reply, BackendError> {
        if channels.len() > messages::SUBSCRIBE_MAX {
            return Err(BackendError::Server(messages::TOO_MANY_CHANNELS.to_owned()));
        }
        let (seen, refused): (Vec<String>, Vec<String>) = channels
            .iter()
            .cloned()
            .partition(|c| self.visible(c).is_some());
        self.subscribed.clone_from(&seen);
        Ok(Reply::Subscribed {
            channels: seen,
            refused,
        })
    }

    /// Posts `text` in `channel` as the server would: once per command id,
    /// checked, sequenced, then pushed to the subscribers with the head.
    pub(super) fn send_message(
        &mut self,
        id: CommandId,
        channel: &str,
        text: &str,
    ) -> Result<Reply, BackendError> {
        if let Some(reply) = self.sent.get(&id) {
            return Ok(reply.clone());
        }
        let refuse = |why: &str| Err(BackendError::Server(why.to_owned()));
        let Some((w, _, may_post)) = self.visible(channel) else {
            return refuse(messages::CANNOT_POST);
        };
        if !may_post {
            return refuse(messages::CANNOT_POST);
        }
        let workspace = w.id.clone();
        let text = messages::body(text).map_err(|why| BackendError::Server(why.to_owned()))?;
        let message = self.post(&workspace, channel, MessageKind::Text(text));
        let reply = Reply::MessageSent {
            id: message.id,
            seq: message.seq,
            created_at_ms: message.created_at_ms,
        };
        self.sent.insert(id, reply.clone());
        Ok(reply)
    }

    /// Writes a message by the mock person in `channel` of `workspace`:
    /// the next in the channel, pushed to the subscribers (if this
    /// connection is one) and the head to the members.
    fn post(&mut self, workspace: &str, channel: &str, kind: MessageKind) -> ChatMessage {
        let message = self.write(channel, crate::mock::ME, kind);
        if self.subscribed.iter().any(|c| c == channel) {
            self.fresh.push(Push::MessagePosted(message.clone()));
        }
        self.fresh.push(Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: workspace.to_owned(),
            channel_id: channel.to_owned(),
            last_seq: message.seq,
            last_message_seq: message.seq,
            last_message_id: Some(message.id.clone()),
            last_message_at_ms: message.created_at_ms,
        }));
        message
    }

    /// `channel`'s messages, oldest first (made with its starting history
    /// the first time they're needed).
    fn log(&mut self, channel: &str) -> &mut Vec<ChatMessage> {
        let (n, now_ms) = (self.history, self.now_ms);
        self.log
            .entry(channel.to_owned())
            .or_insert_with(|| seeded(channel, n, now_ms, &mut self.rng))
    }

    /// Adds a message by `author` to `channel`'s, the next in order.
    pub(super) fn write(&mut self, channel: &str, author: &str, kind: MessageKind) -> ChatMessage {
        let id = self.next_uuid();
        let created_at_ms = self.now_ms;
        let log = self.log(channel);
        let message = ChatMessage {
            channel_id: channel.to_owned(),
            id,
            seq: log.len() as u64 + 1,
            author_id: author.to_owned(),
            kind,
            created_at_ms,
        };
        log.push(message.clone());
        message
    }

    /// A page of `channel`'s messages, as the server reads them.
    pub(super) fn fetch_history(
        &mut self,
        channel: &str,
        anchor: &HistoryAnchor,
        limit: u32,
    ) -> Result<Reply, BackendError> {
        if self.visible(channel).is_none() {
            return Err(BackendError::Server(messages::CANNOT_READ.to_owned()));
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
        let gone = || BackendError::Server(messages::NO_SUCH_MESSAGE.to_owned());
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
            HistoryAnchor::AroundSeq(seq) => {
                if *seq == 0 || index(*seq) < usize::try_from(*seq).unwrap_or(usize::MAX) {
                    return Err(gone());
                }
                around(index(*seq) - 1)
            }
            HistoryAnchor::AroundId(id) => {
                around(log.iter().position(|m| m.id == *id).ok_or_else(gone)?)
            }
        };
        Ok(Reply::History(History {
            // lo ≤ hi ≤ len by construction; empty if that ever broke.
            messages: log.get(lo..hi).unwrap_or_default().to_vec(),
            more_before: lo > 0,
            more_after: hi < len,
            last_seq: len as u64,
        }))
    }
}

/// The mock people asked for (each once; unknown ids left out), as the
/// server answers `identity.fetch_profiles`.
pub(super) fn fetch_profiles(ids: &[String]) -> Result<Reply, BackendError> {
    if ids.len() > profiles::PROFILES_MAX {
        return Err(BackendError::Server(profiles::TOO_MANY_PROFILES.to_owned()));
    }
    let mut out: Vec<Profile> = Vec::new();
    for id in ids {
        if out.iter().any(|p| p.id == *id) {
            continue;
        }
        if let Some(p) = crate::mock::PEOPLE.iter().find(|p| p.id == id) {
            out.push(Profile {
                id: p.id.to_owned(),
                username: p.username.to_owned(),
                display_name: p.name.to_owned(),
            });
        }
    }
    Ok(Reply::Profiles(out))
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
fn seeded(channel: &str, n: u64, now_ms: i64, rng: &mut fastrand::Rng) -> Vec<ChatMessage> {
    const STEP: i64 = 7 * 60_000;
    let people = &crate::mock::PEOPLE[..6];
    (1..=n)
        .map(|seq| {
            let i = usize::try_from(seq).unwrap_or(0);
            let back = i64::try_from(n - seq).unwrap_or(i64::MAX / STEP);
            ChatMessage {
                channel_id: channel.to_owned(),
                id: uuid(rng),
                seq,
                author_id: people
                    .get(i % people.len())
                    .map_or(crate::mock::ME, |p| p.id)
                    .to_owned(),
                kind: MessageKind::Text(
                    SAID.get((i * 5) % SAID.len())
                        .copied()
                        .unwrap_or_default()
                        .to_owned(),
                ),
                created_at_ms: now_ms - 60_000 - back * STEP,
            }
        })
        .collect()
}

/// A UUID-shaped id drawn from `rng` (the mock's own things).
pub(super) fn uuid(rng: &mut fastrand::Rng) -> String {
    // The 32 hex digits of two draws, grouped 8-4-4-4-12.
    let (a, b) = (rng.u64(..), rng.u64(..));
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xffff,
        b >> 48,
        b & 0xffff_ffff_ffff
    )
}
