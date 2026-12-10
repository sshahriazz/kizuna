//! Read state (C23), as the server keeps it: marks move positions forward
//! only, clamped to each conversation's newest message, for the ones the
//! mock person can see; a conversation never read is read up to where
//! they joined (its last message then, if any came since; else its
//! newest); direct mentions count until read past. The inbox and the
//! notification preferences are `inbox`'s; someone mentioning the person
//! is a test hook ([`MockBackend::someone_mentions_me`]).

use std::collections::HashMap;

use super::MockBackend;
use super::directory::{invalid, is_admin, sees, structure_of};
use super::messaging::new_id;
use crate::backend::readstate::check_marks;
use crate::backend::{
    Alert, AlertKind, ApiError, ChannelId, ChannelList, MessageId, MessageKind, Moment,
    Notification, NotificationKind, NotificationPrefs, PersonId, PresenceState, Push, ReadMark,
    ReadState, ReadStateCommand, ReadStatePush, ReadStateReply, WorkspaceId,
};
use crate::mock::ME_ID;

/// A conversation's state as the server stores it: a position once
/// marked (a mention counted before any mark leaves none).
#[derive(Debug, Clone, Copy, Default)]
struct Stored {
    workspace: Option<WorkspaceId>,
    last_read_seq: Option<u64>,
    last_read_message: Option<MessageId>,
    mention_count: u32,
    last_mention_seq: u64,
}

/// What the mock keeps of read state (C23).
#[derive(Debug, Clone, Default)]
pub(super) struct Reads {
    /// The mock person's stored states, by conversation.
    stored: HashMap<ChannelId, Stored>,
    /// Their notifications, oldest first.
    pub(super) inbox: Vec<Notification>,
    /// Their preferences as set: mutes (in force or not), the levels set,
    /// the schedule and the digest (`None`: never chosen).
    pub(super) prefs: NotificationPrefs,
}

/// `stored` as the contract carries it, read up to `read`.
fn state(channel: ChannelId, read: u64, stored: &Stored) -> ReadState {
    ReadState {
        channel,
        workspace: stored.workspace,
        last_read_seq: read,
        last_read_message: stored.last_read_message,
        mention_count: stored.mention_count,
        last_mention_seq: stored.last_mention_seq,
    }
}

impl MockBackend {
    /// Read state's answer to `command`.
    pub(super) fn serve_readstate(
        &mut self,
        command: &ReadStateCommand,
    ) -> Result<ReadStateReply, ApiError> {
        match command {
            ReadStateCommand::MarkRead { marks } => self.mark_read(marks),
            ReadStateCommand::FetchReadStates { workspace } => {
                Ok(self.fetch_read_states(*workspace))
            }
            ReadStateCommand::FetchNotifications(query) => Ok(self.fetch_notifications(query)),
            ReadStateCommand::SetNotificationsRead { target, read } => {
                self.set_notifications_read(target, *read)
            }
            ReadStateCommand::FetchNotificationPrefs => {
                Ok(ReadStateReply::NotificationPrefs(self.prefs_in_force()))
            }
            ReadStateCommand::SetNotificationPrefs(prefs) => self.set_notification_prefs(prefs),
        }
    }

    /// A conversation the mock person can see, with its workspace (`None`:
    /// a DM): a workspace's channel, one of their DMs, or a thread under a
    /// channel they see.
    pub(super) fn readable(&self, channel: ChannelId) -> Option<Option<WorkspaceId>> {
        if let Some((w, _, _)) = self.visible(channel) {
            return Some(Some(w.id));
        }
        if self.talk.dms.iter().any(|d| d.channel == channel) {
            return Some(None);
        }
        let thread = self.talk.threads.iter().find(|t| t.id == channel)?;
        self.readable(thread.channel)?;
        Some(thread.workspace)
    }

