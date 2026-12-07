//! Files (slice 11.1; docs/02 §9.13, docs/03 §5.7): begin an upload,
//! cancel it, send files with a message, and read them.
//!
//! - **Begin** (`media.begin_upload`): needs `post` in the channel (no
//!   channel and no permission get the same answer, `CANNOT_ATTACH`). The
//!   name is cleaned (no paths, no control characters) and sealed with the
//!   uploader's data key (AAD tag ‖ file ‖ uploader ‖ key), as message
//!   bodies are; the row and the key, if new, in one transaction. The
//!   answer has a one-time upload token, kept only as its hash, for
//!   [`super::transfer`]'s endpoint.
//! - **Send:** the send's transaction puts the files on its message
//!   ([`attach`]): only the sender's own `ready` files in that channel not
//!   yet sent; any other is refused `NOT_READY` and nothing is sent.
//! - **Read:** a message comes with its files ([`shown`]), their names
//!   opened in the same key load as the bodies. Their bytes need
//!   `media.authorize_downloads`: a short-lived token for the files the
//!   person may see right then (sent ones in a channel they see, and their
//!   own unsent ones); one answer (`refused`) for not there, not ready and
//!   not theirs to see.
//! - **Cancel** (`media.cancel_upload`): the uploader's unsent file;
//!   deleted, then its bytes. Unsent files go after a day anyway (the
//!   sweep, [`Workspaces::sweep_files`]).
//! - **Previews** (11.2): begun in [`super::previews`]; a file shows its
//!   stored one ([`shown`]), or none ("preview unavailable").
//! - **Pictures** (11.5): begun in [`super::pictures`], rows with no
//!   channel ([`Making::Picture`]).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use aws_lc_rs::digest;
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_media as media;
use kizuna_contract_messaging as contract;
use kizuna_module_access::Question;
use kizuna_module_crypto::{DataKey, Owner};
use kizuna_module_media::previews::Described;
use kizuna_module_media::scan::Scanner;
use kizuna_module_media::{Attachment, Attachments, Blobs, New, Picture, State};
use sqlx::PgConnection;
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::messages::bytes;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// What [`Workspaces::begin_file`] begins.
#[derive(Debug, Clone, Copy)]
pub(super) enum Making<'a> {
    /// A file for a channel.
    File,
    /// A preview of file `.0` (11.2), as described.
    Preview(Uuid, &'a Described<'a>),
    /// A picture (11.5).
    Picture(Picture),
}

/// Unsent files go this long after they were begun.
pub const SWEEP_AGE_SECS: i64 = 24 * 60 * 60;

const FILENAME_TAG: &[u8] = b"kizuna/media/v1/filename";

/// Where files are kept and checked; none configured: uploads are
/// refused (`CANT_UPLOAD_NOW`), sent files still show.
#[derive(Clone)]
pub struct Files {
    pub(super) blobs: Blobs,
    pub(super) scanner: Arc<dyn Scanner>,
    /// Uploads streaming at once on this node (each holds a few MiB).
    pub(super) uploads: Arc<Semaphore>,
}

impl Files {
    #[must_use]
    pub fn new(blobs: Blobs, scanner: Arc<dyn Scanner>, uploads: usize) -> Self {
        Self {
            blobs,
            scanner,
            uploads: Arc::new(Semaphore::new(uploads.max(1))),
        }
    }
}

/// The AAD sealing file `id`'s name.
fn filename_aad(id: Uuid, uploader: Uuid, key: Uuid) -> Vec<u8> {
    [
        FILENAME_TAG,
        id.as_bytes(),
        uploader.as_bytes(),
        key.as_bytes(),
    ]
    .concat()
}

/// A new token (64 hex characters, 256 random bits) and its hash.
pub(super) fn token() -> Result<(String, Vec<u8>), Error> {
    let mut raw = [0u8; 32];
    aws_lc_rs::rand::fill(&mut raw).map_err(|_| unavailable("randomness failed"))?;
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let hash = token_hash(&token);
    Ok((token, hash))
}

/// A token's SHA-256, as stored.
#[must_use]
pub fn token_hash(token: &str) -> Vec<u8> {
    digest::digest(&digest::SHA256, token.as_bytes())
        .as_ref()
        .to_vec()
}

