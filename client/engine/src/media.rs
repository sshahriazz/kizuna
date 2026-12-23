//! Media (C24; slices 11.1 to 11.5): files attached in a composer and
//! their previews, new profile pictures and workspace icons, download
//! links, and a channel's files. The intents, the stores they keep
//! (`kizuna-client-store`'s `Uploads`, `Downloads` and `ChannelFiles`),
//! and what the backend's answers do to them.
//!
//! **Bytes never pass through the engine.** It begins each upload for a
//! one-time ticket and hands the host the stream
//! ([`crate::Effect::Upload`]): the host reads the file from where it is
//! (`source`) and streams it to the server, saying how far it got and how
//! it ended (intents). Downloads are the host's too: views say which files
//! they show ([`MediaIntent::ShowFiles`]), the engine asks for links where
//! needed, and the host reads a file with its link
//! ([`kizuna_client_store::Downloads::link`]).
//!
//! **Only with a server.** The simulation has no upload endpoint, so
//! attaching there is refused in the server's words for it.

use kizuna_client_core::backend::media::{
    ChannelFilesQuery, FileKind, MediaFile, PictureFor, PictureSpec, PreviewDraft, TransferFailure,
    limits, upload_name,
};
use kizuna_client_core::backend::{
    AttachmentId, BackendError, ChannelId, CommandId, Moment, ProfilePatch, Refusal, Reply,
    WorkspaceChange,
};
use kizuna_client_store::{
    ChannelFiles, Downloads, FileSaves, PreviewStep, SaveFailure, UploadFor, UploadId, UploadState,
    UploadStep, Uploads,
};

use crate::{Effect, Engine, Outcome, Topic, requests};

/// What the person (or the host) wants of media (C24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaIntent {
    /// Attach the file at `source` (the host's handle: a path, a URI) in
    /// `channel`'s composer: checked as the server checks it
    /// ([`Outcome::Refused`] if it breaks a rule), then begun at once
    /// ([`Outcome::Attached`]). `preview`: a small image of it made on
    /// the device (images and videos), uploaded once the file is in.
    AttachFile {
        channel: ChannelId,
        source: String,
        filename: String,
        size_bytes: u64,
        preview: Option<MadePreview>,
    },
    /// The host's stream of `upload` has sent `sent` bytes. Said every so
    /// often (a few times a second at most): each one redraws the list.
    UploadProgress { upload: UploadId, sent: u64 },
    /// The host's stream of `upload` ended: the file the server answered
    /// with, or why not ([`TransferFailure`]). It goes again by itself
    /// where that can help.
    UploadFinished {
        upload: UploadId,
        result: Result<MediaFile, TransferFailure>,
    },
    /// Retry an upload given up on.
    RetryUpload { upload: UploadId },
    /// Remove an upload (the composer's ×): cancelled at the server if it
    /// was begun, its stream stopped.
    RemoveUpload { upload: UploadId },
    /// A new profile picture or workspace icon from `source` (made on the
    /// device: square, small): put to use once uploaded; one still on its
    /// way for the same is replaced. Taking one off is
    /// [`ProfilePatch::picture`] or [`WorkspaceChange::icon`] with `None`.
    SetPicture {
        of: PictureFor,
        source: String,
        size_bytes: u64,
    },
    /// Put `of`'s picture the server wouldn't use to use again (the
    /// uploads' `unused`); unchanged if there is none.
    UsePictureAgain { of: PictureFor },
    /// Forget `of`'s picture the server wouldn't use (Remove picture), so
    /// it can't be put to use again; unchanged if there is none.
    ForgetUnusedPicture { of: PictureFor },
    /// These files show: links are asked for those without a good one.
    /// Send it whenever they show; nothing goes unless something is
    /// needed.
    ShowFiles { files: Vec<AttachmentId> },
    /// The host's read of `file` with its link was turned away: asked for
    /// again once.
    DownloadFailed { file: AttachmentId },
    /// Download `file` (`filename`, `size_bytes`, as its message shows it)
    /// to this device ([`crate::Engine::file_saves`]): once it has a link,
    /// the host writes it ([`Effect::SaveFile`]). Nothing while it is on
    /// its way already.
    SaveFile {
        file: AttachmentId,
        filename: String,
        size_bytes: u64,
    },
    /// The host has written `got` bytes of `file`. Said every so often (a
    /// few times a second at most).
    SaveProgress { file: AttachmentId, got: u64 },
    /// The host finished writing `file`: the path it wrote, or why not
    /// (not found: its link was turned away, asked for again once).
    SaveFinished {
        file: AttachmentId,
        result: Result<String, SaveFailure>,
    },
    /// Forget `file`'s download (its note dismissed), stopping one still going.
    ForgetSave { file: AttachmentId },
    /// The host's fetch of `file` for the system's previewer stands at `step` (none: at rest).
    PreviewStands(AttachmentId, Option<PreviewStep>),
    /// `channel`'s files of `kind` (the details panel's Files), newest
    /// first; fetched again on every signed-in connection not resumed.
    FetchChannelFiles { channel: ChannelId, kind: FileKind },
    /// `channel`'s next page of files; unchanged if there is no more.
    FetchMoreChannelFiles { channel: ChannelId },
}

