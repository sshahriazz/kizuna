//! Group DMs (slice 9.2) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::collections::HashSet;
use std::sync::Arc;

use kizuna_contract_conversation::group_dms::{
    AddToGroupDm, LeaveGroupDm, NO_SUCH_DM, NOT_A_GROUP, RenameGroupDm, TOO_MANY_PEOPLE,
};
use kizuna_contract_conversation::{self as conv};
use kizuna_contract_directory as directory;
use kizuna_contract_messaging as messaging;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};

async fn open(w: &Workspaces, me: Uuid, others: &[Uuid]) -> Result<conv::Dm, Error> {
    w.open_dm(
        me,
        &conv::OpenDm {
            principal_ids: others.iter().map(|p| bytes(*p)).collect(),
        },
    )
    .await
}

fn set(ids: &[Vec<u8>]) -> HashSet<Vec<u8>> {
    ids.iter().cloned().collect()
}

fn people(ids: &[Uuid]) -> HashSet<Vec<u8>> {
    ids.iter().map(|p| bytes(*p)).collect()
}

async fn say(w: &Workspaces, who: Uuid, channel: &[u8], text: &str) -> Result<(), Error> {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
    .map(|_| ())
}

async fn read(w: &Workspaces, who: Uuid, channel: &[u8]) -> Result<usize, Error> {
    w.fetch_history(
        who,
        &messaging::FetchHistory {
            channel_id: channel.to_vec(),
            ..messaging::FetchHistory::default()
        },
    )
    .await
    .map(|page| page.messages.len())
}

