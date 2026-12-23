//! Held messages (slice 10.4), a workspace's numbers (4.6), typing (8.2),
//! search (12.2) and resync (2.4), as the server answers them. Nobody
//! else types in the mock; its search matches words and phrases by the
//! contract's rules, a page at most (no cursor).

use kizuna_contract_messaging::search as search_rules;

use super::MockBackend;
use super::directory::{forbidden, invalid};
use super::keeping::page_size;
use crate::backend::messaging::limits;
use crate::backend::{
    ApiError, ChannelCursor, ChannelDelta, ChannelDeltas, ChannelId, ChannelSaved, ChatMessage,
    HeldId, HeldPage, HeldQuery, HeldStatus, MessageHit, MessageKind, MessageMatches,
    MessagingReply, Push, SavedItem, SearchQuery, WorkspaceId, WorkspaceStats, messages,
};
use crate::mock::ME_ID;

/// A week, in ms (the numbers' "this week").
const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

impl MockBackend {
    /// `workspace`, if the mock person is one of its Admins.
    fn moderates(&self, workspace: WorkspaceId) -> bool {
        self.workspaces
            .iter()
            .any(|w| w.id == workspace && self.admin_of(w))
    }

    /// `messaging.fetch_held_messages`: those waiting, oldest first.
    pub(super) fn fetch_held(&self, query: &HeldQuery) -> Result<MessagingReply, ApiError> {
        if !self.moderates(query.workspace) {
            return Err(forbidden(limits::NO_REVIEW));
        }
        let waiting: Vec<_> = self
            .kept
            .held
            .iter()
            .filter(|h| h.workspace == query.workspace && h.status == HeldStatus::Pending)
            .collect();
        let total = u32::try_from(waiting.len()).unwrap_or(u32::MAX);
        let from = query
            .after
            .and_then(|after| waiting.iter().position(|h| h.id == after))
            .map_or(0, |at| at + 1);
        let limit = page_size(
            query.limit,
            limits::HELD_PAGE_DEFAULT,
            limits::HELD_PAGE_MAX,
        );
        let rest = waiting.get(from..).unwrap_or_default();
        Ok(MessagingReply::HeldPage(HeldPage {
            held: rest.iter().take(limit).copied().cloned().collect(),
            more: rest.len() > limit,
            total,
        }))
    }

    /// `messaging.review_held_message`: approved, it is posted as a new
    /// message; either way its author hears (a reason trimmed).
    pub(super) fn review_held(
        &mut self,
        id: HeldId,
        approve: bool,
        reason: &str,
    ) -> Result<MessagingReply, ApiError> {
        let at = self
            .kept
            .held
            .iter()
            .position(|h| h.id == id)
            .filter(|at| {
                self.kept
                    .held
                    .get(*at)
                    .is_some_and(|h| self.moderates(h.workspace))
            })
            .ok_or_else(|| forbidden(limits::NO_REVIEW))?;
        let Some(held) = self.kept.held.get(at).cloned() else {
            return Err(forbidden(limits::NO_REVIEW));
        };
        if held.status != HeldStatus::Pending {
            return Err(invalid(limits::REVIEWED_ALREADY));
        }
        let posted = if approve {
            let text = held.text.clone().unwrap_or_default();
            let reply_to = held.reply_to;
            let workspace = Some(held.workspace);
            let kind = MessageKind::Text(text.into());
            let message = self.post(held.channel, workspace, kind, |m| {
                m.author_id = held.author;
                m.reply_to = reply_to;
            });
            self.deliver(&message, workspace, None);
            Some(message.id)
        } else {
            None
        };
        let now_ms = self.now_ms;
        let Some(decided) = self.kept.held.get_mut(at) else {
            return Err(forbidden(limits::NO_REVIEW));
        };
        decided.status = if approve {
            HeldStatus::Approved
        } else {
            HeldStatus::Rejected
        };
        decided.decided_by = Some(ME_ID);
        decided.decided_at_ms = Some(now_ms);
        decided.reason = reason.trim().to_owned();
        decided.message = posted;
        let decided = Box::new(decided.clone());
        // Its author hears (this connection too, if theirs); a reviewer
        // only on their other sessions.
        if decided.author == ME_ID {
            self.fresh.push(Push::HeldMessageUpdated(decided.clone()));
        }
        Ok(MessagingReply::Held(decided))
    }

