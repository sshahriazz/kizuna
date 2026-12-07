//! Edit and delete (slice 7.1) against a real PostgreSQL and SpiceDB, as
//! the workspace tests, with an in-memory KEK for OpenBao Transit and an
//! in-memory bucket for SeaweedFS.

use kizuna_contract_conversation as conv;
use kizuna_contract_messaging::{self as contract, edits as e, mentions::user_token};
use kizuna_module_media::State;
use uuid::Uuid;

use super::super::files::tests::{Team, png};
use super::super::messages::bytes;
use super::super::tests::relay_all;
use super::super::{Error, Workspaces};
use super::{MessageChange, MessageChanged};

type Edit = Result<(contract::Edited, Option<MessageChanged>), Error>;
type Delete = Result<(contract::Deleted, Option<MessageChanged>), Error>;

async fn edit(w: &Workspaces, who: Uuid, (channel, id): (&[u8], &[u8]), text: &str) -> Edit {
    w.edit_message(
        who,
        &contract::EditMessage {
            channel_id: channel.to_vec(),
            message_id: id.to_vec(),
            body: Some(contract::Body {
                text: text.into(),
                rich: None,
            }),
        },
    )
    .await
}

async fn delete(w: &Workspaces, who: Uuid, (channel, id): (&[u8], &[u8])) -> Delete {
    w.delete_message(
        who,
        &contract::DeleteMessage {
            channel_id: channel.to_vec(),
            message_id: id.to_vec(),
        },
    )
    .await
}

async fn revisions(
    w: &Workspaces,
    who: Uuid,
    (channel, id): (&[u8], &[u8]),
) -> Result<Vec<(u32, String)>, Error> {
    let got = w
        .fetch_revisions(
            who,
            &contract::FetchRevisions {
                channel_id: channel.to_vec(),
                message_id: id.to_vec(),
                ..contract::FetchRevisions::default()
            },
        )
        .await?;
    Ok(got
        .revisions
        .into_iter()
        .map(|r| (r.revision, r.body.map(|b| b.text).unwrap_or_default()))
        .collect())
}

/// `who`'s newest page of `channel`, and the quotes outside it.
async fn page(w: &Workspaces, who: Uuid, channel: &[u8]) -> contract::History {
    w.fetch_history(
        who,
        &contract::FetchHistory {
            channel_id: channel.to_vec(),
            ..contract::FetchHistory::default()
        },
    )
    .await
    .unwrap()
}

fn find<'a>(h: &'a contract::History, id: &[u8]) -> &'a contract::ChatMessage {
    h.messages.iter().find(|m| m.id == id).unwrap()
}

