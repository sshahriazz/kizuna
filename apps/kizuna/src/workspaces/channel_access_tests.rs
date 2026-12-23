//! Private channels (slice 5.2, part 2) against a real PostgreSQL and
//! SpiceDB, as the workspace tests: who sees them, who is in them, and the
//! minimal access list.

use kizuna_contract_access::{self as contract, AccessLevel};
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::joining::{self as joining, ASK_TO_BE_ADDED, NO_SUCH_CHANNEL};
use kizuna_contract_conversation::{self as conv};
use kizuna_contract_directory::Kind;
use kizuna_module_access::Resource;
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, Workspaces};

async fn sidebar(w: &Workspaces, who: Uuid, ws: &[u8]) -> Vec<String> {
    w.fetch_channels(who, ws)
        .await
        .unwrap()
        .channels
        .into_iter()
        .map(|c| c.name)
        .collect()
}

async fn browsed(w: &Workspaces, who: Uuid, ws: &[u8]) -> Vec<String> {
    w.browse_channels(
        who,
        &joining::BrowseChannels {
            workspace_id: ws.to_vec(),
            query: String::new(),
        },
    )
    .await
    .unwrap()
    .channels
    .into_iter()
    .map(|c| c.name)
    .collect()
}

fn set(channel: &[u8], who: Uuid, level: AccessLevel) -> contract::SetChannelAccess {
    contract::SetChannelAccess {
        channel_id: channel.to_vec(),
        principal_id: who.as_bytes().to_vec(),
        level: level.into(),
        ..contract::SetChannelAccess::default()
    }
}

/// Bo makes #secret with Cy: they see it and are in it; Dee and others
/// don't know it exists; the owner sees it (admins manage every channel)
/// in the browser but isn't in it. Bo adds Dee, changes her level, takes
/// her out; Cy (not a manager) can't; Cy leaves.
#[tokio::test]
async fn a_private_channel_is_its_peoples() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo, cy, dee, eve) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let ws = made.id.clone();
    join(&w, &access, &made, &[bo, cy, dee]).await;
    let private = |name: &str, people: &[Uuid]| conv::CreateChannel {
        workspace_id: ws.clone(),
        name: name.into(),
        private: true,
        member_ids: people.iter().map(|p| p.as_bytes().to_vec()).collect(),
        ..Default::default()
    };
    assert_eq!(
        w.create_channel(bo, &private("nope", &[eve]))
            .await
            .map(|m| m.value.name),
        Err(Error::Invalid(conv::BAD_PRIVATE_MEMBERS.into()))
    );
    let made_secret = w
        .create_channel(bo, &private("secret", &[cy]))
        .await
        .unwrap();
    let secret = made_secret.value;
    assert!(secret.is_private && secret.joined);
    assert_eq!(secret.member_count, 2);
    let mut audience = made_secret.audience;
    audience.sort();
    let mut theirs = vec![bo, cy];
    theirs.sort();
    assert_eq!(audience, theirs, "only its people hear of it");
    relay_all(&access).await;

    for who in [bo, cy] {
        assert!(sidebar(&w, who, &ws).await.contains(&"secret".to_owned()));
    }
    assert!(!sidebar(&w, dee, &ws).await.contains(&"secret".to_owned()));
    assert!(!browsed(&w, dee, &ws).await.contains(&"secret".to_owned()));
    let join_it = joining::JoinChannel {
        channel_id: secret.id.clone(),
    };
    assert_eq!(
        w.join_channel(dee, &join_it).await,
        Err(Error::NotFound(NO_SUCH_CHANNEL.into()))
    );
    // The owner manages every channel: sees it, isn't in it.
    assert!(!sidebar(&w, ada, &ws).await.contains(&"secret".to_owned()));
    assert!(browsed(&w, ada, &ws).await.contains(&"secret".to_owned()));
    assert_eq!(
        w.join_channel(ada, &join_it).await,
        Err(Error::Invalid(ASK_TO_BE_ADDED.into()))
    );

    // Bo adds Dee; again changes nothing; then she may only see.
    let added = w
        .set_channel_access(bo, &set(&secret.id, dee, AccessLevel::Post))
        .await
        .unwrap();
    assert!(added.changed);
    assert_eq!(added.change.member_count, 3);
    let appeared = added.appeared.expect("new to it");
    assert_eq!(
        (
            appeared.name.as_str(),
            appeared.can_post,
            appeared.is_private
        ),
        ("secret", true, true)
    );
    let again = w
        .set_channel_access(bo, &set(&secret.id, dee, AccessLevel::Post))
        .await
        .unwrap();
    assert!(!again.changed && again.appeared.is_none());
    let lowered = w
        .set_channel_access(bo, &set(&secret.id, dee, AccessLevel::See))
        .await
        .unwrap();
    assert!(lowered.changed && lowered.appeared.is_none());
    relay_all(&access).await;
    assert!(sidebar(&w, dee, &ws).await.contains(&"secret".to_owned()));
    let channel = Resource::Channel {
        workspace: Some(Uuid::from_slice(&ws).unwrap()),
        channel: Uuid::from_slice(&secret.id).unwrap(),
    };
    let d = access.authorizer().decide(dee, channel).await;
    assert!(d.allows(ChannelPermission::View) && !d.allows(ChannelPermission::Post));

    // Refusals.
    assert_eq!(
        w.set_channel_access(cy, &set(&secret.id, dee, AccessLevel::Manage))
            .await
            .map(|a| a.changed),
        Err(Error::Forbidden(contract::NO_MANAGE_CHANNEL))
    );
    let general = made.default_channel.as_ref().unwrap().id.clone();
    // A public channel's list is edited too (10.2): Dee manages #general
    // by name; nobody is told it appeared (she saw it already).
    let managed = w
        .set_channel_access(ada, &set(&general, dee, AccessLevel::Manage))
        .await
        .unwrap();
    assert!(managed.changed && managed.appeared.is_none());
    assert!(!managed.change.is_private);
    assert!(
        w.remove_channel_access(
            ada,
            &contract::RemoveChannelAccess {
                channel_id: general.clone(),
                principal_id: dee.as_bytes().to_vec(),
                ..contract::RemoveChannelAccess::default()
            }
        )
        .await
        .unwrap()
        .changed
    );
    assert_eq!(
        w.set_channel_access(bo, &set(&secret.id, eve, AccessLevel::Post))
            .await
            .map(|a| a.changed),
        Err(Error::Invalid(contract::NOT_THEIR_WORKSPACE.into()))
    );

    // Taken out, at once; Cy leaves by herself.
    let removed = w
        .remove_channel_access(
            bo,
            &contract::RemoveChannelAccess {
                channel_id: secret.id.clone(),
                principal_id: dee.as_bytes().to_vec(),
                ..contract::RemoveChannelAccess::default()
            },
        )
        .await
        .unwrap();
    assert!(removed.changed);
    assert_eq!(removed.change.member_count, 2);
    assert!(!sidebar(&w, dee, &ws).await.contains(&"secret".to_owned()));
    let left = w
        .leave_channel(
            cy,
            &joining::LeaveChannel {
                channel_id: secret.id.clone(),
            },
        )
        .await
        .unwrap();
    assert!(left.changed);
    assert_eq!(left.channel.member_count, 1);
    relay_all(&access).await;
    assert!(!sidebar(&w, cy, &ws).await.contains(&"secret".to_owned()));
    world.finish().await;
}

