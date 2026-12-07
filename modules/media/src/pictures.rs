//! Pictures (slice 11.5; docs/02 §9.45): a person's profile picture and a
//! workspace's icon. Each goes up the file path as any file, a row with no
//! channel and its kind in `picture` (begun by the app, [`crate::New`]);
//! the person's app makes it square and small, and the upload is checked
//! from its header only ([`crate::check::picture_fits`]).
//!
//! - **Used** ([`Attachments::use_picture_in`]): in the transaction that
//!   puts it on the profile or the workspace, the uploader's own ready
//!   picture of that kind (an icon: of that workspace) is marked
//!   `used_at`, so the sweep of unsent files never takes it.
//! - **Released** ([`Attachments::release_in`]): replaced or removed, in
//!   the same transaction, it is `deleted`; its bytes go with the sweep.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::Error;
use crate::attachments::{Attachments, Sweepable};

/// What a picture is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    /// A person's profile picture.
    Avatar,
    /// A workspace's icon.
    Icon,
}

impl Picture {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Avatar => "avatar",
            Self::Icon => "icon",
        }
    }

    pub(crate) fn parse(s: &str) -> Option<Self> {
        match s {
            "avatar" => Some(Self::Avatar),
            "icon" => Some(Self::Icon),
            _ => None,
        }
    }
}

impl Attachments {
    /// In the caller's transaction: marks `uploader`'s ready picture `id`
    /// of `kind` (for an icon, of `workspace`) used. `false` when it isn't
    /// one (not theirs, not that kind or workspace, not ready, or gone).
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn use_picture_in(
        conn: &mut PgConnection,
        id: Uuid,
        uploader: Uuid,
        kind: Picture,
        workspace: Option<Uuid>,
    ) -> Result<bool, Error> {
        let done = sqlx::query!(
            "UPDATE media.attachments SET used_at = coalesce(used_at, now())
             WHERE id = $1 AND uploader_id = $2 AND picture = $3 AND state = 'ready'
               AND workspace_id IS NOT DISTINCT FROM $4",
            id,
            uploader,
            kind.as_str(),
            workspace,
        )
        .execute(&mut *conn)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// In the caller's transaction: picture `id`, replaced or removed, is
    /// `deleted` (no download granted any more); where its bytes are, for
    /// the sweep. `None` when it isn't a picture or is gone already.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn release_in(conn: &mut PgConnection, id: Uuid) -> Result<Option<Sweepable>, Error> {
        let row = sqlx::query!(
            "UPDATE media.attachments SET state = 'deleted', deleted_at = now()
             WHERE id = $1 AND picture IS NOT NULL AND state <> 'deleted'
             RETURNING id, object_key",
            id,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| Sweepable {
            id: r.id,
            object_key: r.object_key,
        }))
    }
}