/// A preview made on the device (11.2): where its bytes are, and what it
/// says of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadePreview {
    pub source: String,
    pub draft: PreviewDraft,
}

/// The media stores.
#[derive(Debug, Default)]
pub(crate) struct Media {
    uploads: Uploads,
    pub(crate) downloads: Downloads,
    files: ChannelFiles,
    /// The files downloaded to this device (`file_saves`).
    pub(crate) saves: FileSaves,
}

impl Media {
    /// When an upload waiting to go again is due.
    pub(crate) fn next_wake(&self) -> Option<Moment> {
        self.uploads.next_wake()
    }
}

/// Checked here and refused: `why`, the contract's words.
fn refused(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.to_owned()))
}

impl Engine {
    /// The files being uploaded ([`Topic::Uploads`]).
    #[must_use]
    pub fn uploads(&self) -> &Uploads {
        &self.media.uploads
    }

    /// The download links given ([`Topic::Downloads`]).
    #[must_use]
    pub fn downloads(&self) -> &Downloads {
        &self.media.downloads
    }

    /// The channels' files asked for ([`Topic::ChannelFiles`]).
    #[must_use]
    pub fn channel_files(&self) -> &ChannelFiles {
        &self.media.files
    }

    /// [`crate::Intent::Media`].
    pub(crate) fn media(&mut self, intent: MediaIntent, now: Moment) -> Outcome {
        use MediaIntent as I;
        match intent {
            I::AttachFile {
                channel,
                source,
                filename,
                size_bytes,
                preview,
            } => self.attach(channel, source, &filename, size_bytes, preview, now),
            I::UploadProgress { upload, sent } => {
                let changed = self.media.uploads.progress(upload, sent);
                self.uploads_changed(changed, Vec::new(), now)
            }
            I::UploadFinished { upload, result } => {
                // One no longer streaming (removed) ends unheard.
                let before = self.media.uploads.clone();
                let steps = self.media.uploads.finished(upload, result, now);
                let changed = self.media.uploads != before || !steps.is_empty();
                self.uploads_changed(changed, steps, now)
            }
            I::RetryUpload { upload } => {
                let steps = self.media.uploads.retry(upload);
                self.uploads_changed(!steps.is_empty(), steps, now)
            }
            I::RemoveUpload { upload } => {
                let known = self.media.uploads.get(upload).is_some();
                let steps = self.media.uploads.remove(upload);
                self.uploads_changed(known, steps, now)
            }
            I::SetPicture {
                of,
                source,
                size_bytes,
            } => self.set_picture(of, source, size_bytes, now),
            I::UsePictureAgain { of } => match self.media.uploads.use_again(of) {
                Some(file) => {
                    self.use_picture(of, file, now);
                    self.topics.mark(Topic::Uploads);
                    Outcome::Done
                }
                None => Outcome::Unchanged,
            },
            I::ForgetUnusedPicture { of } => {
                let changed = self.media.uploads.forget_unused(of);
                if changed {
                    self.topics.mark(Topic::Uploads);
                }
                crate::done(changed)
            }
            I::ShowFiles { files } => self.show_files(&files, now),
            I::DownloadFailed { file } => {
                let changed = self.media.downloads.failed(file);
                if changed {
                    self.topics.mark(Topic::Downloads);
                }
                crate::done(changed)
            }
            I::SaveFile {
                file,
                filename,
                size_bytes,
            } => self.save_file(file, filename, size_bytes, now),
            I::SaveProgress { file, got } => {
                let changed = self.media.saves.progress(file, got);
                self.saves_changed(changed)
            }
            I::SaveFinished { file, result } => self.save_finished(file, result, now),
            I::ForgetSave { file } => self.forget_save(file),
            I::PreviewStands(file, step) => self.preview_stands(file, step),
            I::FetchChannelFiles { channel, kind } => {
                let query = ChannelFilesQuery::first(channel, kind);
                Outcome::Sent(self.fetch_channel_files(&query, now))
            }
            I::FetchMoreChannelFiles { channel } => match self.media.files.next_page(channel) {
                Some(query) if !self.media.files.fetching(channel) => {
                    Outcome::Sent(self.fetch_channel_files(&query, now))
                }
                _ => Outcome::Unchanged,
            },
        }
    }

