//! Download links (slice 11.1; docs/02 §9.13): `media.authorize_downloads`
//! grants a short-lived token for the files a person may read right then:
//! sent ones in a channel they see, and their own unsent ones (a preview,
//! 11.2, is a file like any); and pictures (11.5) as
//! [`Workspaces::pictures_seen`] says. Split from [`super::files`].

use std::collections::HashSet;

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_media as media;
use kizuna_module_access::Question;
use kizuna_module_media::{Attachment, State};
use uuid::Uuid;

use super::files::{ids, now_ms, token};
use super::messages::bytes;
use super::{Error, Workspaces, unavailable};

impl Workspaces {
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
            .filter(|a| a.message_id.is_some() || a.uploader_id == principal || a.picture.is_some())
            .collect();
        let pictures = self.pictures_seen(principal, &candidates).await?;
        let channels: Vec<Uuid> = {
            let mut c: Vec<Uuid> = candidates.iter().filter_map(|a| a.channel_id).collect();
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
            .filter(|a| match a.channel_id {
                Some(channel) => seen.contains(&channel),
                None => pictures.contains(&a.id),
            })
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
}