/// Ids from the wire, each once (repeats refused), at most `max` (else
/// `too_many`).
pub(super) fn ids(raw: &[Vec<u8>], max: usize, too_many: &str) -> Result<Vec<Uuid>, Error> {
    if raw.len() > max {
        return Err(Error::Invalid(too_many.into()));
    }
    let mut seen = HashSet::with_capacity(raw.len());
    raw.iter()
        .map(|r| {
            let id = Uuid::from_slice(r).map_err(|_| Error::Invalid(MALFORMED.into()))?;
            if seen.insert(id) {
                Ok(id)
            } else {
                Err(Error::Invalid(MALFORMED.into()))
            }
        })
        .collect()
}

/// A file's name, opened with its key; empty when it can't be.
fn filename(a: &Attachment, key: Option<&DataKey>) -> String {
    let aad = filename_aad(a.id, a.uploader_id, a.key_id);
    key.and_then(|k| k.open(&a.filename_ct, &a.filename_nonce, &aad).ok())
        .and_then(|plain| String::from_utf8(plain).ok())
        .unwrap_or_default()
}

fn unsigned(n: Option<i32>) -> u32 {
    n.and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
}

/// `a` as a message shows it, with its stored preview.
pub(super) fn shown(a: &Attachment, key: Option<&DataKey>) -> contract::Attachment {
    contract::Attachment {
        id: bytes(a.id),
        filename: filename(a, key),
        content_type: a.content_type.clone().unwrap_or_default(),
        size_bytes: u64::try_from(a.size_bytes).unwrap_or(0),
        width: unsigned(a.width),
        height: unsigned(a.height),
        preview: a.preview.as_ref().map(|p| contract::AttachmentPreview {
            id: bytes(p.id),
            content_type: p.content_type.clone(),
            width: unsigned(Some(p.width)),
            height: unsigned(Some(p.height)),
        }),
        duration_ms: unsigned(a.duration_ms),
        blurhash: a.blurhash.clone().unwrap_or_default(),
    }
}

/// `a` as the media commands answer it.
pub(super) fn described(a: &Attachment, key: Option<&DataKey>) -> media::Attachment {
    let state = match a.state {
        State::Uploading => media::AttachmentState::Uploading,
        State::Ready => media::AttachmentState::Ready,
        State::Quarantined => media::AttachmentState::Quarantined,
        State::Failed => media::AttachmentState::Failed,
        State::Deleted => media::AttachmentState::Deleted,
    };
    let s = shown(a, key);
    media::Attachment {
        id: s.id,
        channel_id: a.channel_id.map(bytes).unwrap_or_default(),
        state: state.into(),
        filename: s.filename,
        content_type: s.content_type,
        size_bytes: s.size_bytes,
        width: s.width,
        height: s.height,
        preview_of: a.preview_of.map(bytes).unwrap_or_default(),
        preview: s.preview.map(|p| media::AttachmentPreview {
            id: p.id,
            content_type: p.content_type,
            width: p.width,
            height: p.height,
        }),
        duration_ms: s.duration_ms,
        blurhash: s.blurhash,
        picture: match a.picture {
            None => media::PictureKind::None,
            Some(Picture::Avatar) => media::PictureKind::Avatar,
            Some(Picture::Icon) => media::PictureKind::Icon,
        }
        .into(),
    }
}

/// In the send's transaction: `ids` onto `message`, all or nothing.
///
/// # Errors
/// `Invalid` (`NOT_READY`) when any isn't the sender's, ready, in the
/// channel and unsent (the caller rolls back); `Unavailable` when the
/// database fails.
pub(super) async fn attach(
    conn: &mut PgConnection,
    ids: &[Uuid],
    sender: Uuid,
    channel: Uuid,
    message: Uuid,
) -> Result<(), Error> {
    let n = Attachments::attach_in(conn, ids, sender, channel, message)
        .await
        .map_err(unavailable)?;
    if n == ids.len() {
        Ok(())
    } else {
        Err(Error::Invalid(media::NOT_READY.into()))
    }
}

impl Workspaces {
    /// The files configured, or `Down` (`CANT_UPLOAD_NOW`).
    pub(super) fn files(&self) -> Result<&Files, Error> {
        self.files
            .as_ref()
            .ok_or_else(|| Error::Down(media::CANT_UPLOAD_NOW, "no [s3] configured".into()))
    }

