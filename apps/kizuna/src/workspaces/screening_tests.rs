//! Rules screening (slice 10.6) against a real PostgreSQL and SpiceDB, as
//! the workspace tests.

use kizuna_contract_access::permissions::{Because, FetchEffectivePermissions};
use kizuna_contract_access::screening::{self as contract, RulesScreening};
use kizuna_contract_audit as audit;
use kizuna_contract_conversation as conv;
use kizuna_contract_directory::{self as directory, Kind};
use kizuna_contract_messaging::reactions as r;
use uuid::Uuid;

use super::super::members::members_tests::person;
use super::super::moderation::tests::{keyed, say};
use super::super::send::Sent;
use super::super::tests::{World, join, relay_all};
use super::super::{Error, Workspaces};

fn ws_of(made: &directory::Workspace) -> Vec<u8> {
    made.id.clone()
}

async fn screening(w: &Workspaces, who: Uuid, made: &directory::Workspace) -> RulesScreening {
    w.fetch_rules_screening(
        who,
        &contract::FetchRulesScreening {
            workspace_id: ws_of(made),
        },
    )
    .await
    .unwrap()
}

fn agree(made: &directory::Workspace) -> contract::AgreeToRules {
    contract::AgreeToRules {
        workspace_id: ws_of(made),
    }
}

fn set(made: &directory::Workspace, enabled: Option<bool>) -> contract::UpdateRulesScreening {
    contract::UpdateRulesScreening {
        workspace_id: ws_of(made),
        enabled,
        rules_channel_id: None,
    }
}

/// `who` accepts an invite to `made` (without agreeing to anything).
async fn arrive(w: &Workspaces, made: &directory::Workspace, who: Uuid) {
    let owner = Uuid::from_slice(&made.owner_id).unwrap();
    let invite = w.create_invite(owner, &made.id, 3_600, 0).await.unwrap();
    w.accept_invite(who, &invite.code).await.unwrap();
}

async fn channel_named(w: &Workspaces, who: Uuid, made: &directory::Workspace, name: &str) -> Uuid {
    let list = w.fetch_channels(who, &made.id).await.unwrap();
    let c = list.channels.iter().find(|c| c.name == name).unwrap();
    Uuid::from_slice(&c.id).unwrap()
}

/// A newcomer to a community reads but can't post, react or open DMs
/// through it until they agree; right after, they can. Moderators see who
/// is waiting and when each agreed.
#[tokio::test]
async fn a_newcomer_posts_only_after_agreeing_to_the_rules() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let ada = person(&w, &world, "ada", "Ada", Some("ada")).await;
    let mei = person(&w, &world, "mei", "Mei", Some("mei")).await;
    let bo = person(&w, &world, "bo", "Bo", Some("bob")).await;
    let made = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[bo]).await;
    arrive(&w, &made, mei).await;
    relay_all(&access).await;

    let rules = channel_named(&w, ada, &made, "rules").await;
    let mine = screening(&w, mei, &made).await;
    assert!(mine.enabled && mine.awaiting);
    assert_eq!(mine.rules_channel_id, rules.as_bytes().to_vec());
    assert_eq!(mine.agreed_at_ms, 0);
    let owners = screening(&w, ada, &made).await;
    assert!(owners.enabled && !owners.awaiting, "the owner isn't asked");

    // Reading works; posting, reacting and DMs wait.
    let Ok(Sent::New(posted)) = w
        .send_message_once(ada, &say(general, "welcome"), None)
        .await
    else {
        panic!("sent");
    };
    let welcome = posted.message.id.clone();
    let read = w
        .fetch_history(
            mei,
            &kizuna_contract_messaging::FetchHistory {
                channel_id: general.as_bytes().to_vec(),
                ..kizuna_contract_messaging::FetchHistory::default()
            },
        )
        .await;
    assert!(read.is_ok(), "they can read");
    assert_eq!(
        w.send_message_once(mei, &say(general, "hi"), None)
            .await
            .map(|_| ()),
        Err(Error::Forbidden(contract::AGREE_FIRST))
    );
    let react = kizuna_contract_messaging::AddReaction {
        channel_id: general.as_bytes().to_vec(),
        message_id: welcome,
        emoji: "👋".into(),
    };
    assert_eq!(
        w.add_reaction(mei, &react).await.map(|_| ()),
        Err(Error::Forbidden(r::CANNOT_REACT))
    );
    let dm = conv::OpenDm {
        principal_ids: vec![bo.as_bytes().to_vec()],
    };
    assert_eq!(
        w.open_dm(mei, &dm).await.map(|_| ()),
        Err(Error::Forbidden(contract::AGREE_BEFORE_DM))
    );
    let perms = w
        .effective_permissions(
            mei,
            &FetchEffectivePermissions {
                workspace_id: ws_of(&made),
            },
        )
        .await
        .unwrap();
    let in_general = perms
        .channels
        .iter()
        .find(|c| c.channel_id == general.as_bytes().to_vec())
        .unwrap();
    let post = in_general.denied.iter().find(|d| d.name == "post").unwrap();
    assert_eq!(post.because(), Because::RulesNotAgreed);
    assert!(in_general.allowed.iter().any(|p| p == "view"));

    // Moderators see who is waiting; a plain member doesn't.
    let list = |who| {
        let w = &w;
        let made = &made;
        async move {
            w.fetch_members(
                who,
                &directory::FetchMembers {
                    workspace_id: ws_of(made),
                    ..directory::FetchMembers::default()
                },
            )
            .await
            .unwrap()
            .members
            .into_iter()
            .find(|m| m.principal_id == mei.as_bytes().to_vec())
            .unwrap()
        }
    };
    assert!(list(ada).await.awaiting_rules);
    assert!(!list(bo).await.awaiting_rules, "only for moderators");

    // Agreeing: at once, once.
    let agreed = w.agree_to_rules(mei, &agree(&made)).await.unwrap();
    assert!(agreed.changed && !agreed.value.awaiting && agreed.value.agreed_at_ms > 0);
    assert_eq!(agreed.affected.unwrap().people, vec![mei]);
    relay_all(&access).await;
    assert!(
        w.send_message_once(mei, &say(general, "hi"), None)
            .await
            .is_ok()
    );
    assert!(w.add_reaction(mei, &react).await.is_ok());
    assert!(w.open_dm(mei, &dm).await.is_ok());
    let again = w.agree_to_rules(mei, &agree(&made)).await.unwrap();
    assert!(!again.changed && again.affected.is_none());
    let seen = list(ada).await;
    assert!(!seen.awaiting_rules && seen.rules_agreed_at_ms > 0);

    // Leaving and coming back asks again.
    w.leave(
        mei,
        &directory::LeaveWorkspace {
            workspace_id: ws_of(&made),
        },
    )
    .await
    .unwrap();
    arrive(&w, &made, mei).await;
    relay_all(&access).await;
    assert!(screening(&w, mei, &made).await.awaiting);
    world.finish().await;
}

