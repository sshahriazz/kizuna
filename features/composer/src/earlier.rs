//! Drafts kept from an earlier run (G97), and what quitting and reconnecting do with those not
//! synced.
//!
//! A draft the server didn't have as the app quit is on this device ([`super::drafts`]). It
//! shows as its channel opens, at once and offline too, and the server is asked for its own: the
//! one changed last wins (`kizuna_client_view::composer::draft::later`), and ours goes to the
//! server if that is it. The main composer does this for every channel that has one as a
//! connection opens, one question at a time, so your other devices get them without the channel
//! being opened here.
//!
//! As the app quits, every draft typed since its last save is written to this device, and those
//! a connection is there for go to the server; the quit waits for their answers (GPUI bounds the
//! wait). Nothing stays or goes if quitting leaves nothing of the person here.

use std::future::Future;

use gpui::Context;
use kizuna_client_core::backend::{BackendError, Reply};
use kizuna_client_engine::{KeptDraft, MessagingIntent};
use kizuna_client_view::composer::draft::{self, Later};
use kizuna_session::{ChannelId, CommandId, Intent, Outcome};

use crate::drafts::Kept;
use crate::names::COMPOSER;
use crate::view::ComposerView;

impl ComposerView {
    /// `channel`'s draft as it is known the first time it is written to in this run: kept here
    /// from an earlier one, else the server's as the engine has it.
    fn load(&mut self, channel: ChannelId, cx: &gpui::App) {
        if self.book.kept.contains_key(&channel) {
            return;
        }
        let kept = (self.session.read(cx).engine())
            .kept_draft(channel)
            .and_then(|kept| {
                Some(Kept {
                    draft: draft::unpack(&kept.bytes)?,
                    edited: true,
                    earlier: true,
                    typed_at_ms: kept.written_at_ms,
                    seen_seq: kept.after_seq,
                    ..Kept::default()
                })
            });
        let kept = kept.unwrap_or_else(|| {
            let (seq, draft) = self.servers(channel, cx);
            Kept {
                draft,
                seen_seq: seq,
                ..Kept::default()
            }
        });
        self.book.kept.insert(channel, kept);
    }

    /// `channel` shows: its draft comes back, and the server is asked for its own until it has
    /// answered once.
    pub(crate) fn arrive(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        self.load(channel, cx);
        let kept = self.book.kept.get(&channel);
        let draft = kept.map(|k| k.draft.clone()).unwrap_or_default();
        self.show_draft(&draft, cx);
        if kept_unanswered(self.book.kept.get(&channel)) {
            self.ask_draft(channel, cx);
        }
    }

    /// Asks the server for `channel`'s draft, unless that is on its way.
    pub(crate) fn ask_draft(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        if (self.book.kept.get(&channel)).is_none_or(|k| k.asked.is_some()) {
            return;
        }
        let fetch = Intent::Messaging(MessagingIntent::FetchDraft { channel });
        if let Outcome::Sent(id) = self.intent(fetch, cx)
            && let Some(kept) = self.book.kept.get_mut(&channel)
        {
            kept.asked = Some(id);
        }
    }

