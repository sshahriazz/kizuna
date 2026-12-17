//! Each channel's text: kept as you switch channels, synced across your devices as a draft a
//! moment after you stop typing (`kizuna_client_view::composer::draft`: whole snapshots, the
//! newest wins), and given back as you return. A draft another device changed comes in while
//! you haven't typed here since; while you have, yours wins when it syncs.
//!
//! Your own save is acknowledged when its number comes back with your words: until then the
//! text counts as typed (an incoming draft doesn't replace it, and a save that failed goes again
//! with the next sync), and while a send's clearing is on its way nothing comes in (the echo of
//! the save before it would put the sent words back). A save answered with an error, or lost
//! with the connection, stops being on its way (drafts come in again) but stays typed, so it goes
//! again. As the app quits, syncs still waiting go, and the quit waits for the saves on their way
//! to be answered (GPUI bounds the wait); nothing goes if quitting leaves nothing of the person.
//!
//! Edit mode sets the draft aside and gives it back after (a message being edited is never a
//! draft).

use std::collections::HashMap;
use std::future::Future;

use gpui::{Context, SharedString, Task};
use kizuna_client_engine::MessagingIntent;
use kizuna_client_view::composer::draft::{self, NotKept};
use kizuna_client_view::composer::{Mode, words};
use kizuna_rich_text::Fragment;
use kizuna_session::{ChannelId, CommandId, Intent, Outcome};

use crate::view::ComposerView;

/// One channel's text here.
#[derive(Default)]
struct Kept {
    text: Fragment,
    /// Typed since its last save was acknowledged (or since it came back).
    edited: bool,
    /// The words of the save on its way (empty: a clearing), until its number comes back.
    saving: Option<Fragment>,
    /// The command that save went as.
    saving_id: Option<CommandId>,
    /// The newest draft number taken in.
    seen_seq: u64,
    /// "This draft is too big to save." was said.
    said_too_big: bool,
    /// A draft was synced from here since it was last emptied: a send empties it everywhere.
    synced: bool,
}

/// The channels' texts, and the sync on its way.
#[derive(Default)]
pub(crate) struct Book {
    kept: HashMap<ChannelId, Kept>,
    /// Edit mode's: the draft set aside.
    stash: Option<Fragment>,
    /// Edit mode's: the mode it started from (replying, or writing), back as it ends.
    pub(crate) before_edit: Option<Mode>,
    /// Edit mode's: the message's words as they were, so an unchanged edit isn't saved.
    pub(crate) edit_from: Option<Fragment>,
    /// The open channel's sync, a moment after its last change.
    pending: Option<Task<()>>,
    /// The editor's version as this view last set its text: a change at it isn't typing.
    pub(crate) set_version: Option<u64>,
}

