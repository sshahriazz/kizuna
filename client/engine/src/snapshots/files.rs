//! A kept message's files (11.1, 11.2): each as the message carried it,
//! its preview's id, type and size with it. Every one is ready in the
//! page's channel (the key names it), so neither is written.

use kizuna_client_core::backend::ChannelId;
use kizuna_client_core::backend::media::{FilePreview, FileState, MediaFile};
use serde::{Deserialize, Serialize};

use super::record::{id, parse};

#[derive(Serialize, Deserialize)]
pub(super) struct FileValue {
    id: String,
    name: String,
    #[serde(rename = "type")]
    content_type: String,
    bytes: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    w: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    h: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    ms: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    blurhash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preview: Option<PreviewValue>,
}

#[derive(Serialize, Deserialize)]
struct PreviewValue {
    id: String,
    #[serde(rename = "type")]
    content_type: String,
    w: u32,
    h: u32,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde's signature")]
const fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// `file` as kept.
pub(super) fn encode(file: &MediaFile) -> FileValue {
    FileValue {
        id: id(file.id),
        name: file.filename.clone(),
        content_type: file.content_type.clone(),
        bytes: file.size_bytes,
        w: file.width,
        h: file.height,
        ms: file.duration_ms,
        blurhash: file.blurhash.clone(),
        preview: file.preview.as_ref().map(|p| PreviewValue {
            id: id(p.id),
            content_type: p.content_type.clone(),
            w: p.width,
            h: p.height,
        }),
    }
}

/// The file kept in `value`, ready in `channel`.
///
/// # Errors
/// A bad id, its own or its preview's.
pub(super) fn decode(channel: ChannelId, value: FileValue) -> Result<MediaFile, String> {
    let preview = match value.preview {
        Some(p) => Some(FilePreview {
            id: parse(&p.id, "a file's preview")?,
            content_type: p.content_type,
            width: p.w,
            height: p.h,
        }),
        None => None,
    };
    Ok(MediaFile {
        id: parse(&value.id, "a file")?,
        channel: Some(channel),
        state: FileState::Ready,
        filename: value.name,
        content_type: value.content_type,
        size_bytes: value.bytes,
        width: value.w,
        height: value.h,
        duration_ms: value.ms,
        blurhash: value.blurhash,
        preview,
        preview_of: None,
        picture: None,
    })
}
