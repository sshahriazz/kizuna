//! Bans and timeouts (slice 10.4) against a real PostgreSQL and SpiceDB,
//! as the workspace tests, with an in-memory KEK for the messages.

use std::sync::Arc;

use kizuna_contract_access::moderation::{self as contract, DeleteWindow, TimeoutFor};
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_directory::{self as directory, Departure, Kind};
use kizuna_contract_messaging as messaging;
use kizuna_module_access::{Access, Resource};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::members::members_tests::person;
use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, Workspaces};

pub(in crate::workspaces) fn keyed(world: &World, access: &Access) -> Workspaces {
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    service(world, access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )))
}

pub(in crate::workspaces) fn say(channel: Uuid, text: &str) -> messaging::SendMessage {
    messaging::SendMessage {
        channel_id: channel.as_bytes().to_vec(),
        body: Some(messaging::Body {
            text: text.into(),
            rich: None,
        }),
        ..messaging::SendMessage::default()
    }
}

fn ban(ws: Uuid, who: Uuid, window: DeleteWindow) -> contract::BanMember {
    contract::BanMember {
        workspace_id: ws.as_bytes().to_vec(),
        principal_id: who.as_bytes().to_vec(),
        reason: "spam".into(),
        delete_messages: window.into(),
    }
}

fn time_out(ws: Uuid, who: Uuid) -> contract::TimeoutMember {
    contract::TimeoutMember {
        workspace_id: ws.as_bytes().to_vec(),
        principal_id: who.as_bytes().to_vec(),
        duration: TimeoutFor::Hour.into(),
        reason: String::new(),
    }
}

fn bans(ws: Uuid) -> contract::FetchBans {
    contract::FetchBans {
        workspace_id: ws.as_bytes().to_vec(),
        ..contract::FetchBans::default()
    }
}

async fn posts(access: &Access, who: Uuid, ws: Uuid, channel: Uuid) -> bool {
    access
        .authorizer()
        .decide(
            who,
            Resource::Channel {
                workspace: Some(ws),
                channel,
            },
        )
        .await
        .allows(ChannelPermission::Post)
}

/// Who may ban whom; a ban ends the membership, deletes the day's
/// messages in the workspace's channels, and keeps them out of an invite
/// until it is lifted. The bans list says who and why.
#[tokio::test]
async fn bans_remove_people_and_their_recent_messages_until_lifted() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, mei, bo, dee) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let made = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[mei, bo, dee]).await;
    let moderator = role(&world, ws, "Moderator").await;
    access
        .store()
        .assign_role(ws, bo, moderator, None, None)
        .await
        .unwrap();
    relay_all(&access).await;
    for text in ["hello", "buy my stuff"] {
        w.send_message(mei, &say(general, text)).await.unwrap();
    }
    let kept = w.send_message(dee, &say(general, "hi")).await.unwrap();

    // Who may.
    assert_eq!(
        w.ban_member(dee, &ban(ws, mei, DeleteWindow::None)).await,
        Err(Error::Forbidden(contract::NO_BAN)),
        "a plain member"
    );
    for (by, whom) in [(bo, ada), (bo, bo), (ada, ada)] {
        assert_eq!(
            w.ban_member(by, &ban(ws, whom, DeleteWindow::None)).await,
            Err(Error::Forbidden(contract::SANCTION_ABOVE)),
            "never the owner or oneself"
        );
    }

    // Bo (a Moderator) bans Mei with the last day's messages.
    let banned = w
        .ban_member(bo, &ban(ws, mei, DeleteWindow::Day))
        .await
        .unwrap();
    assert_eq!(banned.ban.deleted_messages, 2);
    assert_eq!(banned.deleted.len(), 2);
    let left = banned.left.as_ref().unwrap();
    assert_eq!(
        (left.departure(), left.member_count),
        (Departure::Banned, 3)
    );
    assert!(banned.affected.is_some());
    assert!(!posts(&access, mei, ws, general).await, "denied at once");
    assert!(w.mine(mei).await.unwrap().workspaces.is_empty());
    let page = w
        .fetch_history(
            ada,
            &messaging::FetchHistory {
                channel_id: general.as_bytes().to_vec(),
                ..messaging::FetchHistory::default()
            },
        )
        .await
        .unwrap();
    let deleted: Vec<bool> = page
        .messages
        .iter()
        .filter(|m| m.author_id == mei.as_bytes() && m.system.is_none())
        .map(|m| m.deleted)
        .collect();
    assert_eq!(deleted, [true, true], "her words; \"joined\" stays");
    assert!(
        page.messages
            .iter()
            .any(|m| m.id == kept.message.id && !m.deleted)
    );

    // Banned again: nothing changes. An invite doesn't let her in.
    let again = w
        .ban_member(ada, &ban(ws, mei, DeleteWindow::Week))
        .await
        .unwrap();
    assert!(again.affected.is_none() && again.deleted.is_empty());
    let invite = w.create_invite(ada, &made.id, 604_800, 0).await.unwrap();
    assert_eq!(
        w.accept_invite(mei, &invite.code).await.map(|_| ()),
        Err(Error::Forbidden(directory::BANNED))
    );

    // The list, for those who may ban.
    assert_eq!(
        w.fetch_bans(dee, &bans(ws)).await,
        Err(Error::Forbidden(contract::NO_BAN))
    );
    let list = w.fetch_bans(bo, &bans(ws)).await.unwrap();
    assert_eq!((list.total, list.more, list.bans.len()), (1, false, 1));
    assert_eq!(list.bans[0].principal_id, mei.as_bytes());
    assert_eq!(list.bans[0].reason, "spam");
    assert_eq!(list.bans[0].banned_by, bo.as_bytes());
    assert_eq!(
        w.fetch_bans(
            bo,
            &contract::FetchBans {
                before_ms: 1,
                ..bans(ws)
            }
        )
        .await,
        Err(Error::Invalid(contract::BAD_CURSOR.into()))
    );

    // Lifted: she may join again; her messages stay deleted.
    let unban = contract::UnbanMember {
        workspace_id: ws.as_bytes().to_vec(),
        principal_id: mei.as_bytes().to_vec(),
    };
    let lifted = w.unban_member(bo, &unban).await.unwrap();
    assert!(lifted.changed && lifted.value.lifted_at_ms > 0);
    assert!(!w.unban_member(bo, &unban).await.unwrap().changed);
    assert_eq!(w.fetch_bans(bo, &bans(ws)).await.unwrap().total, 0);
    relay_all(&access).await;
    w.accept_invite(mei, &invite.code).await.unwrap();
    world.finish().await;
}