    /// Begins `principal`'s upload of a file to `asked`'s channel.
    ///
    /// # Errors
    /// `Invalid` for a malformed id, a bad name (`BAD_FILENAME`) or too
    /// large a size (`TOO_LARGE`); `Forbidden` (`CANNOT_ATTACH`) without
    /// post or for no such channel; `Down` when files or keys aren't set
    /// up or OpenBao is down; `Unavailable` when a module fails.
    pub async fn begin_upload(
        &self,
        principal: Uuid,
        asked: &media::BeginUpload,
    ) -> Result<media::UploadBegun, Error> {
        self.files()?;
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let name = media::filename(&asked.filename).map_err(|why| Error::Invalid(why.into()))?;
        if asked.size_bytes > media::SIZE_MAX {
            return Err(Error::Invalid(media::TOO_LARGE.into()));
        }
        let size =
            i64::try_from(asked.size_bytes).map_err(|_| Error::Invalid(media::TOO_LARGE.into()))?;
        let Some(place) = self.places(&[channel]).await?.remove(&channel) else {
            return Err(Error::Forbidden(media::CANNOT_ATTACH));
        };
        let workspace = place.workspace();
        let may = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Channel {
                    workspace,
                    channel: self.asked_of(channel),
                    permission: ChannelPermission::Post,
                },
            )
            .await;
        if !may {
            return Err(Error::Forbidden(media::CANNOT_ATTACH));
        }
        self.begin_file(
            (principal, workspace, Some(channel)),
            &name,
            size,
            Making::File,
        )
        .await
    }

    /// Begins a file row (`uploading`) of `principal`'s in `place`
    /// (workspace, channel: none for a picture), its name sealed with their
    /// data key; for a preview, its original is checked first in the same
    /// transaction and may refuse (`Forbidden`, `CANNOT_PREVIEW`).
    ///
    /// # Errors
    /// `Down` when keys aren't set up or OpenBao is down; `Unavailable`
    /// when a module fails.
    pub(super) async fn begin_file(
        &self,
        (principal, workspace, channel): (Uuid, Option<Uuid>, Option<Uuid>),
        name: &str,
        size: i64,
        making: Making<'_>,
    ) -> Result<media::UploadBegun, Error> {
        let keys = self.keys.as_ref().ok_or_else(|| {
            Error::Down(media::CANT_UPLOAD_NOW, "no [openbao] transit_key".into())
        })?;
        let owner = match workspace {
            Some(workspace) => Owner::Author {
                workspace,
                principal,
            },
            None => Owner::Personal(principal),
        };
        let down = |e: kizuna_module_crypto::Error| match e {
            kizuna_module_crypto::Error::Kek(why) => Error::Down(media::CANT_UPLOAD_NOW, why),
            other => unavailable(other),
        };
        // Before the transaction: OpenBao is never waited on with a
        // connection held.
        let prepared = keys.prepare(owner).await.map_err(down)?;
        let id = Uuid::now_v7();
        let (upload_token, token_sha256) = token()?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        if let Making::Preview(original, described) = making {
            let ready =
                Attachments::ready_for_preview_in(&mut tx, (original, principal), described)
                    .await
                    .map_err(unavailable)?;
            if !ready {
                return Err(Error::Forbidden(media::CANNOT_PREVIEW));
            }
        }
        let key = keys.settle(&mut tx, prepared).await.map_err(down)?;
        let sealed = key
            .seal(name.as_bytes(), &filename_aad(id, principal, key.id()))
            .map_err(unavailable)?;
        let secs = media::UPLOAD_TOKEN_MS / 1000;
        Attachments::begin(
            &mut tx,
            &New {
                id,
                workspace,
                channel,
                uploader: principal,
                key_id: key.id(),
                filename_ct: sealed.ciphertext,
                filename_nonce: sealed.nonce.to_vec(),
                size,
                upload_token_sha256: token_sha256,
                upload_secs: secs,
                preview_of: match making {
                    Making::Preview(original, _) => Some(original),
                    _ => None,
                },
                picture: match making {
                    Making::Picture(p) => Some(p),
                    _ => None,
                },
            },
        )
        .await
        .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(media::UploadBegun {
            attachment_id: bytes(id),
            upload_path: media::path_for(media::UPLOAD_PATH, &id.to_string()),
            upload_token,
            expires_at_ms: now_ms() + media::UPLOAD_TOKEN_MS,
        })
    }

    /// Cancels `principal`'s unsent file: deleted, then its bytes.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`CANT_CANCEL`) when it
    /// isn't theirs, was sent or is gone; `Unavailable` when a module
    /// fails.
    pub async fn cancel_upload(
        &self,
        principal: Uuid,
        asked: &media::CancelUpload,
    ) -> Result<media::Attachment, Error> {
        let id =
            Uuid::from_slice(&asked.attachment_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let gone = self
            .media
            .cancel(id, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(media::CANT_CANCEL))?;
        if let (Some(key), Some(files)) = (&gone.object_key, &self.files) {
            match files.blobs.delete(key).await {
                Ok(()) => self.media.forget(&[id]).await.map_err(unavailable)?,
                // The sweep tries again.
                Err(e) => {
                    tracing::warn!(attachment = %id, error = %e, "a cancelled file's bytes weren't deleted")
                }
            }
        }
        let row = self.media.get(&[id]).await.map_err(unavailable)?;
        let row = row
            .first()
            .ok_or_else(|| unavailable("cancelled file vanished"))?;
        let key = self.file_keys(std::slice::from_ref(row)).await?;
        Ok(described(row, key.get(&row.key_id)))
    }

    /// The data keys of `rows`' names, loaded together.
    ///
    /// # Errors
    /// `Down` when keys can't be had; `Unavailable` when a module fails.
    pub(super) async fn file_keys(
        &self,
        rows: &[Attachment],
    ) -> Result<HashMap<Uuid, DataKey>, Error> {
        if rows.is_empty() {
            return Ok(HashMap::new());
        }
        let vault = self.keys.as_ref().ok_or_else(|| {
            Error::Down(
                super::messages::CANT_READ_NOW,
                "no [openbao] transit_key".into(),
            )
        })?;
        let mut ids: Vec<Uuid> = rows.iter().map(|a| a.key_id).collect();
        ids.sort_unstable();
        ids.dedup();
        vault.load(&ids).await.map_err(|e| match e {
            kizuna_module_crypto::Error::Kek(why) => {
                Error::Down(super::messages::CANT_READ_NOW, why)
            }
            other => unavailable(other),
        })
    }

    /// Files `ids` as a message shows them, in order (any not there are
    /// left out).
    ///
    /// # Errors
    /// As [`Workspaces::file_keys`].
    pub(super) async fn shown_files(
        &self,
        ids: &[Uuid],
    ) -> Result<Vec<contract::Attachment>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = self.media.get(ids).await.map_err(unavailable)?;
        let keys = self.file_keys(&rows).await?;
        let by_id: HashMap<Uuid, &Attachment> = rows.iter().map(|a| (a.id, a)).collect();
        Ok(ids
            .iter()
            .filter_map(|id| by_id.get(id))
            .map(|a| shown(a, keys.get(&a.key_id)))
            .collect())
    }

    /// Sweeps up to `limit` unsent files a day old and expired download
    /// grants: the files are marked deleted first, then their bytes go.
    /// The answer is how many files were swept.
    ///
    /// # Errors
    /// `Unavailable` when the database fails (object storage failing is
    /// logged and tried again next time).
    pub async fn sweep_files(&self, limit: i64) -> Result<usize, Error> {
        self.media.sweep_grants(limit).await.map_err(unavailable)?;
        let swept = self
            .media
            .sweep(SWEEP_AGE_SECS, limit)
            .await
            .map_err(unavailable)?;
        let mut gone = Vec::with_capacity(swept.len());
        for s in &swept {
            match (&s.object_key, &self.files) {
                (None, _) => {}
                (Some(key), Some(files)) => match files.blobs.delete(key).await {
                    Ok(()) => gone.push(s.id),
                    Err(e) => {
                        tracing::warn!(attachment = %s.id, error = %e, "a swept file's bytes weren't deleted")
                    }
                },
                // No storage configured on this node: left for one with it.
                (Some(_), None) => {}
            }
        }
        self.media.forget(&gone).await.map_err(unavailable)?;
        Ok(swept.len())
    }
}

/// Now, in milliseconds since the epoch.
pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
#[path = "files_tests.rs"]
pub(super) mod tests;