    /// Uploading needs a server's upload endpoint, and someone signed in.
    fn may_upload(&self) -> Result<(), Outcome> {
        if !self.live {
            return Err(refused(limits::CANT_UPLOAD_NOW));
        }
        if self.account.is_none() {
            return Err(Outcome::Refused(Refusal::NotSignedIn));
        }
        Ok(())
    }

    /// [`MediaIntent::AttachFile`].
    fn attach(
        &mut self,
        channel: ChannelId,
        source: String,
        filename: &str,
        size_bytes: u64,
        preview: Option<MadePreview>,
        now: Moment,
    ) -> Outcome {
        if let Err(no) = self.may_upload() {
            return no;
        }
        let filename = match upload_name(filename, size_bytes) {
            Ok(name) => name,
            Err(why) => return refused(why),
        };
        if self.media.uploads.in_channel(channel).count() >= limits::ATTACHMENTS_MAX {
            return refused(limits::TOO_MANY_ATTACHMENTS);
        }
        let uploads = &mut self.media.uploads;
        let upload = uploads.add(UploadFor::File(channel), source, filename, size_bytes);
        // A preview that breaks the contract's rules is left out: the
        // file goes without one.
        if let Some(p) = preview.filter(|p| p.draft.check().is_ok()) {
            let size = p.draft.size_bytes;
            let of = UploadFor::Preview {
                of: upload,
                draft: p.draft,
            };
            uploads.show_as(upload, p.source.clone());
            uploads.add(of, p.source, "preview".into(), size);
        }
        self.uploads_changed(true, vec![UploadStep::Begin(upload)], now);
        Outcome::Attached(upload)
    }

    /// [`MediaIntent::SetPicture`].
    fn set_picture(
        &mut self,
        of: PictureFor,
        source: String,
        size_bytes: u64,
        now: Moment,
    ) -> Outcome {
        if let Err(no) = self.may_upload() {
            return no;
        }
        if let Err(why) = (PictureSpec { of, size_bytes }).check() {
            return refused(why);
        }
        let mut steps = match self.media.uploads.picture(of).map(|u| u.id) {
            Some(before) => self.media.uploads.remove(before),
            None => Vec::new(),
        };
        let name = match of {
            PictureFor::Avatar => "avatar",
            PictureFor::Icon(_) => "icon",
        };
        let picture = UploadFor::Picture(of);
        let upload = self
            .media
            .uploads
            .add(picture, source, name.into(), size_bytes);
        steps.push(UploadStep::Begin(upload));
        self.uploads_changed(true, steps, now);
        Outcome::Attached(upload)
    }

    /// Asks links for the `files` shown that need one.
    pub(crate) fn show_files(&mut self, files: &[AttachmentId], now: Moment) -> Outcome {
        let batches = self.media.downloads.to_ask(files, now);
        if batches.is_empty() {
            return Outcome::Unchanged;
        }
        for batch in batches {
            let id = self.send(requests::authorize_downloads(batch.clone()), now);
            self.media.downloads.asked(id, batch, now);
        }
        Outcome::Done
    }

    /// Sends `media.fetch_channel_files` for `query`; its id.
    fn fetch_channel_files(&mut self, query: &ChannelFilesQuery, now: Moment) -> CommandId {
        let id = self.send(requests::channel_files(query.clone()), now);
        if self.media.files.asked(id, query) {
            self.topics.mark(Topic::ChannelFiles(query.channel));
        }
        id
    }

    /// Each of `files` is ready in `channel`'s uploads (in its composer,
    /// uploaded, not sent yet): a send may carry them (F-C24). True for
    /// none.
    pub(crate) fn files_ready(&self, channel: ChannelId, files: &[AttachmentId]) -> bool {
        if files.is_empty() {
            return true;
        }
        let ready = self.media.uploads.ready_files(channel);
        files.iter().all(|f| ready.contains(f))
    }

    /// A send carries `files` now: they leave the uploads list, and their
    /// previews still going stop (a file goes without one).
    pub(crate) fn files_sent(&mut self, files: &[AttachmentId], now: Moment) {
        if files.is_empty() {
            return;
        }
        let before = self.media.uploads.clone();
        let steps = self.media.uploads.sent(files);
        let changed = self.media.uploads != before;
        self.uploads_changed(changed, steps, now);
    }

