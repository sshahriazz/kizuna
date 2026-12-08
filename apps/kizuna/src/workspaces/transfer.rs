//! A file's bytes (slice 11.1; docs/02 §9.13): the upload endpoint's
//! work, and the download's.
//!
//! - **Upload** ([`Workspaces::upload`]): the token is taken once (by its
//!   hash, on the file's row, so any node can take it); at most
//!   [`super::files::Files`]' limit stream at once on a node (more are
//!   `busy`). The body is cut into 64 KiB chunks as it comes
//!   (`kizuna_module_media::pieces`); the first shows its real type
//!   (programs refused before anything is stored), every chunk is hashed,
//!   shown to the scanner, sealed with the uploader's data key (AAD binds
//!   file, key, place and end) and written once, under a random key. More
//!   or fewer bytes than begun with, or any failure, leaves nothing stored
//!   and the file `failed`. A clean scan makes it `ready`; an infected one
//!   `quarantined` (kept, never served). A preview (11.2) must also fit
//!   its file ([`super::previews::fits`]) before it is kept; a misfit is
//!   refused `not_allowed` (`BAD_PREVIEW`) like a program.
//! - **Download** ([`Workspaces::download`]): a grant from
//!   `media.authorize_downloads` covering the file, which is `ready`; the
//!   frames are read as they come and each opened in place, so a file is
//!   never held whole. A frame that doesn't open ends the stream (the
//!   bytes were altered): logged, and the reader sees it cut off.

use bytes::Bytes;
use futures_util::stream::{self, BoxStream, Stream, StreamExt as _};
use kizuna_contract_media::{self as media, MediaError, MediaErrorCode};
use kizuna_module_crypto::DataKey;
use kizuna_module_media::check::{Check, Checked};
use kizuna_module_media::pieces::{self, Cut, NONCE, Pieces};
use kizuna_module_media::scan::Verdict;
use kizuna_module_media::{Attachment, State, Stored, Writer, blobs};
use uuid::Uuid;

use super::Workspaces;
use super::files::{described, token_hash};

pub(super) fn refusal(code: MediaErrorCode, message: &str) -> MediaError {
    MediaError {
        code,
        message: message.to_owned(),
    }
}

fn down(e: impl std::fmt::Display) -> MediaError {
    tracing::error!(error = %e, "file transfer failed");
    refusal(MediaErrorCode::Unavailable, media::CANT_UPLOAD_NOW)
}

/// A file to serve: what it is, and its bytes as they open.
pub struct Download {
    pub content_type: String,
    pub size: u64,
    pub filename: String,
    pub body: BoxStream<'static, Result<Bytes, std::io::Error>>,
}

