//! Each channel's draft: its words and the message they reply to, kept as you switch channels,
//! synced across your devices a moment after you stop typing
//! (`kizuna_client_view::composer::draft`: whole snapshots, the newest wins), and given back as
//! you return. A draft another device changed comes in while you haven't typed here since;
//! while you have, yours wins when it syncs. How one is kept on this device and goes is
//! [`super::syncing`]'s; one typed with no connection, or in an earlier run, is compared with
//! the server's first ([`super::earlier`]).
//!
//! Edit mode sets the draft aside and gives it back after (a message being edited is never a
//! draft).

use std::collections::{HashMap, HashSet};

use gpui::Context;
use kizuna_client_engine::MessagingIntent;
use kizuna_client_view::composer::Mode;
use kizuna_client_view::composer::draft::{self, Draft, ReplyTo};
#[cfg(doc)]
use kizuna_client_view::composer::newest;
use kizuna_rich_text::Fragment;
use kizuna_session::{ChannelId, CommandId, Intent};

use crate::syncing::Typing;
use crate::view::ComposerView;

/// One channel's draft here.
#[derive(Default)]
pub(crate) struct Kept {
    pub(crate) draft: Draft,
    /// Typed since its last save was acknowledged (or since it came back).
    pub(crate) edited: bool,
    /// When it was last typed in (the host's wall clock).
    pub(crate) typed_at_ms: i64,
    /// The save on its way (empty: a clearing), until the command it went as is answered.
    pub(crate) saving: Option<Draft>,
    /// The command that save went as.
    pub(crate) saving_id: Option<CommandId>,
    /// A save not known to have reached the server (its connection dropped, or it failed): what
    /// the server has may be it.
    pub(crate) lost: Option<Draft>,
    /// The words it began from: the server's, those an earlier run left, or none after a send.
    /// What was typed is what it has besides ([`newest::both`]).
    pub(crate) base: Draft,
    /// When those were written here (`None`: they are the server's).
    pub(crate) began_ms: Option<i64>,
    /// When it was first typed in after that.
    pub(crate) first_ms: Option<i64>,
    /// Typed in while the server had yet to say what it has: when it had last been typed in
    /// before (`i64::MIN`: it hadn't).
    pub(crate) unheard_ms: Option<i64>,
    /// The newest draft number taken in, or that this one was written after.
    pub(crate) seen_seq: u64,
    /// The server's draft was empty at that number (emptying one leaves its number as it was).
    pub(crate) seen_empty: bool,
    /// "This draft is too long to sync." was said.
    pub(crate) said_too_big: bool,
    /// A draft was synced from here since it was last emptied: a send empties it everywhere.
    pub(crate) synced: bool,
    /// The question to the server for its draft, while on its way.
    pub(crate) asked: Option<CommandId>,
    /// The server has answered it, and since then this computer has heard of every change: false
    /// again as it sleeps, and as a connection opens. Until then the draft here may be an old
    /// one, so nothing of it goes.
    pub(crate) answered: bool,
    /// Typed where the server couldn't be told, or hadn't said what it has (an earlier run, no
    /// connection, a moment after waking): nothing goes until it is compared with the server's.
    pub(crate) unchecked: bool,
    /// Read from what this device keeps, not typed in here: another composer of this app may
    /// see to it.
    pub(crate) borrowed: bool,
}

impl Kept {
    /// It goes on from `words`, written here at `at_ms`, or (`None`) the server's: nothing is
    /// typed since.
    pub(crate) fn began_from(&mut self, words: Draft, at_ms: Option<i64>) {
        self.base = words;
        self.began_ms = at_ms;
        self.first_ms = None;
        self.unheard_ms = None;
    }

    /// It is typed in now, before the server has said what it has.
    fn unheard(&mut self) {
        let before = if self.edited {
            self.typed_at_ms
        } else {
            i64::MIN
        };
        self.unheard_ms.get_or_insert(before);
    }
}

/// The channels' drafts, and the sync on its way.
#[derive(Default)]
pub(crate) struct Book {
    pub(crate) kept: HashMap<ChannelId, Kept>,
    /// Edit mode's: the draft set aside.
    pub(crate) stash: Option<Draft>,
    /// Edit mode's: the message's words as they were, so an unchanged edit isn't saved.
    pub(crate) edit_from: Option<Fragment>,
    /// The open channel's typing, until it syncs.
    pub(crate) typing: Option<Typing>,
    /// The editor's version as this view last set its text: a change at it isn't typing.
    pub(crate) set_version: Option<u64>,
    /// Drafts whose question failed on this connection: not asked again.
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

