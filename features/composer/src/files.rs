//! Files in the tray: picked with `paperclip`, dropped on the pane or pasted (G41). Each shows
//! its tile at once ("Preparing…") and begins uploading as it is ready, in the order given; a
//! tile's `x` removes it and its Try again begins it again.
//!
//! **What is read, and when.** Nothing on the UI thread. One file at a time, off it: its size
//! and kind first (a folder, a file gone or past the server's size is left out and said), then,
//! for a picture, its preview (slice 11.2): a small JPEG or PNG and its BlurHash, uploaded
//! beside it, so people see it at once and the server never decodes anything. So 50 files
//! dropped at once hold one decoded picture in memory, and a 2 GB file none of its bytes; the
//! upload streams each file from disk as it goes, and one that vanished by then fails in its
//! tile. A picture pasted from the clipboard has no file: its bytes are written to one first
//! ([`ComposerView::paste`]), beside the previews. Those are deleted once sent or removed
//! ([`kizuna_session::MadeFiles`]).
//!
//! **The composer closed meanwhile** (a thread's panel): the files being looked at go in all the
//! same, and are in the tray when the conversation is opened again, as its draft is.
//!
//! **How many.** Up to ten on a message (the contract's), counting those in the tray: the first
//! ones go in, the rest are left out and said.

use std::collections::VecDeque;
use std::path::PathBuf;

use gpui::{AsyncApp, Context, PathPromptOptions, SharedString, WeakEntity};
use kizuna_client_core::backend::media::limits::{ATTACHMENTS_MAX, SIZE_MAX, TOO_LARGE};
use kizuna_client_engine::MediaIntent;
use kizuna_client_store::UploadId;
use kizuna_client_view::composer::words;
use kizuna_session::{ChannelId, Intent, Making, PersonId, Session};
use kizuna_ui_kit::composer::Dropping;
use kizuna_ui_kit::text_editor::PastedFiles;

use crate::preparing::{LeftOut, Ready, look, look_at_pasted, name_of, said};
use crate::view::ComposerView;

/// Where files being looked at go: their composer, or, once that has closed, the conversation's
/// tray all the same.
struct Tray {
    view: WeakEntity<ComposerView>,
    session: WeakEntity<Session>,
    channel: ChannelId,
    /// Who gave them: they go in as theirs alone.
    who: Option<PersonId>,
}

impl Tray {
    /// File `n` has been looked at: it goes in.
    fn put(
        &self,
        n: u64,
        looked: Result<Ready, LeftOut>,
        cx: &mut AsyncApp,
    ) -> Result<(), LeftOut> {
        let channel = self.channel;
        if let Some(view) = self.view.upgrade() {
            return view.update(cx, |view, cx| view.prepared(channel, n, looked, cx));
        }
        let ready = looked?;
        let Some(session) = self.session.upgrade() else {
            return Ok(());
        };
        session.update(cx, |s, cx| {
            if s.engine().me() == self.who {
                ready.attach(channel, s, cx)
            } else {
                Ok(())
            }
        })
    }

    /// One more file, `name`, is being looked at; its number.
    fn add(&self, name: String, cx: &mut AsyncApp) -> u64 {
        let channel = self.channel;
        let added = (self.view).update(cx, |view, _| view.preparing.add(channel, name));
        added.unwrap_or_default()
    }

    /// Says which files didn't go in, and why.
    fn say(&self, left_out: &[LeftOut], cx: &mut AsyncApp) {
        if let Some(view) = self.view.upgrade() {
            view.update(cx, |view, cx| view.left_out(self.channel, left_out, cx));
        } else if let Some(said) = said(left_out) {
            let _ = (self.session).update(cx, |s, cx| s.announce(said, false, cx));
        }
    }
}