impl std::fmt::Debug for Download {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Download")
            .field("content_type", &self.content_type)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// Streams `body` into `writer`: cut, checked, scanned, sealed. The
/// answer is what to record, and what the checks learned.
async fn stream_in<S, E>(
    mut body: S,
    file: &Attachment,
    key: &DataKey,
    writer: &mut Writer,
    files: &super::files::Files,
    object_key: String,
) -> Result<(Stored, Checked), MediaError>
where
    S: Stream<Item = Result<Bytes, E>> + Unpin,
    E: std::fmt::Display,
{
    let size = u64::try_from(file.size_bytes).unwrap_or(0);
    let mut cut = Pieces::plaintext(size);
    let mut check = Check::new();
    let mut scan = files.scanner.begin();
    // More bytes than it was begun with.
    let too_large = || refusal(MediaErrorCode::TooLarge, media::INCOMPLETE);
    loop {
        while let Some(piece) = cut.next_piece() {
            check
                .feed(&piece.bytes)
                .map_err(|_| refusal(MediaErrorCode::NotAllowed, media::NOT_ALLOWED))?;
            scan.feed(&piece.bytes);
            let aad = pieces::aad(file.id, file.key_id, piece.index, piece.last);
            let sealed = key.seal(&piece.bytes, &aad).map_err(down)?;
            let mut frame = Vec::with_capacity(NONCE + sealed.ciphertext.len());
            frame.extend_from_slice(&sealed.nonce);
            frame.extend_from_slice(&sealed.ciphertext);
            writer.write(Bytes::from(frame)).await.map_err(down)?;
        }
        match body.next().await {
            Some(Ok(bytes)) => cut.push(&bytes).map_err(|_| too_large())?,
            Some(Err(e)) => {
                tracing::info!(attachment = %file.id, error = %e, "an upload broke off");
                return Err(refusal(MediaErrorCode::Incomplete, media::INCOMPLETE));
            }
            None => break,
        }
    }
    cut.finish().map_err(|c| match c {
        Cut::TooLong => too_large(),
        Cut::TooShort => refusal(MediaErrorCode::Incomplete, media::INCOMPLETE),
    })?;
    let checked = check.finish();
    let state = match scan.finish().await.map_err(down)? {
        Verdict::Clean => State::Ready,
        Verdict::Infected(what) => {
            tracing::warn!(attachment = %file.id, found = %what, "a file was quarantined");
            State::Quarantined
        }
    };
    let stored = Stored {
        object_key,
        content_type: checked.content_type.to_owned(),
        sha256: checked.sha256.clone(),
        width: checked.width.and_then(|w| i32::try_from(w).ok()),
        height: checked.height.and_then(|h| i32::try_from(h).ok()),
        state,
    };
    Ok((stored, checked))
}

impl Workspaces {
    /// Takes file `id`'s bytes with its upload `token`.
    ///
    /// # Errors
    /// A [`MediaError`]: `expired` (no such upload, the wrong token, used
    /// or expired: one answer), `busy`, `too_large` (more than begun
    /// with), `incomplete`, `not_allowed` (a program), `unavailable`.
    pub async fn upload<S, E>(
        &self,
        id: Uuid,
        token: &str,
        body: S,
    ) -> Result<media::Attachment, MediaError>
    where
        S: Stream<Item = Result<Bytes, E>> + Unpin,
        E: std::fmt::Display,
    {
        let files = self
            .files
            .as_ref()
            .ok_or_else(|| refusal(MediaErrorCode::Unavailable, media::CANT_UPLOAD_NOW))?;
        let _permit = files
            .uploads
            .clone()
            .try_acquire_owned()
            .map_err(|_| refusal(MediaErrorCode::Busy, media::CANT_UPLOAD_NOW))?;
        let file = self
            .media
            .claim_upload(id, &token_hash(token))
            .await
            .map_err(down)?
            .ok_or_else(|| refusal(MediaErrorCode::Expired, media::UPLOAD_EXPIRED))?;
        let keys = match self.file_keys(std::slice::from_ref(&file)).await {
            Ok(keys) => keys,
            Err(e) => {
                self.upload_failed(id).await;
                return Err(down(e));
            }
        };
        let Some(key) = keys.get(&file.key_id) else {
            self.upload_failed(id).await;
            return Err(down("the file's key is gone"));
        };
        let size = u64::try_from(file.size_bytes).unwrap_or(0);
        let object_key = blobs::object_key().map_err(down)?;
        let mut writer = match files
            .blobs
            .writer(&object_key, pieces::stored_size(size))
            .await
        {
            Ok(w) => w,
            Err(e) => {
                self.upload_failed(id).await;
                return Err(down(e));
            }
        };
        let streamed =
            match stream_in(body, &file, key, &mut writer, files, object_key.clone()).await {
                Ok((stored, checked)) => match (file.preview_of, file.picture) {
                    (Some(original), _) => self
                        .preview_fits(id, original, &checked)
                        .await
                        .map(|()| stored),
                    (None, Some(_)) => super::pictures::fits(id, &checked).map(|()| stored),
                    (None, None) => Ok(stored),
                },
                Err(e) => Err(e),
            };
        let streamed = match streamed {
            Ok(s) => s,
            Err(e) => {
                if let Err(a) = writer.abort().await {
                    tracing::warn!(attachment = %id, error = %a, "an upload's parts weren't cleaned up");
                }
                self.upload_failed(id).await;
                return Err(e);
            }
        };
        if let Err(e) = writer.finish().await {
            self.upload_failed(id).await;
            return Err(down(e));
        }
        let recorded = if file.preview_of.is_some() {
            self.media.preview_stored(id, &streamed).await
        } else {
            self.media.stored(id, &streamed).await
        }
        .map_err(down)?;
        if !recorded {
            // Cancelled while it streamed: its bytes go too.
            if let Err(e) = files.blobs.delete(&object_key).await {
                tracing::warn!(attachment = %id, error = %e, "a cancelled upload's bytes weren't deleted");
            }
            return Err(refusal(MediaErrorCode::Expired, media::UPLOAD_EXPIRED));
        }
        let mut file = file;
        file.state = streamed.state;
        file.object_key = Some(object_key);
        file.content_type = Some(streamed.content_type);
        file.width = streamed.width;
        file.height = streamed.height;
        Ok(described(&file, Some(key)))
    }

