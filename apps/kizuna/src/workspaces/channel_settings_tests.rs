//! A channel's settings (slice 5.3) against a real PostgreSQL and
//! SpiceDB, as the workspace tests: renaming, the topic, moving, archiving.

use kizuna_contract_conversation::joining::NO_SUCH_CHANNEL;
use kizuna_contract_conversation::settings::{
    self as contract, ArchiveChannel, ChannelPlace, UpdateChannel,
};
use kizuna_contract_conversation::{self as conv, TOPIC_MAX};
use kizuna_contract_directory::Kind;
use uuid::Uuid;

use super::super::once::Key;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};

async fn channels(w: &Workspaces, who: Uuid, ws: &[u8]) -> Vec<conv::Channel> {
    w.fetch_channels(who, ws).await.unwrap().channels
}

async fn id_of(w: &Workspaces, who: Uuid, ws: &[u8], name: &str) -> Vec<u8> {
    channels(w, who, ws)
        .await
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("#{name}"))
        .id
}

fn new_channel(ws: &[u8], name: &str, category: &[u8]) -> conv::CreateChannel {
    conv::CreateChannel {
        workspace_id: ws.to_vec(),
        name: name.into(),
        category_id: category.to_vec(),
        ..Default::default()
    }
}

fn rename(channel: &[u8], name: Option<&str>, topic: Option<&str>) -> UpdateChannel {
    UpdateChannel {
        channel_id: channel.to_vec(),
        name: name.map(str::to_owned),
        topic: topic.map(str::to_owned),
        place: None,
        slowmode_seconds: None,
    }
}

fn move_to(channel: &[u8], category: &[u8], position: u32) -> UpdateChannel {
    UpdateChannel {
        channel_id: channel.to_vec(),
        place: Some(ChannelPlace {
            category_id: category.to_vec(),
            position,
        }),
        ..Default::default()
    }
}

/// Bo makes #design in a team and manages it: he renames it and sets its
/// topic, and everyone hears; Cy can't; a taken name, a long topic and
/// the same again are refused or change nothing.
#[tokio::test]
async fn a_channels_managers_rename_it_and_set_its_topic() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let ws = made.id.clone();
    join(&w, &access, &made, &[bo, cy]).await;
    let design = w
        .create_channel(bo, &new_channel(&ws, "design", &[]))
        .await
        .unwrap()
        .value;
    relay_all(&access).await;

    assert_eq!(
        w.update_channel(cy, &rename(&design.id, Some("mine"), None))
            .await
            .map(|c| c.value.name),
        Err(Error::Forbidden(contract::NO_MANAGE))
    );
    let changed = w
        .update_channel(
            bo,
            &rename(&design.id, Some("pixels"), Some("  All things pixels ")),
        )
        .await
        .unwrap();
    assert_eq!(
        (changed.value.name.as_str(), changed.value.topic.as_str()),
        ("pixels", "All things pixels")
    );
    assert!(changed.value.places.is_empty());
    let [(event, who)] = changed.told.as_slice() else {
        panic!("one event: {:?}", changed.told)
    };
    assert_eq!(event, &changed.value);
    let mut who = who.clone();
    who.sort_unstable();
    let mut everyone = vec![ada, bo, cy];
    everyone.sort_unstable();
    assert_eq!(who, everyone, "a public channel's change reaches everyone");
    let listed = channels(&w, bo, &ws).await;
    let pixels = listed.iter().find(|c| c.id == design.id).unwrap();
    assert_eq!(
        (pixels.name.as_str(), pixels.topic.as_str()),
        ("pixels", "All things pixels")
    );

    // The same again: nothing changes, nobody is told.
    let again = w
        .update_channel(bo, &rename(&design.id, Some("pixels"), None))
        .await
        .unwrap();
    assert!(again.told.is_empty());
    // Refusals.
    assert_eq!(
        w.update_channel(bo, &rename(&design.id, Some("random"), None))
            .await
            .map(|c| c.value.name),
        Err(Error::Invalid(conv::channel_taken("random")))
    );
    let long = "x".repeat(TOPIC_MAX + 1);
    assert_eq!(
        w.update_channel(bo, &rename(&design.id, None, Some(&long)))
            .await
            .map(|c| c.value.name),
        Err(Error::Invalid(conv::TOPIC_TOO_LONG.into()))
    );
    // Cleared.
    let cleared = w
        .update_channel(bo, &rename(&design.id, None, Some("")))
        .await
        .unwrap();
    assert_eq!(cleared.value.topic, "");
    // The owner manages every channel.
    w.update_channel(ada, &rename(&design.id, None, Some("Owned")))
        .await
        .unwrap();
    world.finish().await;
}

