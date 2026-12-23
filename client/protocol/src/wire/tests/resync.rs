//! Resync's cursors and deltas, threads' starts and summaries, and link
//! cards in and out of the wire (C22).

use kizuna_client_core::backend::{
    ChannelCursor, ChannelHead, LinkCards, MessagingCommand, MessagingReply, ThreadStart,
    ThreadSummary,
};
use kizuna_contract_envelope::Message as _;
use kizuna_contract_messaging::{self as messaging, link_cards, threads};

use super::message_changes::{ADA, GENERAL, MESSAGE, OTHER, THREAD, cmd, kept, said};
use super::*;

#[test]
fn resync_threads_and_link_cards() {
    let resync = cmd(MessagingCommand::FetchChannelDeltas {
        cursors: vec![ChannelCursor {
            channel: id(&GENERAL),
            last_seq: 6,
            open: true,
        }],
    });
    let asked: messaging::FetchChannelDeltas = sent(&resync, messaging::FETCH_CHANNEL_DELTAS);
    assert_eq!(
        asked.cursors,
        [messaging::ChannelCursor {
            channel_id: GENERAL.to_vec(),
            last_seq: 6,
            open: true,
        }]
    );
    let summary = threads::ThreadSummary {
        thread_id: THREAD.to_vec(),
        channel_id: GENERAL.to_vec(),
        root_message_id: MESSAGE.to_vec(),
        reply_count: 12,
        last_reply_at_ms: 2_000,
        recent_author_ids: vec![ADA.to_vec()],
        last_message_seq: 30,
    };
    let kept_summary = ThreadSummary {
        thread: id(&THREAD),
        channel: id(&GENERAL),
        root: id(&MESSAGE),
        reply_count: 12,
        last_reply_at_ms: 2_000,
        recent_authors: vec![id(&ADA)],
        last_message_seq: 30,
    };
    let head = messaging::ChannelHeadAdvanced {
        channel_id: GENERAL.to_vec(),
        last_seq: 7,
        last_message_seq: 7,
        last_message_id: MESSAGE.to_vec(),
        last_message_at_ms: 1_700,
        pin_count: 1,
        ..messaging::ChannelHeadAdvanced::default()
    };
    let deltas = messaging::ChannelDeltas {
        channels: vec![
            messaging::ChannelDelta {
                head: Some(head),
                messages: vec![said(7)],
                threads: vec![summary.clone()],
                saved: vec![messaging::SavedItem {
                    channel_id: GENERAL.to_vec(),
                    message_id: MESSAGE.to_vec(),
                    saved_at_ms: 1_800,
                    ..messaging::SavedItem::default()
                }],
                followed: vec![MESSAGE.to_vec()],
                ..messaging::ChannelDelta::default()
            },
            // Without its head: nothing to place it by.
            messaging::ChannelDelta::default(),
        ],
        refused: vec![OTHER.to_vec()],
        saved: vec![messaging::ChannelSaved {
            channel_id: GENERAL.to_vec(),
            items: vec![messaging::SavedItem {
                channel_id: GENERAL.to_vec(),
                message_id: MESSAGE.to_vec(),
                done_at_ms: 1_900,
                saved_at_ms: 1_800,
                ..messaging::SavedItem::default()
            }],
        }],
    };
    let Ok(Reply::Messaging(MessagingReply::Deltas(got))) =
        result(&resync, yes(messaging::CHANNEL_DELTAS_TYPE, &deltas))
    else {
        panic!("deltas")
    };
    assert_eq!(got.refused, [id(&OTHER)]);
    let [delta] = got.channels.as_slice() else {
        panic!("one channel")
    };
    assert_eq!(
        delta.head,
        ChannelHead {
            workspace_id: None,
            channel_id: id(&GENERAL),
            last_seq: 7,
            last_message_seq: 7,
            last_message_id: Some(id(&MESSAGE)),
            last_message_at_ms: 1_700,
            pin_count: 1,
        }
    );
    assert_eq!(delta.messages, [kept(7)]);
    assert_eq!(delta.threads, std::slice::from_ref(&kept_summary));
    assert_eq!(
        delta.followed,
        [id(&MESSAGE)],
        "G107: you follow its thread"
    );
    assert_eq!(
        delta
            .saved
            .iter()
            .map(|s| (s.message, s.done_at_ms))
            .collect::<Vec<_>>(),
        [(id(&MESSAGE), None)],
        "G37: you saved it, not done"
    );
    // Every saved item in the open channel: the done one here.
    let [whole] = got.saved.as_slice() else {
        panic!("one channel's saved items")
    };
    assert_eq!(whole.channel, id(&GENERAL));
    assert_eq!(
        whole
            .items
            .iter()
            .map(|s| (s.message, s.done_at_ms))
            .collect::<Vec<_>>(),
        [(id(&MESSAGE), Some(1_900))]
    );

    let updated = threads::ThreadUpdated {
        summary: Some(summary),
    };
    assert_eq!(
        pushed(threads::THREAD_UPDATED, &updated.encode_to_vec()),
        Some(Push::ThreadUpdated(kept_summary))
    );
    let started = threads::ThreadStarted {
        channel_id: GENERAL.to_vec(),
        message_id: MESSAGE.to_vec(),
        thread_id: THREAD.to_vec(),
        seq: 8,
    };
    assert_eq!(
        pushed(threads::THREAD_STARTED, &started.encode_to_vec()),
        Some(Push::ThreadStarted(ThreadStart {
            channel: id(&GENERAL),
            message: id(&MESSAGE),
            thread: id(&THREAD),
            seq: 8,
        }))
    );
    let cards = link_cards::LinkCardsUpdated {
        channel_id: GENERAL.to_vec(),
        message_id: MESSAGE.to_vec(),
        seq: 9,
        cards: Vec::new(),
    };
    assert_eq!(
        pushed(link_cards::LINK_CARDS_UPDATED, &cards.encode_to_vec()),
        Some(Push::LinkCardsUpdated(LinkCards {
            channel: id(&GENERAL),
            message: id(&MESSAGE),
            seq: 9,
            cards: Vec::new(),
        }))
    );
}
