//! Pages of history and live messages (slices 6.1, 6.2).

use kizuna_client_core::backend::{
    ApiError, ChannelDelta, ChannelDeltas, ChannelHead, ErrorCode, MessagingReply,
};

use super::*;

/// A reconnect whose resync (`id`) the server answers for `c`: `reload`
/// (too far behind for deltas), else nothing moved.
fn reconnect(s: &mut Messages, c: &Channel, id: CommandId, reload: bool) {
    s.reconnected();
    s.asked_resync(id);
    let head = ChannelHead {
        workspace_id: None,
        channel_id: ch(c.name),
        last_seq: c.last,
        last_message_seq: c.last,
        last_message_id: None,
        last_message_at_ms: 1,
        pin_count: 0,
    };
    let channels = reload
        .then(|| ChannelDelta {
            head,
            messages: Vec::new(),
            reload: true,
            quoted: Vec::new(),
            updated: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        })
        .into_iter()
        .collect();
    let deltas = ChannelDeltas {
        channels,
        refused: Vec::new(),
        saved: Vec::new(),
    };
    s.replied(id, &Ok(Reply::Messaging(MessagingReply::Deltas(deltas))));
}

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
    s.pushed(&Push::MessagePosted(Box::new(c.message(501)), None));
    s.pushed(&Push::MessagePosted(Box::new(c.message(501)), None));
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
    s.pushed(&Push::MessagePosted(Box::new(c.message(502)), None));
    s.pushed(&Push::MessagePosted(Box::new(c.message(503)), None));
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
fn a_reconnect_catches_up_until_the_newest() {
    let mut c = Channel {
        name: "general",
        last: 300,
    };
    let (mut s, mut next) = opened(&c);
    // Missed 301..=310: a gap waits (O1: it may still come), and a resync
    // too far behind for deltas fills it by pages.
    c.last = 311;
    s.pushed(&Push::MessagePosted(Box::new(c.message(311)), None));
    assert_eq!(*seqs(&s, "general").last().unwrap(), 311, "kept meanwhile");
    assert!(s.take_pages().is_empty(), "a gap waits");
    reconnect(&mut s, &c, 9_999, true);
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::After(300)]);
    assert_eq!(span(&s, "general"), (181, 311, PAGE + 11));
    assert!(s.take_pages().is_empty());

    // A reconnect too far behind for deltas: what came while away, a page
    // at a time, then the window is the newest three pages.
    c.last = 700;
    reconnect(&mut s, &c, 10_000, true);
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
    // Nothing new: the resync says so, and no page goes.
    reconnect(&mut s, &c, 10_001, false);
    assert!(serve(&mut s, &c, &mut next).is_empty());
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
    s.pushed(&Push::MessagePosted(Box::new(c.message(201)), None));
    s.replied(sent[0].0, &Ok(page));
    assert_eq!(span(&s, "general"), (81, 201, PAGE + 1));
    assert!(s.take_pages().is_empty(), "nothing missing");
}

impl Channel {
    /// The page around `seq` (`messaging.fetch_history` around its id),
    /// as the server reads it: half before, the rest after.
    fn around(&self, seq: u64) -> Reply {
        let limit = PAGE as u64;
        let lo = seq.saturating_sub(limit / 2).max(1);
        let hi = (lo + limit - 1).min(self.last);
        Reply::Messaging(MessagingReply::History(History {
            messages: (lo..=hi).map(|seq| self.message(seq)).collect(),
            more_before: lo > 1,
            more_after: hi < self.last,
            last_seq: self.last,
            quoted: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        }))
    }
}

#[test]
fn jumping_to_a_message_loads_the_page_around_it() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    let (mut s, mut next) = opened(&c);
    // Loaded already: the list shows it where it is.
    assert!(!s.want_around(ch("general"), mid("m950")));
    assert!(s.take_pages().is_empty());
    assert!(s.want_around(ch("general"), mid("m300")));
    let sent = send(&mut s, &mut next);
    assert_eq!(sent[..], [(next, HistoryAnchor::AroundId(mid("m300")))]);
    assert!(window(&s, "general").jumping());
    s.replied(sent[0].0, &Ok(c.around(300)));
    let w = window(&s, "general");
    assert!(!w.jumping() && !w.at_latest() && w.more_before());
    assert_eq!(span(&s, "general"), (240, 359, PAGE));
    // Scrolling down from there, then back to the present.
    assert!(s.want_newer(ch("general")));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::After(359)]);
    assert!(s.want_present(ch("general")));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::Latest]);
    assert_eq!(span(&s, "general"), (881, 1_000, PAGE));
}

