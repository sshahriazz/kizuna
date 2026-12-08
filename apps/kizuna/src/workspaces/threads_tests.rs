//! Threads (slice 9.3) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::group_dms::LeaveGroupDm;
use kizuna_contract_conversation::threads::{
    CANT_REPLY, CreateThread, NO_SUCH_ROOT, NO_SUCH_THREAD, NOT_THREADABLE, SetThreadFollowing,
};
use kizuna_contract_conversation::{self as conv};
use kizuna_contract_directory as directory;
use kizuna_contract_messaging as messaging;
use kizuna_module_access::{Resource, Sink as _};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::send::Posted;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};

async fn say(w: &Workspaces, who: Uuid, channel: Uuid, text: &str, also: bool) -> Posted {
    try_say(w, who, channel, text, also).await.unwrap()
}

async fn try_say(
    w: &Workspaces,
    who: Uuid,
    channel: Uuid,
    text: &str,
    also: bool,
) -> Result<Posted, Error> {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: bytes(channel),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            also_to_channel: also,
            new_post: None,
            ..messaging::SendMessage::default()
        },
    )
    .await
}

async fn thread(
    w: &Workspaces,
    who: Uuid,
    channel: Uuid,
    message: &[u8],
) -> Result<conv::threads::Thread, Error> {
    w.create_thread(
        who,
        &CreateThread {
            channel_id: bytes(channel),
            message_id: message.to_vec(),
        },
    )
    .await
    .map(|(t, _)| t)
}

async fn page(w: &Workspaces, who: Uuid, channel: Uuid) -> Result<messaging::History, Error> {
    w.fetch_history(
        who,
        &messaging::FetchHistory {
            channel_id: bytes(channel),
            ..messaging::FetchHistory::default()
        },
    )
    .await
}

async fn follow(w: &Workspaces, who: Uuid, thread: Uuid, on: bool) -> Result<bool, Error> {
    w.set_thread_following(
        who,
        &SetThreadFollowing {
            thread_id: bytes(thread),
            following: on,
        },
    )
    .await
    .map(|(_, changed)| changed)
}

fn tid_of(t: &conv::threads::Thread) -> Uuid {
    Uuid::from_slice(&t.id).unwrap()
}

fn keyed(world: &World, access: &kizuna_module_access::Access) -> Workspaces {
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    service(world, access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )))
}

