//! Drafts typed where the server couldn't be told: in an earlier run (G97), or with no
//! connection. And what quitting and reconnecting do with those not synced.
//!
//! **The newest change wins, on every connection.** One waiting on this device
//! ([`super::syncing`]) shows as its channel opens, at once and offline too; as a connection
//! opens, the server is asked for its own before anything goes: the one changed last wins
//! (`kizuna_client_view::composer::newest`), and ours goes to the server if that is it. So
//! does the clearing a send made offline: a draft begun on another device since is never emptied.
//! A save whose answer was lost with its connection isn't another device's change: what was
//! typed after it is the newest.
//!
//! **An old draft never goes over a newer one.** What another device did while this computer
//! slept, or the connection was gone too long, never comes as a push: as a connection opens,
//! the open channel's draft is asked for again, typed in here or not, and every other's as its
//! channel opens. A key typed meanwhile, over what may be an old draft, waits for the answer: if
//! the server's is newer, it goes after it.
//!
//! The main composer does this for every channel that has one, a thread's too, one question at a
//! time, so your other devices get them without the channel being opened here. One seen to
//! already is asked about again if it was written since.
//!
//! As the app quits, every draft typed since its last save is written to this device, and those
//! a connection is there for go to the server; the quit waits for their answers (GPUI bounds the
//! wait). Nothing stays or goes if quitting leaves nothing of the person here.

use std::future::Future;

use gpui::Context;
use kizuna_client_core::backend::{BackendError, Reply};
use kizuna_client_engine::{KeptDraft, MessagingIntent};
use kizuna_client_view::composer::draft;
use kizuna_client_view::composer::newest::{self, Later, Typed};
use kizuna_session::{ChannelId, CommandId, Intent, MessagingReply, Outcome, Status};

use crate::drafts::Kept;
use crate::names::COMPOSER;
use crate::view::ComposerView;

impl Kept {
    /// A draft kept on this device by an earlier run, or by another composer of this one; `None`
    /// if it can't be read (a newer app's).
    pub(crate) fn on_this_device(kept: &KeptDraft) -> Option<Self> {
        let draft = draft::unpack(&kept.bytes)?;
        Some(Self {
            base: draft.clone(),
            began_ms: Some(kept.written_at_ms),
            draft,
            edited: true,
            unchecked: true,
            borrowed: true,
            typed_at_ms: kept.written_at_ms,
            seen_seq: kept.after_seq,
            seen_empty: kept.after_clear,
            ..Self::default()
        })
    }
}

