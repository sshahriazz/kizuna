//! Files attached in a composer: taken into the uploads as the host hands
//! them over, and out of them as a message carries them.

use kizuna_client_core::backend::media::{limits, upload_name};
use kizuna_client_core::backend::{AttachmentId, ChannelId, Moment};
use kizuna_client_store::{UploadFor, UploadStep};

use super::{MadePreview, refused};
use crate::{Engine, Outcome};

/// A file as [`super::MediaIntent::AttachFile`] hands it over.
pub(super) struct Attaching {
    pub source: String,
    pub filename: String,
    pub size_bytes: u64,
    pub preview: Option<MadePreview>,
    pub made_here: bool,
}

impl Engine {
    /// [`MediaIntent::AttachFile`].
    pub(super) fn attach(&mut self, channel: ChannelId, file: Attaching, now: Moment) -> Outcome {
        if let Err(no) = self.may_upload() {
            return no;
        }
        let filename = match upload_name(&file.filename, file.size_bytes) {
            Ok(name) => name,
            Err(why) => return refused(why),
        };
        if self.media.uploads.in_channel(channel).count() >= limits::ATTACHMENTS_MAX {
            return refused(limits::TOO_MANY_ATTACHMENTS);
        }
        let uploads = &mut self.media.uploads;
        let of = UploadFor::File(channel);
        let upload = uploads.add(of, file.source, filename, file.size_bytes);
        if file.made_here {
            uploads.made_here(upload);
        }
        // A preview that breaks the contract's rules is left out: the
        // file goes without one.
        let (preview, broken) = match file.preview {
            Some(p) if p.draft.check().is_err() => (None, Some(p.source)),
            preview => (preview, None),
        };
        if let Some(p) = preview {
            let size = p.draft.size_bytes;
            let of = UploadFor::Preview {
                of: upload,
                draft: p.draft,
            };
            uploads.show_as(upload, p.source.clone());
            uploads.add(of, p.source, "preview".into(), size);
        }
        let begin = std::iter::once(UploadStep::Begin(upload));
        let steps = begin.chain(broken.map(UploadStep::Discard)).collect();
        self.uploads_changed(true, steps, now);
        Outcome::Attached(upload)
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
}
