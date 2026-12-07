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

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use aws_lc_rs::digest;
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_media as media;
use kizuna_contract_messaging as contract;
use kizuna_module_access::Question;
use kizuna_module_crypto::{DataKey, Owner};
use kizuna_module_media::scan::Scanner;
use kizuna_module_media::{Attachment, Attachments, Blobs, New, State};
use sqlx::PgConnection;
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::messages::bytes;
use super::{Error, MALFORMED, Workspaces, unavailable};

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

/// `a` as a message shows it.
pub(super) fn shown(a: &Attachment, key: Option<&DataKey>) -> contract::Attachment {
    contract::Attachment {
        id: bytes(a.id),
        filename: filename(a, key),
        content_type: a.content_type.clone().unwrap_or_default(),
        size_bytes: u64::try_from(a.size_bytes).unwrap_or(0),
        width: a.width.and_then(|w| u32::try_from(w).ok()).unwrap_or(0),
        height: a.height.and_then(|h| u32::try_from(h).ok()).unwrap_or(0),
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
        channel_id: bytes(a.channel_id),
        state: state.into(),
        filename: s.filename,
        content_type: s.content_type,
        size_bytes: s.size_bytes,
        width: s.width,
        height: s.height,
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

    /// A download token for the files of `asked` that `principal` may read
    /// now, and the rest refused.
    ///
    /// # Errors
    /// `Invalid` for a malformed or repeated id, or too many
    /// (`TOO_MANY_DOWNLOADS`); `Unavailable` when a module fails.
    pub async fn authorize_downloads(
        &self,
        principal: Uuid,
        asked: &media::AuthorizeDownloads,
    ) -> Result<media::DownloadLinks, Error> {
        let wanted = ids(
            &asked.attachment_ids,
            media::DOWNLOADS_MAX,
            media::TOO_MANY_DOWNLOADS,
        )?;
        let rows = self.media.get(&wanted).await.map_err(unavailable)?;
        let candidates: Vec<&Attachment> = rows
            .iter()
            .filter(|a| a.state == State::Ready && a.object_key.is_some())
            .filter(|a| a.message_id.is_some() || a.uploader_id == principal)
            .collect();
        let channels: Vec<Uuid> = {
            let mut c: Vec<Uuid> = candidates.iter().map(|a| a.channel_id).collect();
            c.sort_unstable();
            c.dedup();
            c
        };
        let places = self.places(&channels).await?;
        let mut seen: HashSet<Uuid> = HashSet::new();
        for c in channels {
            let Some(place) = places.get(&c) else {
                continue;
            };
            let may = self
                .access
                .authorizer()
                .check(
                    principal,
                    Question::Channel {
                        workspace: place.workspace(),
                        channel: self.asked_of(c),
                        permission: ChannelPermission::View,
                    },
                )
                .await;
            if may {
                seen.insert(c);
            }
        }
        let allowed: Vec<Uuid> = candidates
            .iter()
            .filter(|a| seen.contains(&a.channel_id))
            .map(|a| a.id)
            .collect();
        let refused = wanted
            .iter()
            .filter(|id| !allowed.contains(id))
            .map(|id| bytes(*id))
            .collect();
        if allowed.is_empty() {
            return Ok(media::DownloadLinks {
                links: Vec::new(),
                refused,
            });
        }
        let (token, hash) = token()?;
        self.media
            .grant(&hash, principal, &allowed, media::DOWNLOAD_TOKEN_MS / 1000)
            .await
            .map_err(unavailable)?;
        let expires_at_ms = now_ms() + media::DOWNLOAD_TOKEN_MS;
        let links = allowed
            .iter()
            .map(|id| media::DownloadLink {
                attachment_id: bytes(*id),
                path: format!(
                    "{}?token={token}",
                    media::path_for(media::DOWNLOAD_PATH, &id.to_string())
                ),
                expires_at_ms,
            })
            .collect();
        Ok(media::DownloadLinks { links, refused })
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
