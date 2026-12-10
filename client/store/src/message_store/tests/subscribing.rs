//! What this connection receives, and channel heads (slice 6.1).

use super::*;

#[test]
fn the_open_channel_and_the_last_twenty_are_subscribed() {
    let mut s = Messages::default();
    assert!(s.opened(ch("c0")));
    assert!(!s.opened(ch("c0")), "already open");
    for n in 1..=RECENT {
        assert!(s.opened(ch(&format!("c{n}"))));
    }
    assert_eq!(s.wanted().len(), RECENT + 1);
    assert!(s.wanted().len() <= messages::SUBSCRIBE_MAX);
    // Back to one already wanted: the order changes, the set doesn't.
    assert!(!s.opened(ch("c0")));
    assert_eq!(s.open(), Some(ch("c0")));
    // A new one pushes out the least recently opened (c1), and its window.
    assert!(s.window(ch("c1")).is_some());
    assert!(s.opened(ch("new")));
    let wanted = s.wanted();
    assert_eq!(wanted.len(), RECENT + 1);
    assert_eq!(&wanted[..2], [ch("new"), ch("c0")]);
    assert!(!wanted.contains(&ch("c1")));
    assert!(s.window(ch("c1")).is_none());
}

#[test]
fn the_latest_subscribe_answer_and_head_win() {
    let mut s = Messages::default();
    s.asked_subscribe(1);
    s.asked_subscribe(2);
    let answer = |channels: &[&str]| {
        Ok(Reply::Messaging(MessagingReply::Subscribed {
            channels: channels.iter().map(|c| ch(c)).collect(),
            refused: vec![ch("gone")],
        }))
    };
    assert!(!s.replied(1, &answer(&["old"])));
    assert!(s.subscribed().is_empty(), "superseded");
    assert!(s.replied(2, &answer(&["general"])), "changed");
    assert_eq!(
        (s.subscribed(), s.refused()),
        (&[ch("general")][..], &[ch("gone")][..])
    );
    s.asked_subscribe(3);
    assert!(!s.replied(3, &answer(&["general"])), "the same again");

    let head = |seq: u64| ChannelHead {
        workspace_id: Some(id("w")),
        channel_id: ch("general"),
        last_seq: seq,
        last_message_seq: seq,
        last_message_id: Some(mid(&format!("m{seq}"))),
        last_message_at_ms: 1,
        pin_count: 0,
    };
    s.pushed(&Push::ChannelHeadAdvanced(head(5)));
    s.pushed(&Push::ChannelHeadAdvanced(head(4)));
    assert_eq!(
        s.head(ch("general")).map(|h| h.last_seq),
        Some(5),
        "never back"
    );
    assert_eq!(
        s.take_heads().into_iter().collect::<Vec<_>>(),
        [ch("general")]
    );
    assert_eq!(s.head_channels().collect::<Vec<_>>(), [ch("general")]);

    s.opened(ch("general"));
    s.pushed(&Push::MessagePosted(
        Box::new(message("general", "a", 1)),
        None,
    ));
    assert_eq!(s.clear(), [ch("general")]);
    assert!(s.get(ch("general")).is_empty() && s.head(ch("general")).is_none());
    assert_eq!(s.head_channels().count(), 0);
    assert!(s.wanted().is_empty() && s.subscribed().is_empty());
}
