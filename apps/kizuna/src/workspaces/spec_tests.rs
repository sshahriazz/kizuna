//! The permission spec over what Postgres holds (tests only): a
//! workspace's facts read straight from the tables (directory's members
//! and owner, access's roles, grants, channel access, bans, timeouts and
//! mutes, conversation's channels) into `kizuna_contract_authz::model`,
//! the plain-Rust rules of `schema.zed` (docs/03 §5.3). The property test
//! of 10.2 and the permission fuzz of 10.3 compare the server's answers
//! with it.

use std::collections::{BTreeMap, BTreeSet};

use kizuna_contract_authz::model::{Channel, Entry, Model, Role, Workspace};
use kizuna_contract_authz::tuple::Subject;
use kizuna_contract_authz::{Capability, Rule};
use sqlx::PgPool;
use uuid::Uuid;

fn subject(kind: i16, id: Uuid) -> Subject {
    if kind == 0 {
        Subject::Role(id.to_string())
    } else {
        Subject::User(id.to_string())
    }
}

/// `workspace`'s facts as the spec reads them.
pub(super) async fn model_of(pool: &PgPool, workspace: Uuid) -> Model {
    let owner: Uuid = sqlx::query_scalar("SELECT owner_id FROM directory.workspaces WHERE id = $1")
        .bind(workspace)
        .fetch_one(pool)
        .await
        .unwrap();
    let ids = |rows: Vec<Uuid>| -> BTreeSet<String> { rows.iter().map(Uuid::to_string).collect() };
    let members: Vec<Uuid> = sqlx::query_scalar(
        "SELECT principal_id FROM directory.members WHERE workspace_id = $1 AND status = 'active'",
    )
    .bind(workspace)
    .fetch_all(pool)
    .await
    .unwrap();
    let banned: Vec<Uuid> = sqlx::query_scalar(
        "SELECT principal_id FROM access.bans WHERE workspace_id = $1 AND upper_inf(during)",
    )
    .bind(workspace)
    .fetch_all(pool)
    .await
    .unwrap();
    let timed_out: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT principal_id, (extract(epoch FROM upper(during)) * 1000)::int8
         FROM access.timeouts WHERE workspace_id = $1 AND during @> now()",
    )
    .bind(workspace)
    .fetch_all(pool)
    .await
    .unwrap();
    let awaiting: Vec<Uuid> = sqlx::query_scalar(
        "SELECT principal_id FROM access.rules_agreements
         WHERE workspace_id = $1 AND agreed_at IS NULL",
    )
    .bind(workspace)
    .fetch_all(pool)
    .await
    .unwrap();
    let roles: Vec<(Uuid, bool)> =
        sqlx::query_as("SELECT id, is_base FROM access.roles WHERE workspace_id = $1")
            .bind(workspace)
            .fetch_all(pool)
            .await
            .unwrap();
    let held: Vec<(Uuid, Uuid, Option<i64>)> = sqlx::query_as(
        "SELECT role_id, principal_id, (extract(epoch FROM until) * 1000)::int8
         FROM access.member_roles WHERE workspace_id = $1",
    )
    .bind(workspace)
    .fetch_all(pool)
    .await
    .unwrap();
    let grants: Vec<(String, i16, Uuid, Option<i64>)> = sqlx::query_as(
        "SELECT capability, subject_kind, subject_id, (extract(epoch FROM until) * 1000)::int8
         FROM access.workspace_grants WHERE workspace_id = $1",
    )
    .bind(workspace)
    .fetch_all(pool)
    .await
    .unwrap();
    let channels: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM conversation.channels WHERE workspace_id = $1")
            .bind(workspace)
            .fetch_all(pool)
            .await
            .unwrap();
    let access: Vec<(Uuid, String, i16, Uuid, Option<i64>)> = sqlx::query_as(
        "SELECT channel_id, rule, subject_kind, subject_id, (extract(epoch FROM until) * 1000)::int8
         FROM access.channel_access WHERE workspace_id = $1",
    )
    .bind(workspace)
    .fetch_all(pool)
    .await
    .unwrap();
    let mutes: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
        "SELECT channel_id, principal_id, (extract(epoch FROM upper(during)) * 1000)::int8
         FROM access.channel_mutes WHERE workspace_id = $1 AND during @> now()",
    )
    .bind(workspace)
    .fetch_all(pool)
    .await
    .unwrap();

    let ws = workspace.to_string();
    let roles = roles
        .into_iter()
        .map(|(id, base)| Role {
            id: id.to_string(),
            base,
            members: held
                .iter()
                .filter(|(r, _, _)| *r == id)
                .map(|(_, p, until)| (p.to_string(), *until))
                .collect(),
        })
        .collect();
    let grants = grants
        .into_iter()
        .filter_map(|(cap, kind, id, until_ms)| {
            Some((
                Capability::from_name(&cap)?,
                Entry {
                    subject: subject(kind, id),
                    until_ms,
                },
            ))
        })
        .collect();
    let channels = channels
        .into_iter()
        .map(|c| Channel {
            id: c.to_string(),
            workspace: Some(ws.clone()),
            access: access
                .iter()
                .filter(|(ch, ..)| *ch == c)
                .filter_map(|(_, rule, kind, id, until_ms)| {
                    Some((
                        Rule::from_name(rule)?,
                        Entry {
                            subject: subject(*kind, *id),
                            until_ms: *until_ms,
                        },
                    ))
                })
                .collect(),
            muted: mutes
                .iter()
                .filter(|(ch, ..)| *ch == c)
                .map(|(_, p, until)| (p.to_string(), *until))
                .collect::<BTreeMap<_, _>>(),
            ..Channel::default()
        })
        .collect();
    Model {
        workspaces: vec![Workspace {
            id: ws,
            owner: owner.to_string(),
            members: ids(members),
            banned: ids(banned),
            timed_out: timed_out
                .into_iter()
                .map(|(p, until)| (p.to_string(), until))
                .collect(),
            awaiting_rules: ids(awaiting),
            roles,
            grants,
        }],
        channels,
    }
}