    /// `readstate.mark_read`, as the server: each conversation's furthest
    /// mark, clamped to its newest message (its id kept only when the mark
    /// reaches it), moved only forward; the states that moved.
    fn mark_read(&mut self, marks: &[ReadMark]) -> Result<ReadStateReply, ApiError> {
        check_marks(marks).map_err(invalid)?;
        let mut furthest: Vec<(ChannelId, Option<WorkspaceId>, u64, Option<MessageId>)> =
            Vec::new();
        for m in marks {
            let Some(workspace) = self.readable(m.channel) else {
                continue;
            };
            let Some(newest) = self.log(m.channel).last().map(|n| (n.seq, n.id)) else {
                continue;
            };
            let seq = m.seq.min(newest.0);
            let message = (m.seq >= newest.0).then_some(newest.1);
            if seq == 0 {
                continue;
            }
            match furthest.iter_mut().find(|f| f.0 == m.channel) {
                Some(f) if seq > f.2 => *f = (m.channel, workspace, seq, message),
                Some(_) => {}
                None => furthest.push((m.channel, workspace, seq, message)),
            }
        }
        let mut moved = Vec::new();
        for (channel, workspace, seq, message) in furthest {
            let s = self.reads.stored.entry(channel).or_default();
            if s.last_read_seq.is_some_and(|read| read >= seq) {
                continue;
            }
            s.workspace = s.workspace.or(workspace);
            s.last_read_seq = Some(seq);
            s.last_read_message = message;
            if s.last_mention_seq <= seq {
                s.mention_count = 0;
            }
            moved.push(state(channel, seq, s));
        }
        Ok(ReadStateReply::Marked(moved))
    }

    /// `readstate.fetch_read_states`, as the server: every channel each
    /// asked workspace's sidebar lists (a team's joined ones, a
    /// community's not hidden), the DMs when none is named, and the
    /// threads followed there.
    fn fetch_read_states(&mut self, only: Option<WorkspaceId>) -> ReadStateReply {
        let mine: Vec<_> = self
            .workspaces
            .iter()
            .filter(|w| only.is_none_or(|o| o == w.id))
            .cloned()
            .collect();
        // (channel, workspace, when they joined it)
        let mut asked: Vec<(ChannelId, Option<WorkspaceId>, i64)> = Vec::new();
        for w in &mine {
            let (admin, list) = (is_admin(w), ChannelList::default_for(w.kind));
            let structure = structure_of(&mut self.channels, &mut self.rng, w);
            asked.extend(
                structure
                    .channels
                    .iter()
                    .filter(|(c, posters)| {
                        sees(admin, *posters) && (list == ChannelList::All || c.joined) && !c.hidden
                    })
                    .map(|(c, _)| (c.id, Some(w.id), w.joined_at_ms)),
            );
        }
        if only.is_none() {
            asked.extend(
                self.talk
                    .dms
                    .iter()
                    .map(|d| (d.channel, None, d.created_at_ms)),
            );
        }
        let followed: Vec<_> = self
            .talk
            .threads
            .iter()
            .filter(|t| t.following)
            .filter(|t| match t.workspace {
                Some(ws) => mine.iter().any(|w| w.id == ws),
                None => only.is_none(),
            })
            .map(|t| (t.id, t.workspace, t.created_at_ms))
            .collect();
        asked.extend(followed);
        let states = asked
            .into_iter()
            .map(|(channel, workspace, joined)| {
                let stored = self.reads.stored.get(&channel).copied().unwrap_or(Stored {
                    workspace,
                    ..Stored::default()
                });
                let read = match stored.last_read_seq {
                    Some(seq) => seq,
                    None => self.read_at_join(channel, joined),
                };
                ReadState {
                    workspace,
                    ..state(channel, read, &stored)
                }
            })
            .collect();
        ReadStateReply::ReadStates(states)
    }

    /// Where a conversation never read is read up to: its last message
    /// when they joined (at `joined`, Unix ms) if any came since, else its
    /// newest (0: none).
    fn read_at_join(&mut self, channel: ChannelId, joined: i64) -> u64 {
        let log = self.log(channel);
        match log.last() {
            Some(newest) if newest.created_at_ms > joined => log
                .iter()
                .rev()
                .find(|m| m.created_at_ms <= joined)
                .map_or(0, |m| m.seq),
            Some(newest) => newest.seq,
            None => 0,
        }
    }

