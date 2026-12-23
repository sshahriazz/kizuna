//! The files the person is uploading (the catalog's `UploadQueue`, C24;
//! slices 11.1, 11.2 and 11.5): files attached in a composer until the
//! message is sent, their previews, and a new profile picture or
//! workspace icon until it is put to use.
//!
//! - **Begun, then streamed.** Each is begun (`media.begin_upload`,
//!   `begin_preview` or `begin_picture`) for a one-time ticket; the host
//!   streams its bytes from where they are (`source`, never read here)
//!   and says how far it got and how it ended. No byte passes through
//!   the store.
//! - **Going again.** Busy: the same ticket after the server's wait,
//!   unless its token would have run out by then. Its token spent or run
//!   out, or the bytes broke off: begun again, up to [`BEGINS_MAX`] times
//!   in all. Too big, not allowed, not found: given up, in the server's
//!   words. A refused begin is given up too (Retry begins again).
//! - **Previews** wait for their file: begun once it is in, and shown on
//!   it once uploaded. One that fails is dropped: the file goes without.
//! - **Removed** (the composer's ×): what was begun is cancelled at the
//!   server, and a stream still going is stopped.
//! - **Sent** with a message ([`Uploads::sent`]): off the list, and
//!   remembered for the run ([`Uploads::sent_file`], the last
//!   [`SENT_KEPT`]): the rows show your own files from this device, never
//!   downloading what is already here.
//! - **Files the host made** (a pasted picture: [`Uploads::made_here`];
//!   each preview) are done with as they leave the list
//!   ([`UploadStep::Discard`]), so none stays on the device.
//! - **Pictures** leave the list once uploaded: the profile or the
//!   workspace takes them ([`UploadStep::Use`]). One the server won't put
//!   to use is kept with why ([`Uploads::unused`]), to try again.
//! - Signing out or in forgets them (streams still going are stopped).

mod again;
mod using;

pub use using::Unused;

use std::collections::BTreeSet;

use kizuna_client_core::backend::media::{
    FilePreview, MediaFile, PictureFor, PreviewDraft, UploadTicket,
};
use kizuna_client_core::backend::{
    AttachmentId, BackendError, ChannelId, CommandId, MediaReply, Moment, Reply,
};

/// How many times one upload is begun before it is given up on.
pub const BEGINS_MAX: u32 = 3;

/// How many files sent from here are remembered ([`Uploads::sent_file`]).
pub const SENT_KEPT: usize = 64;

/// An upload, by this device's count (never sent to the server).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UploadId(u64);

impl UploadId {
    /// The count, for the host's bookkeeping and logs.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// What an upload is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadFor {
    /// A file attached in this channel's composer.
    File(ChannelId),
    /// The preview of upload `of` (an image or a video), made on the
    /// device: begun once that file is in.
    Preview { of: UploadId, draft: PreviewDraft },
    /// A new profile picture or workspace icon.
    Picture(PictureFor),
}

/// Where an upload is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadState {
    /// Not begun yet: a preview waiting for its file.
    Held,
    /// Its begin is on its way (that command).
    Beginning(CommandId),
    /// The host is streaming its bytes: `sent` of them so far.
    Sending {
        ticket: UploadTicket,
        /// When it was begun (its token lasts the contract's
        /// `UPLOAD_TOKEN_MS` from about then).
        begun_at: Moment,
        sent: u64,
    },
    /// Going again `at` then: with the same ticket, or begun again.
    Again {
        at: Moment,
        ticket: Option<(UploadTicket, Moment)>,
    },
    /// In: a file to send with a message.
    Ready(MediaFile),
    /// Given up on: why, in the server's words (Retry begins again).
    Failed(String),
}

/// One upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub id: UploadId,
    pub of: UploadFor,
    /// The host's handle on the bytes (a path, a URI): never read here.
    pub source: String,
    /// As it will be stored (the contract's `filename` rules applied).
    pub filename: String,
    pub size_bytes: u64,
    pub state: UploadState,
    /// Begun this many times since added (or since Retry).
    pub begins: u32,
    /// The small picture its tile shows: its preview, made on this device
    /// (the original is never read for the tile).
    pub shown: Option<String>,
    /// The host made the file for this upload alone.
    pub made_here: bool,
}

