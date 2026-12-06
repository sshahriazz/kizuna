//! A channel's details (slice 5.4) against a real PostgreSQL and SpiceDB,
//! as the workspace tests.

use kizuna_contract_conversation::details::{ChannelDetails, FetchChannelDetails};
use kizuna_contract_conversation::joining::{JoinChannel, NO_SUCH_CHANNEL};
use kizuna_contract_conversation::{self as conv};
use kizuna_contract_directory::Kind;
use uuid::Uuid;

use super::super::members::members_tests::person;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};

async fn details(w: &Workspaces, who: Uuid, channel: &[u8]) -> Result<ChannelDetails, Error> {
    w.fetch_channel_details(
        who,
        &FetchChannelDetails {
            channel_id: channel.to_vec(),
        },
    )
    .await
}

fn ids(people: &[Uuid]) -> Vec<Vec<u8>> {
    let mut sorted = people.to_vec();
    sorted.sort_unstable();
    sorted.iter().map(|p| p.as_bytes().to_vec()).collect()
}

/// A team: #general is everyone's; #design lists who joined it and who
/// made it; a private channel lists its people and stays unknown to
/// others; only managers may manage.
#[tokio::test]
async fn a_channels_details_say_who_made_it_and_who_is_in_it() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada Lovelace", None).await;
    let bo = person(&w, &world, "bo", "Bo Diddley", None).await;
    let cy = person(&w, &world, "cy", "Cy Twombly", None).await;
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let ws = made.id.clone();
    join(&w, &access, &made, &[bo, cy]).await;
    let new = |name: &str, private: bool, people: &[Uuid]| conv::CreateChannel {
        workspace_id: ws.clone(),
        name: name.into(),
        private,
        member_ids: people.iter().map(|p| p.as_bytes().to_vec()).collect(),
        ..Default::default()
    };
    let design = w
        .create_channel(bo, &new("design", false, &[]))
        .await
        .unwrap()
        .value;
    let secret = w
        .create_channel(cy, &new("secret", true, &[bo]))
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    w.join_channel(
        cy,
        &JoinChannel {
            channel_id: design.id.clone(),
        },
    )
    .await
    .unwrap();

    let general = made.default_channel.as_ref().unwrap().id.clone();
    let about = details(&w, cy, &general).await.unwrap();
    assert!(about.everyone && about.member_ids.is_empty());
    assert_eq!(about.created_by_name, "Ada Lovelace");
    assert_eq!(about.channel.unwrap().member_count, 3);

    let about = details(&w, cy, &design.id).await.unwrap();
    assert!(!about.everyone && !about.can_manage);
    assert_eq!(about.member_ids, ids(&[bo, cy]));
    assert_eq!(about.created_by_name, "Bo Diddley");
    let channel = about.channel.unwrap();
    assert_eq!((channel.member_count, channel.joined), (2, true));
    assert!(details(&w, bo, &design.id).await.unwrap().can_manage);

    let about = details(&w, bo, &secret.id).await.unwrap();
    assert_eq!(about.member_ids, ids(&[bo, cy]));
    assert_eq!(about.created_by_name, "Cy Twombly");
    assert!(about.channel.unwrap().is_private);
    assert_eq!(
        details(&w, Uuid::now_v7(), &secret.id).await,
        Err(Error::NotFound(NO_SUCH_CHANNEL.into()))
    );
    world.finish().await;
}