impl ComposerView {
    /// The editor's text now.
    pub(crate) fn text(&self, cx: &gpui::App) -> Fragment {
        self.editor.read(cx).editor().to_fragment()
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

    /// The editor changed: typing (unless this view set the text). Says you are typing, and
    /// syncs the draft a moment later.
    pub(crate) fn changed(&mut self, cx: &mut Context<Self>) {
        let version = self.editor.read(cx).editor().version();
        if self.book.set_version == Some(version) {
            return;
        }
        let Some(args) = self.args() else {
            return;
        };
        if self.refused.take().is_some() {
            cx.notify();
        }
        if matches!(args.mode, Mode::Edit(_)) {
            return;
        }
        let channel = args.channel;
        self.book.kept.entry(channel).or_default().edited = true;
        if !self.editor.read(cx).editor().is_empty() {
            self.intent(Intent::Messaging(MessagingIntent::Typing { channel }), cx);
        }
        self.book.pending = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(draft::SYNC_AFTER).await;
            let _ = view.update(cx, |view, cx| view.sync(channel, cx));
        }));
    }

    /// Syncs `channel`'s draft now, if it was typed in since.
    pub(crate) fn sync(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        self.book.pending = None;
        let open = self.channel() == Some(channel) && !matches!(self.mode(), Mode::Edit(_));
        let text = if open {
            self.text(cx)
        } else {
            match self.book.kept.get(&channel) {
                Some(kept) => kept.text.clone(),
                None => return,
            }
        };
        let last_seq = self.session.read(cx).drafts().last_seq(channel);
        let kept = self.book.kept.entry(channel).or_default();
        if !kept.edited {
            return;
        }
        kept.text = text.clone();
        if kept
            .saving
            .as_ref()
            .is_some_and(|saving| same(saving, &text))
        {
            return; // On its way already.
        }
        match draft::change(channel, &text, last_seq) {
            Ok(change) => {
                kept.said_too_big = false;
                kept.synced = !change.clear;
                // Still typed until it is acknowledged: a refused or lost save goes again.
                kept.saving = Some(text);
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
                if !kept.said_too_big {
                    kept.said_too_big = true;
                    self.refused = Some(SharedString::new_static(words::TOO_BIG_TO_SAVE));
                    cx.notify();
                }
            }
            Err(NotKept::Unwritable) => {}
        }
    }

    /// `channel` stops showing: its text is kept, and synced now if it was typed in.
    pub(crate) fn leave(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        if matches!(self.mode(), Mode::Edit(_)) {
            // The edit is dropped; the draft set aside is the channel's text.
            let stash = self.book.stash.take().unwrap_or_default();
            self.book.kept.entry(channel).or_default().text = stash;
            self.book.before_edit = None;
            self.book.edit_from = None;
        } else {
            let text = self.text(cx);
            self.book.kept.entry(channel).or_default().text = text;
        }
        self.sync(channel, cx);
    }

    /// `channel` shows: its text comes back (kept here, else the draft the engine has), and
    /// the first time, its draft is asked for.
    pub(crate) fn arrive(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let first = !self.book.kept.contains_key(&channel);
        let text = if first {
            let (seq, text) = {
                let drafts = self.session.read(cx).drafts();
                (
                    drafts.last_seq(channel),
                    draft::restored(drafts.updates(channel)),
                )
            };
            let kept = self.book.kept.entry(channel).or_default();
            kept.seen_seq = seq;
            kept.text = text.unwrap_or_default();
            kept.text.clone()
        } else {
            self.book
                .kept
                .get(&channel)
                .map(|k| k.text.clone())
                .unwrap_or_default()
        };
        self.set_text(&text, cx);
        if first {
            self.intent(
                Intent::Messaging(MessagingIntent::FetchDraft { channel }),
                cx,
            );
        }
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
        let (seq, text) = {
            let drafts = self.session.read(cx).drafts();
            (
                drafts.last_seq(channel),
                draft::restored(drafts.updates(channel)).unwrap_or_default(),
            )
        };
        let kept = self.book.kept.entry(channel).or_default();
        // Typed and not acknowledged yet, or a send's clearing on its way (the save before it
        // would put the sent words back): nothing comes in.
        if seq <= kept.seen_seq || kept.edited || kept.saving.is_some() {
            return;
        }
        kept.seen_seq = seq;
        kept.text = text.clone();
        if !same(&self.text(cx), &text) {
            self.set_text(&text, cx);
        }
    }

    /// Your saves whose numbers came back with your words: taken in. A channel's text stays
    /// typed if it changed since (the open one's field, or a channel's kept text).
    fn take_answers(&mut self, cx: &mut Context<Self>) {
        let open = self
            .channel()
            .filter(|_| !matches!(self.mode(), Mode::Edit(_)));
        let field = open.map(|_| self.text(cx));
        let drafts = self.session.read(cx).drafts();
        for (channel, kept) in &mut self.book.kept {
            let Some(saving) = &kept.saving else {
                continue;
            };
            let seq = drafts.last_seq(*channel);
            if seq <= kept.seen_seq {
                continue;
            }
            let answered = draft::restored(drafts.updates(*channel)).unwrap_or_default();
            if !same(saving, &answered) {
                continue;
            }
            let now = match (open, &field) {
                (Some(open), Some(field)) if open == *channel => field,
                _ => &kept.text,
            };
            kept.seen_seq = seq;
            kept.edited = !same(saving, now);
            kept.saving = None;
            kept.saving_id = None;
        }
    }

    /// Command `id` was answered with an error: if it was a save, it is no longer on its way
    /// (drafts come in again), and the text stays typed, so it goes again with the next sync.
    pub(crate) fn save_failed(&mut self, id: CommandId) {
        if let Some(kept) = self
            .book
            .kept
            .values_mut()
            .find(|kept| kept.saving_id == Some(id))
        {
            kept.saving = None;
            kept.saving_id = None;
        }
    }

    /// A connection opened: saves sent before it may never be answered, so none is on its way
    /// (their texts stay typed, and go again with the next sync).
    pub(crate) fn reconnected(&mut self) {
        for kept in self.book.kept.values_mut() {
            kept.saving = None;
            kept.saving_id = None;
        }
    }

    /// A message went: the draft is emptied here and everywhere (if there is one).
    pub(crate) fn sent(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        self.book.pending = None;
        self.set_text(&Fragment::default(), cx);
        let elsewhere = !self.session.read(cx).drafts().updates(channel).is_empty();
        let kept = self.book.kept.entry(channel).or_default();
        kept.text = Fragment::default();
        if std::mem::take(&mut kept.synced) || elsewhere {
            // Cleared everywhere, acknowledged like any save.
            kept.edited = true;
            self.sync(channel, cx);
        } else {
            kept.edited = false;
            kept.saving = None;
            kept.saving_id = None;
        }
    }

    /// The app quits (`cx.on_app_quit`): every channel's text not yet acknowledged syncs now
    /// (the one waiting for a pause in typing too), and the future ends once the saves on
    /// their way are answered (GPUI waits for it, up to its shutdown timeout). Nothing goes if
    /// quitting leaves nothing of the person here (the session's quit, which runs first, wiped
    /// their data).
    pub fn at_quit(&mut self, cx: &mut Context<Self>) -> impl Future<Output = ()> + use<> {
        let answered = if self.session.read(cx).leaves_nothing_at_quit() {
            None
        } else {
            self.flush(cx);
            let ids: Vec<CommandId> = self
                .book
                .kept
                .values()
                .filter_map(|k| k.saving_id)
                .collect();
            self.session.read(cx).answers_to(&ids)
        };
        async move {
            if let Some(answered) = answered {
                answered.await;
            }
        }
    }

    /// Every channel's text not yet acknowledged syncs now.
    fn flush(&mut self, cx: &mut Context<Self>) {
        let channels: Vec<ChannelId> = self
            .book
            .kept
            .iter()
            .filter(|(_, kept)| kept.edited)
            .map(|(channel, _)| *channel)
            .collect();
        for channel in channels {
            self.sync(channel, cx);
        }
        self.book.pending = None;
    }

    /// Edit mode starts: the draft is set aside (synced first) and `text` is the field's.
    pub(crate) fn set_aside(&mut self, text: &Fragment, cx: &mut Context<Self>) {
        if let Some(channel) = self.channel() {
            let now = self.text(cx);
            self.book.kept.entry(channel).or_default().text = now.clone();
            self.sync(channel, cx);
            self.book.stash = Some(now);
        }
        self.set_text(text, cx);
    }

    /// Edit mode ends: the draft set aside comes back.
    pub(crate) fn give_back(&mut self, cx: &mut Context<Self>) {
        self.book.edit_from = None;
        let text = self.book.stash.take().unwrap_or_default();
        self.set_text(&text, cx);
    }
}

/// The same words, whatever spaces end them.
fn same(a: &Fragment, b: &Fragment) -> bool {
    a.clone().trimmed() == b.clone().trimmed()
}