/// A timeout stops posting at once and says so; members' list shows it
/// to those who may time people out; ended, posting comes back.
#[tokio::test]
async fn timeouts_stop_posting_until_they_end() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, mei) = (Uuid::now_v7(), Uuid::now_v7());
    let dee = person(&w, &world, "dee", "Dee", None).await;
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[mei, dee]).await;

    assert_eq!(
        w.timeout_member(mei, &time_out(ws, dee)).await,
        Err(Error::Forbidden(contract::NO_TIMEOUT))
    );
    assert_eq!(
        w.timeout_member(
            ada,
            &contract::TimeoutMember {
                duration: TimeoutFor::Unspecified.into(),
                ..time_out(ws, dee)
            }
        )
        .await,
        Err(Error::Invalid(contract::BAD_DURATION.into()))
    );
    let out = w.timeout_member(ada, &time_out(ws, dee)).await.unwrap();
    assert!(out.changed && out.value.until_ms > 0);
    assert_eq!(
        w.send_message(dee, &say(general, "hi")).await.map(|_| ()),
        Err(Error::Forbidden(contract::TIMED_OUT))
    );
    let list = w.fetch_bans(ada, &bans(ws)).await.unwrap();
    assert_eq!(list.timeouts.len(), 1);
    assert_eq!(list.timeouts[0].principal_id, dee.as_bytes());

    // Members: the timeout shows to the owner, not to Mei.
    let members = |who| {
        let w = w.clone();
        let ws = made.id.clone();
        async move {
            w.fetch_members(
                who,
                &directory::FetchMembers {
                    workspace_id: ws,
                    ..directory::FetchMembers::default()
                },
            )
            .await
            .unwrap()
            .members
            .into_iter()
            .find(|m| m.principal_id == dee.as_bytes())
            .unwrap()
            .timed_out_until_ms
        }
    };
    assert_eq!(members(ada).await, out.value.until_ms);
    assert_eq!(members(mei).await, 0);

    let end = contract::EndTimeout {
        workspace_id: ws.as_bytes().to_vec(),
        principal_id: dee.as_bytes().to_vec(),
    };
    assert!(w.end_timeout(ada, &end).await.unwrap().changed);
    assert!(!w.end_timeout(ada, &end).await.unwrap().changed);
    relay_all(&access).await;
    assert!(posts(&access, dee, ws, general).await);
    w.send_message(dee, &say(general, "back")).await.unwrap();
    world.finish().await;
}
