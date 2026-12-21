//! The workspace audit log (slice 10.5) against a real PostgreSQL and
//! SpiceDB, as the workspace tests: admin actions are written with their
//! changes in their own transactions, read back newest first by those
//! with view_audit_log, filtered and paged, and an altered entry reads
//! unverified.

use kizuna_contract_access::moderation::{self as moderation, TimeoutFor};
use kizuna_contract_access::roles;
use kizuna_contract_audit as contract;
use kizuna_contract_authz::Capability;
use kizuna_contract_conversation::settings as conv;
use kizuna_contract_directory::{self as directory, Kind};
use uuid::Uuid;

use super::super::members::members_tests::person;
use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, Workspaces};

fn ask(ws: Uuid) -> contract::FetchAuditEvents {
    contract::FetchAuditEvents {
        workspace_id: ws.as_bytes().to_vec(),
        ..contract::FetchAuditEvents::default()
    }
}

fn actions(page: &contract::AuditEvents) -> Vec<&str> {
    page.events.iter().map(|e| e.action.as_str()).collect()
}

fn change<'a>(e: &'a contract::AuditEvent, field: &str) -> (&'a str, &'a str) {
    let c = e
        .changes
        .iter()
        .find(|c| c.field == field)
        .unwrap_or_else(|| panic!("{} has no {field}", e.action));
    (c.before.as_str(), c.after.as_str())
}