/// Admins turn screening off (those waiting are let in) and on (only
/// newcomers from then on are asked), and choose the rules channel; it is
/// in the audit log. A team doesn't screen by default.
#[tokio::test]
async fn admins_turn_screening_off_and_on() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, bo, mei, cy) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let made = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[bo]).await;
    arrive(&w, &made, mei).await;
    relay_all(&access).await;

    assert_eq!(
        w.update_rules_screening(bo, &set(&made, Some(false)))
            .await
            .map(|_| ()),
        Err(Error::Forbidden(contract::NO_SCREENING))
    );
    // The rules channel: one everyone sees, of this workspace.
    let mut elsewhere = set(&made, None);
    elsewhere.rules_channel_id = Some(Uuid::now_v7().as_bytes().to_vec());
    assert_eq!(
        w.update_rules_screening(ada, &elsewhere).await.map(|_| ()),
        Err(Error::Invalid(contract::BAD_RULES_CHANNEL.into()))
    );
    let mut to_general = set(&made, None);
    to_general.rules_channel_id = Some(general.as_bytes().to_vec());
    let moved = w.update_rules_screening(ada, &to_general).await.unwrap();
    assert!(moved.changed);
    assert_eq!(moved.value.rules_channel_id, general.as_bytes().to_vec());
    assert!(moved.affected.unwrap().people.is_empty());

    // Off: Mei, still waiting, is let in.
    let off = w
        .update_rules_screening(ada, &set(&made, Some(false)))
        .await
        .unwrap();
    assert!(off.changed && !off.value.enabled);
    assert_eq!(off.affected.unwrap().people, vec![mei]);
    relay_all(&access).await;
    assert!(!screening(&w, mei, &made).await.awaiting);
    assert!(
        w.send_message_once(mei, &say(general, "in"), None)
            .await
            .is_ok()
    );
    let same = w
        .update_rules_screening(ada, &set(&made, Some(false)))
        .await
        .unwrap();
    assert!(!same.changed);

    // On again: those there stay in; newcomers are asked.
    w.update_rules_screening(ada, &set(&made, Some(true)))
        .await
        .unwrap();
    arrive(&w, &made, cy).await;
    relay_all(&access).await;
    assert!(!screening(&w, mei, &made).await.awaiting);
    assert!(screening(&w, cy, &made).await.awaiting);

    // In the workspace's log, newest first.
    let log = w
        .fetch_audit_events(
            ada,
            &audit::FetchAuditEvents {
                workspace_id: ws_of(&made),
                actions: vec![audit::RULES_SCREENING_UPDATED.into()],
                ..audit::FetchAuditEvents::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(log.events.len(), 3, "a repeat isn't logged");
    let first = log.events.last().unwrap();
    assert_eq!(first.changes.len(), 1);
    assert_eq!(
        (
            first.changes[0].field.as_str(),
            first.changes[0].after.as_str()
        ),
        ("rules_channel", "general")
    );
    assert_eq!(log.events[1].changes[0].field, "enabled");

    // A team doesn't screen.
    let team = w.create(ada, "Studio", Kind::Team).await.unwrap();
    relay_all(&access).await;
    arrive(&w, &team, cy).await;
    relay_all(&access).await;
    let theirs = screening(&w, cy, &team).await;
    assert!(!theirs.enabled && !theirs.awaiting);
    let team_general = Uuid::from_slice(&team.default_channel.as_ref().unwrap().id).unwrap();
    assert!(
        w.send_message_once(cy, &say(team_general, "hello"), None)
            .await
            .is_ok()
    );
    world.finish().await;
}