/// Ada edits her message: the change is delivered as the message now, in
/// the channel's order without making it unread; the same words again
/// change nothing; the earlier words are kept as revisions, newest first,
/// for anyone who sees the channel; history and resync show the edit.
/// Only she edits it, not to nothing, and not a message gone.
#[tokio::test]
async fn edits_replace_the_words_and_keep_the_old_ones() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let (w, g) = (&t.w, t.general.as_slice());
    let sent = t.send(t.ada, "helo", &[]).await.unwrap();
    let at = (g, sent.id.as_slice());

    let (done, changed) = edit(w, t.ada, at, "hello").await.unwrap();
    assert!(done.changed && done.seq > sent.seq && done.edited_at_ms > 0);
    let changed = changed.unwrap();
    assert_eq!(changed.seq, done.seq);
    let MessageChange::Edited(event) = &changed.change else {
        panic!("an edit")
    };
    let now = event.message.as_ref().unwrap();
    assert_eq!(now.body.as_ref().unwrap().text, "hello");
    assert_eq!((now.seq, now.edited_at_ms), (sent.seq, done.edited_at_ms));

    // The same words: nothing happens.
    let (same, none) = edit(w, t.ada, at, "  hello ").await.unwrap();
    assert_eq!((same.changed, same.seq, none), (false, 0, None));

    let (again, _) = edit(w, t.ada, at, "hello!").await.unwrap();
    assert!(again.seq > done.seq);
    assert_eq!(
        revisions(w, t.bo, at).await.unwrap(),
        [(2, "hello".to_owned()), (1, "helo".to_owned())]
    );

    // History and resync show it as it is now; it's never unread.
    let h = page(w, t.bo, g).await;
    let shown = find(&h, &sent.id);
    assert_eq!(shown.body.as_ref().unwrap().text, "hello!");
    assert!(shown.edited_at_ms >= done.edited_at_ms && !shown.deleted);
    let deltas = w
        .fetch_channel_deltas(
            t.bo,
            &contract::FetchChannelDeltas {
                cursors: vec![contract::ChannelCursor {
                    channel_id: g.to_vec(),
                    last_seq: sent.seq,
                    open: true,
                }],
            },
        )
        .await
        .unwrap();
    let delta = &deltas.channels[0];
    assert!(delta.messages.is_empty() && !delta.reload);
    assert_eq!(delta.updated.len(), 1, "each changed message once");
    assert_eq!(delta.updated[0].body.as_ref().unwrap().text, "hello!");
    let head = delta.head.as_ref().unwrap();
    assert_eq!(
        (head.last_seq, head.last_message_seq),
        (again.seq, sent.seq)
    );

    // Refused: someone else's, nothing in it, no such message, a
    // stranger's look at the revisions.
    assert!(matches!(
        edit(w, t.bo, at, "mine now").await,
        Err(Error::Forbidden(e::CANNOT_EDIT))
    ));
    assert!(matches!(
        edit(w, t.ada, at, "   ").await,
        Err(Error::Invalid(why)) if why == contract::EMPTY_BODY
    ));
    let nowhere = bytes(Uuid::now_v7());
    assert!(matches!(
        edit(w, t.ada, (g, &nowhere), "x").await,
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        revisions(w, Uuid::now_v7(), at).await,
        Err(Error::Forbidden(contract::CANNOT_READ))
    ));

    // A message with a file may lose its words, keeping the file.
    let file = t.file("cat.png", &png()).await;
    let with = t.send(t.ada, "look", &[&file.id]).await.unwrap();
    let (_, changed) = edit(w, t.ada, (g, &with.id), "").await.unwrap();
    let Some(MessageChanged {
        change: MessageChange::Edited(event),
        ..
    }) = changed
    else {
        panic!("an edit")
    };
    let now = event.message.unwrap();
    assert_eq!(now.body.unwrap().text, "");
    assert_eq!(now.attachments.len(), 1);
    t.world.finish().await;
}

/// A mention edited in is shown as one but tells nobody; an edit to the
/// mentions doesn't take back what was told.
#[tokio::test]
async fn an_edit_tells_nobody_new() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let (w, g) = (&t.w, t.general.as_slice());
    let sent = t.send(t.ada, "hi all", &[]).await.unwrap();
    let text = format!("hi {}", user_token(t.bo.as_bytes()));
    edit(w, t.ada, (g, &sent.id), &text).await.unwrap();
    let shown = find(&page(w, t.bo, g).await, &sent.id).clone();
    assert_eq!(shown.mention_user_ids, vec![bytes(t.bo)]);
    let states = kizuna_module_readstate::ReadStates::new(t.world.pool.clone())
        .states(t.bo, &[Uuid::from_slice(g).unwrap()])
        .await
        .unwrap();
    assert!(states.iter().all(|s| s.mention_count == 0));
    t.world.finish().await;
}