    /// You changed the open channel's draft (typed, or began or left a reply): it is on this
    /// device within a second, and syncs as you pause.
    pub(crate) fn draft_changed(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel() else {
            return;
        };
        let typed_at_ms = self.typed_now(channel, cx);
        let kept = self.book.kept.entry(channel).or_default();
        if !kept.answered {
            kept.unheard();
            kept.unchecked = true;
        }
        kept.first_ms.get_or_insert(typed_at_ms);
        kept.edited = true;
        kept.borrowed = false;
        kept.typed_at_ms = typed_at_ms;
        self.typing(channel, cx);
    }

    /// Now, for words typed in `channel`: the newest there are, so never before those kept here
    /// (the clock may have been set back since).
    fn typed_now(&self, channel: ChannelId, cx: &gpui::App) -> i64 {
        let kept = self.session.read(cx).engine().kept_draft(channel);
        kept.map_or(i64::MIN, |k| k.written_at_ms)
            .max((self.wall)(cx))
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

    /// The drafts changed in the engine: the open channel's comes in if it is newer and nothing
    /// was typed here since.
    pub(crate) fn drafts_changed(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel() else {
            return;
        };
        if matches!(self.mode(), Mode::Edit(_)) {
            return;
        }
        let drafts = self.session.read(cx).drafts();
        let (seq, empty) = (drafts.last_seq(channel), drafts.updates(channel).is_empty());
        let kept = self.book.kept.entry(channel).or_default();
        // Emptied on another device, it has the number it had.
        let news = seq > kept.seen_seq || (seq == kept.seen_seq && empty && !kept.seen_empty);
        // Typed and not acknowledged yet, or a send's clearing on its way (the save before it
        // would put the sent words back): nothing comes in.
        if !news || kept.edited || kept.saving.is_some() {
            return;
        }
        let (seq, draft) = self.servers(channel, cx);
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
        let empty = self.session.read(cx).drafts().updates(channel).is_empty();
        let kept = self.book.kept.entry(channel).or_default();
        kept.seen_seq = seq;
        kept.seen_empty = empty;
        kept.edited = false;
        kept.unchecked = false;
        kept.began_from(draft.clone(), None);
        self.shown_now(channel, &draft, cx);
        self.settled(channel, cx);
    }

    /// `draft` is `channel`'s here now: in the field if it is open and reads otherwise (set
    /// aside while a message is edited).
    pub(crate) fn shown_now(&mut self, channel: ChannelId, draft: &Draft, cx: &mut Context<Self>) {
        let differs = !self.written(channel, cx).same(draft);
        self.book.kept.entry(channel).or_default().draft = draft.clone();
        if self.channel() != Some(channel) {
            return;
        }
        if matches!(self.mode(), Mode::Edit(_)) {
            self.book.stash = Some(draft.clone());
        } else if differs {
            self.show_draft(draft, cx);
        }
    }

    /// A message went: the draft is emptied here and everywhere (if there is one).
    pub(crate) fn sent(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let typed_at_ms = self.typed_now(channel, cx);
        self.book.typing.take_if(|t| t.is_of(channel));
        if self.channel() == Some(channel) && !matches!(self.mode(), Mode::Edit(_)) {
            self.show_draft(&Draft::default(), cx);
        } else if self.channel() == Some(channel) {
            self.book.stash = Some(Draft::default());
        }
        let elsewhere = !self.session.read(cx).drafts().updates(channel).is_empty();
        let kept = self.book.kept.entry(channel).or_default();
        kept.draft = Draft::default();
        if kept.answered {
            kept.began_from(Draft::default(), Some(typed_at_ms));
        } else {
            // It was sent without seeing the server's, which stays if it is newer.
            kept.unheard();
            let unheard_ms = kept.unheard_ms;
            kept.began_from(Draft::default(), None);
            kept.unheard_ms = unheard_ms;
        }
        kept.typed_at_ms = typed_at_ms;
        kept.borrowed = false;
        // A save not acknowledged may be there: emptied everywhere too, acknowledged like any
        // save.
        let known = kept.synced || kept.saving.is_some() || kept.lost.is_some();
        kept.edited = known || elsewhere || kept.unchecked;
        if kept.edited {
            self.sync(channel, cx);
        } else {
            self.settled(channel, cx);
        }
    }

    /// Edit mode starts: the draft is set aside (synced first) and `text` is the field's.
    pub(crate) fn set_aside(&mut self, text: &Fragment, cx: &mut Context<Self>) {
        if let Some(channel) = self.channel() {
            let now = self.draft(cx);
            self.book.kept.entry(channel).or_default().draft = now;
            self.sync(channel, cx);
            // What it is after that: another composer here may have written it later.
            self.book.stash = self.book.kept.get(&channel).map(|k| k.draft.clone());
        }
        self.set_text(text, cx);
    }

    /// Edit mode ends: the draft set aside comes back.
    pub(crate) fn give_back(&mut self, cx: &mut Context<Self>) {
        self.book.edit_from = None;
        let draft = self.book.stash.take().unwrap_or_default();
        self.show_draft(&draft, cx);
        // One another device changed meanwhile.
        self.drafts_changed(cx);
    }
}
