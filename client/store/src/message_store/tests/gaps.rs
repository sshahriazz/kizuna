//! Gaps (O1): a run that stops short of its channel's newest seq waits,
//! as events can arrive out of order; the heartbeat's heads say which
//! channels are short, and a fill asks for just those.

use kizuna_client_core::backend::{ChannelCursor, ChannelDelta, ChannelDeltas, ChannelHead};

use super::*;

/// #general's head at `last`.
fn head(last: u64) -> ChannelHead {
    ChannelHead {
        workspace_id: None,
        channel_id: ch("general"),
        last_seq: last,
        last_message_seq: last,
        last_message_id: None,
        last_message_at_ms: 1,
        pin_count: 0,
    }
}

/// The server's deltas for #general: `messages`, up to `last`.
fn deltas(messages: Vec<ChatMessage>, last: u64) -> Result<Reply, BackendError> {
    Ok(Reply::Messaging(MessagingReply::Deltas(ChannelDeltas {
        channels: vec![ChannelDelta {
            head: head(last),
            messages,
            reload: false,
            quoted: Vec::new(),
            updated: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        }],
        refused: Vec::new(),
        saved: Vec::new(),
    })))
}

fn general() -> Channel {
    Channel {
        name: "general",
        last: 300,
    }
}

#[test]
fn a_gap_waits_and_closes_when_the_late_message_comes() {
    let c = general();
    let (mut s, _) = opened(&c);
    // 302 before 301 (published out of order).
    s.pushed(&Push::MessagePosted(Box::new(c.message(302)), None));
    assert!(s.take_pages().is_empty(), "no page for it");
    assert_eq!(s.gaps(), std::collections::BTreeSet::from([ch("general")]));
    assert_eq!(s.heartbeat(&[(ch("general"), 302)]), [ch("general")]);
    // A channel without a window isn't short of anything here.
    assert!(s.heartbeat(&[(ch("random"), 9)]).is_empty());

    s.pushed(&Push::MessagePosted(Box::new(c.message(301)), None));
    assert!(s.gaps().is_empty(), "closed");
    assert!(s.heartbeat(&[(ch("general"), 302)]).is_empty());
    assert_eq!(*seqs(&s, "general").last().unwrap(), 302);
}

#[test]
fn a_newest_not_arrived_is_filled_by_one_request_for_that_channel() {
    let c = general();
    let (mut s, mut next) = opened(&c);
    // Nothing pushed, but the heartbeat says 301 was published.
    assert_eq!(s.heartbeat(&[(ch("general"), 301)]), [ch("general")]);
    assert_eq!(window(&s, "general").last_seq(), 301);
    let cursors = s.gap_cursors(&[ch("general")]);
    assert_eq!(
        cursors,
        [ChannelCursor {
            channel: ch("general"),
            last_seq: 300,
            open: true,
        }]
    );
    s.asked_fill(50, &cursors);
    assert!(s.gaps().is_empty(), "being filled");
    s.take_changed();
    s.replied(50, &deltas(vec![c.message(301)], 301));
    assert_eq!(*seqs(&s, "general").last().unwrap(), 301);
    assert_eq!(s.take_changed()[&ch("general")], [server("m301")]);
    assert!(s.gaps().is_empty());
    assert!(send(&mut s, &mut next).is_empty(), "nothing more to ask");

    // Filled with nothing (the head was only a change): the run reaches
    // the head anyway, and nothing loops.
    s.heartbeat(&[(ch("general"), 302)]);
    s.asked_fill(51, &s.gap_cursors(&[ch("general")]));
    s.replied(51, &deltas(Vec::new(), 302));
    assert!(s.gaps().is_empty());
}

/// A fill that fails, or is answered with anything but deltas, catches
/// that channel up by pages (never asked for again every grace).
#[test]
fn a_failed_fill_catches_up_by_pages() {
    for answer in [Err(BackendError::NotUnderstood), Ok(Reply::Pong)] {
        let mut c = general();
        let (mut s, mut next) = opened(&c);
        c.last = 303;
        s.heartbeat(&[(ch("general"), 303)]);
        s.asked_fill(50, &s.gap_cursors(&[ch("general")]));
        s.replied(50, &answer);
        assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::After(300)]);
        assert!(s.gaps().is_empty(), "{answer:?}");
    }
}

