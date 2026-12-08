//! A team's default channel as a joined channel (follow-up 12.2).
//!
//! A team (a JOINED list) shows its default channel (#general) to every
//! member, and until 12.2 nobody had a `channel_members` row there: the
//! sidebar treated it as joined. What read membership from the rows
//! didn't: message search's ranking (own channels first) and the data
//! export's channels missed it, and when an admin made another channel the
//! default, #general dropped out of every sidebar (and its unread counts)
//! for everyone who hadn't joined it by hand. Now:
//!
//! - the creator, and everyone who joins, gets the row (with the default
//!   channels; [`Workspaces::join_defaults_in`]);
//! - a new default channel gets a row for every member, in the update's
//!   transaction, so the one before stays joined for them;
//! - `kizuna migrate` writes the rows for teams made before
//!   ([`backfill_default_joined`], once per workspace).
//!
//! The sidebar still treats the current default as joined (a member who
//! joins while the default changes may miss the new one's row; they keep
//! seeing it while it is the default).

use kizuna_module_conversation::Conversation;
use kizuna_module_directory::Workspace;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Error, Workspaces, channel_list, unavailable};
use kizuna_contract_conversation::ChannelList;

/// The name of this backfill in `access.backfills`.
const BACKFILL_12_2: &str = "12.2-default-channel-joined";

impl Workspaces {
    /// Who joins `next` when it becomes `view`'s default channel: every
    /// member of a team (a JOINED list) when it is a new default; nobody
    /// otherwise.
    ///
    /// # Errors
    /// `Unavailable` when directory fails.
    pub(super) async fn default_joiners(
        &self,
        view: &Workspace,
        next: Option<Uuid>,
    ) -> Result<Vec<Uuid>, Error> {
        let joins = channel_list(view.kind, view.channel_list.as_deref()) == ChannelList::Joined;
        match next {
            Some(next) if joins && view.default_channel_id != Some(next) => {
                self.directory.members(view.id).await.map_err(unavailable)
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Puts `people` in `channel` (in the caller's transaction); those in
    /// already stay as they were.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub(super) async fn join_default_in(
        conn: &mut PgConnection,
        channel: Option<Uuid>,
        people: &[Uuid],
    ) -> Result<(), Error> {
        if let Some(channel) = channel {
            Conversation::join_all_in(conn, &[channel], people)
                .await
                .map_err(unavailable)?;
        }
        Ok(())
    }
}

/// The 12.2 backfill (`kizuna migrate`, as the schema owner): each active
/// member of each team gets a `channel_members` row in its default
/// channel, once per workspace. Returns the joins written.
///
/// # Errors
/// `Unavailable` when a module fails; workspaces already done stay done.
pub async fn backfill_default_joined(pool: &sqlx::PgPool) -> Result<u64, Error> {
    let directory = kizuna_module_directory::Directory::new(pool.clone());
    let done = kizuna_module_access::Store::backfilled(pool, BACKFILL_12_2)
        .await
        .map_err(unavailable)?;
    let mut written = 0;
    for (workspace, general) in directory.team_defaults().await.map_err(unavailable)? {
        if done.contains(&workspace) {
            continue;
        }
        let members = directory.members(workspace).await.map_err(unavailable)?;
        let mut tx = pool.begin().await.map_err(unavailable)?;
        if kizuna_module_access::Store::first_backfill_in(&mut tx, BACKFILL_12_2, workspace)
            .await
            .map_err(unavailable)?
        {
            let n = Conversation::join_all_in(&mut tx, &[general], &members)
                .await
                .map_err(unavailable)?;
            if n > 0 {
                tracing::info!(%workspace, joins = n, "12.2 backfill: default channel joined");
            }
            written += n;
        }
        tx.commit().await.map_err(unavailable)?;
    }
    Ok(written)
}

#[cfg(test)]
#[path = "default_joined_tests.rs"]
mod tests;