impl Upload {
    /// Still on its way: neither in nor given up on.
    #[must_use]
    pub fn going(&self) -> bool {
        !matches!(self.state, UploadState::Ready(_) | UploadState::Failed(_))
    }

    /// The files the host made for it, to delete once it is over: its own
    /// if so, and its preview's.
    fn discards(&self) -> impl Iterator<Item = UploadStep> + use<> {
        let own = self.made_here.then(|| self.source.clone());
        (own.into_iter().chain(self.shown.clone())).map(UploadStep::Discard)
    }
}

/// What the store wants done next: the engine sends the commands and
/// hands the host the streams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadStep {
    /// Begin this upload, then [`Uploads::asked`].
    Begin(UploadId),
    /// Stream this upload's bytes with its ticket.
    Send(UploadId),
    /// Stop streaming this upload's bytes.
    Stop(UploadId),
    /// Cancel this file at the server: begun, and not wanted now.
    Cancel(AttachmentId),
    /// The host made the file at this source for an upload that is over:
    /// it is to be deleted.
    Discard(String),
    /// This picture is in: put it on the profile or the workspace.
    Use(PictureFor, AttachmentId),
}

/// A file sent from this device this run: what the server has, and where
/// its bytes are here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentFile {
    pub file: MediaFile,
    /// The host's handle on the bytes it was sent from.
    pub source: String,
}

/// The uploads store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uploads {
    list: Vec<Upload>,
    /// Files sent from here, oldest first, at most [`SENT_KEPT`].
    sent: Vec<SentFile>,
    /// The last id given.
    last: u64,
    /// Begins on their way whose upload was removed: cancelled once begun.
    abandoned: BTreeSet<CommandId>,
    /// Pictures being put to use: the command, for what, the file.
    using: Vec<(CommandId, PictureFor, AttachmentId)>,
    /// Pictures the server wouldn't put to use.
    unused: Vec<Unused>,
}

impl Uploads {
    /// Every upload, oldest first.
    #[must_use]
    pub fn list(&self) -> &[Upload] {
        &self.list
    }

    #[must_use]
    pub fn get(&self, id: UploadId) -> Option<&Upload> {
        self.list.iter().find(|u| u.id == id)
    }

    /// File `id`, if it was sent from here this run (one of the last
    /// [`SENT_KEPT`]).
    #[must_use]
    pub fn sent_file(&self, id: AttachmentId) -> Option<&SentFile> {
        self.sent.iter().rev().find(|s| s.file.id == id)
    }

    /// The files attached in `channel`'s composer, in the order attached.
    pub fn in_channel(&self, channel: ChannelId) -> impl Iterator<Item = &Upload> {
        self.list
            .iter()
            .filter(move |u| u.of == UploadFor::File(channel))
    }

    /// The files of `channel`'s composer that are in, to send with the
    /// message, in the order attached.
    #[must_use]
    pub fn ready_files(&self, channel: ChannelId) -> Vec<AttachmentId> {
        self.in_channel(channel)
            .filter_map(|u| match &u.state {
                UploadState::Ready(file) => Some(file.id),
                _ => None,
            })
            .collect()
    }

    /// Nothing of `channel`'s composer is still on its way (the previews
    /// of files in included; a file given up on isn't): the message may
    /// go.
    #[must_use]
    pub fn settled(&self, channel: ChannelId) -> bool {
        self.in_channel(channel).all(|u| match u.state {
            UploadState::Ready(_) => self.previews_of(u.id).next().is_none(),
            UploadState::Failed(_) => true,
            _ => false,
        })
    }

    /// The new picture for `of` on its way, if any.
    #[must_use]
    pub fn picture(&self, of: PictureFor) -> Option<&Upload> {
        self.list.iter().find(|u| u.of == UploadFor::Picture(of))
    }