/// In a community Admins arrange channels: a move renumbers the categories
/// it touches, members hear only the places they can see (never the private
/// #moderators'), and two moves at once still leave one dense order.
#[tokio::test]
async fn admins_move_channels_and_moves_converge() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Club", Kind::Community).await.unwrap();
    let ws = made.id.clone();
    join(&w, &access, &made, &[bo]).await;
    let categories = w.fetch_channels(ada, &ws).await.unwrap().categories;
    let (info, text) = (categories[0].id.clone(), categories[1].id.clone());
    for name in ["art", "memes"] {
        w.create_channel(ada, &new_channel(&ws, name, &text))
            .await
            .unwrap();
    }
    relay_all(&access).await;
    // Text channels: general, moderators (private), art, memes.
    let art = id_of(&w, ada, &ws, "art").await;
    let memes = id_of(&w, ada, &ws, "memes").await;

    assert_eq!(
        w.update_channel(bo, &move_to(&art, &text, 0))
            .await
            .map(|c| c.value.places.len()),
        Err(Error::Forbidden(contract::NO_ARRANGE))
    );
    let foreign = Uuid::now_v7();
    assert_eq!(
        w.update_channel(ada, &move_to(&art, foreign.as_bytes(), 0))
            .await
            .map(|c| c.value.places.len()),
        Err(Error::NotFound(conv::NO_SUCH_CATEGORY.into()))
    );

    // #art to the top of Text channels: everything after it shifts.
    let moved = w
        .update_channel(ada, &move_to(&art, &text, 0))
        .await
        .unwrap();
    // #memes stays 3rd: art, general and moderators shift.
    assert_eq!(moved.value.places.len(), 3, "Ada sees all three");
    let bos = moved
        .told
        .iter()
        .find(|(_, who)| who.contains(&bo))
        .map(|(e, _)| e)
        .expect("Bo hears it");
    let mods = id_of(&w, ada, &ws, "moderators").await;
    assert_eq!(bos.places.len(), 2);
    assert!(
        bos.places.iter().all(|p| p.channel_id != mods),
        "not #moderators"
    );
    let order = |list: Vec<conv::Channel>| -> Vec<(String, i32)> {
        list.into_iter()
            .filter(|c| c.category_id == text)
            .map(|c| (c.name, c.position))
            .collect()
    };
    assert_eq!(
        order(channels(&w, ada, &ws).await),
        [
            ("art".into(), 0),
            ("general".into(), 1),
            ("moderators".into(), 2),
            ("memes".into(), 3)
        ]
    );

    // #memes into Information, last; Text channels close the gap.
    w.update_channel(ada, &move_to(&memes, &info, 99))
        .await
        .unwrap();
    let listed = channels(&w, ada, &ws).await;
    let memes_now = listed.iter().find(|c| c.id == memes).unwrap();
    assert_eq!(
        (memes_now.category_id.clone(), memes_now.position),
        (info.clone(), 2)
    );

    // Two moves at once: one order, positions 0.. in each category.
    let (art_down, memes_up) = (move_to(&art, &text, 2), move_to(&memes, &text, 0));
    let (one, two) = tokio::join!(
        w.update_channel(ada, &art_down),
        w.update_channel(ada, &memes_up),
    );
    one.unwrap();
    two.unwrap();
    let listed = channels(&w, ada, &ws).await;
    for category in [&info, &text] {
        let mut positions: Vec<i32> = listed
            .iter()
            .filter(|c| &c.category_id == category)
            .map(|c| c.position)
            .collect();
        positions.sort_unstable();
        let dense: Vec<i32> = (0..).take(positions.len()).collect();
        assert_eq!(positions, dense);
    }
    world.finish().await;
}

/// Bo archives #design: it leaves every list, nothing can be sent there,
/// its name is free again; Cy can't, nobody archives #general, and an
/// archived default channel leaves the team's defaults. A retry with the
/// same key gets the same answer.
#[tokio::test]
async fn archiving_takes_a_channel_out_of_every_list() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let ws = made.id.clone();
    let ws_id = Uuid::from_slice(&ws).unwrap();
    join(&w, &access, &made, &[bo, cy]).await;
    let design = w
        .create_channel(bo, &new_channel(&ws, "design", &[]))
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    let archive = |id: &[u8]| ArchiveChannel {
        channel_id: id.to_vec(),
    };

    assert_eq!(
        w.archive_channel(cy, &archive(&design.id))
            .await
            .map(|a| a.replayed),
        Err(Error::Forbidden(contract::NO_MANAGE))
    );
    let general = made.default_channel.as_ref().unwrap().id.clone();
    assert_eq!(
        w.archive_channel(ada, &archive(&general))
            .await
            .map(|a| a.replayed),
        Err(Error::Invalid(contract::DEFAULT_CANT_ARCHIVE.into()))
    );

    let design_id = Uuid::from_slice(&design.id).unwrap();
    assert!(!w.places(&[design_id]).await.unwrap().is_empty(), "cached");
    let done = w.archive_channel(bo, &archive(&design.id)).await.unwrap();
    let mut audience = done.audience.clone();
    audience.sort_unstable();
    let mut everyone = vec![ada, bo, cy];
    everyone.sort_unstable();
    assert_eq!(audience, everyone);
    assert!(
        w.places(&[design_id]).await.unwrap().is_empty(),
        "nothing can be sent there"
    );
    assert!(
        channels(&w, bo, &ws)
            .await
            .iter()
            .all(|c| c.id != design.id)
    );
    assert_eq!(
        w.archive_channel(bo, &archive(&design.id))
            .await
            .map(|a| a.replayed),
        Err(Error::NotFound(NO_SUCH_CHANNEL.into()))
    );
    // Its name is free.
    w.create_channel(bo, &new_channel(&ws, "design", &[]))
        .await
        .unwrap();

    // #random is a default channel: archived, it leaves the defaults. Once
    // per key.
    let random = id_of(&w, ada, &ws, "random").await;
    let key = Key::new(Uuid::now_v7(), contract::ARCHIVE_CHANNEL, &random);
    let first = w
        .archive_channel_once(ada, &archive(&random), Some(key))
        .await
        .unwrap();
    let again = w
        .archive_channel_once(ada, &archive(&random), Some(key))
        .await
        .unwrap();
    assert!(!first.replayed && again.replayed);
    assert_eq!(first.value, again.value);
    let view = w.directory.membership(ws_id, ada).await.unwrap().unwrap();
    assert!(view.default_channel_ids.is_empty());
    world.finish().await;
}