    /// `messaging.fetch_workspace_stats`: its Admins only.
    pub(super) fn workspace_stats(
        &mut self,
        workspace: WorkspaceId,
    ) -> Result<MessagingReply, ApiError> {
        let w = self.member_of(workspace)?.clone();
        if !self.admin_of(&w) {
            return Err(forbidden(limits::NO_STATS));
        }
        let channels: Vec<ChannelId> = self
            .channels
            .get(&workspace)
            .map(|s| s.channels.iter().map(|(c, _)| c.id).collect())
            .unwrap_or_default();
        let since = self.now_ms - WEEK_MS;
        let mut messages_this_week = 0;
        for channel in &channels {
            messages_this_week += self
                .log(*channel)
                .iter()
                .filter(|m| m.created_at_ms >= since && is_said(m))
                .count() as u64;
        }
        Ok(MessagingReply::WorkspaceStats(WorkspaceStats {
            workspace,
            messages_this_week,
            channel_count: u32::try_from(channels.len()).unwrap_or(u32::MAX),
            member_count: u32::try_from(self.member_ids(&w).len()).unwrap_or(u32::MAX),
            as_of_ms: self.now_ms,
        }))
    }

    /// `messaging.start_typing`: heard (nobody else is here to see it).
    pub(super) fn start_typing(&self, channel: ChannelId) -> Result<MessagingReply, ApiError> {
        if !self.place(channel).is_some_and(|p| p.may_post) {
            return Err(forbidden(messages::CANNOT_POST));
        }
        Ok(MessagingReply::Typed)
    }

    /// `messaging.search_messages`: messages the mock person can see with
    /// every word (typos allowed) and phrase of the query, within its
    /// dates, newest first, in `workspace` or anywhere, each with its
    /// snippet. Its `from:`, `in:` and `has:` are the server's to apply.
    pub(super) fn search_messages(
        &mut self,
        query: &SearchQuery,
    ) -> Result<MessagingReply, ApiError> {
        let parsed = search_rules::parse(&query.query).map_err(invalid)?;
        let mut channels: Vec<ChannelId> = self
            .workspaces
            .iter()
            .filter(|w| query.workspace.is_none_or(|q| q == w.id))
            .filter_map(|w| self.channels.get(&w.id))
            .flat_map(|s| s.channels.iter().map(|(c, _)| c.id))
            .collect();
        if query.workspace.is_none() {
            channels.extend(self.talk.dms.iter().map(|d| d.channel));
        }
        let found = |m: &ChatMessage| {
            let words = search_rules::words(m.text().unwrap_or_default());
            parsed.has_text()
                && parsed.after_ms.is_none_or(|at| m.created_at_ms >= at)
                && parsed.before_ms.is_none_or(|at| m.created_at_ms < at)
                && parsed
                    .words
                    .iter()
                    .all(|t| words.iter().any(|w| search_rules::matches(w, t)))
                && parsed
                    .phrases
                    .iter()
                    .all(|p| words.windows(p.len().max(1)).any(|at| at == p.as_slice()))
        };
        let mut hits: Vec<ChatMessage> = Vec::new();
        for channel in channels {
            hits.extend(self.log(channel).iter().filter(|m| found(m)).cloned());
        }
        hits.sort_by_key(|m| std::cmp::Reverse((m.created_at_ms, m.id)));
        let limit = page_size(
            query.limit,
            limits::SEARCH_LIMIT_DEFAULT,
            limits::SEARCH_LIMIT_MAX,
        );
        hits.truncate(limit);
        let hits = hits
            .into_iter()
            .map(|message| {
                let (snippet, marks) =
                    search_rules::snippet(message.text().unwrap_or_default(), &parsed);
                MessageHit {
                    snippet,
                    highlights: marks.iter().map(|h| (h.start, h.end)).collect(),
                    channel: message.channel_id,
                    message,
                }
            })
            .collect();
        Ok(MessagingReply::Matches(MessageMatches {
            hits,
            next_cursor: None,
        }))
    }

