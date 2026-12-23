//! Saved messages and reminders (slice 7.5) against a real PostgreSQL and
//! SpiceDB, as the workspace tests, with an in-memory KEK standing in for
//! OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as contract, saved as s};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::scheduled::now_ms;
use super::super::tests::{World, relay_all, service};
use super::super::{Error, Workspaces};
use super::{REMINDER, ReminderArgs};

async fn say(w: &Workspaces, who: Uuid, channel: &[u8], text: &str) -> contract::ChatMessage {
    w.send_message(
        who,
        &contract::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(contract::Body {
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
    .unwrap()
    .message
}

fn ask(m: &contract::ChatMessage, saved: bool, remind_at_ms: i64, done: bool) -> s::SetSaved {
    s::SetSaved {
        channel_id: m.channel_id.clone(),
        message_id: m.id.clone(),
        saved,
        remind_at_ms,
        done,
    }
}

async fn list(w: &Workspaces, who: Uuid, done: bool) -> s::SavedItems {
    w.fetch_saved(
        who,
        &s::FetchSaved {
            done,
            ..s::FetchSaved::default()
        },
    )
    .await
    .unwrap()
}

/// The reminder jobs of `(who, message)`: (state, args), oldest first.
async fn jobs(world: &World, who: Uuid, message: &[u8]) -> Vec<(String, String)> {
    let key = format!("{who}:{}", Uuid::from_slice(message).unwrap());
    sqlx::query_as(
        "SELECT state, args::text FROM jobs.jobs WHERE kind = $1 AND unique_key = $2
         ORDER BY inserted_at, id",
    )
    .bind(REMINDER.name)
    .bind(key)
    .fetch_all(&world.pool)
    .await
    .unwrap()
}

/// Saved, listed newest first with the message, paged; a reminder is a
/// job with ids only; a new time replaces it; it goes off once, and a
/// stale one does nothing; done moves it to the other list; unsaving takes
/// the reminder back. Someone who can't see the channel can't save.
#[tokio::test]
async fn saved_messages_remind_once_and_come_off() {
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
    let (ada, stranger) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let first = say(&w, ada, &general, "first").await;
    let second = say(&w, ada, &general, "second").await;

    // Saved: both listed, newest first, each with its message.
    let (one, changed) = w
        .set_saved(ada, &ask(&first, true, 0, false))
        .await
        .unwrap();
    assert!(changed && !one.removed);
    let item = one.item.unwrap();
    assert_eq!((item.remind_at_ms, item.done_at_ms), (0, 0));
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    w.set_saved(ada, &ask(&second, true, 0, false))
        .await
        .unwrap();
    let both = list(&w, ada, false).await;
    let texts: Vec<_> = both
        .entries
        .iter()
        .map(|e| {
            e.message
                .as_ref()
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .text
                .as_str()
        })
        .collect();
    assert_eq!(texts, ["second", "first"]);
    // Paged: one at a time, then the next from its cursor.
    let page = w
        .fetch_saved(
            ada,
            &s::FetchSaved {
                limit: 1,
                ..s::FetchSaved::default()
            },
        )
        .await
        .unwrap();
    assert!(page.more && page.entries.len() == 1);
    let last = page.entries[0].item.as_ref().unwrap();
    let rest = w
        .fetch_saved(
            ada,
            &s::FetchSaved {
                before_saved_at_ms: last.saved_at_ms,
                before_message_id: last.message_id.clone(),
                limit: 1,
                ..s::FetchSaved::default()
            },
        )
        .await
        .unwrap();
    assert!(!rest.more);
    assert_eq!(rest.entries[0].item.as_ref().unwrap().message_id, first.id);

    // A reminder: a job at its time, ids only.
    let soon = now_ms() + 3_600_000;
    let (reminded, _) = w
        .set_saved(ada, &ask(&first, true, soon, false))
        .await
        .unwrap();
    assert_eq!(reminded.item.unwrap().remind_at_ms, soon);
    let made_jobs = jobs(&world, ada, &first.id).await;
    assert_eq!(made_jobs.len(), 1);
    assert_eq!(made_jobs[0].0, "available");
    assert!(!made_jobs[0].1.contains("first"), "nothing of the message");
    let stale = ReminderArgs::from_json(&made_jobs[0].1).unwrap();
    assert_eq!(stale.remind_at_ms, soon);
    // Saved again with the same time: the same job.
    w.set_saved(ada, &ask(&first, true, soon, false))
        .await
        .unwrap();
    assert_eq!(jobs(&world, ada, &first.id).await.len(), 1);
    // A new time: the old job cancelled, a new one.
    let later = soon + 60_000;
    w.set_saved(ada, &ask(&first, true, later, false))
        .await
        .unwrap();
    let states: Vec<_> = jobs(&world, ada, &first.id)
        .await
        .into_iter()
        .map(|j| j.0)
        .collect();
    assert_eq!(states, ["cancelled", "available"]);
    let current = ReminderArgs::from_json(&jobs(&world, ada, &first.id).await[1].1).unwrap();

    // The stale job does nothing; the current one goes off once.
    assert_eq!(w.remind(&stale).await.unwrap(), None);
    let went = w.remind(&current).await.unwrap().unwrap();
    assert_eq!(went.principal, ada);
    assert!(went.event.reminder);
    assert!(went.event.item.as_ref().unwrap().reminded_at_ms > 0);
    assert_eq!(w.remind(&current).await.unwrap(), None, "once");

    // Done: in the other list.
    w.set_saved(ada, &ask(&second, true, 0, true))
        .await
        .unwrap();
    assert_eq!(list(&w, ada, true).await.entries.len(), 1);
    assert_eq!(list(&w, ada, false).await.entries.len(), 1);

    // Unsaved: gone, its reminder taken back; twice changes nothing.
    w.set_saved(ada, &ask(&first, true, later + 60_000, false))
        .await
        .unwrap();
    let (gone, changed) = w
        .set_saved(ada, &ask(&first, false, 0, false))
        .await
        .unwrap();
    assert!(gone.removed && changed);
    let states: Vec<_> = jobs(&world, ada, &first.id)
        .await
        .into_iter()
        .map(|j| j.0)
        .collect();
    assert_eq!(states, ["cancelled", "cancelled", "cancelled"]);
    assert!(
        !w.set_saved(ada, &ask(&first, false, 0, false))
            .await
            .unwrap()
            .1
    );
    assert!(list(&w, ada, false).await.entries.is_empty());

    // Refused: a time gone by, someone outside, a message not here.
    assert!(matches!(
        w.set_saved(ada, &ask(&first, true, now_ms() - 1, false)).await,
        Err(Error::Invalid(why)) if why == s::BAD_REMIND_AT
    ));
    assert!(matches!(
        w.set_saved(stranger, &ask(&first, true, 0, false)).await,
        Err(Error::Forbidden(s::CANNOT_SAVE))
    ));
    let mut nowhere = first.clone();
    nowhere.id = bytes(Uuid::now_v7());
    assert!(matches!(
        w.set_saved(ada, &ask(&nowhere, true, 0, false)).await,
        Err(Error::NotFound(_))
    ));
    world.finish().await;
}

/// The newest page of `channel` as `who` reads it.
async fn page(w: &Workspaces, who: Uuid, channel: &[u8]) -> contract::History {
    w.fetch_history(
        who,
        &contract::FetchHistory {
            channel_id: channel.to_vec(),
            anchor: None,
            limit: 0,
        },
    )
    .await
    .unwrap()
}

/// G37: a page of history and a resync's delta say which of their
/// messages the reader saved, done ones too, as they are now, and only
/// the reader's: so an app shows the saved mark and offers "Remove from
/// saved" (never "Save for later", which would reopen a done one).
#[tokio::test]
async fn history_and_deltas_carry_the_readers_saved_messages() {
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
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    super::super::tests::join(&w, &access, &made, &[bo]).await;
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let open = say(&w, ada, &general, "open").await;
    let done = say(&w, ada, &general, "done").await;
    let theirs = say(&w, ada, &general, "theirs").await;
    w.set_saved(ada, &ask(&open, true, 0, false)).await.unwrap();
    w.set_saved(ada, &ask(&done, true, 0, true)).await.unwrap();
    w.set_saved(bo, &ask(&theirs, true, 0, false))
        .await
        .unwrap();
    let marks = |saved: &[s::SavedItem]| {
        let mut m: Vec<(Vec<u8>, bool)> = saved
            .iter()
            .map(|s| (s.message_id.clone(), s.done_at_ms > 0))
            .collect();
        m.sort();
        m
    };
    let mut expected = vec![(open.id.clone(), false), (done.id.clone(), true)];
    expected.sort();

    let read = page(&w, ada, &general).await;
    assert!(read.messages.iter().any(|m| m.id == theirs.id));
    assert_eq!(marks(&read.saved), expected, "hers, done ones too");
    assert!(
        read.saved
            .iter()
            .all(|s| s.channel_id == general && s.saved_at_ms > 0)
    );
    assert_eq!(
        marks(&page(&w, bo, &general).await.saved),
        [(theirs.id.clone(), false)],
        "only the reader's"
    );

    // A resync since before them: the same.
    let deltas = w
        .fetch_channel_deltas(
            ada,
            &contract::FetchChannelDeltas {
                cursors: vec![contract::ChannelCursor {
                    channel_id: general.clone(),
                    last_seq: open.seq - 1,
                    open: true,
                }],
            },
        )
        .await
        .unwrap();
    let delta = &deltas.channels[0];
    assert!(!delta.reload && delta.messages.len() >= 3);
    assert_eq!(marks(&delta.saved), expected);

    // Unsaved: no longer carried.
    w.set_saved(ada, &ask(&done, false, 0, false))
        .await
        .unwrap();
    assert_eq!(
        marks(&page(&w, ada, &general).await.saved),
        [(open.id.clone(), false)]
    );
    world.finish().await;
}

/// G37: a resync lists every saved item of the reader's in each open
/// channel, moved on or not (so the app knows the mark of every message it
/// holds there); not for a closed one, and not for a channel with more
/// than `SAVED_IN_CHANNEL_MAX` (left out: the app keeps those unknown).
#[tokio::test]
async fn a_resync_lists_every_saved_item_of_each_open_channel() {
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
    let ada = Uuid::now_v7();
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let open = say(&w, ada, &general, "open").await;
    let done = say(&w, ada, &general, "done").await;
    let last = say(&w, ada, &general, "plain").await;
    w.set_saved(ada, &ask(&open, true, 0, false)).await.unwrap();
    w.set_saved(ada, &ask(&done, true, 0, true)).await.unwrap();
    let resync = |open| contract::FetchChannelDeltas {
        cursors: vec![contract::ChannelCursor {
            channel_id: general.clone(),
            last_seq: last.seq,
            open,
        }],
    };

    let deltas = w.fetch_channel_deltas(ada, &resync(true)).await.unwrap();
    assert!(deltas.channels.is_empty(), "nothing moved on");
    let [whole] = deltas.saved.as_slice() else {
        panic!("one channel's list: {:?}", deltas.saved)
    };
    assert_eq!(whole.channel_id, general);
    let mut listed: Vec<(Vec<u8>, bool)> = whole
        .items
        .iter()
        .map(|s| (s.message_id.clone(), s.done_at_ms > 0))
        .collect();
    listed.sort();
    let mut expected = vec![(open.id.clone(), false), (done.id.clone(), true)];
    expected.sort();
    assert_eq!(listed, expected, "every one, done ones too");

    let closed = w.fetch_channel_deltas(ada, &resync(false)).await.unwrap();
    assert!(closed.saved.is_empty(), "only open channels");

    // At the cap: listed whole; one more: left out.
    let channel = Uuid::from_slice(&general).unwrap();
    let fill = |n: usize| {
        sqlx::query(
            "INSERT INTO messaging.saved_items (principal_id, channel_id, message_id)
             SELECT $1, $2, gen_random_uuid() FROM generate_series(1, $3)",
        )
        .bind(ada)
        .bind(channel)
        .bind(i64::try_from(n).unwrap())
        .execute(&world.pool)
    };
    fill(contract::SAVED_IN_CHANNEL_MAX - 2).await.unwrap();
    let at_cap = w.fetch_channel_deltas(ada, &resync(true)).await.unwrap();
    assert_eq!(
        at_cap.saved.first().map(|c| c.items.len()),
        Some(contract::SAVED_IN_CHANNEL_MAX)
    );
    fill(1).await.unwrap();
    let over = w.fetch_channel_deltas(ada, &resync(true)).await.unwrap();
    assert!(over.saved.is_empty(), "over the cap: left out");
    world.finish().await;
}
