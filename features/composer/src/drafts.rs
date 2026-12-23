//! Each channel's draft: its words and the message they reply to, kept as you switch channels,
//! synced across your devices a moment after you stop typing
//! (`kizuna_client_view::composer::draft`: whole snapshots, the newest wins), and given back as
//! you return. A draft another device changed comes in while you haven't typed here since;
//! while you have, yours wins when it syncs.
//!
//! **On this device first** (G97). A sync writes the draft to the engine's store before it asks
//! the server ([`MessagingIntent::KeepDraft`]), and it stays there until the server has it: so
//! what was typed offline, a moment before quitting, or past what the server keeps, is there at
//! the next launch (`earlier`).
//!
//! Your own save is acknowledged when its number comes back with your words: until then the
//! text counts as typed (an incoming draft doesn't replace it, and a save that failed goes again
//! with the next sync), and while a send's clearing is on its way nothing comes in (the echo of
//! the save before it would put the sent words back). A save answered with an error, or lost
//! with the connection, stops being on its way (drafts come in again) but stays typed, so it goes
//! again, at the latest as the connection comes back.
//!
//! Edit mode sets the draft aside and gives it back after (a message being edited is never a
//! draft).

use std::collections::{HashMap, HashSet};

use gpui::{Context, SharedString, Task};
use kizuna_client_engine::{KeptDraft, MessagingIntent};
use kizuna_client_view::composer::draft::{self, Draft, NotKept, ReplyTo};
use kizuna_client_view::composer::{Mode, words};
use kizuna_rich_text::Fragment;
use kizuna_session::{ChannelId, CommandId, Intent, Outcome};

use crate::view::ComposerView;

/// One channel's draft here.
#[derive(Default)]
pub(crate) struct Kept {
    pub(crate) draft: Draft,
    /// Typed since its last save was acknowledged (or since it came back).
    pub(crate) edited: bool,
    /// When it was last typed in (the host's wall clock).
    pub(crate) typed_at_ms: i64,
    /// The save on its way (empty: a clearing), until its number comes back.
    pub(crate) saving: Option<Draft>,
    /// The command that save went as.
    pub(crate) saving_id: Option<CommandId>,
    /// The newest draft number taken in, or that this one was written after.
    pub(crate) seen_seq: u64,
    /// "This draft is too long to sync." was said.
    pub(crate) said_too_big: bool,
    /// A draft was synced from here since it was last emptied: a send empties it everywhere.
    pub(crate) synced: bool,
    /// The question to the server for its draft, while on its way.
    pub(crate) asked: Option<CommandId>,
    /// The server has answered it, on this connection or one before.
    pub(crate) answered: bool,
    /// From an earlier run, not compared with the server's yet: nothing goes until it is.
    pub(crate) earlier: bool,
}

/// The channels' drafts, and the sync on its way.
#[derive(Default)]
pub(crate) struct Book {
    pub(crate) kept: HashMap<ChannelId, Kept>,
    /// Edit mode's: the draft set aside.
    pub(crate) stash: Option<Draft>,
    /// Edit mode's: the message's words as they were, so an unchanged edit isn't saved.
    pub(crate) edit_from: Option<Fragment>,
    /// The open channel's sync, a moment after its last change.
    pub(crate) pending: Option<Task<()>>,
    /// The editor's version as this view last set its text: a change at it isn't typing.
    pub(crate) set_version: Option<u64>,
    /// Drafts of an earlier run whose question failed on this connection: not asked again.
    pub(crate) passed: HashSet<ChannelId>,
}

impl ComposerView {
    /// The editor's text now.
    pub(crate) fn text(&self, cx: &gpui::App) -> Fragment {
        self.editor.read(cx).editor().to_fragment()
    }

    /// The draft in the field now: its text, and the message it replies to.
    pub(crate) fn draft(&self, cx: &gpui::App) -> Draft {
        let reply_to = self.args().and_then(|a| match a.mode {
            Mode::Reply(message) => a.reply_author.map(|author| ReplyTo { message, author }),
            _ => None,
        });
        Draft {
            words: self.text(cx),
            reply_to,
        }
    }

    /// `channel`'s draft as it stands: in the field if it is open, else as it was left.
    pub(crate) fn written(&self, channel: ChannelId, cx: &gpui::App) -> Draft {
        if self.channel() == Some(channel) && !matches!(self.mode(), Mode::Edit(_)) {
            return self.draft(cx);
        }
        let kept = self.book.kept.get(&channel);
        kept.map(|k| k.draft.clone()).unwrap_or_default()
    }

    /// Puts `text` in the editor (a draft back, a message to edit, empty after a send): not
    /// typing.
    pub(crate) fn set_text(&mut self, text: &Fragment, cx: &mut Context<Self>) {
        let version = self.editor.update(cx, |editor, cx| {
            editor.update_editor(cx, |e| {
                if text.is_empty() {
                    e.clear();
                } else {
                    e.set_fragment(text);
                }
                e.version()
            })
        });
        self.book.set_version = Some(version);
    }

