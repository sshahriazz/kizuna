//! A draft on its way: onto this device, then to the server, and what comes back.
//!
//! **On this device first** (G97). What is typed is in the engine's store within a second of the
//! first change not there yet, however long the typing goes on
//! ([`draft::KEPT_WITHIN`]), and stays until the server has it: so what was typed offline, a
//! moment before quitting or crashing, or past what the server keeps, is there at the next
//! launch ([`super::earlier`]). The server is told once you pause ([`draft::SYNC_AFTER`]).
//!
//! **Acknowledged by its own command.** A save, or the clearing a send makes, is done when the
//! command it went as is answered; never by its number: a clearing is answered with the number
//! the draft had. Until then the text counts as typed (an incoming draft doesn't replace it),
//! and while a send's clearing is on its way nothing comes in. One answered with an error, or
//! lost with the connection, stays typed, so it goes again.
//!
//! **Two composers here** (the main one, and a thread's beside it) may write one conversation's
//! draft: the later words are both's. An older copy never replaces a newer one on this device
//! (the engine's rule), and gives way to it here ([`ComposerView::give_way`]).

use std::time::{Duration, Instant};

use gpui::{Context, SharedString, Task};
use kizuna_client_engine::KeptDraft;
use kizuna_client_view::composer::draft::{self, Draft, NotKept};
use kizuna_client_view::composer::words;
use kizuna_session::{ChannelId, CommandId, Outcome};

use crate::drafts::Kept;
use crate::view::ComposerView;

/// The open channel's typing: when to keep it here, and when to tell the server.
pub(crate) struct Typing {
    channel: ChannelId,
    /// The last change.
    last: Instant,
    /// The first change not on this device yet.
    unkept: Option<Instant>,
    /// Sleeps until the next of the two is due.
    _due: Task<()>,
}

impl Typing {
    /// Whether it is `channel`'s.
    pub(crate) fn is_of(&self, channel: ChannelId) -> bool {
        self.channel == channel
    }
}

impl ComposerView {
    /// `channel`'s draft changed just now: it is kept here and synced as each falls due. A key
    /// costs two times written down.
    pub(crate) fn typing(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if let Some(typing) = self.book.typing.as_mut().filter(|t| t.is_of(channel)) {
            typing.last = now;
            typing.unkept.get_or_insert(now);
            return;
        }
        let due = cx.spawn(async move |view, cx| {
            while let Ok(Some(wait)) = view.update(cx, |view, cx| view.typing_due(cx)) {
                cx.background_executor().timer(wait).await;
            }
        });
        self.book.typing = Some(Typing {
            channel,
            last: now,
            unkept: Some(now),
            _due: due,
        });
    }

    /// Does what is due of the typing now; how long until the next (`None`: nothing more).
    fn typing_due(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let now = cx.background_executor().now();
        let typing = self.book.typing.as_mut()?;
        let channel = typing.channel;
        let paused = typing.last + draft::SYNC_AFTER;
        if now >= paused {
            self.sync(channel, cx);
            return None;
        }
        let due = |typing: &Typing| typing.unkept.map(|at| at + draft::KEPT_WITHIN);
        if due(typing).is_some_and(|due| now >= due) {
            typing.unkept = None;
            self.keep_now(channel, cx);
        }
        let next = self.book.typing.as_ref().and_then(due);
        Some(next.map_or(paused, |due| due.min(paused)) - now)
    }

    /// `channel`'s draft typed in and not acknowledged is on this device now: its words and
    /// their bytes. `None`: there is nothing to keep, or it can't be written out.
    pub(crate) fn keep_now(
        &mut self,
        channel: ChannelId,
        cx: &mut Context<Self>,
    ) -> Option<(Draft, Vec<u8>)> {
        self.give_way(channel, cx);
        let now = self.written(channel, cx);
        let kept = (self.book.kept.get_mut(&channel)).filter(|k| k.edited)?;
        kept.draft = now.clone();
        let bytes = draft::pack(&now).ok()?;
        self.keep(channel, bytes.clone(), cx);
        Some((now, bytes))
    }

    /// Syncs `channel`'s draft now, if it was typed in since: kept on this device, then on its
    /// way to the server. Typed with no connection, or before the server said what it has, it
    /// waits for that ([`super::earlier`]).
    pub(crate) fn sync(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        self.book.typing.take_if(|t| t.is_of(channel));
        self.give_way(channel, cx);
        let now = self.written(channel, cx);
        let elsewhere = !self.session.read(cx).drafts().updates(channel).is_empty();
        let Some(kept) = (self.book.kept.get_mut(&channel)).filter(|k| k.edited) else {
            return;
        };
        if kept.saving.as_ref().is_some_and(|saving| saving.same(&now)) {
            return; // On its way already, and kept here as it went.
        }
        let known = kept.synced || elsewhere || kept.saving.is_some() || kept.unchecked;
        if now.is_empty() && !known {
            // Nothing to tell the server; a reply chosen with nothing written yet is this
            // device's alone.
            if now.reply_to.is_some() {
                self.keep_now(channel, cx);
            } else {
                kept.draft = now;
                self.settled(channel, cx);
            }
            if let Some(kept) = self.book.kept.get_mut(&channel) {
                kept.edited = false;
            }
            return;
        }
        let Some((now, bytes)) = self.keep_now(channel, cx) else {
            return;
        };
        let connected = self.session.read(cx).engine().status().is_connected();
        let Some(kept) = self.book.kept.get_mut(&channel) else {
            return;
        };
        // The server may have a newer one, or by the time there is a connection.
        kept.unchecked |= !connected || !kept.answered;
        if kept.unchecked {
            self.ask_draft(channel, cx);
        } else {
            self.save(channel, now, &bytes, cx);
        }
    }