    /// Message `seq` of `channel` mentions the mock person: counted if
    /// they haven't read past it (as the server's send); the state then.
    fn count_mention(
        &mut self,
        channel: ChannelId,
        workspace: Option<WorkspaceId>,
        seq: u64,
    ) -> Option<ReadState> {
        let s = self.reads.stored.entry(channel).or_insert(Stored {
            workspace,
            ..Stored::default()
        });
        if s.last_read_seq.is_some_and(|read| read >= seq) {
            return None;
        }
        s.mention_count = s.mention_count.saturating_add(1);
        s.last_mention_seq = s.last_mention_seq.max(seq);
        Some(state(channel, s.last_read_seq.unwrap_or(0), s))
    }

    /// Whether the mock person takes an alert in `channel` now: not muted
    /// there, its level not nothing, not in do not disturb. (Their
    /// schedule's window isn't worked out here: the mock has no time
    /// zones.)
    fn takes_alerts(&self, channel: ChannelId, workspace: Option<WorkspaceId>) -> bool {
        let prefs = &self.reads.prefs;
        let me = self.people.mine();
        let dnd = me.state == PresenceState::Dnd
            && me.dnd_until_ms.is_none_or(|until| until > self.now_ms);
        !dnd && !prefs.muted_at(channel, workspace, self.now_ms)
            && prefs.level_in(channel, workspace) != crate::backend::Level::Nothing
    }

    /// Tests (C23): someone new joins one of the mock person's workspaces
    /// with its invite `code` ([`MockBackend::someone_joins`]) and
    /// mentions the person in `channel` of it, as the server delivers it:
    /// the message and head, the person's mention count, their inbox's new
    /// notification and, unless they muted it or chose do not disturb, an
    /// alert, each heard at once. Who; `None` if they couldn't join or
    /// the person can't see `channel`.
    pub fn someone_mentions_me(&mut self, code: &str, channel: ChannelId) -> Option<PersonId> {
        let who = self.someone_joins(code)?;
        let workspace = self.visible(channel).map(|(w, _, _)| w.id)?;
        let mention = kizuna_contract_messaging::mentions::user_token(ME_ID.as_bytes());
        let text = format!("Over to you, {mention}.");
        let before = self.fresh.len();
        let message = self.write(channel, who, MessageKind::Text(text.as_str().into()));
        self.deliver(&message, Some(workspace), None);
        if let Some(counted) = self.count_mention(channel, Some(workspace), message.seq) {
            self.fresh
                .push(Push::ReadState(ReadStatePush::ReadStates(vec![counted])));
        }
        let told = Notification {
            id: new_id(&mut self.rng),
            kind: NotificationKind::Mention,
            workspace: Some(workspace),
            channel,
            message: message.id,
            actor: who,
            emoji: String::new(),
            created_at_ms: self.now_ms,
            read: false,
            text,
            unreadable: false,
        };
        self.reads.inbox.push(told.clone());
        let alert = Alert {
            kind: AlertKind::Mention,
            workspace: told.workspace,
            channel: Some(channel),
            message: Some(told.message),
            seq: message.seq,
            actor: Some(who),
            emoji: String::new(),
            text: told.text.clone(),
            unreadable: false,
            notification: Some(told.id),
            created_at_ms: told.created_at_ms,
            summary: None,
            urgent: false,
        };
        self.fresh
            .push(Push::ReadState(ReadStatePush::NotificationCreated(
                Box::new(told),
            )));
        if self.takes_alerts(channel, Some(workspace)) {
            self.fresh
                .push(Push::ReadState(ReadStatePush::Alert(Box::new(alert))));
        }
        // Heard now, not with the next answer.
        for push in self.fresh.split_off(before) {
            self.pushes.push((Moment::ZERO, push));
        }
        Some(who)
    }
}
