//! What the mock keeps of messaging beyond the messages themselves (C22),
//! and the person's own lists as the server answers them: saved messages
//! and reminders, scheduled messages (slice 7.5) and drafts (6.4).
//!
//! The mock never sends a scheduled message or a reminder by itself (the
//! server's jobs do); tests see them as scheduled.

use std::collections::HashMap;

use kizuna_contract_conversation::forums;
use kizuna_contract_messaging::{drafts as draft_rules, scheduled as scheduled_rules};

use super::MockBackend;
use super::directory::{forbidden, invalid};
use super::messaging::new_id;
use super::sending::kept_body;
use crate::backend::messaging::limits;
use crate::backend::{
    ApiError, ChannelId, ChatMessage, Draft, DraftChange, DraftHead, DraftUpdate, ErrorCode,
    Formatted, HeldMessage, IdempotencyKey, MessageId, MessageKind, MessageRevision,
    MessagingReply, PersonId, SavedChange, SavedEntry, SavedItem, SavedPage, SavedQuery,
    SavedUpdate, ScheduledId, ScheduledMessage, ScheduledStatus, ThreadSummary, check_send_at,
    messages,
};

/// What the mock keeps besides each channel's log (C22).
#[derive(Debug, Clone, Default)]
pub(super) struct Kept {
    /// Each channel's last seq, where a change went past its newest
    /// message.
    pub(super) heads: HashMap<ChannelId, u64>,
    /// Changes to messages: (channel, the change's seq, the message).
    pub(super) changes: Vec<(ChannelId, u64, MessageId)>,
    /// Each message's earlier words, oldest first.
    pub(super) revisions: HashMap<MessageId, Vec<MessageRevision>>,
    /// Who reacted with each emoji, per message, in id order.
    pub(super) reactors: HashMap<(MessageId, String), Vec<PersonId>>,
    /// Each channel's pins, newest first: (message, by, when).
    pub(super) pins: HashMap<ChannelId, Vec<(MessageId, PersonId, i64)>>,
    /// Each thread's summary, by the thread.
    pub(super) summaries: HashMap<ChannelId, ThreadSummary>,
    /// When the mock person last posted in each channel (slow mode).
    pub(super) last_post: HashMap<ChannelId, i64>,
    pub(super) saved: Vec<SavedItem>,
    pub(super) scheduled: Vec<ScheduledMessage>,
    /// Each draft's head and updates, by its channel.
    pub(super) drafts: HashMap<ChannelId, (DraftHead, Vec<DraftUpdate>)>,
    pub(super) held: Vec<HeldMessage>,
    /// Words that hold a message for review ([`MockBackend::hold_words`]).
    pub(super) hold_words: Vec<String>,
    /// The keys the mock person's sends went with, by the message each
    /// wrote (O7: their own copies name them).
    pub(super) send_keys: HashMap<MessageId, IdempotencyKey>,
}

/// The server's words for a message that isn't there.
pub(super) fn no_message() -> ApiError {
    ApiError::new(ErrorCode::NotFound, messages::NO_SUCH_MESSAGE)
}

/// A page's size: 0 is `default`, at most `max`.
pub(super) fn page_size(limit: u32, default: u32, max: u32) -> usize {
    let limit = if limit == 0 { default } else { limit.min(max) };
    usize::try_from(limit).unwrap_or(usize::MAX)
}

impl MockBackend {
    /// `messaging.set_saved`: save (with a reminder), mark done, or
    /// unsave.
    pub(super) fn set_saved(&mut self, change: &SavedChange) -> Result<MessagingReply, ApiError> {
        let at = self
            .kept
            .saved
            .iter()
            .position(|s| s.channel == change.channel && s.message == change.message);
        if !change.saved {
            // As the server: unsaving asks nothing, and says only which.
            if let Some(at) = at {
                self.kept.saved.remove(at);
            }
            return Ok(MessagingReply::Saved(SavedUpdate {
                item: SavedItem {
                    channel: change.channel,
                    message: change.message,
                    remind_at_ms: None,
                    reminded_at_ms: None,
                    done_at_ms: None,
                    saved_at_ms: 0,
                },
                removed: true,
                reminder: false,
            }));
        }
        change.check(self.now_ms).map_err(invalid)?;
        if self.place(change.channel).is_none() {
            return Err(forbidden(limits::CANNOT_SAVE));
        }
        let now_ms = self.now_ms;
        if self.message(change.channel, change.message).is_none() {
            return Err(no_message());
        }
        let at = match at {
            Some(at) => at,
            None => {
                if self.kept.saved.len() >= usize::try_from(limits::SAVED_MAX).unwrap_or(0) {
                    return Err(invalid(limits::TOO_MANY_SAVED));
                }
                self.kept.saved.push(SavedItem {
                    channel: change.channel,
                    message: change.message,
                    remind_at_ms: None,
                    reminded_at_ms: None,
                    done_at_ms: None,
                    saved_at_ms: now_ms,
                });
                self.kept.saved.len() - 1
            }
        };
        let Some(item) = self.kept.saved.get_mut(at) else {
            return Err(no_message());
        };
        item.remind_at_ms = change.remind_at_ms;
        item.done_at_ms = change.done.then_some(now_ms);
        Ok(MessagingReply::Saved(SavedUpdate {
            item: item.clone(),
            removed: false,
            reminder: false,
        }))
    }