impl ComposerView {
    /// `paperclip`: the system's file picker; each file picked begins uploading.
    pub(crate) fn pick_files(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel() else {
            return;
        };
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |view, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let _ = view.update(cx, |view, cx| view.attach(channel, paths, cx));
        })
        .detach();
    }

    /// What dropping files on its pane does now: they are attached ("Drop to attach to
    /// #design"), or refused with why (you may not post there). `None` with no channel open.
    #[must_use]
    pub fn dropping(&self) -> Option<Dropping> {
        let model = self.model()?;
        Some(match &model.read_only {
            Some(why) => Dropping::Refuses(SharedString::from(why.clone())),
            None => Dropping::Takes(words::drop_to_attach(&model.placeholder).into()),
        })
    }

    /// Files dropped on its pane, by where they are: attached in the open channel.
    pub fn drop_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let may = self.model().is_some_and(|m| m.read_only.is_none());
        if let Some(channel) = self.channel().filter(|_| may) {
            self.attach(channel, paths, cx);
        }
    }

    /// Files pasted in the field, or a picture: its bytes are written to a file of the app's
    /// own first, off the UI thread, and it goes as any file does.
    pub(crate) fn paste(&mut self, pasted: PastedFiles, cx: &mut Context<Self>) {
        let Some(channel) = self.channel() else {
            return;
        };
        let (format, bytes) = match pasted {
            PastedFiles::Paths(paths) => {
                self.attach(channel, paths, cx);
                return;
            }
            PastedFiles::Picture { format, bytes } => (format, bytes),
        };
        if self.room(channel, cx) == 0 {
            self.left_out(channel, &[LeftOut::NoRoom], cx);
            return;
        }
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > SIZE_MAX {
            self.left_out(channel, &[LeftOut::Refused(TOO_LARGE.to_owned())], cx);
            return;
        }
        let extension = format.extension();
        let filename = words::pasted(extension);
        let n = self.preparing.add(channel, filename.clone());
        cx.notify();
        let (tray, making) = self.tray(channel, cx);
        cx.spawn(async move |_, cx| {
            let looked = cx
                .background_executor()
                .spawn(async move { look_at_pasted(bytes, extension, filename, making.as_ref()) })
                .await;
            if let Err(why) = tray.put(n, looked, cx) {
                tray.say(&[why], cx);
            }
        })
        .detach();
    }

    /// `channel`'s tray, and what makes files for it (none: nowhere to).
    fn tray(&self, channel: ChannelId, cx: &Context<Self>) -> (Tray, Option<Making>) {
        let session = self.session.read(cx);
        let tray = Tray {
            view: cx.weak_entity(),
            session: self.session.downgrade(),
            channel,
            who: session.engine().me(),
        };
        (tray, session.made_files().map(|files| files.making()))
    }

    /// How many more files `channel`'s message takes.
    fn room(&self, channel: ChannelId, cx: &gpui::App) -> usize {
        let going = self.session.read(cx).uploads().in_channel(channel).count();
        let waiting = self.preparing.in_channel(channel).count();
        ATTACHMENTS_MAX.saturating_sub(going + waiting)
    }

    /// Shows a tile for each of `paths` there is room for in `channel`'s composer at once, then
    /// begins uploading each, in order, as it has been looked at off the UI thread. One left
    /// out (a folder, a file gone) leaves its place to the next.
    pub(crate) fn attach(
        &mut self,
        channel: ChannelId,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let mut rest = VecDeque::from(paths);
        let mut waiting: VecDeque<(u64, PathBuf)> = VecDeque::new();
        for _ in 0..self.room(channel, cx) {
            let Some(path) = rest.pop_front() else {
                break;
            };
            waiting.push_back((self.preparing.add(channel, name_of(&path)), path));
        }
        cx.notify();
        let (tray, making) = self.tray(channel, cx);
        cx.spawn(async move |_, cx| {
            let mut left_out = Vec::new();
            while let Some((n, path)) = waiting.pop_front() {
                let making = making.clone();
                let looked = cx
                    .background_executor()
                    .spawn(async move { look(&path, name_of(&path), making.as_ref()) })
                    .await;
                let Err(why) = tray.put(n, looked, cx) else {
                    continue;
                };
                left_out.push(why);
                if let Some(next) = rest.pop_front() {
                    waiting.push_back((tray.add(name_of(&next), cx), next));
                }
            }
            left_out.extend((!rest.is_empty()).then_some(LeftOut::NoRoom));
            tray.say(&left_out, cx);
        })
        .detach();
    }

    /// File `n` has been looked at: it begins uploading, unless it was removed meanwhile.
    fn prepared(
        &mut self,
        channel: ChannelId,
        n: u64,
        looked: Result<Ready, LeftOut>,
        cx: &mut Context<Self>,
    ) -> Result<(), LeftOut> {
        cx.notify();
        if !self.preparing.take(n) {
            return Ok(());
        }
        let ready = looked?;
        self.session
            .update(cx, |s, cx| ready.attach(channel, s, cx))
    }

    /// Says which files didn't go in, and why: over the frame, or aloud if `channel` is no
    /// longer the one shown.
    fn left_out(&mut self, channel: ChannelId, files: &[LeftOut], cx: &mut Context<Self>) {
        let Some(said) = said(files) else {
            return;
        };
        if self.channel() == Some(channel) {
            self.refuse(said, cx);
        } else {
            self.session.update(cx, |s, cx| s.announce(said, false, cx));
        }
    }

    /// A preparing tile's `x`: the file never begins uploading.
    pub(crate) fn remove_preparing(&mut self, n: u64, cx: &mut Context<Self>) {
        if self.preparing.take(n) {
            cx.notify();
        }
    }

    /// A tile's `x`: the file goes (its upload cancelled).
    pub(crate) fn remove_file(&mut self, upload: UploadId, cx: &mut Context<Self>) {
        self.intent(Intent::Media(MediaIntent::RemoveUpload { upload }), cx);
    }

    /// A failed tile's Try again.
    pub(crate) fn retry_file(&mut self, upload: UploadId, cx: &mut Context<Self>) {
        self.intent(Intent::Media(MediaIntent::RetryUpload { upload }), cx);
    }
}
