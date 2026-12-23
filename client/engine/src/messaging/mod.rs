//! Messaging beyond plain sends and history (C22): sends with a reply, a
//! thread copy or a forum's new post; edits, deletes, reactions and pins;
//! saved and scheduled messages; held messages; typing; drafts; a
//! workspace's numbers; search; and resync. The intents here, what the
//! backend's events do to their stores in `kept`.
//!
//! Each intent is checked by the contract's rule first
//! ([`Outcome::Refused`] with its words, sending nothing). A change to a
//! message is applied when answered (the message store keeps what was
//! asked); answers that are the reply itself (who reacted, earlier words,
//! a workspace's numbers, search) come as their
//! [`crate::Notice::Replied`].

mod kept;

use kizuna_client_core::backend::{
    Body, ChannelId, CommandId, DraftChange, Formatted, HeldId, HeldQuery, MessageId, Moment,
    ReactorsQuery, Refusal, RevisionsQuery, SavedChange, SavedQuery, ScheduledId, SearchQuery,
    SendOptions, WorkspaceId, check_emoji, check_reschedule_at, words_to_send,
};
use kizuna_client_store::{HeldMessages, MessageChange};

use crate::{Engine, KeptDraft, Outcome, Topic, requests};

/// What the person (or the app) wants of messaging (C22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessagingIntent {
    /// Send `text` to `channel` of `workspace` as a reply, a thread reply
    /// also sent to the channel, or a forum's new post (`options`): as
    /// [`crate::Intent::SendMessage`], `options` checked too. `workspace`
    /// is `None` for a direct message (S8), whose posting rights are the
    /// server's to check.
    Send {
        workspace: Option<WorkspaceId>,
        channel: ChannelId,
        text: String,
        options: SendOptions,
        written_at_ms: i64,
    },
    /// New words for your message (the body rule), formatted when
    /// `formatted` is (its rules too: a plain one goes as `text`); shown
    /// once answered.
    Edit {
        channel: ChannelId,
        message: MessageId,
        text: String,
        formatted: Option<Formatted>,
    },
    /// Delete a message (yours, or any you manage): its tombstone shows
    /// once answered.
    Delete {
        channel: ChannelId,
        message: MessageId,
    },
    /// React with `emoji` (`add`), or take yours back (the emoji rule).
    React {
        channel: ChannelId,
        message: MessageId,
        emoji: String,
        add: bool,
    },
    /// Who reacted with one emoji, a page (not kept).
    FetchReactors { query: ReactorsQuery },
    /// A page of a message's earlier words (not kept).
    FetchRevisions { query: RevisionsQuery },
    /// Pin (`pinned`) or unpin a message.
    Pin {
        channel: ChannelId,
        message: MessageId,
        pinned: bool,
    },
    /// `channel`'s pins (the pins panel); from then on fetched again on
    /// every signed-in connection not resumed, and when a pin comes it
    /// hasn't got.
    FetchPins { channel: ChannelId },
    /// Save, unsave, remind or mark done, checked at `now_ms` (the host's
    /// wall clock).
    SetSaved { change: SavedChange, now_ms: i64 },
    /// The saved list's first page: the open ones, or the done ones
    /// (`done`); from then on fetched again on every signed-in connection
    /// not resumed.
    FetchSaved { done: bool },
    /// The saved list's next page; unchanged if there is no more.
    FetchMoreSaved,
    /// Send `text` (`formatted`: with its formatting, as a send's) to
    /// `channel` at `send_at_ms`, checked at `now_ms`.
    Schedule {
        channel: ChannelId,
        text: String,
        formatted: Option<Formatted>,
        send_at_ms: i64,
        now_ms: i64,
    },
    /// Send scheduled message `id` at `send_at_ms` instead.
    Reschedule {
        id: ScheduledId,
        send_at_ms: i64,
        now_ms: i64,
    },
    /// Don't send scheduled message `id`.
    CancelScheduled { id: ScheduledId },
    /// Your scheduled messages; from then on fetched again on every
    /// signed-in connection.
    FetchScheduled,
    /// `workspace`'s held messages, first page (its moderators); from then
    /// on fetched again on every signed-in connection not resumed.
    FetchHeld { workspace: WorkspaceId },
    /// `workspace`'s next page of held messages; unchanged if no more.
    FetchMoreHeld { workspace: WorkspaceId },
    /// Approve (post it) or reject held message `id`; `reason` may be
    /// empty.
    ReviewHeld {
        id: HeldId,
        approve: bool,
        reason: String,
    },
    /// You are typing in `channel`: the signal goes at most once per
    /// [`TYPING_THROTTLE_MS`](kizuna_client_core::backend::messaging::limits::TYPING_THROTTLE_MS),
    /// and only while connected.
    Typing { channel: ChannelId },
    /// A change to your draft (the composer's update, snapshot or
    /// clearing), checked as the server checks it.
    UpdateDraft { change: DraftChange },
    /// Keep `channel`'s draft on this device until the server has it, in
    /// place of the one kept before; `None`: it has it, or there is none
    /// ([`crate::Engine::kept_draft`]). Nothing goes to the server.
    KeepDraft {
        channel: ChannelId,
        draft: Option<KeptDraft>,
    },
    /// Where each of your drafts is; from then on fetched again on every
    /// signed-in connection.
    FetchDrafts,
    /// `channel`'s draft after the last update known.
    FetchDraft { channel: ChannelId },
    /// `workspace`'s numbers for its overview (admins; not kept).
    FetchWorkspaceStats { workspace: WorkspaceId },
    /// Messages matching `query` (the search syntax checked; not kept).
    Search { query: SearchQuery },
    /// What changed in the channels known since their last message here,
    /// in one round trip (an open one's new and changed messages too);
    /// unchanged if none is known.
    Resync,
}

