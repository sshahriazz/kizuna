//! Leaving and kicks (slice 4.5) against a real PostgreSQL and SpiceDB, as
//! the workspace tests.

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_directory::{self as contract, Departure};
use kizuna_module_access::Resource;
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, Workspaces};

fn kick(ws: &[u8], who: Uuid, reason: &str) -> contract::KickMember {
    contract::KickMember {
        workspace_id: ws.to_vec(),
        principal_id: who.as_bytes().to_vec(),
        reason: reason.into(),
    }
}

fn leave(ws: &[u8]) -> contract::LeaveWorkspace {
    contract::LeaveWorkspace {
        workspace_id: ws.to_vec(),
    }
}

async fn ids_of(w: &Workspaces, who: Uuid) -> Vec<Vec<u8>> {
    w.mine(who)
        .await
        .unwrap()
        .workspaces
        .into_iter()
        .map(|x| x.id)
        .collect()
}

/// Mei leaves: she's out of the list, the count and #general, and asking
/// again changes nothing; the owner can't leave. Kicks need kick_members
/// and a role above the other's (the owner may kick anyone); nobody kicks
/// the owner or themselves. A kicked Admin loses the role, and what it let
/// them do, with the membership.
#[tokio::test]
async fn members_leave_and_are_kicked_by_those_above_them() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, mei, bo, cy, dee) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let made = w
        .create(ada, "Book club", contract::Kind::Community)
        .await
        .unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[mei, bo, cy, dee]).await;
    let (moderator, admin) = (
        role(&world, ws, "Moderator").await,
        role(&world, ws, "Admin").await,
    );
    let store = access.store();
    store
        .assign_role(ws, bo, moderator, None, None)
        .await
        .unwrap();
    store.assign_role(ws, cy, admin, None, None).await.unwrap();
    relay_all(&access).await;

    // The owner stays until ownership moves (4.6).
    assert_eq!(
        w.leave(ada, &leave(&made.id)).await,
        Err(Error::Forbidden(contract::OWNER_STAYS))
    );

    // Mei leaves.
    let left = w.leave(mei, &leave(&made.id)).await.unwrap();
    assert!(left.changed);
    assert_eq!(
        (left.left.departure(), left.left.member_count),
        (Departure::Left, 4)
    );
    assert!(ids_of(&w, mei).await.is_empty());
    let again = w.leave(mei, &leave(&made.id)).await.unwrap();
    assert!(!again.changed, "gone already: nothing changes");
    relay_all(&access).await;
    let sees = |who| {
        let access = access.clone();
        async move {
            access
                .authorizer()
                .decide(
                    who,
                    Resource::Channel {
                        workspace: Some(ws),
                        channel: general,
                    },
                )
                .await
                .allows(ChannelPermission::View)
        }
    };
    assert!(!sees(mei).await, "Mei no longer sees #general");
    assert!(sees(dee).await);

    // Who may kick whom.
    assert_eq!(
        w.kick(dee, &kick(&made.id, bo, "")).await,
        Err(Error::Forbidden(contract::NO_KICK)),
        "a plain member"
    );
    assert_eq!(
        w.kick(bo, &kick(&made.id, cy, "")).await,
        Err(Error::Forbidden(contract::KICK_ABOVE)),
        "a Moderator, an Admin"
    );
    assert_eq!(
        w.kick(cy, &kick(&made.id, ada, "")).await,
        Err(Error::Forbidden(contract::OWNER_NOT_KICKED))
    );
    assert_eq!(
        w.kick(bo, &kick(&made.id, bo, "")).await,
        Err(Error::Invalid(contract::KICK_YOURSELF.into()))
    );
    assert_eq!(
        w.kick(mei, &kick(&made.id, dee, "")).await,
        Err(Error::Forbidden(contract::NOT_A_MEMBER)),
        "someone who left"
    );
    assert_eq!(
        w.kick(cy, &kick(&made.id, dee, &"x".repeat(513))).await,
        Err(Error::Invalid(contract::REASON_TOO_LONG.into()))
    );

    // A Moderator kicks a plain member, with a reason.
    let kicked = w.kick(bo, &kick(&made.id, dee, " spam ")).await.unwrap();
    assert!(kicked.changed);
    assert_eq!(
        (
            kicked.left.departure(),
            kicked.left.reason.as_str(),
            kicked.left.member_count
        ),
        (Departure::Kicked, "spam", 3)
    );
    assert!(!w.kick(bo, &kick(&made.id, dee, "")).await.unwrap().changed);

    // The owner kicks the Admin: the role goes with the membership.
    assert!(w.kick(ada, &kick(&made.id, cy, "")).await.unwrap().changed);
    assert!(!store.held_roles(ws, &[cy]).await.unwrap().contains_key(&cy));
    relay_all(&access).await;
    assert!(!sees(cy).await && !sees(dee).await);
    let status: String = sqlx::query_scalar(
        "SELECT status FROM directory.members WHERE workspace_id = $1 AND principal_id = $2",
    )
    .bind(ws)
    .bind(cy)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(status, "kicked");
    assert_eq!(ids_of(&w, ada).await, std::slice::from_ref(&made.id));
    world.finish().await;
}
