//! Pages of history and live messages (slices 6.1, 6.2).

use kizuna_client_core::backend::{ApiError, ErrorCode};

use super::*;

#[test]
fn opening_loads_the_newest_page_once() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    let mut s = Messages::default();
    let mut next = 100;
    s.opened(ch("general"));
    s.opened(ch("general"));
    let sent = send(&mut s, &mut next);
    assert_eq!(sent, [(101, HistoryAnchor::Latest)], "once");
    assert!(window(&s, "general").loading_newer());
    // Asked again while it is on its way: nothing more.
    assert!(!s.want_present(ch("general")));
    s.replied(101, &Ok(c.page(&HistoryAnchor::Latest)));
    let w = window(&s, "general");
    assert!(w.is_loaded() && w.at_latest() && w.more_before());
    assert!(!w.loading_newer());
    assert_eq!(w.last_seq(), 1_000);
    assert_eq!(span(&s, "general"), (881, 1_000, PAGE));
    assert_eq!(s.take_changed()[&ch("general")], Vec::<MessageKey>::new());
    assert_eq!(
        s.take_authors().into_iter().collect::<Vec<_>>(),
        ["author-0", "author-1", "author-2"].map(person)
    );
    // Open again later: kept, nothing asked.
    s.opened(ch("random"));
    s.opened(ch("general"));
    s.take_pages();
    assert!(s.take_pages().is_empty());
    assert_eq!(span(&s, "general").2, PAGE);
}

#[test]
fn an_empty_channel_has_nothing_before_and_nothing_yet() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (s, _) = opened(&c);
    let w = window(&s, "general");
    assert!(w.is_loaded() && w.at_latest() && !w.more_before());
    assert_eq!((w.last_seq(), w.messages().len()), (0, 0));
}

#[test]
fn scrolling_up_loads_older_pages_once_and_keeps_three() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    let (mut s, mut next) = opened(&c);
    assert!(s.want_older(ch("general")));
    assert!(!s.want_older(ch("general")), "wanted once");
    let sent = send(&mut s, &mut next);
    assert_eq!(sent[0].1, HistoryAnchor::Before(881));
    assert!(window(&s, "general").loading_older());
    assert!(!s.want_older(ch("general")), "on its way");
    s.replied(sent[0].0, &Ok(c.page(&sent[0].1)));
    assert_eq!(span(&s, "general"), (761, 1_000, 2 * PAGE));
    assert!(window(&s, "general").at_latest());

    // Three pages loaded; the fourth drops the newest page.
    for _ in 0..2 {
        assert!(s.want_older(ch("general")));
        serve(&mut s, &c, &mut next);
    }
    assert_eq!(span(&s, "general"), (521, 880, KEEP));
    let w = window(&s, "general");
    assert!(!w.at_latest() && w.more_before());

    // Down again: the page below, dropping the oldest.
    assert!(s.want_newer(ch("general")));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::After(880)]);
    assert_eq!(span(&s, "general"), (641, 1_000, KEEP));
    let w = window(&s, "general");
    assert!(w.at_latest(), "the last page reached the newest");
    assert!(!s.want_newer(ch("general")), "nothing below");
}

#[test]
fn the_first_message_ends_scrolling_up() {
    let c = Channel {
        name: "general",
        last: 150,
    };
    let (mut s, mut next) = opened(&c);
    assert!(window(&s, "general").more_before());
    assert!(s.want_older(ch("general")));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::Before(31)]);
    assert_eq!(span(&s, "general"), (1, 150, 150));
    assert!(!window(&s, "general").more_before());
    assert!(!s.want_older(ch("general")), "the start of the channel");
}

#[test]
fn live_messages_append_at_the_newest_and_are_counted_away_from_it() {
    let mut c = Channel {
        name: "general",
        last: 500,
    };
    let (mut s, mut next) = opened(&c);
    s.take_changed();
    c.last = 501;
    s.pushed(&Push::MessagePosted(c.message(501)));
    s.pushed(&Push::MessagePosted(c.message(501)));
    assert_eq!(*seqs(&s, "general").last().unwrap(), 501);
    assert_eq!(s.take_changed()[&ch("general")], [server("m501")], "once");
    assert!(s.take_pages().is_empty(), "no gap");

    // Away from the newest (four pages up): pushed messages are counted,
    // not kept, and the head moves on.
    for _ in 0..3 {
        s.want_older(ch("general"));
        serve(&mut s, &c, &mut next);
    }
    assert!(!window(&s, "general").at_latest());
    let before = seqs(&s, "general");
    s.take_changed();
    c.last = 503;
    s.pushed(&Push::MessagePosted(c.message(502)));
    s.pushed(&Push::MessagePosted(c.message(503)));
    assert_eq!(seqs(&s, "general"), before);
    let w = window(&s, "general");
    assert_eq!((w.unseen(), w.last_seq()), (2, 503));
    assert_eq!(s.take_changed()[&ch("general")], Vec::<MessageKey>::new());

    // Jumping to the present loads the newest page again.
    assert!(s.want_present(ch("general")));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::Latest]);
    let w = window(&s, "general");
    assert!(w.at_latest() && w.unseen() == 0);
    assert_eq!(span(&s, "general"), (384, 503, PAGE));
    assert!(!s.want_present(ch("general")), "already there");
}

