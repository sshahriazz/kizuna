//! Invite by username (slice 4.7) against a real PostgreSQL and SpiceDB,
//! as the workspace tests: people are found by @username or name, flagged
//! as in the workspace or invited; personal invites go to those who can
//! take one, work for them alone, show in their invites until used or
//! declined.

use kizuna_contract_directory as contract;
use kizuna_contract_identity::people;
use uuid::Uuid;

use super::super::members::members_tests::person;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};

fn search(query: &str, ws: &[u8]) -> people::SearchPeople {
    people::SearchPeople {
        query: query.into(),
        workspace_id: ws.to_vec(),
        limit: 0,
    }
}

fn names(found: &people::People) -> Vec<(String, bool, bool)> {
    found
        .people
        .iter()
        .map(|p| {
            (
                p.profile.as_ref().unwrap().display_name.clone(),
                p.member,
                p.invited,
            )
        })
        .collect()
}

fn invite(ws: &[u8], who: &[Uuid]) -> contract::InviteMembers {
    contract::InviteMembers {
        workspace_id: ws.to_vec(),
        principal_ids: who.iter().map(|id| id.as_bytes().to_vec()).collect(),
    }
}

fn ids(raw: &[Vec<u8>]) -> Vec<Uuid> {
    raw.iter().map(|b| Uuid::from_slice(b).unwrap()).collect()
}

async fn codes(w: &Workspaces, who: Uuid) -> Vec<String> {
    w.my_invites(who)
        .await
        .unwrap()
        .invites
        .into_iter()
        .map(|i| i.code)
        .collect()
}

/// Ada (owner) finds people by @username and by name, never herself;
/// asking about her workspace says who's in. She invites Mei, Bo (in
/// already), Cy (banned before joining) and someone who doesn't exist:
/// only Mei is invited, and inviting her again says so. Mei sees the
/// invite; Dee can't use Mei's code; Mei joins with it, and it's gone from
/// her list. Outsiders can't invite to the workspace or search it.
#[tokio::test]
async fn people_are_found_and_invited_personally() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada Lovelace", Some("ada")).await;
    let mei = person(&w, &world, "mei", "Mei Chen", Some("mei")).await;
    let meg = person(&w, &world, "meg", "Meg Ryan", Some("megastar")).await;
    let bo = person(&w, &world, "bo", "Bo Diddley", Some("bodiddley")).await;
    let cy = person(&w, &world, "cy", "Cy Twombly", None).await;
    let dee = person(&w, &world, "dee", "Dee Dee", Some("deedee")).await;
    let made = w
        .create(ada, "Book club", contract::Kind::Community)
        .await
        .unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(&w, &access, &made, &[bo]).await;
    access.store().ban(ws, cy, None, ada).await.unwrap();
    relay_all(&access).await;

    // By @username: the exact one first; by name; never the asker.
    let found = w.search_people(ada, &search("@me", &[])).await.unwrap();
    assert_eq!(
        names(&found),
        [
            ("Meg Ryan".into(), false, false),
            ("Mei Chen".into(), false, false)
        ]
    );
    let found = w.search_people(ada, &search("mei", &[])).await.unwrap();
    assert_eq!(names(&found)[0].0, "Mei Chen", "the exact @username first");
    let found = w.search_people(ada, &search("ada", &[])).await.unwrap();
    assert!(found.people.is_empty(), "not herself");
    let found = w.search_people(ada, &search("cy tw", &[])).await.unwrap();
    assert_eq!(names(&found)[0].0, "Cy Twombly", "by name, no @username");
    assert_eq!(
        w.search_people(ada, &search("@m", &[])).await,
        Err(Error::Invalid(people::BAD_QUERY.into()))
    );
    let found = w.search_people(ada, &search("bo", &made.id)).await.unwrap();
    assert_eq!(names(&found), [("Bo Diddley".into(), true, false)]);
    assert_eq!(
        w.search_people(mei, &search("bo", &made.id)).await,
        Err(Error::Forbidden(contract::NOT_A_MEMBER))
    );

    // Inviting sorts the people named.
    let nobody = Uuid::now_v7();
    let first = w
        .invite_members(ada, &invite(&made.id, &[mei, bo, cy, nobody, mei]))
        .await
        .unwrap();
    assert_eq!(ids(&first.sent.invited), [mei]);
    assert_eq!(ids(&first.sent.members), [bo]);
    assert_eq!(ids(&first.sent.not_invited), [cy, nobody]);
    assert_eq!(first.told.len(), 1);
    let (to, told) = &first.told[0];
    assert_eq!(*to, mei);
    assert_eq!(
        (told.workspace_name.as_str(), told.invited_by_name.as_str()),
        ("Book club", "Ada Lovelace")
    );
    assert!(told.expires_at_ms - told.created_at_ms >= 29 * 86_400_000);
    let again = w
        .invite_members(ada, &invite(&made.id, &[mei]))
        .await
        .unwrap();
    assert_eq!(ids(&again.sent.invited_before), [mei]);
    assert!(again.told.is_empty());
    let found = w
        .search_people(ada, &search("mei", &made.id))
        .await
        .unwrap();
    assert_eq!(names(&found), [("Mei Chen".into(), false, true)]);

    // Who may invite, and how many.
    assert_eq!(
        w.invite_members(dee, &invite(&made.id, &[meg])).await,
        Err(Error::Forbidden(contract::NO_INVITES))
    );
    assert_eq!(
        w.invite_members(ada, &invite(&made.id, &[])).await,
        Err(Error::Invalid(contract::BAD_INVITEES.into()))
    );
    let crowd: Vec<Uuid> = (0..=contract::INVITE_MEMBERS_MAX)
        .map(|_| Uuid::now_v7())
        .collect();
    assert_eq!(
        w.invite_members(ada, &invite(&made.id, &crowd)).await,
        Err(Error::Invalid(contract::BAD_INVITEES.into()))
    );

    // Mei's alone: Dee can't use it; Mei can.
    assert_eq!(codes(&w, mei).await, std::slice::from_ref(&told.code));
    assert!(codes(&w, dee).await.is_empty());
    assert!(matches!(
        w.accept_invite(dee, &told.code).await,
        Err(Error::NotFound(_))
    ));
    let joined = w.accept_invite(mei, &told.code).await.unwrap();
    assert!(joined.joined);
    assert!(codes(&w, mei).await.is_empty(), "used");
    world.finish().await;
}

