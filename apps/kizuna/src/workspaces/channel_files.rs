//! A channel's files (slice 11.4; docs/02 §9.44): `media.fetch_channel_files`
//! lists the files sent in a channel, newest first, a page at a time,
//! filtered by kind, for whoever may see the channel now. Each comes with
//! the message it came on, its sender (the uploader: only the sender's
//! own files go on a message) and when it was sent (from the message's
//! UUIDv7). A deleted message's files are `deleted` in its transaction, so
//! a listed file's message is there. Names open in one key load.

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_media as media;
use kizuna_contract_messaging as contract;
use kizuna_module_media::Kinds;
use uuid::Uuid;

use super::files::described;
use super::messages::{bytes, created_ms};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// The media module's filter for `kind` (an unknown one: every file).
fn kinds(kind: media::FileKind) -> Kinds {
    match kind {
        media::FileKind::Any => Kinds::Any,
        media::FileKind::Images => Kinds::Images,
        media::FileKind::Videos => Kinds::Videos,
        media::FileKind::Audio => Kinds::Audio,
        media::FileKind::Other => Kinds::Other,
    }
}

impl Workspaces {
    /// A page of the channel's files, if `principal` may see it now.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or a limit over `FILES_PAGE_MAX`;
    /// `Forbidden` (`CANNOT_READ`) when they may not see the channel (or it
    /// isn't there); `Down` / `Unavailable` when keys or a module fail.
    pub async fn fetch_channel_files(
        &self,
        principal: Uuid,
        asked: &media::FetchChannelFiles,
    ) -> Result<media::ChannelFiles, Error> {
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let before = if asked.before_id.is_empty() {
            None
        } else {
            Some(Uuid::from_slice(&asked.before_id).map_err(|_| Error::Invalid(MALFORMED.into()))?)
        };
        let limit = match asked.limit {
            0 => media::FILES_PAGE_MAX,
            n if n <= media::FILES_PAGE_MAX => n,
            _ => return Err(Error::Invalid(MALFORMED.into())),
        };
        if self
            .may_in(principal, channel, ChannelPermission::View)
            .await?
            .is_none()
        {
            return Err(Error::Forbidden(contract::CANNOT_READ));
        }
        // One more than asked, to know whether there is a next page.
        let mut rows = self
            .media
            .in_channel(channel, before, kinds(asked.kind()), i64::from(limit) + 1)
            .await
            .map_err(unavailable)?;
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        let keys = self.file_keys(&rows).await?;
        let next_before_id = match rows.last() {
            Some(last) if more => bytes(last.id),
            _ => Vec::new(),
        };
        let files = rows
            .iter()
            .filter_map(|a| {
                let message = a.message_id?;
                Some(media::ChannelFile {
                    file: Some(described(a, keys.get(&a.key_id))),
                    message_id: bytes(message),
                    author_id: bytes(a.uploader_id),
                    sent_at_ms: created_ms(message),
                })
            })
            .collect();
        Ok(media::ChannelFiles {
            files,
            next_before_id,
        })
    }
}

#[cfg(test)]
#[path = "channel_files_tests.rs"]
mod tests;