    /// The server answered command `id`: a question for a draft, or a save it refused.
    pub(crate) fn draft_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) {
        if result.is_err() {
            self.save_failed(id);
        }
        let asked = |(channel, kept): (&ChannelId, &mut Kept)| {
            kept.asked.take_if(|asked| *asked == id).map(|_| *channel)
        };
        let Some(channel) = self.book.kept.iter_mut().find_map(asked) else {
            return;
        };
        if result.is_err() {
            // Asked again as its channel opens, or the connection does.
            self.book.passed.insert(channel);
        } else {
            self.compare(channel, cx);
        }
        self.catch_up(cx);
    }

    /// The server's draft of `channel` is known now: one from an earlier run gives way to it, or
    /// goes to the server.
    fn compare(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let mine = self.written(channel, cx);
        let (seq, theirs) = self.servers(channel, cx);
        let head = self.session.read(cx).drafts().head(channel).copied();
        let Some(kept) = self.book.kept.get_mut(&channel) else {
            return;
        };
        kept.answered = true;
        if !kept.earlier {
            return;
        }
        let ours = KeptDraft {
            bytes: Vec::new(),
            after_seq: kept.seen_seq,
            written_at_ms: kept.typed_at_ms,
        };
        if mine.same(&theirs) || draft::later(&ours, head.as_ref()) == Later::Elsewhere {
            self.take_in(channel, seq, theirs, cx);
        } else {
            kept.earlier = false;
            self.sync(channel, cx);
        }
    }

    /// The main composer: asks for the next channel with a draft from an earlier run, so it is
    /// synced without being opened. One question at a time.
    fn catch_up(&mut self, cx: &mut Context<Self>) {
        let engine = self.session.read(cx).engine();
        if self.landmark.1 != COMPOSER || !engine.status().is_connected() {
            return;
        }
        let kept = &self.book.kept;
        if kept.values().any(|k| k.earlier && k.asked.is_some()) {
            return;
        }
        let next = engine.kept_draft_channels().find(|channel| {
            !self.book.passed.contains(channel) && kept.get(channel).is_none_or(|k| k.earlier)
        });
        if let Some(channel) = next {
            self.load(channel, cx);
            self.ask_draft(channel, cx);
        }
    }

    /// Command `id` was answered with an error: if it was a save, it is no longer on its way
    /// (drafts come in again), and the text stays typed, so it goes again with the next sync.
    fn save_failed(&mut self, id: CommandId) {
        let mut kept = self.book.kept.values_mut();
        if let Some(kept) = kept.find(|kept| kept.saving_id == Some(id)) {
            kept.saving = None;
            kept.saving_id = None;
        }
    }

    /// A connection opened: saves and questions sent before it may never be answered, so none
    /// is on its way; the drafts typed meanwhile go now.
    pub(crate) fn reconnected(&mut self, cx: &mut Context<Self>) {
        for kept in self.book.kept.values_mut() {
            kept.saving = None;
            kept.saving_id = None;
            kept.asked = None;
        }
        self.book.passed.clear();
        self.flush(cx);
        if let Some(channel) = self.channel()
            && kept_unanswered(self.book.kept.get(&channel))
        {
            self.ask_draft(channel, cx);
        }
        self.catch_up(cx);
    }

    /// The app quits (`cx.on_app_quit`): every channel's draft not yet acknowledged is written
    /// to this device and syncs now (the one waiting for a pause in typing too), and the future
    /// ends once the saves on their way are answered (GPUI waits for it, up to its shutdown
    /// timeout). Nothing goes if quitting leaves nothing of the person here (the session's quit,
    /// which runs first, wiped their data).
    pub fn at_quit(&mut self, cx: &mut Context<Self>) -> impl Future<Output = ()> + use<> {
        let answered = if self.session.read(cx).leaves_nothing_at_quit() {
            None
        } else {
            self.flush(cx);
            // The session wrote what it keeps before this: these are newer.
            self.session.update(cx, |s, _| s.write_local_now());
            let saves = self.book.kept.values().filter_map(|k| k.saving_id);
            let ids: Vec<CommandId> = saves.collect();
            self.session.read(cx).answers_to(&ids)
        };
        async move {
            if let Some(answered) = answered {
                answered.await;
            }
        }
    }

    /// Every channel's draft not yet acknowledged syncs now.
    fn flush(&mut self, cx: &mut Context<Self>) {
        let edited = (self.book.kept.iter()).filter(|(_, kept)| kept.edited);
        let channels: Vec<ChannelId> = edited.map(|(channel, _)| *channel).collect();
        for channel in channels {
            self.sync(channel, cx);
        }
    }
}

/// The server hasn't said what this channel's draft is.
fn kept_unanswered(kept: Option<&Kept>) -> bool {
    kept.is_some_and(|k| !k.answered)
}