/// Everything the workspace's admins and moderators did, newest first;
/// those with view_audit_log read it, others are refused; filters and
/// pages.
#[tokio::test]
async fn admin_actions_are_logged_and_read_by_those_who_may() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada", Some("ada")).await;
    let bo = person(&w, &world, "bo", "Bo", None).await;
    let mei = person(&w, &world, "mei", "Mei", Some("mei")).await;
    let dee = person(&w, &world, "dee", "Dee", Some("dee")).await;
    let made = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    let general = made.default_channel.as_ref().unwrap().id.clone();
    join(&w, &access, &made, &[bo, mei, dee]).await;
    let moderator = role(&world, ws, "Moderator").await;
    access
        .store()
        .assign_role(ws, bo, moderator, None, None)
        .await
        .unwrap();
    relay_all(&access).await;

    // Ada makes a role, renames it, lets it pin, gives it to Dee.
    let helpers = w
        .create_role(
            ada,
            &roles::CreateRole {
                workspace_id: made.id.clone(),
                name: "Helpers".into(),
                colour: Some(0x0030_A46C),
                ..roles::CreateRole::default()
            },
        )
        .await
        .unwrap()
        .value;
    let helpers_id = Uuid::from_slice(&helpers.id).unwrap();
    w.update_role(
        ada,
        &roles::UpdateRole {
            role_id: helpers.id.clone(),
            name: Some("Hosts".into()),
            ..roles::UpdateRole::default()
        },
    )
    .await
    .unwrap();
    // The same again changes nothing, and writes nothing.
    w.update_role(
        ada,
        &roles::UpdateRole {
            role_id: helpers.id.clone(),
            name: Some("Hosts".into()),
            ..roles::UpdateRole::default()
        },
    )
    .await
    .unwrap();
    let pin = roles::Grant {
        workspace_id: made.id.clone(),
        capability: Capability::PinMessages.name().into(),
        role_id: helpers.id.clone(),
        ..roles::Grant::default()
    };
    let granted = w.grant(ada, &pin).await.unwrap();
    assert_eq!(granted.events.len(), 1, "announced");
    // Granted again with the same end: nothing changes, nothing is
    // written or announced (it stays safe to send again).
    let again = w.grant(ada, &pin).await.unwrap();
    assert!(again.events.is_empty(), "nothing announced");
    assert!(again.affected.is_none(), "nobody's permissions changed");
    w.set_member_roles(
        ada,
        &roles::SetMemberRoles {
            workspace_id: made.id.clone(),
            principal_id: dee.as_bytes().to_vec(),
            roles: vec![roles::HeldRole {
                role_id: helpers.id.clone(),
                until_ms: 0,
            }],
        },
    )
    .await
    .unwrap();
    relay_all(&access).await;

    // Bo times Mei out; Ada slows #general, describes the workspace and
    // kicks Mei.
    w.timeout_member(
        bo,
        &moderation::TimeoutMember {
            workspace_id: made.id.clone(),
            principal_id: mei.as_bytes().to_vec(),
            duration: TimeoutFor::Hour.into(),
            reason: "off topic".into(),
        },
    )
    .await
    .unwrap();
    w.update_channel(
        ada,
        &conv::UpdateChannel {
            channel_id: general.clone(),
            slowmode_seconds: Some(30),
            ..conv::UpdateChannel::default()
        },
    )
    .await
    .unwrap();
    w.update_workspace(
        ada,
        &directory::UpdateWorkspace {
            workspace_id: made.id.clone(),
            description: Some("We read.".into()),
            ..directory::UpdateWorkspace::default()
        },
    )
    .await
    .unwrap();
    w.kick(
        ada,
        &directory::KickMember {
            workspace_id: made.id.clone(),
            principal_id: mei.as_bytes().to_vec(),
            reason: "spoilers".into(),
        },
    )
    .await
    .unwrap();

    // Bo (a Moderator: view_audit_log) reads it, newest first.
    let page = w.fetch_audit_events(bo, &ask(ws)).await.unwrap();
    assert_eq!(
        actions(&page),
        [
            contract::MEMBER_KICKED,
            contract::WORKSPACE_UPDATED,
            contract::SLOW_MODE_CHANGED,
            contract::MEMBER_TIMED_OUT,
            contract::MEMBER_ROLES_CHANGED,
            contract::PERMISSION_GRANTED,
            contract::ROLE_UPDATED,
            contract::ROLE_CREATED,
            // Joining is logged too (4.8): Bo, Dee and Mei.
            contract::MEMBER_JOINED,
            contract::MEMBER_JOINED,
            contract::MEMBER_JOINED,
            // The invite they joined with (follow-up 2026-12-08).
            contract::INVITE_CREATED,
        ]
    );
    assert_eq!(page.total, 12);
    assert!(!page.more);
    assert!(page.events.iter().all(|e| e.chain_verified));
    let by = |e: &contract::AuditEvent| Uuid::from_slice(&e.actor_id).unwrap();
    let kicked = &page.events[0];
    assert_eq!(
        (
            by(kicked),
            kicked.target_kind.as_str(),
            kicked.target_label.as_str()
        ),
        (ada, "person", "mei")
    );
    assert_eq!(kicked.reason, "spoilers");
    assert_eq!(change(&page.events[1], "description"), ("", "We read."));
    assert_eq!(change(&page.events[2], "slowmode_seconds"), ("0", "30"));
    assert_eq!(by(&page.events[3]), bo);
    assert_eq!(page.events[3].reason, "off topic");
    assert_eq!(change(&page.events[4], "roles"), ("", "Hosts"));
    assert_eq!(change(&page.events[5], "capability"), ("", "pin_messages"));
    assert_eq!(page.events[5].target_label, "Hosts");
    assert_eq!(change(&page.events[6], "name"), ("Helpers", "Hosts"));
    assert_eq!(page.events[6].changes.len(), 1, "only what changed");
    let created = &page.events[7];
    assert_eq!(created.target_id, helpers_id.as_bytes());
    assert_eq!(change(created, "colour"), ("", "#30a46c"));

    // Not for a plain member, nor for a stranger; and not anyone's own
    // security events either way.
    for who in [dee, Uuid::now_v7()] {
        assert_eq!(
            w.fetch_audit_events(who, &ask(ws)).await,
            Err(Error::Forbidden(contract::NO_AUDIT_LOG))
        );
    }

    // By actor, by action, by time.
    let mine = w
        .fetch_audit_events(
            bo,
            &contract::FetchAuditEvents {
                actor_id: bo.as_bytes().to_vec(),
                ..ask(ws)
            },
        )
        .await
        .unwrap();
    assert_eq!(
        actions(&mine),
        [contract::MEMBER_TIMED_OUT, contract::MEMBER_JOINED]
    );
    let roles_only = w
        .fetch_audit_events(
            bo,
            &contract::FetchAuditEvents {
                actions: vec![contract::ROLE_CREATED.into(), contract::ROLE_UPDATED.into()],
                ..ask(ws)
            },
        )
        .await
        .unwrap();
    assert_eq!(roles_only.total, 2);
    let later = w
        .fetch_audit_events(
            bo,
            &contract::FetchAuditEvents {
                since_ms: kicked.occurred_at_ms + 1,
                ..ask(ws)
            },
        )
        .await
        .unwrap();
    assert!(later.events.is_empty());
    assert_eq!(
        w.fetch_audit_events(
            bo,
            &contract::FetchAuditEvents {
                actions: vec![contract::SIGNED_IN.into()],
                ..ask(ws)
            },
        )
        .await,
        Err(Error::Invalid(contract::UNKNOWN_ACTION.into()))
    );
    assert_eq!(
        w.fetch_audit_events(
            bo,
            &contract::FetchAuditEvents {
                since_ms: 2_000,
                until_ms: 1_000,
                ..ask(ws)
            },
        )
        .await,
        Err(Error::Invalid(contract::BAD_RANGE.into()))
    );

    // Pages of three: nothing skipped or repeated.
    let mut seen = Vec::new();
    let mut next = ask(ws);
    next.limit = 3;
    loop {
        let p = w.fetch_audit_events(bo, &next).await.unwrap();
        assert_eq!(p.total, 12);
        let last = p.events.last().unwrap().clone();
        seen.extend(p.events.into_iter().map(|e| e.id));
        if !p.more {
            break;
        }
        next.before_ms = last.occurred_at_ms;
        next.before_id = last.id;
    }
    let ids: Vec<Vec<u8>> = page.events.iter().map(|e| e.id.clone()).collect();
    assert_eq!(seen, ids);
    world.finish().await;
}

/// An entry changed after it was written reads unverified; the others
/// still verify.
#[tokio::test]
async fn an_altered_entry_reads_unverified() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w: Workspaces = service(&world, &access);
    let ada = Uuid::now_v7();
    let made = w.create(ada, "Team", Kind::Team).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    relay_all(&access).await;
    for name in ["One", "Two"] {
        w.create_role(
            ada,
            &roles::CreateRole {
                workspace_id: made.id.clone(),
                name: name.into(),
                ..roles::CreateRole::default()
            },
        )
        .await
        .unwrap();
    }
    let page = w.fetch_audit_events(ada, &ask(ws)).await.unwrap();
    assert!(page.events.iter().all(|e| e.chain_verified));
    let first = Uuid::from_slice(&page.events[1].id).unwrap();
    let mut tx = world.pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(r#"UPDATE audit.events SET details = '{"label":"Zero"}'::jsonb WHERE id = $1"#)
        .bind(first)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let page = w.fetch_audit_events(ada, &ask(ws)).await.unwrap();
    let verified: Vec<bool> = page.events.iter().map(|e| e.chain_verified).collect();
    assert_eq!(verified, [true, false]);
    world.finish().await;
}
