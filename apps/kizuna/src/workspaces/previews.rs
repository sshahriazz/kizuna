//! Previews (slice 11.2; docs/02 §9.42): owner decision 2026-12-07, the
//! **sender's app** makes a file's preview (an image's thumbnail, a
//! video's poster frame) and uploads it as a small file of its own; the
//! server never decodes a file and runs no thumbnailer.
//!
//! - **Begin** (`media.begin_preview`): the uploader's own file, `ready`,
//!   unsent, an image or a video, with no stored preview
//!   (`CANNOT_PREVIEW`, one answer). Its size at most `PREVIEW_SIZE_MAX`;
//!   what the server can't read without decoding comes with it and is
//!   checked by shape only: a video's width and height (an image's come
//!   from its header and win), a length up to `DURATION_MAX_MS`, a
//!   well-formed BlurHash (`BAD_PREVIEW`). The preview's row is begun as
//!   a file's ([`Workspaces::begin_file`]), in the transaction that
//!   checks the original again under its write.
//! - **Upload**: the file endpoint ([`super::transfer`]) takes its bytes
//!   as any file's (sniffed, sealed, stored once), then checks it fits
//!   ([`fits`]): PNG, JPEG or WebP, its header's size within the sides,
//!   the original's shape. A misfit is refused (`not_allowed`,
//!   `BAD_PREVIEW`), nothing is kept, and the file shows without one.
//! - **Read**: a message's file carries its stored preview
//!   (`Attachment.preview`), read with `media.authorize_downloads` like
//!   any file: by whoever may see the channel.

use kizuna_contract_media as media;
use kizuna_module_media::check::{Checked, Misfit, PreviewRules, preview_fits};
use kizuna_module_media::previews::Described;
use kizuna_module_media::{Attachment, State};
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

/// The contract's limits, for the module's check.
const RULES: PreviewRules<'static> = PreviewRules {
    types: &media::PREVIEW_TYPES,
    side_max: media::PREVIEW_SIDE_MAX,
    side_min: media::PREVIEW_SIDE_MIN,
};

/// The name a preview is kept under.
const NAME: &str = "preview";

/// An original's width and height, if it has both.
fn size_of(a: &Attachment) -> Option<(u32, u32)> {
    let (w, h) = (
        u32::try_from(a.width?).ok()?,
        u32::try_from(a.height?).ok()?,
    );
    (w > 0 && h > 0).then_some((w, h))
}

/// Whether a stored preview fits `original`: one of the types, its
/// header's size within the sides, the original's shape.
///
/// # Errors
/// The [`Misfit`]; an original without a size can't have one.
pub(super) fn fits(checked: &Checked, original: &Attachment) -> Result<(), Misfit> {
    preview_fits(&RULES, checked, size_of(original).ok_or(Misfit::Shape)?)
}

impl Workspaces {
    /// Begins a preview of `principal`'s file `asked.attachment_id`.
    ///
    /// # Errors
    /// `Invalid` for a malformed id, or a size, length or BlurHash out of
    /// shape (`BAD_PREVIEW`); `Forbidden` (`CANNOT_PREVIEW`) when the file
    /// can't have one now; `Down` when files or keys aren't set up or
    /// OpenBao is down; `Unavailable` when a module fails.
    pub async fn begin_preview(
        &self,
        principal: Uuid,
        asked: &media::BeginPreview,
    ) -> Result<media::UploadBegun, Error> {
        self.files()?;
        let id =
            Uuid::from_slice(&asked.attachment_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let bad = || Error::Invalid(media::BAD_PREVIEW.into());
        if asked.size_bytes == 0 || asked.size_bytes > media::PREVIEW_SIZE_MAX {
            return Err(bad());
        }
        if asked.duration_ms > media::DURATION_MAX_MS {
            return Err(bad());
        }
        if !asked.blurhash.is_empty() && !media::blurhash_ok(&asked.blurhash) {
            return Err(bad());
        }
        let claimed = match (asked.width, asked.height) {
            (0, 0) => None,
            (w, h) if w > 0 && h > 0 => Some((
                i32::try_from(w).map_err(|_| bad())?,
                i32::try_from(h).map_err(|_| bad())?,
            )),
            _ => return Err(bad()),
        };
        let original = self
            .media
            .get(&[id])
            .await
            .map_err(unavailable)?
            .into_iter()
            .next()
            .filter(|a| {
                a.uploader_id == principal
                    && a.state == State::Ready
                    && a.message_id.is_none()
                    && a.preview_of.is_none()
                    && a.picture.is_none()
                    && a.preview.is_none()
            })
            .ok_or(Error::Forbidden(media::CANNOT_PREVIEW))?;
        let kind = original.content_type.as_deref().unwrap_or_default();
        if !kind.starts_with("image/") && !kind.starts_with("video/") {
            return Err(Error::Forbidden(media::CANNOT_PREVIEW));
        }
        // A header's size wins; without one, the app must say.
        if size_of(&original).is_none() && claimed.is_none() {
            return Err(bad());
        }
        let described = Described {
            size: claimed,
            duration_ms: (asked.duration_ms > 0)
                .then(|| i32::try_from(asked.duration_ms).ok())
                .flatten(),
            blurhash: (!asked.blurhash.is_empty()).then_some(asked.blurhash.as_str()),
        };
        let size = i64::try_from(asked.size_bytes).map_err(|_| bad())?;
        self.begin_file(
            (principal, original.workspace_id, original.channel_id),
            NAME,
            size,
            super::files::Making::Preview(id, &described),
        )
        .await
    }
}

#[cfg(test)]
#[path = "previews_tests.rs"]
mod tests;