/// A thread is made once under a message; its replies keep its summary,
/// follow it and tell the root's author, but move only the thread's head
/// unless also sent to the channel; it has its channel's permissions and
/// goes with the member who leaves.
#[tokio::test]
async fn thread_replies_stay_in_the_thread_unless_also_sent() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let [ada, bo, cy, stranger] = [(); 4].map(|()| Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(&w, &access, &made, &[bo, cy]).await;
    let root = say(&w, ada, general, "ship it friday?", false).await;
    let head = |w: &Workspaces| {
        let w = w.clone();
        async move { w.messaging.head(general).await.unwrap().unwrap() }
    };
    let before = head(&w).await;

    // Made once: asked again (by anyone), the same thread, no change.
    let made_thread = w
        .create_thread(
            bo,
            &CreateThread {
                channel_id: bytes(general),
                message_id: root.message.id.clone(),
            },
        )
        .await
        .unwrap();
    let (t, begun) = made_thread;
    let begun = begun.expect("told to the channel");
    assert_eq!(begun.event.seq, before.last_seq as u64 + 1);
    assert!(t.following, "its maker follows it");
    assert!(
        w.conversation.follows(tid_of(&t), ada).await.unwrap(),
        "and the root's author"
    );
    let tid = Uuid::from_slice(&t.id).unwrap();
    assert_eq!(
        (
            t.channel_id.clone(),
            t.root_message_id.clone(),
            t.workspace_id.clone()
        ),
        (bytes(general), root.message.id.clone(), bytes(ws))
    );
    let again = thread(&w, cy, general, &root.message.id).await.unwrap();
    assert_eq!(again.id, t.id);
    assert!(!again.following);
    let after_start = head(&w).await;
    assert_eq!(
        after_start.last_message_seq, before.last_message_seq,
        "a thread starting is no new message"
    );

    // What can't have one, or isn't there.
    assert_eq!(
        thread(&w, bo, general, &bytes(Uuid::now_v7())).await,
        Err(Error::NotFound(NO_SUCH_ROOT.into()))
    );
    assert_eq!(
        thread(&w, bo, tid, &root.message.id).await,
        Err(Error::Invalid(NOT_THREADABLE.into()))
    );
    assert_eq!(
        thread(&w, stranger, general, &root.message.id).await,
        Err(Error::Forbidden(CANT_REPLY))
    );
    let joined = page(&w, ada, general)
        .await
        .unwrap()
        .messages
        .into_iter()
        .find(|m| m.kind == i32::from(messaging::MessageKind::System))
        .expect("bo joined");
    assert_eq!(
        thread(&w, ada, general, &joined.id).await,
        Err(Error::Invalid(NOT_THREADABLE.into()))
    );

    // The thread's parent is in SpiceDB once the relay ran: asked about
    // the thread itself, SpiceDB answers as for its channel.
    relay_all(&access).await;
    let a = access.authorizer();
    let on_thread = |who| {
        a.decide(
            who,
            Resource::Channel {
                workspace: Some(ws),
                channel: tid,
            },
        )
    };
    assert!(on_thread(cy).await.allows(ChannelPermission::Post));
    assert!(!on_thread(stranger).await.allows(ChannelPermission::View));

    // A reply: the thread's head and summary move, the channel's doesn't.
    let reply = say(&w, bo, tid, "yes, after QA", false).await;
    assert!(reply.also.is_none());
    let summary = reply.thread.clone().expect("a thread reply");
    assert_eq!(
        (summary.reply_count, summary.recent_author_ids.clone()),
        (1, vec![bytes(bo)])
    );
    assert_eq!(head(&w).await, after_start, "the channel isn't unread");
    // Ada's message: she is told of the reply.
    assert!(reply.told.iter().any(|(p, _)| *p == ada));
    assert!(!w.conversation.follows(tid, cy).await.unwrap());
    assert!(w.conversation.follows(tid, bo).await.unwrap());

    // Also sent to the channel: a copy there moves its head.
    let also = say(&w, cy, tid, "and the notes", true).await;
    let copy = also.also.as_ref().expect("the copy");
    assert_eq!(copy.message.sent_from_thread_id, t.id);
    assert_eq!(copy.channel, general);
    assert!(copy.thread.is_none());
    let moved = head(&w).await;
    assert_eq!(moved.last_message_seq, after_start.last_seq + 1);
    assert!(
        w.conversation.follows(tid, cy).await.unwrap(),
        "replying follows"
    );

    // The channel's page: the root with its thread, the summary with it.
    let p = page(&w, ada, general).await.unwrap();
    let shown = p.messages.iter().find(|m| m.id == root.message.id).unwrap();
    assert_eq!(shown.thread_id, t.id);
    assert_eq!(p.threads.len(), 1);
    let s = &p.threads[0];
    assert_eq!(
        (
            s.reply_count,
            s.recent_author_ids.clone(),
            s.root_message_id.clone()
        ),
        (2, vec![bytes(cy), bytes(bo)], root.message.id.clone())
    );
    assert!(s.last_reply_at_ms > 0);
    assert!(
        p.messages
            .iter()
            .any(|m| m.sent_from_thread_id == t.id && m.id == copy.message.id)
    );
    // The thread's page: its replies; nobody outside reads it.
    assert_eq!(page(&w, ada, tid).await.unwrap().messages.len(), 2);
    assert_eq!(
        page(&w, stranger, tid).await,
        Err(Error::Forbidden(messaging::CANNOT_READ))
    );

    // Following: off, the same again, on.
    assert_eq!(follow(&w, ada, tid, false).await, Ok(true));
    assert_eq!(follow(&w, ada, tid, false).await, Ok(false));
    assert_eq!(follow(&w, ada, tid, true).await, Ok(true));
    assert_eq!(
        follow(&w, stranger, tid, true).await,
        Err(Error::NotFound(NO_SUCH_THREAD.into()))
    );
    assert_eq!(
        follow(&w, ada, general, true).await,
        Err(Error::NotFound(NO_SUCH_THREAD.into())),
        "a channel isn't a thread"
    );

    // Leaving the workspace takes the threads followed there.
    w.leave(
        cy,
        &directory::LeaveWorkspace {
            workspace_id: made.id.clone(),
        },
    )
    .await
    .unwrap();
    assert!(!w.conversation.follows(tid, cy).await.unwrap());

    // The reconcile knows threads' parents: nothing to repair.
    relay_all(&access).await;
    let report = access.reconcile(&w.facts()).await.unwrap();
    assert_eq!(report.fixed(), 0);
    world.finish().await;
}