    /// The uploads list changed if `changed`; then does `steps`.
    fn uploads_changed(&mut self, changed: bool, steps: Vec<UploadStep>, now: Moment) -> Outcome {
        if changed {
            self.topics.mark(Topic::Uploads);
        }
        for step in steps {
            self.upload_step(step, now);
        }
        crate::done(changed)
    }

    /// Does what the uploads store wants next.
    fn upload_step(&mut self, step: UploadStep, now: Moment) {
        let uploads = &self.media.uploads;
        match step {
            UploadStep::Begin(id) => {
                let Some(u) = uploads.get(id) else { return };
                let command = match &u.of {
                    UploadFor::File(channel) => {
                        requests::begin_upload(*channel, u.filename.clone(), u.size_bytes)
                    }
                    UploadFor::Preview { of, draft } => match uploads.get(*of).map(|o| &o.state) {
                        Some(UploadState::Ready(file)) => {
                            requests::begin_preview(draft.clone().of(file.id))
                        }
                        _ => return,
                    },
                    UploadFor::Picture(of) => requests::begin_picture(PictureSpec {
                        of: *of,
                        size_bytes: u.size_bytes,
                    }),
                };
                let command = self.send(command, now);
                self.media.uploads.asked(id, command);
            }
            UploadStep::Send(id) => {
                let Some(u) = uploads.get(id) else { return };
                let UploadState::Sending { ticket, .. } = &u.state else {
                    return;
                };
                self.effects.push(Effect::Upload {
                    upload: id,
                    source: u.source.clone(),
                    ticket: ticket.clone(),
                    size_bytes: u.size_bytes,
                });
            }
            UploadStep::Stop(upload) => self.effects.push(Effect::StopUpload { upload }),
            UploadStep::Cancel(file) => {
                self.send(requests::cancel_upload(file), now);
            }
            UploadStep::Use(of, file) => self.use_picture(of, file, now),
        }
    }

    /// Puts picture `file` on the profile or the workspace; a refusal is
    /// kept with the uploads, to try again.
    fn use_picture(&mut self, of: PictureFor, file: AttachmentId, now: Moment) {
        let command = match of {
            PictureFor::Avatar => requests::update_profile(ProfilePatch::picture(Some(file))),
            PictureFor::Icon(workspace) => {
                requests::update_workspace(WorkspaceChange::icon(workspace, Some(file)))
            }
        };
        let id = self.send(command, now);
        self.media.uploads.using(id, of, file);
    }

    /// Uploads waiting to go again whose time has come (each poll).
    pub(crate) fn uploads_due(&mut self, now: Moment) {
        let steps = self.media.uploads.due(now);
        self.uploads_changed(!steps.is_empty(), steps, now);
    }

    /// Command `id`'s answer, for the media stores.
    pub(crate) fn media_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) {
        let before = self.media.uploads.clone();
        let steps = if self.media.uploads.use_replied(id, result) {
            Vec::new()
        } else {
            self.media.uploads.replied(id, result, now)
        };
        let changed = self.media.uploads != before;
        self.uploads_changed(changed, steps, now);
        if self.media.downloads.replied(id, result) {
            self.topics.mark(Topic::Downloads);
            self.saves_go(false, now);
        }
        if let Some(channel) = self.media.files.replied(id, result) {
            self.topics.mark(Topic::ChannelFiles(channel));
        }
    }

    /// A signed-in connection opened: the channels' files asked for start
    /// from their first pages again (nothing pushes a file sent while
    /// away).
    pub(crate) fn media_welcomed(&mut self, now: Moment) {
        for query in self.media.files.first_pages() {
            self.fetch_channel_files(&query, now);
        }
    }

    /// Forgets the uploads (stopping their streams), the links and the
    /// channels' files (someone else, or nobody, is signed in).
    pub(crate) fn forget_media(&mut self) {
        if *self.uploads() != Uploads::default() {
            for step in self.media.uploads.clear() {
                if let UploadStep::Stop(upload) = step {
                    self.effects.push(Effect::StopUpload { upload });
                }
            }
            self.topics.mark(Topic::Uploads);
        }
        if *self.downloads() != Downloads::default() {
            self.media.downloads.clear();
            self.topics.mark(Topic::Downloads);
        }
        self.forget_saves();
        for channel in self.media.files.clear() {
            self.topics.mark(Topic::ChannelFiles(channel));
        }
    }
}