    /// Which of `messages` the mock person saved, done ones too (G37: a
    /// page's `saved`, as the server reads it: a deleted one's is left
    /// out).
    pub(super) fn saved_among(&self, messages: &[ChatMessage]) -> Vec<SavedItem> {
        self.kept
            .saved
            .iter()
            .filter(|s| {
                messages.iter().any(|m| {
                    m.channel_id == s.channel
                        && m.id == s.message
                        && !matches!(m.kind, MessageKind::Deleted)
                })
            })
            .cloned()
            .collect()
    }

    /// `messaging.fetch_saved`: newest saved first, done or not.
    pub(super) fn fetch_saved(&mut self, query: &SavedQuery) -> MessagingReply {
        let mut items: Vec<SavedItem> = self
            .kept
            .saved
            .iter()
            .filter(|s| s.done_at_ms.is_some() == query.done)
            .filter(|s| query.before.is_none_or(|b| (s.saved_at_ms, s.message) < b))
            .cloned()
            .collect();
        items.sort_by_key(|s| std::cmp::Reverse((s.saved_at_ms, s.message)));
        let limit = page_size(
            query.limit,
            limits::SAVED_PAGE_DEFAULT,
            limits::SAVED_PAGE_MAX,
        );
        let more = items.len() > limit;
        items.truncate(limit);
        let entries = items
            .into_iter()
            .map(|item| SavedEntry {
                message: self.message(item.channel, item.message),
                item,
            })
            .collect();
        MessagingReply::SavedPage(SavedPage { entries, more })
    }

    /// `messaging.schedule_message`: checked as a send, sent later (by
    /// the server's job; never by the mock).
    pub(super) fn schedule(
        &mut self,
        channel: ChannelId,
        text: &str,
        formatted: Option<&Formatted>,
        send_at_ms: i64,
    ) -> Result<MessagingReply, ApiError> {
        let body = kept_body(text, formatted, false)?;
        let text = check_send_at(body.text(), send_at_ms, self.now_ms).map_err(invalid)?;
        let place = match self.place(channel) {
            Some(p) if p.may_post => p,
            _ => return Err(forbidden(limits::CANNOT_SCHEDULE)),
        };
        if place.forum {
            return Err(invalid(forums::START_A_POST));
        }
        let waiting = self
            .kept
            .scheduled
            .iter()
            .filter(|s| s.status == ScheduledStatus::Scheduled)
            .count();
        if waiting >= usize::try_from(limits::SCHEDULED_MAX).unwrap_or(0) {
            return Err(invalid(limits::TOO_MANY_SCHEDULED));
        }
        let made = ScheduledMessage {
            id: new_id(&mut self.rng),
            channel,
            text: Some(text),
            send_at_ms,
            status: ScheduledStatus::Scheduled,
            message: None,
            failure: String::new(),
            created_at_ms: self.now_ms,
        };
        self.kept.scheduled.push(made.clone());
        Ok(MessagingReply::Scheduled(made))
    }