    /// When an upload waiting to go again is due (the engine's wake).
    #[must_use]
    pub fn next_wake(&self) -> Option<Moment> {
        self.list
            .iter()
            .filter_map(|u| match u.state {
                UploadState::Again { at, .. } => Some(at),
                _ => None,
            })
            .min()
    }

    /// A new upload of `size_bytes` from `source`, not begun: the engine
    /// begins it ([`UploadStep::Begin`]) unless it is a preview, which waits for
    /// its file.
    pub fn add(
        &mut self,
        of: UploadFor,
        source: String,
        filename: String,
        size_bytes: u64,
    ) -> UploadId {
        if let UploadFor::Picture(picture) = &of {
            self.unused.retain(|u| u.of != *picture);
        }
        self.last = self.last.saturating_add(1);
        let id = UploadId(self.last);
        self.list.push(Upload {
            id,
            of,
            source,
            filename,
            size_bytes,
            state: UploadState::Held,
            begins: 0,
            shown: None,
            made_here: false,
        });
        id
    }

    /// `id`'s tile shows the picture at `source` (its preview).
    pub fn show_as(&mut self, id: UploadId, source: String) {
        if let Some(u) = self.get_mut(id) {
            u.shown = Some(source);
        }
    }

    /// `id`'s file was made by the host for this upload alone (a pasted
    /// picture): nothing shows it from here once it went.
    pub fn made_here(&mut self, id: UploadId) {
        if let Some(u) = self.get_mut(id) {
            u.made_here = true;
        }
    }

    /// `id`'s begin went as command `command`.
    pub fn asked(&mut self, id: UploadId, command: CommandId) {
        if let Some(u) = self.get_mut(id) {
            u.state = UploadState::Beginning(command);
            u.begins = u.begins.saturating_add(1);
        }
    }