    /// Shows `draft`: its words, and its reply bar.
    pub(crate) fn show_draft(&mut self, draft: &Draft, cx: &mut Context<Self>) {
        self.set_text(&draft.words, cx);
        self.set_reply(draft.reply_to, cx);
    }

    /// The editor changed: typing (unless this view set the text). Says you are typing, looks
    /// for who is being mentioned, and syncs the draft a moment later.
    pub(crate) fn changed(&mut self, cx: &mut Context<Self>) {
        self.look_for_members(cx);
        let version = self.editor.read(cx).editor().version();
        if self.book.set_version == Some(version) {
            return;
        }
        let Some(args) = self.args() else {
            return;
        };
        let said = [self.refused.take(), self.scheduled.take()];
        if said.iter().any(Option::is_some) {
            cx.notify();
        }
        if matches!(args.mode, Mode::Edit(_)) {
            return;
        }
        let channel = args.channel;
        if !self.editor.read(cx).editor().is_empty() {
            self.intent(Intent::Messaging(MessagingIntent::Typing { channel }), cx);
        }
        self.draft_changed(cx);
    }

    /// You changed the open channel's draft (typed, or began or left a reply): it syncs a
    /// moment later.
    pub(crate) fn draft_changed(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel() else {
            return;
        };
        let now_ms = (self.wall)(cx);
        let kept = self.book.kept.entry(channel).or_default();
        kept.edited = true;
        kept.typed_at_ms = now_ms;
        self.book.pending = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(draft::SYNC_AFTER).await;
            let _ = view.update(cx, |view, cx| view.sync(channel, cx));
        }));
    }

    /// Syncs `channel`'s draft now, if it was typed in since: kept on this device, then on its
    /// way to the server.
    pub(crate) fn sync(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        if self.channel() == Some(channel) {
            self.book.pending = None;
        }
        let now = self.written(channel, cx);
        let Some(kept) = self.book.kept.get_mut(&channel).filter(|k| k.edited) else {
            return;
        };
        kept.draft = now.clone();
        let (saving, earlier) = (kept.saving.clone(), kept.earlier);
        if saving.as_ref().is_some_and(|saving| saving.same(&now)) {
            return; // On its way already.
        }
        let has = {
            let drafts = self.session.read(cx).drafts();
            kept.synced || !drafts.updates(channel).is_empty()
        };
        if now.is_empty() && !has && saving.is_none() && !earlier {
            // Nothing to tell the server; a reply chosen with nothing written yet is this
            // device's alone.
            kept.edited = false;
            let keep = (now.reply_to.is_some())
                .then(|| draft::pack(&now).ok())
                .flatten();
            self.keep(channel, keep, cx);
            return;
        }
        let Ok(bytes) = draft::pack(&now) else {
            return;
        };
        self.keep(channel, Some(bytes.clone()), cx);
        if earlier {
            self.ask_draft(channel, cx);
            return;
        }
        if self.session.read(cx).engine().status().is_connected() {
            self.save(channel, now, &bytes, cx);
        }
    }

    /// Sends `draft` (packed as `bytes`) as `channel`'s: it stays typed until the server's
    /// number for it comes back.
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
                kept.saving = Some(draft);
                let outcome = self.intent(draft::intent(change), cx);
                if let Some(kept) = self.book.kept.get_mut(&channel) {
                    match outcome {
                        Outcome::Sent(id) => kept.saving_id = Some(id),
                        Outcome::Refused(_) => {
                            kept.saving = None;
                            kept.saving_id = None;
                        }
                        _ => kept.saving_id = None,
                    }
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

    /// Keeps `channel`'s draft (`bytes`) on this device until the server has it, or (`None`)
    /// keeps none.
    pub(crate) fn keep(
        &mut self,
        channel: ChannelId,
        bytes: Option<Vec<u8>>,
        cx: &mut Context<Self>,
    ) {
        let last_seq = self.session.read(cx).drafts().last_seq(channel);
        let (seen, typed_at_ms) =
            (self.book.kept.get(&channel)).map_or((0, 0), |k| (k.seen_seq, k.typed_at_ms));
        let draft = bytes.map(|bytes| KeptDraft {
            bytes,
            after_seq: seen.max(last_seq),
            written_at_ms: typed_at_ms,
        });
        if let Outcome::Refused(why) = self.intent(draft::keep(channel, draft), cx) {
            self.say_draft(channel, why.message().to_owned(), cx);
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

    /// The server has `channel`'s draft: this device needn't keep it, unless what is kept was
    /// typed later (in another composer).
    pub(crate) fn settled(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let typed_at_ms = self.book.kept.get(&channel).map_or(0, |k| k.typed_at_ms);
        let kept = self.session.read(cx).engine().kept_draft(channel);
        if kept.is_some_and(|kept| kept.written_at_ms <= typed_at_ms) {
            self.keep(channel, None, cx);
        }
    }

    /// `channel` stops showing: its draft is kept, and synced now if it was typed in.
    pub(crate) fn leave(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let draft = if matches!(self.mode(), Mode::Edit(_)) {
            // The edit is dropped; the draft set aside is the channel's.
            self.book.edit_from = None;
            self.book.stash.take().unwrap_or_default()
        } else {
            self.draft(cx)
        };
        self.book.kept.entry(channel).or_default().draft = draft;
        self.sync(channel, cx);
    }

    /// The drafts changed in the engine: your saves answered are taken in (every channel's),
    /// and the open channel's draft comes in if it is newer and nothing was typed here since.
    pub(crate) fn drafts_changed(&mut self, cx: &mut Context<Self>) {
        self.take_answers(cx);
        let Some(channel) = self.channel() else {
            return;
        };
        if matches!(self.mode(), Mode::Edit(_)) {
            return;
        }
        let (seq, draft) = self.servers(channel, cx);
        let kept = self.book.kept.entry(channel).or_default();
        // Typed and not acknowledged yet, or a send's clearing on its way (the save before it
        // would put the sent words back): nothing comes in.
        if seq <= kept.seen_seq || kept.edited || kept.saving.is_some() {
            return;
        }
        self.take_in(channel, seq, draft, cx);
    }

    /// The server's draft of `channel` as the engine has it: its number, and what it holds.
    pub(crate) fn servers(&self, channel: ChannelId, cx: &gpui::App) -> (u64, Draft) {
        let drafts = self.session.read(cx).drafts();
        (
            drafts.last_seq(channel),
            draft::restored(drafts.updates(channel)).unwrap_or_default(),
        )
    }

    /// `draft`, the server's number `seq`, is `channel`'s now: shown if it is open.
    pub(crate) fn take_in(
        &mut self,
        channel: ChannelId,
        seq: u64,
        draft: Draft,
        cx: &mut Context<Self>,
    ) {
        let differs = !self.written(channel, cx).same(&draft);
        let kept = self.book.kept.entry(channel).or_default();
        kept.seen_seq = seq;
        kept.edited = false;
        kept.earlier = false;
        kept.draft = draft.clone();
        if differs && self.channel() == Some(channel) {
            if matches!(self.mode(), Mode::Edit(_)) {
                self.book.stash = Some(draft);
            } else {
                self.show_draft(&draft, cx);
            }
        }
        self.settled(channel, cx);
    }

    /// Your saves whose numbers came back with your words: taken in. A channel's draft stays
    /// typed if it changed since (the open one's field, or a channel's kept draft).
    fn take_answers(&mut self, cx: &mut Context<Self>) {
        let saving: Vec<ChannelId> = (self.book.kept.iter())
            .filter(|(_, kept)| kept.saving.is_some())
            .map(|(channel, _)| *channel)
            .collect();
        for channel in saving {
            let (seq, answered) = self.servers(channel, cx);
            let now = self.written(channel, cx);
            let Some(kept) = self.book.kept.get_mut(&channel) else {
                continue;
            };
            let ours = (kept.saving.as_ref()).is_some_and(|saving| {
                seq > kept.seen_seq
                    && (saving.same(&answered) || (saving.is_empty() && answered.is_empty()))
            });
            if !ours {
                continue;
            }
            let saved = kept.saving.take().unwrap_or_default();
            kept.seen_seq = seq;
            kept.edited = !saved.same(&now);
            kept.saving_id = None;
            if !kept.edited && now.reply_to.is_none_or(|_| !now.is_empty()) {
                self.settled(channel, cx);
            }
        }
    }

    /// A message went: the draft is emptied here and everywhere (if there is one).
    pub(crate) fn sent(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let now_ms = (self.wall)(cx);
        if self.channel() == Some(channel) && !matches!(self.mode(), Mode::Edit(_)) {
            self.book.pending = None;
            self.show_draft(&Draft::default(), cx);
        } else if self.channel() == Some(channel) {
            self.book.stash = Some(Draft::default());
        }
        let elsewhere = !self.session.read(cx).drafts().updates(channel).is_empty();
        let kept = self.book.kept.entry(channel).or_default();
        kept.draft = Draft::default();
        kept.typed_at_ms = now_ms;
        if kept.synced || elsewhere || kept.saving.is_some() || kept.earlier {
            // Cleared everywhere, acknowledged like any save.
            kept.edited = true;
            self.sync(channel, cx);
        } else {
            kept.edited = false;
            self.keep(channel, None, cx);
        }
    }

    /// Edit mode starts: the draft is set aside (synced first) and `text` is the field's.
    pub(crate) fn set_aside(&mut self, text: &Fragment, cx: &mut Context<Self>) {
        if let Some(channel) = self.channel() {
            let now = self.draft(cx);
            self.book.kept.entry(channel).or_default().draft = now.clone();
            self.sync(channel, cx);
            self.book.stash = Some(now);
        }
        self.set_text(text, cx);
    }

    /// Edit mode ends: the draft set aside comes back.
    pub(crate) fn give_back(&mut self, cx: &mut Context<Self>) {
        self.book.edit_from = None;
        let draft = self.book.stash.take().unwrap_or_default();
        self.show_draft(&draft, cx);
    }
}
