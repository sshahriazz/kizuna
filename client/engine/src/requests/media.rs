//! Media's commands (C24), built here and nowhere else in the engine.

use kizuna_client_core::backend::media::{ChannelFilesQuery, PictureSpec, PreviewSpec};
use kizuna_client_core::backend::{AttachmentId, ChannelId, Command, MediaCommand};

/// `media.begin_upload`: `filename` (checked already) of `size_bytes` in
/// `channel`.
pub(crate) fn begin_upload(channel: ChannelId, filename: String, size_bytes: u64) -> Command {
    Command::Media(MediaCommand::BeginUpload {
        channel,
        filename,
        size_bytes,
    })
}

/// `media.begin_preview`.
pub(crate) fn begin_preview(spec: PreviewSpec) -> Command {
    Command::Media(MediaCommand::BeginPreview(spec))
}

/// `media.begin_picture`.
pub(crate) fn begin_picture(spec: PictureSpec) -> Command {
    Command::Media(MediaCommand::BeginPicture(spec))
}

/// `media.cancel_upload`.
pub(crate) fn cancel_upload(file: AttachmentId) -> Command {
    Command::Media(MediaCommand::CancelUpload { file })
}

/// `media.authorize_downloads` for `files` (at most the contract's
/// `DOWNLOADS_MAX`, each once).
pub(crate) fn authorize_downloads(files: Vec<AttachmentId>) -> Command {
    Command::Media(MediaCommand::AuthorizeDownloads { files })
}

/// `media.fetch_channel_files`.
pub(crate) fn channel_files(query: ChannelFilesQuery) -> Command {
    Command::Media(MediaCommand::FetchChannelFiles(query))
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::Id;
    use kizuna_client_core::backend::media::{FileKind, PictureFor, PreviewDraft};

    use super::*;
    use crate::kinds::{kind, latest};
    use crate::retry::Kind;

    /// Media's (C24): the queries read only; the gateway keys none of the
    /// rest, so they never go again by themselves (a begin that landed
    /// twice would leave a file begun for nothing).
    #[test]
    fn each_media_command_has_its_kind() {
        let general = Id::from_u128(1);
        let file = Id::from_u128(2);
        let draft = PreviewDraft {
            size_bytes: 1,
            width: 0,
            height: 0,
            duration_ms: 0,
            blurhash: String::new(),
        };
        let picture = PictureSpec {
            of: PictureFor::Avatar,
            size_bytes: 1,
        };
        let rows = [
            (authorize_downloads(vec![file]), Kind::ReadOnly),
            (
                channel_files(ChannelFilesQuery::first(general, FileKind::Any)),
                Kind::ReadOnly,
            ),
            (begin_upload(general, "a".into(), 1), Kind::NotRetried),
            (begin_preview(draft.of(file)), Kind::NotRetried),
            (begin_picture(picture), Kind::NotRetried),
            (cancel_upload(file), Kind::NotRetried),
        ];
        for (command, want) in rows {
            assert_eq!(kind(&command), want, "{command:?}");
            assert!(latest(&command).is_none(), "{command:?}");
        }
    }
}