    /// The server's answer to command `id`, at `now`.
    pub fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) -> Vec<UploadStep> {
        let begun = match result {
            Ok(Reply::Media(MediaReply::UploadBegun(ticket))) => Some(ticket),
            _ => None,
        };
        if self.abandoned.remove(&id) {
            return begun
                .map(|t| UploadStep::Cancel(t.file))
                .into_iter()
                .collect();
        }
        let Some(upload) = self
            .list
            .iter()
            .find(|u| u.state == UploadState::Beginning(id))
            .map(|u| u.id)
        else {
            return Vec::new();
        };
        match (begun, result) {
            (Some(ticket), _) => {
                self.set(
                    upload,
                    UploadState::Sending {
                        ticket: ticket.clone(),
                        begun_at: now,
                        sent: 0,
                    },
                );
                vec![UploadStep::Send(upload)]
            }
            (None, Err(e)) => self.fail(upload, e.message()),
            (None, Ok(_)) => Vec::new(),
        }
    }

    /// The host has streamed `sent` bytes of `id`; true if that is news.
    pub fn progress(&mut self, id: UploadId, sent: u64) -> bool {
        match self.get_mut(id).map(|u| &mut u.state) {
            Some(UploadState::Sending { sent: was, .. }) if *was != sent => {
                *was = sent;
                true
            }
            _ => false,
        }
    }

    /// Removes `id` and its preview (the composer's ×, or a picture
    /// replaced): what was begun is cancelled, a stream is stopped.
    pub fn remove(&mut self, id: UploadId) -> Vec<UploadStep> {
        let gone: Vec<UploadId> = std::iter::once(id).chain(self.previews_of(id)).collect();
        let mut steps = Vec::new();
        for upload in gone {
            let Some(at) = self.list.iter().position(|u| u.id == upload) else {
                continue;
            };
            let u = self.list.remove(at);
            let discards = u.discards();
            match u.state {
                UploadState::Beginning(command) => {
                    self.abandoned.insert(command);
                }
                UploadState::Sending { ticket, .. } => {
                    steps.extend([UploadStep::Stop(upload), UploadStep::Cancel(ticket.file)]);
                }
                UploadState::Again {
                    ticket: Some((ticket, _)),
                    ..
                } => steps.push(UploadStep::Cancel(ticket.file)),
                UploadState::Ready(file) => steps.push(UploadStep::Cancel(file.id)),
                UploadState::Held | UploadState::Again { .. } | UploadState::Failed(_) => {}
            }
            steps.extend(discards);
        }
        steps
    }

    /// `files` went with a message: off the list (a preview still going
    /// for one is stopped: the message went without it).
    pub fn sent(&mut self, files: &[AttachmentId]) -> Vec<UploadStep> {
        let done: Vec<UploadId> = self
            .list
            .iter()
            .filter(|u| matches!(&u.state, UploadState::Ready(f) if files.contains(&f.id)))
            .map(|u| u.id)
            .collect();
        let mut steps = Vec::new();
        for id in done {
            if let Some(u) = self.get(id) {
                steps.extend(u.discards());
                let file = match &u.state {
                    UploadState::Ready(file) if !u.made_here => Some(file.clone()),
                    _ => None,
                };
                let source = u.source.clone();
                (self.sent).extend(file.map(|file| SentFile { file, source }));
            }
            for preview in self.previews_of(id).collect::<Vec<_>>() {
                let stops = self.remove(preview).into_iter();
                steps.extend(stops.filter(|s| matches!(s, UploadStep::Stop(_))));
            }
            self.list.retain(|u| u.id != id);
        }
        let over = self.sent.len().saturating_sub(SENT_KEPT);
        self.sent.drain(..over);
        steps
    }

    /// Forgets them (signed out, or someone else signed in): streams still
    /// going are stopped. The files the host made go with everything else
    /// of the person's.
    pub fn clear(&mut self) -> Vec<UploadStep> {
        let steps = self
            .list
            .iter()
            .filter(|u| matches!(u.state, UploadState::Sending { .. }))
            .map(|u| UploadStep::Stop(u.id))
            .collect();
        *self = Self::default();
        steps
    }

    fn get_mut(&mut self, id: UploadId) -> Option<&mut Upload> {
        self.list.iter_mut().find(|u| u.id == id)
    }

    fn set(&mut self, id: UploadId, state: UploadState) {
        if let Some(u) = self.get_mut(id) {
            u.state = state;
        }
    }

    fn previews_of(&self, id: UploadId) -> impl Iterator<Item = UploadId> + '_ {
        self.list
            .iter()
            .filter(move |u| matches!(u.of, UploadFor::Preview { of, .. } if of == id))
            .map(|u| u.id)
    }

    /// Given up on `id`: why. A preview is dropped instead.
    fn fail(&mut self, id: UploadId, why: &str) -> Vec<UploadStep> {
        let preview = self
            .get(id)
            .is_some_and(|u| matches!(u.of, UploadFor::Preview { .. }));
        if preview {
            self.list.retain(|u| u.id != id);
        } else {
            self.set(id, UploadState::Failed(why.to_owned()));
        }
        Vec::new()
    }

    /// `id` is in as `file`.
    fn uploaded(&mut self, id: UploadId, of: UploadFor, file: MediaFile) -> Vec<UploadStep> {
        match of {
            UploadFor::Preview { of, .. } => {
                self.list.retain(|u| u.id != id);
                if let Some(UploadState::Ready(original)) = self.get_mut(of).map(|u| &mut u.state) {
                    original.preview = Some(FilePreview {
                        id: file.id,
                        content_type: file.content_type,
                        width: file.width,
                        height: file.height,
                    });
                }
                Vec::new()
            }
            UploadFor::Picture(of) => {
                self.list.retain(|u| u.id != id);
                vec![UploadStep::Use(of, file.id)]
            }
            UploadFor::File(_) => {
                self.set(id, UploadState::Ready(file));
                self.previews_of(id)
                    .filter(|p| self.get(*p).is_some_and(|u| u.state == UploadState::Held))
                    .map(UploadStep::Begin)
                    .collect()
            }
        }
    }
}

#[cfg(test)]
mod tests;