/// Checked here and refused: `why`, the contract's words.
fn refused(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.to_owned()))
}

impl Engine {
    /// Whether message `message` of `channel` has files, so an edit may
    /// leave it no words (the server's rule).
    fn has_files(&self, channel: ChannelId, message: MessageId) -> bool {
        self.messages
            .get(channel)
            .iter()
            .any(|m| m.id == message && !m.attachments.is_empty())
    }

    /// [`crate::Intent::Messaging`].
    pub(crate) fn messaging(&mut self, intent: MessagingIntent, now: Moment) -> Outcome {
        use MessagingIntent as I;
        match intent {
            I::Send {
                workspace,
                channel,
                text,
                options,
                written_at_ms,
            } => self.send_message(workspace, channel, &text, options, written_at_ms, now),
            I::Edit {
                channel,
                message,
                text,
                formatted,
            } => match words_to_send(&text, formatted, self.has_files(channel, message)) {
                Err(why) => refused(why),
                Ok((text, formatted)) => {
                    let shown = formatted
                        .as_ref()
                        .map_or_else(|| Body::plain(text.clone()), Formatted::body);
                    let command = requests::edit_message(channel, message, text, formatted);
                    self.change(command, channel, message, MessageChange::Edit(shown), now)
                }
            },
            I::Delete { channel, message } => {
                let command = requests::delete_message(channel, message);
                self.change(command, channel, message, MessageChange::Delete, now)
            }
            I::React {
                channel,
                message,
                emoji,
                add,
            } => match check_emoji(&emoji) {
                Err(why) => refused(why),
                Ok(_) => {
                    let command = requests::react(channel, message, emoji.clone(), add);
                    let what = MessageChange::React { emoji, add };
                    self.change(command, channel, message, what, now)
                }
            },
            I::FetchReactors { query } => match check_emoji(&query.emoji) {
                Err(why) => refused(why),
                Ok(_) => self.ask(requests::reactors(query), now),
            },
            I::FetchRevisions { query } => self.ask(requests::revisions(query), now),
            I::Pin {
                channel,
                message,
                pinned,
            } => {
                let command = requests::pin(channel, message, pinned);
                self.change(command, channel, message, MessageChange::Pin(pinned), now)
            }
            I::FetchPins { channel } => Outcome::Sent(self.fetch_pins(channel, now)),
            I::SetSaved { change, now_ms } => match change.check(now_ms) {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::set_saved(change), now),
            },
            I::FetchSaved { done } => {
                let query = SavedQuery {
                    done,
                    ..SavedQuery::default()
                };
                Outcome::Sent(self.fetch_saved(query, now))
            }
            I::FetchMoreSaved => match self.saved.next_page() {
                Some(query) if !self.saved.fetching() => {
                    Outcome::Sent(self.fetch_saved(query, now))
                }
                _ => Outcome::Unchanged,
            },
            I::Schedule {
                channel,
                text,
                formatted,
                send_at_ms,
                now_ms,
            } => {
                let words = words_to_send(&text, formatted, false)
                    .and_then(|w| check_reschedule_at(send_at_ms, now_ms).map(|_| w));
                match words {
                    Err(why) => refused(why),
                    Ok((text, formatted)) => {
                        let command = requests::schedule(channel, text, formatted, send_at_ms);
                        self.ask(command, now)
                    }
                }
            }
            I::Reschedule {
                id,
                send_at_ms,
                now_ms,
            } => match check_reschedule_at(send_at_ms, now_ms) {
                Err(why) => refused(why),
                Ok(_) => self.ask(requests::reschedule(id, send_at_ms), now),
            },
            I::CancelScheduled { id } => self.ask(requests::cancel_scheduled(id), now),
            I::FetchScheduled => Outcome::Sent(self.fetch_scheduled(now)),
            I::FetchHeld { workspace } => {
                Outcome::Sent(self.fetch_held(HeldMessages::first_page(workspace), now))
            }
            I::FetchMoreHeld { workspace } => match self.held_messages.next_page(workspace) {
                Some(query) if !self.held_messages.fetching(workspace) => {
                    Outcome::Sent(self.fetch_held(query, now))
                }
                _ => Outcome::Unchanged,
            },
            I::ReviewHeld {
                id,
                approve,
                reason,
            } => self.ask(requests::review_held(id, approve, reason), now),
            I::Typing { channel } => {
                // A signal that waits for the connection says nothing true
                // when it goes.
                if !self.status.is_connected() || !self.typing.may_announce(channel, now) {
                    return Outcome::Unchanged;
                }
                self.ask(requests::start_typing(channel), now)
            }
            I::UpdateDraft { change } => match change.check() {
                Err(why) => refused(why),
                Ok(()) => {
                    let id = self.send(requests::update_draft(change.clone()), now);
                    self.drafts.asked_change(id, change);
                    Outcome::Sent(id)
                }
            },
            I::KeepDraft { channel, draft } => self.keep_draft(channel, draft),
            I::FetchDrafts => Outcome::Sent(self.fetch_drafts(now)),
            I::FetchDraft { channel } => Outcome::Sent(self.fetch_draft(channel, now)),
            I::FetchWorkspaceStats { workspace } => {
                self.ask(requests::workspace_stats(workspace), now)
            }
            I::Search { query } => match query.check() {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::search_messages(query), now),
            },
            I::Resync => self.resync(now).map_or(Outcome::Unchanged, Outcome::Sent),
        }
    }

    /// Sends `command`, a change `what` to message `message` of
    /// `channel`: applied when answered.
    fn change(
        &mut self,
        command: kizuna_client_core::backend::Command,
        channel: ChannelId,
        message: MessageId,
        what: MessageChange,
        now: Moment,
    ) -> Outcome {
        let id = self.send(command, now);
        self.messages.asked_change(id, channel, message, what);
        Outcome::Sent(id)
    }

    /// Sends `messaging.fetch_channel_deltas` from where each channel
    /// known is here (`None`: none is); its id.
    pub(crate) fn resync(&mut self, now: Moment) -> Option<CommandId> {
        let cursors = self.messages.resync_cursors();
        if cursors.is_empty() {
            return None;
        }
        let id = self.send(requests::channel_deltas(cursors), now);
        self.messages.asked_resync(id);
        Some(id)
    }

    /// Sends `messaging.fetch_pins` for `channel`; its id.
    pub(crate) fn fetch_pins(&mut self, channel: ChannelId, now: Moment) -> CommandId {
        let id = self.send(requests::pins(channel), now);
        if self.pins.asked(id, channel) {
            self.topics.mark(Topic::Pins(channel));
        }
        id
    }

    /// Sends `messaging.fetch_saved` for the list's page `query`; its id.
    pub(crate) fn fetch_saved(&mut self, query: SavedQuery, now: Moment) -> CommandId {
        let id = self.send(requests::saved(query), now);
        let before = self.saved.clone();
        self.saved.asked(id, &query);
        if self.saved != before {
            self.topics.mark(Topic::Saved);
        }
        id
    }

    /// Sends `messaging.fetch_scheduled`; its id.
    pub(crate) fn fetch_scheduled(&mut self, now: Moment) -> CommandId {
        let id = self.send(requests::scheduled(), now);
        if self.scheduled.asked(id) {
            self.topics.mark(Topic::Scheduled);
        }
        id
    }

    /// Sends `messaging.fetch_held_messages` for the page `query`; its id.
    pub(crate) fn fetch_held(&mut self, query: HeldQuery, now: Moment) -> CommandId {
        let workspace = query.workspace;
        let id = self.send(requests::held(query), now);
        if self.held_messages.asked(id, &query) {
            self.topics.mark(Topic::Held(workspace));
        }
        id
    }

    /// Sends `messaging.fetch_drafts`; its id.
    pub(crate) fn fetch_drafts(&mut self, now: Moment) -> CommandId {
        let id = self.send(requests::drafts(), now);
        self.drafts.asked_heads(id);
        id
    }

    /// Sends `messaging.fetch_draft` for `channel` after its last update
    /// known; its id.
    pub(crate) fn fetch_draft(&mut self, channel: ChannelId, now: Moment) -> CommandId {
        let after = self.drafts.last_seq(channel);
        let id = self.send(requests::draft(channel, after), now);
        self.drafts.asked_draft(id, channel);
        id
    }
}