#[test]
fn a_gap_or_a_reconnect_catches_up_until_the_newest() {
    let mut c = Channel {
        name: "general",
        last: 300,
    };
    let (mut s, mut next) = opened(&c);
    // Missed 301..=310 (say, while the connection was down).
    c.last = 311;
    s.pushed(&Push::MessagePosted(c.message(311)));
    assert_eq!(*seqs(&s, "general").last().unwrap(), 311, "kept meanwhile");
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::After(300)]);
    assert_eq!(span(&s, "general"), (181, 311, PAGE + 11));
    assert!(s.take_pages().is_empty());

    // A reconnect: what came while away, a page at a time, then the window
    // is the newest three pages.
    c.last = 700;
    s.reconnected();
    assert_eq!(
        serve(&mut s, &c, &mut next),
        [
            HistoryAnchor::After(311),
            HistoryAnchor::After(431),
            HistoryAnchor::After(551),
            HistoryAnchor::After(671),
        ]
    );
    assert_eq!(span(&s, "general"), (341, 700, KEEP));
    let w = window(&s, "general");
    assert!(w.at_latest() && w.more_before());
    // Nothing new: a reconnect asks once and is done.
    s.reconnected();
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::After(700)]);
    // Heard of a message the server doesn't have (yet): asked once, then
    // the server's word stands; catching up never loops.
    s.pushed(&Push::MessagePosted(c.message(702)));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::After(700)]);
    assert!(s.take_pages().is_empty());
    assert_eq!(window(&s, "general").last_seq(), 702);
}

#[test]
fn a_page_that_no_longer_fits_is_dropped_and_failures_say_why() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    let (mut s, mut next) = opened(&c);
    for _ in 0..3 {
        s.want_older(ch("general"));
        serve(&mut s, &c, &mut next);
    }
    // Scrolling up while jumping back: the jump wins.
    s.want_older(ch("general"));
    let older = send(&mut s, &mut next);
    s.want_present(ch("general"));
    let latest = send(&mut s, &mut next);
    s.replied(latest[0].0, &Ok(c.page(&latest[0].1)));
    s.replied(older[0].0, &Ok(c.page(&older[0].1)));
    assert_eq!(span(&s, "general"), (881, 1_000, PAGE));
    assert!(!window(&s, "general").loading_older());

    // A failed page says why, and may be asked again.
    s.want_older(ch("general"));
    let sent = send(&mut s, &mut next);
    s.replied(
        sent[0].0,
        &Err(ApiError::new(ErrorCode::Forbidden, messages::CANNOT_READ).into()),
    );
    let w = window(&s, "general");
    assert_eq!(w.error(), Some((Page::Older, messages::CANNOT_READ)));
    assert!(!w.loading_older());
    assert!(s.want_older(ch("general")));
    serve(&mut s, &c, &mut next);
    assert_eq!(window(&s, "general").error(), None);

    // The first page failing: tried again by jumping to the present.
    let mut s = Messages::default();
    s.opened(ch("general"));
    let sent = send(&mut s, &mut next);
    s.replied(
        sent[0].0,
        &Err(ApiError::new(ErrorCode::Forbidden, messages::CANNOT_READ).into()),
    );
    let w = window(&s, "general");
    assert!(!w.is_loaded());
    assert_eq!(w.error(), Some((Page::Latest, messages::CANNOT_READ)));
    s.opened(ch("general"));
    assert!(s.take_pages().is_empty(), "not again by itself");
    assert!(s.want_present(ch("general")));
    serve(&mut s, &c, &mut next);
    assert!(window(&s, "general").is_loaded());
}

#[test]
fn messages_pushed_before_the_first_page_are_kept_with_it() {
    let mut c = Channel {
        name: "general",
        last: 200,
    };
    let mut s = Messages::default();
    let mut next = 100;
    s.opened(ch("general"));
    let sent = send(&mut s, &mut next);
    // Read at 200; 201 is pushed before the page arrives.
    let page = c.page(&sent[0].1);
    c.last = 201;
    s.pushed(&Push::MessagePosted(c.message(201)));
    s.replied(sent[0].0, &Ok(page));
    assert_eq!(span(&s, "general"), (81, 201, PAGE + 1));
    assert!(s.take_pages().is_empty(), "nothing missing");
}