    /// `messaging.reschedule_message` (`Some`) or
    /// `messaging.cancel_scheduled_message` (`None`): one still waiting.
    pub(super) fn reschedule(
        &mut self,
        id: ScheduledId,
        send_at_ms: Option<i64>,
    ) -> Result<MessagingReply, ApiError> {
        if let Some(at) = send_at_ms {
            scheduled_rules::send_at(at, self.now_ms).map_err(invalid)?;
        }
        let s = self
            .kept
            .scheduled
            .iter_mut()
            .find(|s| s.id == id && s.status == ScheduledStatus::Scheduled)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, limits::NOT_SCHEDULED))?;
        match send_at_ms {
            Some(at) => s.send_at_ms = at,
            None => s.status = ScheduledStatus::Cancelled,
        }
        Ok(MessagingReply::Scheduled(s.clone()))
    }

    /// `messaging.fetch_scheduled`: those still waiting, soonest first.
    pub(super) fn fetch_scheduled(&self) -> MessagingReply {
        let mut waiting: Vec<ScheduledMessage> = self
            .kept
            .scheduled
            .iter()
            .filter(|s| s.status == ScheduledStatus::Scheduled)
            .cloned()
            .collect();
        waiting.sort_by_key(|s| (s.send_at_ms, s.id));
        MessagingReply::ScheduledList(waiting)
    }

    /// `messaging.update_draft`: an update kept, a snapshot replacing the
    /// ones before it, or the draft cleared.
    pub(super) fn update_draft(
        &mut self,
        change: &DraftChange,
    ) -> Result<MessagingReply, ApiError> {
        change.check().map_err(invalid)?;
        let now_ms = self.now_ms;
        if change.clear {
            // The person's own: emptied without a check, at its number
            // (numbers are never reused); nothing there, nothing changes.
            return Ok(match self.kept.drafts.get_mut(&change.channel) {
                Some((head, updates)) if !updates.is_empty() => {
                    updates.clear();
                    head.cleared_seq = head.last_seq;
                    head.empty = true;
                    head.updated_at_ms = now_ms;
                    MessagingReply::DraftSaved {
                        seq: head.last_seq,
                        compact: false,
                    }
                }
                _ => MessagingReply::DraftSaved {
                    seq: 0,
                    compact: false,
                },
            });
        }
        let place = self
            .place(change.channel)
            .ok_or_else(|| forbidden(limits::CANNOT_DRAFT))?;
        let (head, updates) = self.kept.drafts.entry(change.channel).or_insert_with(|| {
            let head = DraftHead {
                channel: change.channel,
                workspace: place.workspace,
                last_seq: 0,
                cleared_seq: 0,
                empty: true,
                updated_at_ms: now_ms,
            };
            (head, Vec::new())
        });
        let seq = head.last_seq + 1;
        let mut kept: Vec<DraftUpdate> = updates
            .iter()
            .filter(|u| u.seq > change.replaces_seq)
            .cloned()
            .collect();
        kept.push(DraftUpdate {
            seq,
            update: change.update.clone(),
        });
        let bytes: usize = kept.iter().map(|u| u.update.len()).sum();
        let most = usize::try_from(draft_rules::DRAFT_BYTES_MAX).unwrap_or(0);
        if bytes > most {
            return Err(invalid(limits::DRAFT_FULL));
        }
        *updates = kept;
        head.empty = false;
        head.last_seq = seq;
        head.updated_at_ms = now_ms;
        // As the server: a snapshot once it holds many, or half its room.
        let many = usize::try_from(draft_rules::DRAFT_COMPACT_AFTER).unwrap_or(0);
        let compact = updates.len() > many || bytes > most / 2;
        Ok(MessagingReply::DraftSaved { seq, compact })
    }

    /// `messaging.fetch_drafts`: where each draft is, newest first; only
    /// in conversations the person can still see.
    pub(super) fn fetch_drafts(&self) -> MessagingReply {
        let mut heads: Vec<DraftHead> = self
            .kept
            .drafts
            .values()
            .map(|(h, _)| *h)
            .filter(|h| self.place(h.channel).is_some())
            .collect();
        heads.sort_by_key(|h| std::cmp::Reverse((h.updated_at_ms, h.channel)));
        MessagingReply::Drafts(heads)
    }

    /// `messaging.fetch_draft`: one draft's updates after `after_seq`; a
    /// conversation never drafted, or not seen now, answers an empty one.
    pub(super) fn fetch_draft(&self, channel: ChannelId, after_seq: u64) -> MessagingReply {
        let found = self
            .kept
            .drafts
            .get(&channel)
            .filter(|_| self.place(channel).is_some());
        MessagingReply::Draft(match found {
            Some((head, updates)) => Draft {
                head: Some(*head),
                updates: updates
                    .iter()
                    .filter(|u| u.seq > after_seq)
                    .cloned()
                    .collect(),
            },
            None => Draft {
                head: Some(DraftHead {
                    channel,
                    workspace: None,
                    last_seq: 0,
                    cleared_seq: 0,
                    empty: true,
                    updated_at_ms: 0,
                }),
                updates: Vec::new(),
            },
        })
    }

    /// Tests: sends with any of `words` are held for review from now on,
    /// as a workspace's word filter holds them (10.4): kept trimmed and
    /// lowercase, as the server keeps its list.
    pub fn hold_words(&mut self, words: &[&str]) {
        self.kept.hold_words = words.iter().map(|w| w.trim().to_lowercase()).collect();
    }

    /// The first held word `text` has: as a whole word ignoring case, or
    /// a listed phrase anywhere in it (the server's matching).
    pub(super) fn listed_word(&self, text: &str) -> Option<String> {
        let lower = text.to_lowercase();
        let in_text: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|w| !w.is_empty())
            .collect();
        self.kept
            .hold_words
            .iter()
            .find(|w| {
                if w.contains(char::is_whitespace) {
                    lower.contains(w.as_str())
                } else {
                    in_text.contains(&w.as_str())
                }
            })
            .cloned()
    }

    /// Takes `message` of `channel` off its pins, if pinned; true if it was.
    pub(super) fn unpin(&mut self, channel: ChannelId, message: MessageId) -> bool {
        let Some(pins) = self.kept.pins.get_mut(&channel) else {
            return false;
        };
        let before = pins.len();
        pins.retain(|(m, _, _)| *m != message);
        pins.len() != before
    }

    /// A message deleted: its earlier words and reactors go with it (its
    /// saved items stay, as the server's do).
    pub(super) fn forget_revisions(&mut self, message: MessageId) {
        self.kept.revisions.remove(&message);
        self.kept.reactors.retain(|(m, _), _| *m != message);
    }
}