    /// Sends `draft` (packed as `bytes`) as `channel`'s: it stays typed until that command is
    /// answered.
    fn save(&mut self, channel: ChannelId, draft: Draft, bytes: &[u8], cx: &mut Context<Self>) {
        let last_seq = self.session.read(cx).drafts().last_seq(channel);
        let change = draft::change(channel, &draft, bytes, last_seq);
        let Some(kept) = self.book.kept.get_mut(&channel) else {
            return;
        };
        match change {
            Ok(change) => {
                kept.said_too_big = false;
                kept.synced = !change.clear;
                let outcome = self.intent(draft::intent(change), cx);
                if let Some(kept) = self.book.kept.get_mut(&channel) {
                    (kept.saving, kept.saving_id) = match outcome {
                        Outcome::Sent(id) => (Some(draft), Some(id)),
                        _ => (None, None),
                    };
                }
            }
            Err(NotKept::TooBig) => {
                // It is kept here: said once, until it syncs again.
                if !std::mem::replace(&mut kept.said_too_big, true) {
                    self.say_draft(channel, words::TOO_BIG_TO_SYNC, cx);
                }
            }
            Err(NotKept::Unwritable) => {}
        }
    }

    /// The server took the save (or clearing) that went as command `id`, as number `seq`: a
    /// clearing's is the number the draft had. The draft stays typed if it changed since.
    pub(crate) fn saved(&mut self, id: CommandId, seq: u64, cx: &mut Context<Self>) {
        let mine = |(_, kept): &(&ChannelId, &Kept)| kept.saving_id == Some(id);
        let Some((&channel, _)) = self.book.kept.iter().find(mine) else {
            return;
        };
        let now = self.written(channel, cx);
        let Some(kept) = self.book.kept.get_mut(&channel) else {
            return;
        };
        let saved = kept.saving.take().unwrap_or_default();
        kept.saving_id = None;
        kept.lost = None;
        kept.seen_seq = kept.seen_seq.max(seq);
        kept.seen_empty = saved.is_empty();
        kept.edited = !saved.same(&now);
        kept.began_from(saved, None);
        kept.first_ms = kept.edited.then_some(kept.typed_at_ms);
        if !kept.edited && now.reply_to.is_none_or(|_| !now.is_empty()) {
            self.settled(channel, cx);
        }
        // What another device wrote while it was on its way comes in now.
        self.drafts_changed(cx);
    }

    /// Command `id` was answered with an error: if it was a save, it is no longer on its way
    /// (drafts come in again), and the text stays typed, so it goes again with the next sync.
    pub(crate) fn save_failed(&mut self, id: CommandId) {
        let mut kept = self.book.kept.values_mut();
        if let Some(kept) = kept.find(|kept| kept.saving_id == Some(id)) {
            kept.lost = kept.saving.take();
            kept.saving_id = None;
        }
    }

    /// Keeps `channel`'s draft, `bytes`, on this device until the server has it.
    fn keep(&mut self, channel: ChannelId, bytes: Vec<u8>, cx: &mut Context<Self>) {
        let (after_seq, after_clear) = self.written_after(channel, cx);
        let draft = KeptDraft {
            bytes,
            after_seq,
            after_clear,
            written_at_ms: (self.book.kept.get(&channel)).map_or(0, |k| k.typed_at_ms),
        };
        if let Outcome::Refused(why) = self.intent(draft::keep(channel, Some(draft)), cx) {
            self.say_draft(channel, why.message().to_owned(), cx);
        }
    }

    /// The server's number `channel`'s draft here was written after, and whether the server's
    /// was empty then. While it waits to be compared, as it was when it was typed: what the
    /// server has said since came later.
    pub(crate) fn written_after(&self, channel: ChannelId, cx: &gpui::App) -> (u64, bool) {
        let session = self.session.read(cx);
        let kept = self.book.kept.get(&channel);
        let (seen, empty) = kept.map_or((0, true), |k| (k.seen_seq, k.seen_empty));
        if kept.is_some_and(|k| k.unchecked) {
            return (session.engine().kept_draft(channel))
                .map_or((seen, empty), |k| (k.after_seq, k.after_clear));
        }
        let drafts = session.drafts();
        match drafts.last_seq(channel) {
            last if last >= seen => (last, drafts.updates(channel).is_empty()),
            _ => (seen, empty),
        }
    }

    /// Says `why` over the frame if `channel` is open.
    fn say_draft(
        &mut self,
        channel: ChannelId,
        why: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        if self.channel() == Some(channel) {
            self.refuse(why, cx);
        }
    }

    /// The server has `channel`'s draft (or there is none): this device needn't keep it, unless
    /// what is kept was typed later (in another composer).
    pub(crate) fn settled(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let typed_at_ms = self.book.kept.get(&channel).map_or(0, |k| k.typed_at_ms);
        let kept = self.session.read(cx).engine().kept_draft(channel);
        if kept.is_some_and(|kept| kept.written_at_ms <= typed_at_ms) {
            self.intent(draft::keep(channel, None), cx);
        }
    }

    /// Another composer here wrote `channel`'s draft later than this one: its words are this
    /// one's too, and are compared with the server's before they go.
    pub(crate) fn give_way(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let Some(mine) = self.book.kept.get(&channel) else {
            return;
        };
        let theirs = self.session.read(cx).engine().kept_draft(channel);
        let Some(theirs) = theirs.filter(|k| k.written_at_ms > mine.typed_at_ms) else {
            return;
        };
        let Some(mut kept) = Kept::on_this_device(theirs) else {
            return;
        };
        (kept.asked, kept.answered) = (mine.asked, mine.answered);
        let draft = kept.draft.clone();
        self.book.kept.insert(channel, kept);
        self.shown_now(channel, &draft, cx);
    }
}