    /// `messaging.fetch_channel_deltas`: each channel past its cursor (an
    /// open one with what changed), in the order asked, each once; those
    /// the mock person can't see are refused. More changes than a page
    /// since the cursor: load it afresh.
    pub(super) fn channel_deltas(
        &mut self,
        cursors: &[ChannelCursor],
    ) -> Result<MessagingReply, ApiError> {
        let open = cursors.iter().filter(|c| c.open).count();
        if cursors.len() > limits::DELTAS_CURSORS_MAX || open > messages::SUBSCRIBE_MAX {
            return Err(invalid(messages::TOO_MANY_CHANNELS));
        }
        let mut out = ChannelDeltas::default();
        let mut asked: Vec<ChannelId> = Vec::with_capacity(cursors.len());
        for cursor in cursors {
            if asked.contains(&cursor.channel) {
                continue;
            }
            asked.push(cursor.channel);
            let Some(place) = self.place(cursor.channel) else {
                out.refused.push(cursor.channel);
                continue;
            };
            // Every saved item in an open channel, moved on or not (G37).
            if cursor.open {
                let items: Vec<SavedItem> = self
                    .kept
                    .saved
                    .iter()
                    .filter(|s| s.channel == cursor.channel)
                    .cloned()
                    .collect();
                if items.len() <= limits::SAVED_IN_CHANNEL_MAX {
                    out.saved.push(ChannelSaved {
                        channel: cursor.channel,
                        items,
                    });
                }
            }
            if self.last_seq(cursor.channel) <= cursor.last_seq {
                continue;
            }
            let head = self.head(cursor.channel, place.workspace);
            let mut delta = ChannelDelta {
                head,
                messages: Vec::new(),
                reload: false,
                quoted: Vec::new(),
                updated: Vec::new(),
                threads: Vec::new(),
                saved: Vec::new(),
                followed: Vec::new(),
            };
            if cursor.open {
                let after: Vec<ChatMessage> = self
                    .log(cursor.channel)
                    .iter()
                    .filter(|m| m.seq > cursor.last_seq)
                    .cloned()
                    .collect();
                // Every change took a seq: more than a page of them since.
                let since = self.last_seq(cursor.channel) - cursor.last_seq;
                if since > u64::from(messages::HISTORY_PAGE_MAX) {
                    delta.reload = true;
                } else {
                    let changed: Vec<_> = self
                        .kept
                        .changes
                        .iter()
                        .filter(|(c, seq, _)| *c == cursor.channel && *seq > cursor.last_seq)
                        .map(|(_, _, m)| *m)
                        .collect();
                    delta.updated = self
                        .log(cursor.channel)
                        .iter()
                        .filter(|m| m.seq <= cursor.last_seq && changed.contains(&m.id))
                        .cloned()
                        .collect();
                    delta.quoted = self.quotes(cursor.channel, &after);
                    let both: Vec<ChatMessage> =
                        after.iter().chain(&delta.updated).cloned().collect();
                    delta.threads = self.summaries(&both);
                    delta.saved = self.saved_among(&both);
                    delta.followed = self.followed_among(&both);
                    delta.messages = self.with_send_keys(after);
                    delta.updated = self.with_send_keys(std::mem::take(&mut delta.updated));
                }
            }
            out.channels.push(delta);
        }
        Ok(MessagingReply::Deltas(out))
    }
}

/// A message a person wrote (not a system one), counted in the numbers;
/// deleted ones still count, as the server's do.
fn is_said(m: &ChatMessage) -> bool {
    matches!(
        m.kind,
        MessageKind::Text(_) | MessageKind::Deleted | MessageKind::Unreadable
    )
}
