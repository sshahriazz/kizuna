//! Pictures (slice 11.5; docs/02 §9.45): a person's profile picture and a
//! workspace's icon, through the file path.
//!
//! - **Begin** (`media.begin_picture`): a profile picture by anyone signed
//!   in; an icon by whoever may manage the workspace (`CANNOT_PICTURE`
//!   otherwise, the same for one that isn't there). At most
//!   `PICTURE_SIZE_MAX`. The row has no channel; its name is "avatar" or
//!   "icon", sealed as a file's ([`Workspaces::begin_file`]).
//! - **Upload**: the file endpoint ([`super::transfer`]) takes its bytes as
//!   any file's, then checks it ([`fits`]): PNG, JPEG or WebP, its
//!   header's size a square within the sides. Nothing is decoded; a misfit
//!   is refused (`not_allowed`, `BAD_PICTURE`) and nothing is kept.
//! - **Use**: `identity.update_profile` (`avatar_id`) and
//!   `directory.update_workspace` (`icon_id`) put it on, in one
//!   transaction with [`Workspaces::swap_picture_in`]: the caller's own
//!   ready picture of that kind is marked used, and the one it replaces is
//!   deleted (its bytes swept). The change is pushed as any profile or
//!   workspace change.
//! - **Read**: `media.authorize_downloads` ([`super::downloads`]), as
//!   [`Workspaces::pictures_seen`] says: its uploader always; once used, a
//!   profile picture by whoever may see the person's profile (shares a
//!   workspace with them), an icon by the workspace's members.

use std::collections::HashSet;

use kizuna_contract_media::{self as media, MediaError, MediaErrorCode};
use kizuna_module_media::check::{Checked, PreviewRules, picture_fits};
use kizuna_module_media::{Attachment, Attachments, Picture};
use sqlx::PgConnection;
use uuid::Uuid;

use super::files::Making;
use super::transfer::refusal;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// The contract's limits, for the module's check.
const RULES: PreviewRules<'static> = PreviewRules {
    types: &media::PICTURE_TYPES,
    side_max: media::PICTURE_SIDE_MAX,
    side_min: media::PICTURE_SIDE_MIN,
};

/// Whether stored picture `id`, as `checked`, is one.
///
/// # Errors
/// `not_allowed` (`BAD_PICTURE`) when it isn't.
pub(super) fn fits(id: Uuid, checked: &Checked) -> Result<(), MediaError> {
    picture_fits(&RULES, checked).map_err(|why| {
        tracing::info!(attachment = %id, ?why, "a picture didn't fit");
        refusal(MediaErrorCode::NotAllowed, media::BAD_PICTURE)
    })
}

impl Workspaces {
    /// Begins `principal`'s picture as `asked` says.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or a size out of range
    /// (`BAD_PICTURE`); `Forbidden` (`CANNOT_PICTURE`) for no kind, or an
    /// icon of a workspace they can't manage; `Down` when files or keys
    /// aren't set up or OpenBao is down; `Unavailable` when a module
    /// fails.
    pub async fn begin_picture(
        &self,
        principal: Uuid,
        asked: &media::BeginPicture,
    ) -> Result<media::UploadBegun, Error> {
        self.files()?;
        if asked.size_bytes == 0 || asked.size_bytes > media::PICTURE_SIZE_MAX {
            return Err(Error::Invalid(media::BAD_PICTURE.into()));
        }
        let size = i64::try_from(asked.size_bytes)
            .map_err(|_| Error::Invalid(media::BAD_PICTURE.into()))?;
        let (kind, workspace, name) = match asked.kind() {
            media::PictureKind::Avatar if asked.workspace_id.is_empty() => {
                (Picture::Avatar, None, "avatar")
            }
            media::PictureKind::Icon => {
                let workspace = Uuid::from_slice(&asked.workspace_id)
                    .map_err(|_| Error::Invalid(MALFORMED.into()))?;
                let member = self
                    .directory
                    .membership(workspace, principal)
                    .await
                    .map_err(unavailable)?;
                if member.is_none() || !self.manages(principal, workspace).await {
                    return Err(Error::Forbidden(media::CANNOT_PICTURE));
                }
                (Picture::Icon, Some(workspace), "icon")
            }
            _ => return Err(Error::Forbidden(media::CANNOT_PICTURE)),
        };
        self.begin_file(
            (principal, workspace, None),
            name,
            size,
            Making::Picture(kind),
        )
        .await
    }

    /// Which pictures among `files` `principal` may read now: their own;
    /// used profile pictures of people whose profile they may see; used
    /// icons of workspaces they are a member of.
    ///
    /// # Errors
    /// `Unavailable` when a module fails.
    pub(super) async fn pictures_seen(
        &self,
        principal: Uuid,
        files: &[&Attachment],
    ) -> Result<HashSet<Uuid>, Error> {
        let mut seen = HashSet::new();
        let mut people = Vec::new();
        for a in files.iter().filter(|a| a.picture.is_some()) {
            if a.uploader_id == principal {
                seen.insert(a.id);
            } else if a.used && a.picture == Some(Picture::Avatar) {
                people.push(a.uploader_id);
            }
        }
        let visible = self
            .directory
            .co_members(principal, &people)
            .await
            .map_err(unavailable)?;
        for a in files
            .iter()
            .filter(|a| a.used && a.uploader_id != principal)
        {
            let may = match (a.picture, a.workspace_id) {
                (Some(Picture::Avatar), _) => visible.contains(&a.uploader_id),
                (Some(Picture::Icon), Some(ws)) => self
                    .directory
                    .membership(ws, principal)
                    .await
                    .map_err(unavailable)?
                    .is_some(),
                _ => false,
            };
            if may {
                seen.insert(a.id);
            }
        }
        Ok(seen)
    }

    /// In the caller's transaction, after the profile or workspace row was
    /// locked: picture `next` (if any) of `uploader`'s, of `kind` (an
    /// icon: of `workspace`), is marked used, and `before` (if another) is
    /// released. `false` when `next` isn't such a picture (nothing done).
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub(super) async fn swap_picture_in(
        conn: &mut PgConnection,
        (uploader, kind, workspace): (Uuid, Picture, Option<Uuid>),
        before: Option<Uuid>,
        next: Option<Uuid>,
    ) -> Result<bool, Error> {
        if let Some(next) = next
            && !Attachments::use_picture_in(conn, next, uploader, kind, workspace)
                .await
                .map_err(unavailable)?
        {
            return Ok(false);
        }
        if let Some(before) = before.filter(|b| Some(*b) != next) {
            Attachments::release_in(conn, before)
                .await
                .map_err(unavailable)?;
        }
        Ok(true)
    }
}

#[cfg(test)]
#[path = "pictures_tests.rs"]
mod tests;