impl ComposerView {
    /// `channel`'s draft as it is known the first time it is written to in this run: kept here
    /// from an earlier one, else the server's as the engine has it. Known already, it gives way
    /// to one written here since.
    fn load(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        if self.book.kept.contains_key(&channel) {
            self.give_way(channel, cx);
            return;
        }
        let kept = (self.session.read(cx).engine())
            .kept_draft(channel)
            .and_then(Kept::on_this_device);
        let kept = kept.unwrap_or_else(|| {
            let (seq, draft) = self.servers(channel, cx);
            let updates = self.session.read(cx).drafts().updates(channel);
            Kept {
                seen_seq: seq,
                seen_empty: updates.is_empty(),
                base: draft.clone(),
                draft,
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
        // One another device changed while this channel wasn't open.
        self.drafts_changed(cx);
        if kept_unanswered(self.book.kept.get(&channel)) {
            self.ask_draft(channel, cx);
        }
    }

    /// Asks the server for `channel`'s draft, unless that is on its way or there is no
    /// connection (it is asked as one opens).
    pub(crate) fn ask_draft(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let asked = (self.book.kept.get(&channel)).is_none_or(|k| k.asked.is_some());
        if asked || !self.session.read(cx).engine().status().is_connected() {
            return;
        }
        let fetch = Intent::Messaging(MessagingIntent::FetchDraft { channel });
        if let Outcome::Sent(id) = self.intent(fetch, cx)
            && let Some(kept) = self.book.kept.get_mut(&channel)
        {
            kept.asked = Some(id);
        }
    }

    /// The server answered command `id`: a question for a draft, or a save.
    pub(crate) fn draft_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(Reply::Messaging(MessagingReply::DraftSaved { seq, .. })) => {
                self.saved(id, *seq, cx);
            }
            Ok(_) => {}
            Err(_) => self.save_failed(id),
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

    /// The server's draft of `channel` is known now: one not compared with it yet gives way to
    /// it, or goes to the server.
    fn compare(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        self.give_way(channel, cx);
        let here = self.session.read(cx).engine().kept_draft(channel).is_some();
        let (after_seq, after_clear) = self.written_after(channel, cx);
        let mine = self.written(channel, cx);
        let (seq, theirs) = self.servers(channel, cx);
        let head = self.session.read(cx).drafts().head(channel).copied();
        let open = self.channel() == Some(channel);
        let Some(kept) = self.book.kept.get_mut(&channel) else {
            return;
        };
        kept.answered = true;
        if !kept.unchecked {
            return;
        }
        if kept.borrowed && !here && !open {
            // The composer that wrote it saw to it meanwhile.
            self.book.kept.remove(&channel);
            return;
        }
        let typed = Typed {
            after_seq,
            after_clear,
            began_ms: kept.began_ms,
            first_ms: kept.first_ms,
            last_ms: kept.typed_at_ms,
            unheard_ms: kept.unheard_ms.take(),
        };
        // The save whose answer was lost: what is there is this device's own.
        let own = kept.lost.take().is_some_and(|lost| lost.same(&theirs));
        let later = if own {
            Later::Here
        } else {
            newest::later(&typed, head.as_ref())
        };
        let goes_on = match later {
            Later::Here => mine,
            Later::Elsewhere => theirs.clone(),
            Later::Both => newest::both(&kept.base, &mine, &theirs),
        };
        if goes_on.same(&theirs) {
            self.take_in(channel, seq, theirs, cx);
            return;
        }
        kept.unchecked = false;
        if later == Later::Both {
            (kept.seen_seq, kept.seen_empty) = (seq, theirs.is_empty());
            kept.began_from(theirs, None);
            kept.first_ms = Some(kept.typed_at_ms);
            self.shown_now(channel, &goes_on, cx);
        }
        self.sync(channel, cx);
    }

    /// The main composer: asks for the next channel with a draft the server may not have, so it
    /// is synced without being opened. One question at a time.
    fn catch_up(&mut self, cx: &mut Context<Self>) {
        let engine = self.session.read(cx).engine();
        if self.landmark.1 != COMPOSER || !engine.status().is_connected() {
            return;
        }
        let book = &self.book;
        if (book.kept.values()).any(|k| k.unchecked && k.asked.is_some()) {
            return;
        }
        // One kept here that this composer hasn't, and can read (a newer app's it can't).
        let unread = |channel: &ChannelId| {
            let kept = engine.kept_draft(*channel);
            let mine = book.kept.get(channel).map(|k| k.typed_at_ms);
            kept.filter(|k| mine.is_none_or(|at| at < k.written_at_ms))
                .is_some_and(|k| draft::unpack(&k.bytes).is_some())
        };
        let waits = |channel: &ChannelId| {
            let unchecked = book.kept.get(channel).is_some_and(|k| k.unchecked);
            !book.passed.contains(channel) && (unchecked || unread(channel))
        };
        let unkept = book.kept.iter().filter(|(_, k)| k.unchecked);
        let unkept = unkept.map(|(channel, _)| *channel);
        let next = engine.kept_draft_channels().chain(unkept).find(waits);
        if let Some(channel) = next {
            self.load(channel, cx);
            self.ask_draft(channel, cx);
        }
    }

    /// A connection opened: saves and questions sent before it may never be answered, so none
    /// is on its way, and what other devices did meanwhile may never be said. The open channel's
    /// draft is asked for at once. What was typed meanwhile, or wasn't acknowledged, is compared
    /// with the server's before it goes, as a draft of an earlier run is.
    pub(crate) fn reconnected(&mut self, cx: &mut Context<Self>) {
        for kept in self.book.kept.values_mut() {
            if let Some(saving) = kept.saving.take() {
                kept.lost = Some(saving);
            }
            kept.saving_id = None;
            kept.asked = None;
            kept.answered = false;
        }
        self.book.passed.clear();
        if let Some(channel) = self.channel() {
            // Typed a moment ago: here first, as it was written after what was known then.
            self.keep_now(channel, cx);
        }
        for kept in self.book.kept.values_mut().filter(|k| k.edited) {
            kept.unchecked = true;
        }
        self.ask_again(cx);
    }

    /// The connection changed. As the computer sleeps the drafts here grow old: what is typed as
    /// it wakes, before the connection is back, is typed without knowing. One that opens is
    /// asked, if it couldn't be as the server greeted it ([`Self::reconnected`]).
    pub(crate) fn connection_changed(&mut self, status: Status, cx: &mut Context<Self>) {
        match status {
            Status::Suspended => {
                for kept in self.book.kept.values_mut() {
                    kept.answered = false;
                }
            }
            Status::Connected { .. } => self.ask_again(cx),
            _ => {}
        }
    }

    /// Asks for the open channel's draft if the server has yet to say what it is, and for the
    /// next that waits.
    fn ask_again(&mut self, cx: &mut Context<Self>) {
        if let Some(channel) = self.channel()
            && !self.book.passed.contains(&channel)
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
            let edited = (self.book.kept.iter()).filter(|(_, kept)| kept.edited);
            let channels: Vec<ChannelId> = edited.map(|(channel, _)| *channel).collect();
            for channel in channels {
                self.sync(channel, cx);
            }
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
}

/// The server hasn't said what this channel's draft is.
fn kept_unanswered(kept: Option<&Kept>) -> bool {
    kept.is_some_and(|k| !k.answered)
}
