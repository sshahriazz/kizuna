//! More in the workspace log (follow-up 10.5, 2026-12-08): channels made,
//! invites made and revoked, moderators deleting others' messages and
//! held-message reviews, each written with its change.

use kizuna_contract_access::moderation as automod;
use kizuna_contract_audit as contract;
use kizuna_contract_conversation as conv;
use kizuna_contract_directory::Kind;
use kizuna_contract_messaging::{self as messaging, held as h};
use uuid::Uuid;

use super::super::members::members_tests::person;
use super::super::moderation::tests::{keyed, say};
use super::super::send::Sent;
use super::super::tests::{World, join, relay_all};

fn ask(ws: Uuid, actions: &[&str]) -> contract::FetchAuditEvents {
    contract::FetchAuditEvents {
        workspace_id: ws.as_bytes().to_vec(),
        actions: actions.iter().map(|a| (*a).to_owned()).collect(),
        ..contract::FetchAuditEvents::default()
    }
}

fn change<'a>(e: &'a contract::AuditEvent, field: &str) -> &'a str {
    e.changes.iter().find(|c| c.field == field).map_or_else(
        || panic!("{} has no {field}", e.action),
        |c| c.after.as_str(),
    )
}

#[tokio::test]
async fn channels_invites_deletes_and_reviews_are_logged() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let ada = person(&w, &world, "ada", "Ada", Some("ada")).await;
    let mei = person(&w, &world, "mei", "Mei", Some("mei")).await;
    let made = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[mei]).await;

    // A channel made.
    let news = w
        .create_channel(
            ada,
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "news".into(),
                ..conv::CreateChannel::default()
            },
        )
        .await
        .unwrap()
        .value;
    let page = w
        .fetch_audit_events(ada, &ask(ws, &[contract::CHANNEL_CREATED]))
        .await
        .unwrap();
    assert_eq!(page.events.len(), 1);
    let e = &page.events[0];
    assert_eq!(
        (e.target_kind.as_str(), e.target_id.as_slice()),
        ("channel", news.id.as_slice())
    );
    assert_eq!(e.target_label, "news");
    assert_eq!(change(e, "kind"), "text");
    assert_eq!(change(e, "private"), "false");

    // An invite made and revoked: named by its code's end, never all of it.
    let invite = w.create_invite(ada, &made.id, 0, 10).await.unwrap();
    w.revoke_invite(ada, &made.id, &invite.code).await.unwrap();
    let page = w
        .fetch_audit_events(
            ada,
            &ask(ws, &[contract::INVITE_CREATED, contract::INVITE_REVOKED]),
        )
        .await
        .unwrap();
    let got: Vec<&str> = page.events.iter().map(|e| e.action.as_str()).collect();
    // The newest two (Mei joined with another invite, made before).
    assert_eq!(
        got[..2],
        [contract::INVITE_REVOKED, contract::INVITE_CREATED]
    );
    let tail: String = invite
        .code
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    for e in &page.events[..2] {
        assert!(e.target_label.starts_with('\u{2026}'), "{}", e.target_label);
        assert!(tail.ends_with(e.target_label.trim_start_matches('\u{2026}')));
        assert!(e.target_label.chars().count() <= 5, "not the whole code");
    }
    assert_eq!(change(&page.events[1], "max_uses"), "10");
    assert_eq!(change(&page.events[1], "expires_at"), "");

    // Ada deletes Mei's message (logged) and her own (not).
    let Sent::New(theirs) = w
        .send_message_once(mei, &say(general, "hello"), None)
        .await
        .unwrap()
    else {
        panic!("sent");
    };
    let Sent::New(mine) = w
        .send_message_once(ada, &say(general, "mine"), None)
        .await
        .unwrap()
    else {
        panic!("sent");
    };
    for m in [&theirs, &mine] {
        w.delete_message(
            ada,
            &messaging::DeleteMessage {
                channel_id: general.as_bytes().to_vec(),
                message_id: m.message.id.clone(),
            },
        )
        .await
        .unwrap();
    }
    let page = w
        .fetch_audit_events(ada, &ask(ws, &[contract::MESSAGE_DELETED]))
        .await
        .unwrap();
    assert_eq!(page.events.len(), 1, "only someone else's");
    let e = &page.events[0];
    assert_eq!(e.target_id, mei.as_bytes());
    assert_eq!(e.target_label, "mei");
    assert_eq!(change(e, "channel"), "general");

    // Held messages: one approved, one rejected with a reason.
    w.update_automod(
        ada,
        &automod::UpdateAutomod {
            workspace_id: made.id.clone(),
            word_filter_enabled: Some(true),
            set_words: true,
            words: vec!["spam".into()],
            ..automod::UpdateAutomod::default()
        },
    )
    .await
    .unwrap();
    let mut held = Vec::new();
    for text in ["spam one", "spam two"] {
        let Sent::Held(m) = w
            .send_message_once(mei, &say(general, text), None)
            .await
            .unwrap()
        else {
            panic!("held");
        };
        held.push(m.id);
    }
    for (id, approve, reason) in [(&held[0], true, ""), (&held[1], false, "off topic")] {
        w.review_held_message(
            ada,
            &h::ReviewHeldMessage {
                id: id.clone(),
                approve,
                reason: reason.into(),
            },
        )
        .await
        .unwrap();
    }
    let page = w
        .fetch_audit_events(ada, &ask(ws, &[contract::HELD_MESSAGE_REVIEWED]))
        .await
        .unwrap();
    let decisions: Vec<(&str, &str)> = page
        .events
        .iter()
        .map(|e| (change(e, "decision"), e.reason.as_str()))
        .collect();
    assert_eq!(decisions, [("rejected", "off topic"), ("approved", "")]);
    assert!(page.events.iter().all(|e| e.target_id == mei.as_bytes()));
    assert!(page.events.iter().all(|e| e.chain_verified));
    relay_all(&access).await;
    world.finish().await;
}