/// A new community has a private #moderators: Moderators and Admins see
/// it and post in it, members don't see it; its count is its role holders.
#[tokio::test]
async fn a_community_starts_with_a_private_moderators_channel() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Club", Kind::Community).await.unwrap();
    let ws = made.id.clone();
    join(&w, &access, &made, &[bo, cy]).await;
    let ws_id = Uuid::from_slice(&ws).unwrap();
    let moderator = role(&world, ws_id, "Moderator").await;
    access
        .store()
        .assign_role(ws_id, bo, moderator, None, None)
        .await
        .unwrap();
    relay_all(&access).await;

    assert_eq!(
        sidebar(&w, cy, &ws).await,
        ["rules", "announcements", "general"]
    );
    let bos = w.fetch_channels(bo, &ws).await.unwrap();
    let mods = bos
        .channels
        .iter()
        .find(|c| c.name == "moderators")
        .expect("a moderator sees it");
    assert!(mods.is_private && mods.can_post);
    assert_eq!(mods.member_count, 1, "Bo, by his role");
    assert!(
        sidebar(&w, ada, &ws)
            .await
            .contains(&"moderators".to_owned())
    );
    world.finish().await;
}

/// "Add people" only adds (G66): someone on the list already keeps their
/// level and end, so sending it twice, or from a list gone stale, never
/// makes a manager a member; and what was said before is there for the
/// person added.
#[tokio::test]
async fn adding_someone_on_the_list_keeps_their_level() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let [ada, bo, cy] = [(); 3].map(|()| Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    join(&w, &access, &made, &[bo, cy]).await;
    let secret = w
        .create_channel(
            bo,
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "secret".into(),
                private: true,
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    let add = |who| contract::SetChannelAccess {
        only_add: true,
        ..set(&secret.id, who, AccessLevel::Post)
    };
    let first = w.set_channel_access(ada, &add(cy)).await.unwrap();
    assert!(first.changed && first.appeared.is_some());
    assert_eq!(first.change.member_count, 2);
    // Again, and Bo (who manages it): nothing changes, nobody is told.
    for (who, level) in [(cy, AccessLevel::Post), (bo, AccessLevel::Manage)] {
        let again = w.set_channel_access(ada, &add(who)).await.unwrap();
        assert!(!again.changed && again.appeared.is_none());
        assert_eq!(again.change.level, i32::from(level));
        assert_eq!(again.change.member_count, 2);
    }
    // Without it, it sets the level (the access editor).
    let lower = set(&secret.id, bo, AccessLevel::Post);
    assert!(w.set_channel_access(ada, &lower).await.unwrap().changed);
    world.finish().await;
}