    /// Whether preview `id`, as `checked`, fits file `original` (11.2).
    async fn preview_fits(
        &self,
        id: Uuid,
        original: Uuid,
        checked: &Checked,
    ) -> Result<(), MediaError> {
        let misfit = || refusal(MediaErrorCode::NotAllowed, media::BAD_PREVIEW);
        let rows = self.media.get(&[original]).await.map_err(down)?;
        let original = rows.first().ok_or_else(misfit)?;
        super::previews::fits(checked, original).map_err(|why| {
            tracing::info!(attachment = %id, ?why, "a preview didn't fit its file");
            misfit()
        })
    }

    async fn upload_failed(&self, id: Uuid) {
        if let Err(e) = self.media.failed(id).await {
            tracing::warn!(attachment = %id, error = %e, "a failed upload wasn't marked");
        }
    }

    /// File `id`'s bytes for a grant's `token`.
    ///
    /// # Errors
    /// `not_found` for no such file, not ready, or a token that doesn't
    /// grant it now (one answer); `unavailable` when a module or object
    /// storage fails.
    pub async fn download(&self, id: Uuid, token: &str) -> Result<Download, MediaError> {
        let not_found = || refusal(MediaErrorCode::NotFound, "This file isn't available.");
        let files = self.files.as_ref().ok_or_else(not_found)?;
        if !self
            .media
            .granted(&token_hash(token), id)
            .await
            .map_err(down)?
        {
            return Err(not_found());
        }
        let file = self
            .media
            .get(&[id])
            .await
            .map_err(down)?
            .into_iter()
            .next()
            .filter(|f| f.state == State::Ready)
            .ok_or_else(not_found)?;
        let object_key = file.object_key.clone().ok_or_else(not_found)?;
        let keys = self
            .file_keys(std::slice::from_ref(&file))
            .await
            .map_err(down)?;
        let key = keys.get(&file.key_id).cloned().ok_or_else(not_found)?;
        let shown = super::files::shown(&file, Some(&key));
        let size = u64::try_from(file.size_bytes).unwrap_or(0);
        let frames = files.blobs.read(&object_key).await.map_err(down)?;
        Ok(Download {
            content_type: shown.content_type,
            size,
            filename: shown.filename,
            body: opened(frames, Pieces::frames(size), key, file.id).boxed(),
        })
    }
}

/// `frames` opened as they come. A file that doesn't open (altered,
/// cut short or too long) fails with `ErrorKind::InvalidData`, and
/// reading it again won't help; object storage failing fails with
/// another kind (`Other`), which a retry may cure.
pub(super) fn opened(
    frames: BoxStream<'static, Result<Bytes, kizuna_module_media::StorageError>>,
    cut: Pieces,
    key: DataKey,
    id: Uuid,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> {
    let broken = move |why: String| {
        tracing::error!(attachment = %id, why, "a stored file doesn't open: altered or broken");
        std::io::Error::new(std::io::ErrorKind::InvalidData, "the file couldn't be read")
    };
    let storage = move |why: String| {
        tracing::warn!(attachment = %id, why, "a stored file couldn't be read now");
        std::io::Error::other("the file couldn't be read now")
    };
    stream::try_unfold((frames, cut), move |(mut frames, mut cut)| {
        let key = key.clone();
        async move {
            loop {
                if let Some(piece) = cut.next_piece() {
                    let (nonce, ct) = piece.bytes.split_at(NONCE.min(piece.bytes.len()));
                    let aad = pieces::aad(id, key.id(), piece.index, piece.last);
                    let plain = key
                        .open(ct, nonce, &aad)
                        .map_err(|e| broken(format!("chunk {}: {e}", piece.index)))?;
                    return Ok(Some((Bytes::from(plain), (frames, cut))));
                }
                if cut.done() {
                    return Ok(None);
                }
                match frames.next().await {
                    Some(Ok(b)) => cut
                        .push(&b)
                        .map_err(|_| broken("longer than its size".into()))?,
                    Some(Err(e)) => return Err(storage(e.to_string())),
                    None => return Err(broken("shorter than its size".into())),
                }
            }
        }
    })
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
