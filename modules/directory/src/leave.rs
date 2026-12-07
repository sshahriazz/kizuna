//! Members leaving (slice 4.5): leaving, or being kicked (a ban, 10.4,
//! kicks too). The membership stays as a row with its status ('left' or
//! 'kicked'; coming back by invite makes it active again), the member count
//! goes down, and the member relationship is given back for the authz
//! outbox. In the caller's transaction, with access's forgetting.

use kizuna_contract_authz::tuple::{self, Tuple};
use kizuna_contract_directory::Departure;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Directory, Error};

/// Someone who was a member, now gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone {
    /// Members now.
    pub member_count: i32,
    /// Relationships to delete (the membership).
    pub facts: Vec<Tuple>,
}

impl Directory {
    /// `principal` stops being a member of `workspace`, as `how` says;
    /// `None` when they weren't an active member (nothing changes).
    ///
    /// # Errors
    /// The database failed.
    pub async fn leave_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
        how: Departure,
    ) -> Result<Option<Gone>, Error> {
        let status = match how {
            // A ban sets 'kicked' too: "is banned" is only access.bans.
            Departure::Kicked | Departure::Banned => "kicked",
            Departure::Left | Departure::Unspecified => "left",
        };
        let left = sqlx::query!(
            "UPDATE directory.members SET status = $3, rail_position = NULL, updated_at = now()
             WHERE workspace_id = $1 AND principal_id = $2 AND status = 'active'",
            workspace,
            principal,
            status
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        if left == 0 {
            return Ok(None);
        }
        let member_count = sqlx::query_scalar!(
            "UPDATE directory.workspaces SET member_count = member_count - 1, updated_at = now()
             WHERE id = $1 RETURNING member_count",
            workspace
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(Some(Gone {
            member_count,
            facts: vec![tuple::member(
                &workspace.to_string(),
                &principal.to_string(),
            )],
        }))
    }
}