/// A DM's thread is its people's: someone who leaves the group stops
/// reading it at once, before any relay, and stops following it.
#[tokio::test]
async fn a_group_dm_thread_goes_with_the_group() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let [ada, bo, cy] = [(); 3].map(|()| Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    join(&w, &access, &made, &[bo, cy]).await;
    let group = w
        .open_dm(
            ada,
            &conv::OpenDm {
                principal_ids: vec![bytes(bo), bytes(cy)],
            },
        )
        .await
        .unwrap();
    relay_all(&access).await;
    let dm = Uuid::from_slice(&group.channel_id).unwrap();
    let root = say(&w, ada, dm, "lunch?", false).await;
    let t = thread(&w, bo, dm, &root.message.id).await.unwrap();
    assert!(t.workspace_id.is_empty(), "a DM's thread has no workspace");
    let tid = Uuid::from_slice(&t.id).unwrap();
    relay_all(&access).await;
    let reply = say(&w, cy, tid, "tacos", false).await;
    assert!(reply.workspace.is_none());
    // Only those it names count it: the DM's others aren't pinged.
    assert!(reply.mentioned.is_empty());
    assert!(reply.alerts.iter().all(|(p, _)| *p == ada));
    let heard = w.listeners(None, tid, &[ada, bo, cy]).await;
    assert_eq!(heard.len(), 3);

    w.leave_group_dm(
        cy,
        &LeaveGroupDm {
            channel_id: group.channel_id.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        page(&w, cy, tid).await,
        Err(Error::Forbidden(messaging::CANNOT_READ))
    );
    assert!(matches!(
        try_say(&w, cy, tid, "wait", false).await,
        Err(Error::Forbidden(messaging::CANNOT_POST))
    ));
    assert!(!w.conversation.follows(tid, cy).await.unwrap());
    assert_eq!(page(&w, bo, tid).await.unwrap().messages.len(), 1);
    let heard = w.listeners(None, tid, &[ada, bo, cy]).await;
    assert!(!heard.contains(&cy), "nor hears it");
    relay_all(&access).await;
    let report = access.reconcile(&w.facts()).await.unwrap();
    assert_eq!(report.fixed(), 0);

    // Drift outside kizuna: the thread's parent gone from SpiceDB, and one
    // naming the workspace's #general instead. Read through the parents
    // (not per thread), both are found: the right one is written back in
    // the DM's aggregate, the wrong one deleted in the workspace's.
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let general = Uuid::from_slice(&general).unwrap().to_string();
    let right = kizuna_contract_authz::tuple::thread_parent(&tid.to_string(), &dm.to_string());
    let wrong = kizuna_contract_authz::tuple::thread_parent(&tid.to_string(), &general);
    access
        .spicedb()
        .write(vec![right.delete(), wrong.touch()])
        .await
        .unwrap();
    let report = access.reconcile(&w.facts()).await.unwrap();
    assert_eq!((report.touched, report.deleted), (1, 1));
    let report = access.reconcile(&w.facts()).await.unwrap();
    assert_eq!(report.fixed(), 0, "repaired");
    world.finish().await;
}
