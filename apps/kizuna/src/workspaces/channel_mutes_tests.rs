//! The access editor and mutes (slice 10.2) against a real PostgreSQL and
//! SpiceDB, as the workspace tests: roles on a channel for a while, a
//! public channel made private, who reads the list, and who mutes whom.

use kizuna_contract_access::{self as contract, AccessLevel, channel_access as editor};
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation as conv;
use kizuna_contract_directory::Kind;
use kizuna_module_access::{Access, Resource};
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, files::now_ms};

async fn may(access: &Access, who: Uuid, ws: Uuid, channel: &[u8], p: ChannelPermission) -> bool {
    access
        .authorizer()
        .decide(
            who,
            Resource::Channel {
                workspace: Some(ws),
                channel: Uuid::from_slice(channel).unwrap(),
            },
        )
        .await
        .allows(p)
}

fn mute(channel: &[u8], who: Uuid, reason: &str) -> editor::MuteMember {
    editor::MuteMember {
        channel_id: channel.to_vec(),
        principal_id: who.as_bytes().to_vec(),
        duration: editor::MuteFor::Hour.into(),
        reason: reason.into(),
    }
}

fn unmute(channel: &[u8], who: Uuid) -> editor::UnmuteMember {
    editor::UnmuteMember {
        channel_id: channel.to_vec(),
        principal_id: who.as_bytes().to_vec(),
    }
}

fn fetch(channel: &[u8]) -> editor::FetchChannelAccess {
    editor::FetchChannelAccess {
        channel_id: channel.to_vec(),
    }
}

/// Ada (the owner) gives the Design role sight of #design for an hour:
/// Dee, who holds it, sees it and can't post; the list (roles first)
/// says until when.
/// Taking the base role off #general makes it private: Cy no longer sees
/// it, at once. Only those who manage or mute there read the list.
#[tokio::test]
async fn roles_go_on_a_channel_for_a_while_and_a_public_channel_closes() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, cy, dee) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(&w, &access, &made, &[cy, dee]).await;
    let design = access
        .store()
        .add_role(ws, "Design", None, false, false, 250)
        .await
        .unwrap()
        .id;
    access
        .store()
        .assign_role(ws, dee, design, None, None)
        .await
        .unwrap();
    let room = w
        .create_channel(
            ada,
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "design".into(),
                private: true,
                ..conv::CreateChannel::default()
            },
        )
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    assert!(!may(&access, dee, ws, &room.id, ChannelPermission::View).await);

    let until = now_ms() + 3_600_000;
    let set = w
        .set_channel_access(
            ada,
            &contract::SetChannelAccess {
                channel_id: room.id.clone(),
                role_id: design.as_bytes().to_vec(),
                level: AccessLevel::See.into(),
                until_ms: until,
                ..contract::SetChannelAccess::default()
            },
        )
        .await
        .unwrap();
    assert!(set.changed && set.person.is_none() && set.appeared.is_none());
    assert_eq!(set.change.until_ms, until);
    assert!(set.change.is_private);
    relay_all(&access).await;
    assert!(may(&access, dee, ws, &room.id, ChannelPermission::View).await);
    assert!(!may(&access, dee, ws, &room.id, ChannelPermission::Post).await);
    assert!(!may(&access, cy, ws, &room.id, ChannelPermission::View).await);
    let list = w.fetch_channel_access(ada, &fetch(&room.id)).await.unwrap();
    assert!(list.is_private);
    assert_eq!(
        list.entries
            .iter()
            .map(|e| (e.role_id.clone(), e.level(), e.until_ms))
            .collect::<Vec<_>>(),
        [
            (design.as_bytes().to_vec(), AccessLevel::See, until),
            (Vec::new(), AccessLevel::Manage, 0),
        ],
        "the role, then Ada (who made it)"
    );
    assert_eq!(
        w.fetch_channel_access(dee, &fetch(&room.id)).await,
        Err(Error::Forbidden(editor::NO_SEE_ACCESS))
    );
    // Neither a person nor a role, or both: refused.
    assert_eq!(
        w.set_channel_access(
            ada,
            &contract::SetChannelAccess {
                channel_id: room.id.clone(),
                level: AccessLevel::Post.into(),
                ..contract::SetChannelAccess::default()
            },
        )
        .await
        .map(|c| c.changed),
        Err(Error::Invalid(contract::PERSON_OR_ROLE.into()))
    );

    // #general is public through the base role; taking it off closes it.
    let general = made.default_channel.as_ref().unwrap().id.clone();
    assert!(may(&access, cy, ws, &general, ChannelPermission::View).await);
    let member = role(&world, ws, "Member").await;
    let closed = w
        .remove_channel_access(
            ada,
            &contract::RemoveChannelAccess {
                channel_id: general.clone(),
                role_id: member.as_bytes().to_vec(),
                ..contract::RemoveChannelAccess::default()
            },
        )
        .await
        .unwrap();
    assert!(closed.changed && closed.change.is_private);
    assert!(
        !may(&access, cy, ws, &general, ChannelPermission::View).await,
        "taking away is immediate"
    );
    relay_all(&access).await;
    assert!(!may(&access, cy, ws, &general, ChannelPermission::View).await);
    assert!(may(&access, ada, ws, &general, ChannelPermission::Manage).await);
    world.finish().await;
}