/// A group opens once per set of people; it can be named and added to by
/// anyone in it, each person told the group as they see it; a leaver
/// loses it at once, and the group holds at most ten.
#[tokio::test]
async fn a_group_dm_is_its_peoples_until_they_leave() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let [ada, bo, cy, dee, stranger] = [(); 5].map(|()| Uuid::now_v7());
    let crowd: Vec<Uuid> = (0..8).map(|_| Uuid::now_v7()).collect();
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let mut members = vec![bo, cy, dee];
    members.extend(&crowd);
    join(&w, &access, &made, &members).await;

    // Opened once per set, from anyone's side; one person is a 1:1 DM.
    let group = open(&w, ada, &[bo, cy]).await.unwrap();
    assert!(group.group && group.name.is_empty());
    assert_eq!(set(&group.participant_ids), people(&[bo, cy]));
    relay_all(&access).await;
    let again = open(&w, bo, &[cy, ada, cy]).await.unwrap();
    assert_eq!(again.channel_id, group.channel_id);
    assert_eq!(set(&again.participant_ids), people(&[ada, cy]));
    let one = open(&w, ada, &[bo]).await.unwrap();
    assert!(!one.group && one.channel_id != group.channel_id);
    assert!(matches!(
        open(&w, ada, &[bo, stranger]).await,
        Err(Error::Forbidden(conv::CANT_DM))
    ));
    let mut ten = crowd.clone();
    ten.extend([bo, cy]);
    assert_eq!(
        open(&w, ada, &ten).await,
        Err(Error::Invalid(TOO_MANY_PEOPLE.into()))
    );

    // Its messages are the three's.
    say(&w, ada, &group.channel_id, "standup?").await.unwrap();
    let channel = Uuid::from_slice(&group.channel_id).unwrap();
    let heard: HashSet<Uuid> = w
        .listeners(None, channel, &[ada, bo, cy, dee])
        .await
        .into_iter()
        .collect();
    assert_eq!(heard, [ada, bo, cy].into());
    assert!(matches!(
        read(&w, dee, &group.channel_id).await,
        Err(Error::Forbidden(_))
    ));

    // Named by anyone in it; each told the group as they see it.
    let rename = |name: &str| RenameGroupDm {
        channel_id: group.channel_id.clone(),
        name: name.into(),
    };
    let named = w
        .rename_group_dm(bo, &rename(" Launch crew "))
        .await
        .unwrap();
    assert_eq!(named.value.name, "Launch crew");
    assert_eq!(named.told.len(), 3);
    for (person, dm) in &named.told {
        assert!(!dm.participant_ids.contains(&bytes(*person)));
        assert_eq!(
            (dm.participant_ids.len(), dm.name.as_str()),
            (2, "Launch crew")
        );
    }
    let same = w.rename_group_dm(cy, &rename("Launch crew")).await.unwrap();
    assert!(same.told.is_empty(), "nothing changed, nobody told");
    // Found by its name (the quick switcher, 12.1).
    for query in ["launch", "Crew", "launch cr"] {
        let found = w
            .fetch_dms(
                ada,
                &conv::FetchDms {
                    query: query.into(),
                    ..conv::FetchDms::default()
                },
            )
            .await
            .unwrap();
        assert!(
            found.dms.iter().any(|d| d.channel_id == group.channel_id),
            "{query}"
        );
    }
    assert_eq!(
        w.rename_group_dm(dee, &rename("Mine")).await,
        Err(Error::NotFound(NO_SUCH_DM.into()))
    );
    let one_named = RenameGroupDm {
        channel_id: one.channel_id.clone(),
        name: "Us".into(),
    };
    assert_eq!(
        w.rename_group_dm(ada, &one_named).await,
        Err(Error::Invalid(NOT_A_GROUP.into()))
    );

    // Dee is added: told with the others, and reads its history once the
    // relay has written their access.
    let add = |who: &[Uuid]| AddToGroupDm {
        channel_id: group.channel_id.clone(),
        principal_ids: who.iter().map(|p| bytes(*p)).collect(),
    };
    let added = w.add_to_group_dm(cy, &add(&[dee, bo])).await.unwrap();
    assert_eq!(set(&added.value.participant_ids), people(&[ada, bo, dee]));
    assert_eq!(added.told.len(), 4);
    relay_all(&access).await;
    assert_eq!(read(&w, dee, &group.channel_id).await, Ok(1));
    let nobody_new = w.add_to_group_dm(ada, &add(&[dee])).await.unwrap();
    assert!(nobody_new.told.is_empty());

    // Cy leaves: out at once, before any relay; the others are told.
    let leave = LeaveGroupDm {
        channel_id: group.channel_id.clone(),
    };
    let left = w.leave_group_dm(cy, &leave).await.unwrap();
    assert!(left.left);
    let told: HashSet<Uuid> = left.told.iter().map(|(p, _)| *p).collect();
    assert_eq!(told, [ada, bo, dee].into());
    assert!(matches!(
        read(&w, cy, &group.channel_id).await,
        Err(Error::Forbidden(_))
    ));
    assert!(matches!(
        say(&w, cy, &group.channel_id, "wait").await,
        Err(Error::Forbidden(_))
    ));
    let heard: HashSet<Uuid> = w
        .listeners(None, channel, &[ada, bo, cy, dee])
        .await
        .into_iter()
        .collect();
    assert_eq!(heard, [ada, bo, dee].into());
    assert!(!w.leave_group_dm(cy, &leave).await.unwrap().left);
    let leave_one = LeaveGroupDm {
        channel_id: one.channel_id.clone(),
    };
    assert_eq!(
        w.leave_group_dm(ada, &leave_one).await,
        Err(Error::Invalid(NOT_A_GROUP.into()))
    );

    // At most ten: three in it, eight more is too many; seven fit.
    assert_eq!(
        w.add_to_group_dm(ada, &add(&crowd)).await,
        Err(Error::Invalid(TOO_MANY_PEOPLE.into()))
    );
    let full = w.add_to_group_dm(ada, &add(&crowd[..7])).await.unwrap();
    assert_eq!(full.value.participant_ids.len(), 9);

    // Two opening the same new group at once get the same one.
    let (with_ada, with_dee) = ([bo, dee], [ada, bo]);
    let (a, b) = tokio::join!(open(&w, ada, &with_ada), open(&w, dee, &with_dee));
    assert_eq!(a.unwrap().channel_id, b.unwrap().channel_id);
    world.finish().await;
}