/// Declining stops an invite (declining again, or someone else's, does
/// nothing); a declined invite doesn't count as invited.
#[tokio::test]
async fn invites_are_declined() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada Lovelace", Some("ada")).await;
    let mei = person(&w, &world, "mei", "Mei Chen", Some("mei")).await;
    let dee = person(&w, &world, "dee", "Dee Dee", Some("deedee")).await;
    let made = w.create(ada, "Studio", contract::Kind::Team).await.unwrap();
    relay_all(&access).await;
    let sent = w
        .invite_members(ada, &invite(&made.id, &[mei]))
        .await
        .unwrap();
    let code = sent.told[0].1.code.clone();
    assert_eq!(
        w.decline_invite(dee, &code).await.unwrap().invites.len(),
        0,
        "not hers"
    );
    assert_eq!(codes(&w, mei).await, std::slice::from_ref(&code));
    assert!(
        w.decline_invite(mei, &code)
            .await
            .unwrap()
            .invites
            .is_empty()
    );
    assert!(
        w.decline_invite(mei, &code)
            .await
            .unwrap()
            .invites
            .is_empty()
    );
    assert!(w.accept_invite(mei, &code).await.is_err());
    let found = w
        .search_people(ada, &search("mei", &made.id))
        .await
        .unwrap();
    assert_eq!(names(&found), [("Mei Chen".into(), false, false)]);
    let again = w
        .invite_members(ada, &invite(&made.id, &[mei]))
        .await
        .unwrap();
    assert_eq!(ids(&again.sent.invited), [mei], "invited anew");
    world.finish().await;
}