/// Bo (a Moderator) mutes Cy in #general: Cy still sees it, can't post or
/// react, at once; the list shows it to Bo. Bo can't mute the owner,
/// himself or another Moderator; Dee (no role) can't mute anyone. Bo
/// unmutes Cy; once the relay has it Cy posts again; unmuting again
/// changes nothing.
#[tokio::test]
async fn moderators_mute_those_below_them() {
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
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(&w, &access, &made, &[bo, cy, dee, eve]).await;
    let moderator = role(&world, ws, "Moderator").await;
    for who in [bo, eve] {
        access
            .store()
            .assign_role(ws, who, moderator, None, None)
            .await
            .unwrap();
    }
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    assert!(may(&access, cy, ws, &general, ChannelPermission::Post).await);

    let muted = w
        .mute_member(bo, &mute(&general, cy, "cool off"))
        .await
        .unwrap();
    assert!(muted.changed);
    assert_eq!(muted.person, cy);
    assert_eq!(muted.value.reason, "cool off");
    assert!(muted.value.until_ms > now_ms());
    // At once, Cy is denied there (all of it, until the relay has the
    // mute); then he sees and reads, no more.
    assert!(!may(&access, cy, ws, &general, ChannelPermission::Post).await);
    relay_all(&access).await;
    for (p, allowed) in [
        (ChannelPermission::View, true),
        (ChannelPermission::Post, false),
        (ChannelPermission::React, false),
    ] {
        assert_eq!(may(&access, cy, ws, &general, p).await, allowed, "{p:?}");
    }
    let list = w.fetch_channel_access(bo, &fetch(&general)).await.unwrap();
    assert_eq!(
        list.mutes
            .iter()
            .map(|m| (m.principal_id.clone(), m.set_by.clone()))
            .collect::<Vec<_>>(),
        [(cy.as_bytes().to_vec(), bo.as_bytes().to_vec())]
    );
    assert!(!list.is_private);

    for (who, whom, why) in [
        (bo, ada, editor::MUTE_ABOVE),
        (bo, bo, editor::MUTE_ABOVE),
        (bo, eve, editor::MUTE_ABOVE),
        (dee, cy, editor::NO_MUTE),
    ] {
        assert_eq!(
            w.mute_member(who, &mute(&general, whom, "")).await,
            Err(Error::Forbidden(why))
        );
    }
    let mut bad = mute(&general, dee, "");
    bad.duration = editor::MuteFor::Unspecified.into();
    assert_eq!(
        w.mute_member(bo, &bad).await,
        Err(Error::Invalid(editor::BAD_DURATION.into()))
    );
    let long = "x".repeat(editor::REASON_MAX + 1);
    assert_eq!(
        w.mute_member(bo, &mute(&general, dee, &long)).await,
        Err(Error::Invalid(editor::REASON_TOO_LONG.into()))
    );
    // The owner mutes anyone else, a Moderator too.
    assert!(w.mute_member(ada, &mute(&general, eve, "")).await.is_ok());

    let ended = w.unmute_member(bo, &unmute(&general, cy)).await.unwrap();
    assert!(ended.changed);
    relay_all(&access).await;
    assert!(may(&access, cy, ws, &general, ChannelPermission::Post).await);
    assert!(
        !w.unmute_member(bo, &unmute(&general, cy))
            .await
            .unwrap()
            .changed
    );
    let list = w.fetch_channel_access(ada, &fetch(&general)).await.unwrap();
    assert_eq!(list.mutes.len(), 1, "Eve's");
    world.finish().await;
}