/// Ada deletes her message: a tombstone keeps its place (a reply's quote
/// resolves to it), its words, revisions, reactions and files go, the
/// inbox items it caused go, and Bo's mention count goes back down.
/// Again changes nothing; nothing more is done to it. Bo can't delete
/// hers; Ada, the owner, can delete his. In a DM only your own.
#[tokio::test]
async fn deletes_leave_a_tombstone_and_take_what_it_caused() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let (w, g) = (&t.w, t.general.as_slice());
    let file = t.file("cat.png", &png()).await;
    let text = format!("look {}", user_token(t.bo.as_bytes()));
    let sent = t.send(t.ada, &text, &[&file.id]).await.unwrap();
    let at = (g, sent.id.as_slice());
    edit(w, t.ada, at, &format!("{text}!")).await.unwrap();
    w.add_reaction(
        t.bo,
        &contract::AddReaction {
            channel_id: g.to_vec(),
            message_id: sent.id.clone(),
            emoji: "👍".into(),
        },
    )
    .await
    .unwrap();
    let reply = w
        .send_message(
            t.bo,
            &contract::SendMessage {
                channel_id: g.to_vec(),
                body: Some(contract::Body {
                    text: "nice".into(),
                    rich: None,
                }),
                reply_to_id: sent.id.clone(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            },
        )
        .await
        .unwrap()
        .message;

    assert!(matches!(
        delete(w, t.bo, at).await,
        Err(Error::Forbidden(e::CANNOT_DELETE))
    ));
    let (done, changed) = delete(w, t.ada, at).await.unwrap();
    assert!(done.changed && done.seq > reply.seq);
    let Some(MessageChanged {
        seq,
        change:
            MessageChange::Deleted {
                event,
                untold,
                uncounted,
            },
        ..
    }) = changed
    else {
        panic!("a delete")
    };
    assert_eq!((seq, event.message_id), (done.seq, sent.id.clone()));
    // Bo's mention and Ada's reaction: both gone from the inbox.
    let mut told: Vec<Uuid> = untold.iter().map(|(p, _)| *p).collect();
    told.sort_unstable();
    let mut expected = vec![t.ada, t.bo];
    expected.sort_unstable();
    assert_eq!(told, expected);
    assert_eq!(uncounted.len(), 1);
    assert_eq!((uncounted[0].0, uncounted[0].1.mention_count), (t.bo, 0));

    // Again: nothing.
    let (again, none) = delete(w, t.ada, at).await.unwrap();
    assert_eq!((again.changed, again.seq, none), (false, 0, None));

    // History: the tombstone in its place, the reply's quote is it.
    let h = page(w, t.bo, g).await;
    let tomb = find(&h, &sent.id);
    assert!(tomb.deleted && tomb.body.is_none() && !tomb.unreadable);
    assert!(tomb.reactions.is_empty() && tomb.attachments.is_empty());
    assert!(tomb.mention_user_ids.is_empty());
    assert_eq!(find(&h, &reply.id).reply_to_id, sent.id);

    // Its file is gone, bytes and all.
    let row = w
        .media
        .get(&[Uuid::from_slice(&file.id).unwrap()])
        .await
        .unwrap();
    assert_eq!(
        (row[0].state, row[0].object_key.as_deref()),
        (State::Deleted, None)
    );
    assert!(t.read(t.ada, &file.id).await.is_err());

    // Nothing more to do with it.
    assert!(matches!(
        revisions(w, t.ada, at).await,
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        edit(w, t.ada, at, "back").await,
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        w.add_reaction(
            t.bo,
            &contract::AddReaction {
                channel_id: g.to_vec(),
                message_id: sent.id.clone(),
                emoji: "🎉".into(),
            },
        )
        .await,
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        w.send_message(
            t.bo,
            &contract::SendMessage {
                channel_id: g.to_vec(),
                body: Some(contract::Body {
                    text: "?".into(),
                    rich: None
                }),
                reply_to_id: sent.id.clone(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            },
        )
        .await,
        Err(Error::NotFound(_))
    ));

    // The owner moderates: Bo's reply goes.
    assert!(delete(w, t.ada, (g, &reply.id)).await.unwrap().0.changed);

    // A DM: Ada can't delete Bo's, he can.
    let dm = w
        .open_dm(
            t.ada,
            &conv::OpenDm {
                principal_ids: vec![bytes(t.bo)],
            },
        )
        .await
        .unwrap();
    relay_all(&t.access).await;
    let psst = w
        .send_message(
            t.bo,
            &contract::SendMessage {
                channel_id: dm.channel_id.clone(),
                body: Some(contract::Body {
                    text: "psst".into(),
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
        .message;
    let there = (dm.channel_id.as_slice(), psst.id.as_slice());
    assert!(matches!(
        delete(w, t.ada, there).await,
        Err(Error::Forbidden(e::CANNOT_DELETE))
    ));
    let (gone, changed) = delete(w, t.bo, there).await.unwrap();
    assert!(gone.changed);
    let Some(MessageChanged {
        workspace,
        change: MessageChange::Deleted { uncounted, .. },
        ..
    }) = changed
    else {
        panic!("a delete")
    };
    // Every DM message counts for the other person: taken back.
    assert_eq!(workspace, None);
    assert_eq!(uncounted.len(), 1);
    assert_eq!((uncounted[0].0, uncounted[0].1.mention_count), (t.ada, 0));
    t.world.finish().await;
}