#[test]
fn a_jump_wins_over_the_newest_page_and_the_present_over_a_jump() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    let mut next = 100;
    // Just opened: the newest page not asked for yet gives way.
    let mut s = Messages::default();
    s.opened(ch("general"));
    assert!(s.want_around(ch("general"), mid("m300")));
    let sent = send(&mut s, &mut next);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, HistoryAnchor::AroundId(mid("m300")));

    // The newest page on its way: it no longer fits when it comes, before
    // the jump's page or after it.
    for latest_first in [true, false] {
        let mut s = Messages::default();
        s.opened(ch("general"));
        let latest = send(&mut s, &mut next);
        assert!(s.want_around(ch("general"), mid("m300")));
        let around = send(&mut s, &mut next);
        let (first, second) = if latest_first {
            (
                (latest[0].0, c.page(&latest[0].1)),
                (around[0].0, c.around(300)),
            )
        } else {
            (
                (around[0].0, c.around(300)),
                (latest[0].0, c.page(&latest[0].1)),
            )
        };
        s.replied(first.0, &Ok(first.1));
        s.replied(second.0, &Ok(second.1));
        assert_eq!(span(&s, "general"), (240, 359, PAGE), "{latest_first}");
        assert!(s.take_pages().is_empty());
    }

    // Back to the present before the jump's page comes: it is dropped.
    let (mut s, mut next) = opened(&c);
    assert!(s.want_around(ch("general"), mid("m300")));
    let around = send(&mut s, &mut next);
    assert!(s.want_present(ch("general")), "the jump is called off");
    assert!(!window(&s, "general").jumping());
    assert!(s.take_pages().is_empty(), "the window is at the newest");
    s.replied(around[0].0, &Ok(c.around(300)));
    assert_eq!(span(&s, "general"), (881, 1_000, PAGE));
}

#[test]
fn a_jump_that_fails_leaves_the_window_and_says_why() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    let (mut s, mut next) = opened(&c);
    assert!(s.want_around(ch("general"), mid("m300")));
    let sent = send(&mut s, &mut next);
    s.replied(
        sent[0].0,
        &Err(ApiError::new(ErrorCode::NotFound, messages::CANNOT_READ).into()),
    );
    let w = window(&s, "general");
    assert_eq!(
        w.error(),
        Some((Page::Around(mid("m300")), messages::CANNOT_READ))
    );
    assert!(!w.jumping());
    assert_eq!(span(&s, "general"), (881, 1_000, PAGE));
    // Tried again, it clears.
    assert!(s.want_around(ch("general"), mid("m300")));
    let sent = send(&mut s, &mut next);
    s.replied(sent[0].0, &Ok(c.around(300)));
    assert_eq!(window(&s, "general").error(), None);
}

#[test]
fn a_jump_called_off_drops_its_page_and_an_unloaded_window_wants_the_newest() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    // Loaded: the reader scrolled meanwhile; the late page leaves the window.
    let (mut s, mut next) = opened(&c);
    assert!(s.want_around(ch("general"), mid("m300")));
    let around = send(&mut s, &mut next);
    assert!(s.stop_around(ch("general")));
    assert!(!window(&s, "general").jumping());
    assert!(s.take_pages().is_empty(), "the window has its page");
    s.replied(around[0].0, &Ok(c.around(300)));
    assert_eq!(span(&s, "general"), (881, 1_000, PAGE));
    assert!(!s.stop_around(ch("general")), "nothing to call off");

    // Still to be asked for: it is never asked.
    let (mut s, mut next) = opened(&c);
    assert!(s.want_around(ch("general"), mid("m300")));
    assert!(s.stop_around(ch("general")));
    assert!(send(&mut s, &mut next).is_empty());

    // Just opened (the jump took the newest page's place): the newest is
    // wanted again.
    let mut s = Messages::default();
    s.opened(ch("general"));
    assert!(s.want_around(ch("general"), mid("m300")));
    let around = send(&mut s, &mut next);
    assert!(s.stop_around(ch("general")));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::Latest]);
    s.replied(around[0].0, &Ok(c.around(300)));
    assert_eq!(span(&s, "general"), (881, 1_000, PAGE));
}

#[test]
fn a_reconnect_waits_for_a_jumps_page() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    let mut next = 100;
    let mut s = Messages::default();
    s.opened(ch("general"));
    assert!(s.want_around(ch("general"), mid("m300")));
    let around = send(&mut s, &mut next);
    // Not loaded, the jump's page on its way: no newest page besides it.
    s.reconnected();
    assert!(send(&mut s, &mut next).is_empty());
    s.replied(around[0].0, &Ok(c.around(300)));
    assert_eq!(span(&s, "general"), (240, 359, PAGE));
}

#[test]
fn messages_pushed_while_a_jumps_page_comes_are_counted_below_it() {
    let mut c = Channel {
        name: "general",
        last: 1_000,
    };
    let (mut s, mut next) = opened(&c);
    assert!(s.want_around(ch("general"), mid("m300")));
    let around = send(&mut s, &mut next);
    let page = c.around(300);
    // Read before this one came: it isn't in the page, and the window
    // stops before the newest.
    c.last = 1_001;
    s.pushed(&Push::MessagePosted(Box::new(c.message(1_001)), None));
    s.replied(around[0].0, &Ok(page));
    assert_eq!(span(&s, "general"), (240, 359, PAGE));
    let w = window(&s, "general");
    assert!(!w.at_latest());
    assert_eq!((w.unseen(), w.last_seq()), (1, 1_001));
}