#[test]
fn a_resync_on_its_way_or_a_scrolled_back_window_has_no_gap() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    let (mut s, mut next) = opened(&c);
    s.asked_resync(9);
    assert!(s.heartbeat(&[(ch("general"), 1_001)]).is_empty());
    assert!(s.gaps().is_empty(), "the resync brings it");
    s.replied(9, &deltas(vec![c.message(1_001)], 1_001));
    assert!(s.gaps().is_empty());

    for _ in 0..3 {
        s.want_older(ch("general"));
        serve(&mut s, &c, &mut next);
    }
    assert!(!window(&s, "general").at_latest());
    assert!(s.heartbeat(&[(ch("general"), 1_005)]).is_empty());
    assert!(s.gaps().is_empty(), "only counted as unseen");
}

/// A fill that doesn't bring the channel (nothing past the cursor, as the
/// server sees it; or refused: the person can't see it any more) isn't
/// asked again on every heartbeat: missing, only once a head passes the
/// one it was asked for; refused, not until the next full resync.
#[test]
fn a_channel_a_fill_doesnt_bring_isnt_asked_again_every_heartbeat() {
    let c = general();
    let (mut s, _) = opened(&c);
    let nothing = |refused: Vec<ChannelId>| {
        Ok(Reply::Messaging(MessagingReply::Deltas(ChannelDeltas {
            channels: Vec::new(),
            refused,
            saved: Vec::new(),
        })))
    };
    // Missing from the answer: quiet until the head moves on.
    assert_eq!(s.heartbeat(&[(ch("general"), 301)]), [ch("general")]);
    s.asked_fill(50, &s.gap_cursors(&[ch("general")]));
    s.replied(50, &nothing(Vec::new()));
    assert!(s.gaps().is_empty());
    assert!(s.heartbeat(&[(ch("general"), 301)]).is_empty(), "same head");
    assert_eq!(s.heartbeat(&[(ch("general"), 302)]), [ch("general")]);

    // Refused: never again, whatever the heads say.
    s.asked_fill(51, &s.gap_cursors(&[ch("general")]));
    s.replied(51, &nothing(vec![ch("general")]));
    assert!(s.gaps().is_empty());
    assert!(s.heartbeat(&[(ch("general"), 400)]).is_empty());

    // A full resync forgets: the channel's gaps count again.
    s.asked_resync(52);
    s.replied(52, &nothing(Vec::new()));
    assert_eq!(s.heartbeat(&[(ch("general"), 401)]), [ch("general")]);
}

/// What a fill brought goes with the window: a channel refused, then
/// opened again (or forgotten, as no longer recent, and opened later),
/// has its gaps counted again.
#[test]
fn a_refused_channel_opened_again_counts_its_gaps_again() {
    let c = general();
    let (mut s, mut next) = opened(&c);
    let refused = Ok(Reply::Messaging(MessagingReply::Deltas(ChannelDeltas {
        channels: Vec::new(),
        refused: vec![ch("general")],
        saved: Vec::new(),
    })));
    let refuse = |s: &mut Messages, id: CommandId| {
        s.asked_fill(id, &s.gap_cursors(&[ch("general")]));
        s.replied(id, &refused);
        assert!(s.heartbeat(&[(ch("general"), 900)]).is_empty(), "refused");
    };
    assert_eq!(s.heartbeat(&[(ch("general"), 301)]), [ch("general")]);
    refuse(&mut s, 50);

    // Opened again, its window kept.
    s.opened(ch("general"));
    assert_eq!(s.heartbeat(&[(ch("general"), 901)]), [ch("general")]);

    // Forgotten, then opened later.
    refuse(&mut s, 51);
    for n in 0..=RECENT {
        s.opened(ch(&format!("other-{n}")));
    }
    s.take_pages();
    assert!(s.window(ch("general")).is_none(), "forgotten");
    s.opened(ch("general"));
    serve(&mut s, &c, &mut next);
    assert_eq!(s.heartbeat(&[(ch("general"), 301)]), [ch("general")]);
}
