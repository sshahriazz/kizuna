use kizuna_client_core::backend::{ApiError, ErrorCode};

use super::*;

const PAGE: usize = messages::HISTORY_PAGE_MAX as usize;

fn message(channel: &str, id: &str, seq: u64) -> ChatMessage {
    ChatMessage {
        channel_id: channel.into(),
        id: id.into(),
        seq,
        author_id: format!("author-{}", seq % 3),
        kind: MessageKind::Text(format!("message {seq}")),
        created_at_ms: 1,
    }
}

/// A channel as the server keeps it: `seq` n is message `m{n}`.
struct Channel {
    name: &'static str,
    last: u64,
}

impl Channel {
    fn message(&self, seq: u64) -> ChatMessage {
        message(self.name, &format!("m{seq}"), seq)
    }

    /// A page, read as the server reads it.
    fn page(&self, anchor: &HistoryAnchor) -> Reply {
        let len = self.last;
        let limit = PAGE as u64;
        let (lo, hi) = match anchor {
            HistoryAnchor::Latest => (len.saturating_sub(limit) + 1, len),
            HistoryAnchor::Before(seq) => {
                let end = seq.saturating_sub(1).min(len);
                (end.saturating_sub(limit) + 1, end)
            }
            HistoryAnchor::After(seq) => (seq + 1, (seq + limit).min(len)),
            HistoryAnchor::AroundSeq(_) | HistoryAnchor::AroundId(_) => unreachable!(),
        };
        Reply::History(History {
            messages: (lo..=hi).map(|seq| self.message(seq)).collect(),
            more_before: lo > 1,
            more_after: hi < len,
            last_seq: len,
        })
    }
}

/// Sends what the store wants (ids from 100 on); the requests, in order.
fn send(s: &mut Messages, next: &mut CommandId) -> Vec<(CommandId, HistoryAnchor)> {
    s.take_pages()
        .into_iter()
        .map(|(channel, page, anchor)| {
            *next += 1;
            s.asked_page(*next, &channel, page);
            (*next, anchor)
        })
        .collect()
}

/// Answers every page wanted, and the pages those want in turn.
fn serve(s: &mut Messages, c: &Channel, next: &mut CommandId) -> Vec<HistoryAnchor> {
    let mut asked = Vec::new();
    loop {
        let sent = send(s, next);
        if sent.is_empty() {
            return asked;
        }
        for (id, anchor) in sent {
            s.replied(id, &Ok(c.page(&anchor)));
            asked.push(anchor);
        }
    }
}

fn seqs(s: &Messages, channel: &str) -> Vec<u64> {
    s.get(channel).iter().map(|m| m.seq).collect()
}

fn span(s: &Messages, channel: &str) -> (u64, u64, usize) {
    let all = seqs(s, channel);
    (all[0], *all.last().unwrap(), all.len())
}

fn window<'a>(s: &'a Messages, channel: &str) -> &'a Window {
    s.window(channel).unwrap()
}

/// A store with `general` open and its newest page in.
fn opened(c: &Channel) -> (Messages, CommandId) {
    let mut s = Messages::default();
    let mut next = 100;
    s.opened(c.name);
    assert!(!window(&s, c.name).is_loaded());
    serve(&mut s, c, &mut next);
    (s, next)
}

#[test]
fn opening_loads_the_newest_page_once() {
    let c = Channel {
        name: "general",
        last: 1_000,
    };
    let mut s = Messages::default();
    let mut next = 100;
    s.opened("general");
    s.opened("general");
    let sent = send(&mut s, &mut next);
    assert_eq!(sent, [(101, HistoryAnchor::Latest)], "once");
    assert!(window(&s, "general").loading_newer());
    // Asked again while it is on its way: nothing more.
    assert!(!s.want_present("general"));
    s.replied(101, &Ok(c.page(&HistoryAnchor::Latest)));
    let w = window(&s, "general");
    assert!(w.is_loaded() && w.at_latest() && w.more_before());
    assert!(!w.loading_newer());
    assert_eq!(w.last_seq(), 1_000);
    assert_eq!(span(&s, "general"), (881, 1_000, PAGE));
    assert_eq!(s.take_changed()["general"], Vec::<String>::new());
    assert_eq!(
        s.take_authors().into_iter().collect::<Vec<_>>(),
        ["author-0", "author-1", "author-2"]
    );
    // Open again later: kept, nothing asked.
    s.opened("random");
    s.opened("general");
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
    assert!(s.want_older("general"));
    assert!(!s.want_older("general"), "wanted once");
    let sent = send(&mut s, &mut next);
    assert_eq!(sent[0].1, HistoryAnchor::Before(881));
    assert!(window(&s, "general").loading_older());
    assert!(!s.want_older("general"), "on its way");
    s.replied(sent[0].0, &Ok(c.page(&sent[0].1)));
    assert_eq!(span(&s, "general"), (761, 1_000, 2 * PAGE));
    assert!(window(&s, "general").at_latest());

    // Three pages loaded; the fourth drops the newest page.
    for _ in 0..2 {
        assert!(s.want_older("general"));
        serve(&mut s, &c, &mut next);
    }
    assert_eq!(span(&s, "general"), (521, 880, KEEP));
    let w = window(&s, "general");
    assert!(!w.at_latest() && w.more_before());

    // Down again: the page below, dropping the oldest.
    assert!(s.want_newer("general"));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::After(880)]);
    assert_eq!(span(&s, "general"), (641, 1_000, KEEP));
    let w = window(&s, "general");
    assert!(w.at_latest(), "the last page reached the newest");
    assert!(!s.want_newer("general"), "nothing below");
}

#[test]
fn the_first_message_ends_scrolling_up() {
    let c = Channel {
        name: "general",
        last: 150,
    };
    let (mut s, mut next) = opened(&c);
    assert!(window(&s, "general").more_before());
    assert!(s.want_older("general"));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::Before(31)]);
    assert_eq!(span(&s, "general"), (1, 150, 150));
    assert!(!window(&s, "general").more_before());
    assert!(!s.want_older("general"), "the start of the channel");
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
    assert_eq!(s.take_changed()["general"], ["m501"], "once");
    assert!(s.take_pages().is_empty(), "no gap");

    // Away from the newest (four pages up): pushed messages are counted,
    // not kept, and the head moves on.
    for _ in 0..3 {
        s.want_older("general");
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
    assert_eq!(s.take_changed()["general"], Vec::<String>::new());

    // Jumping to the present loads the newest page again.
    assert!(s.want_present("general"));
    assert_eq!(serve(&mut s, &c, &mut next), [HistoryAnchor::Latest]);
    let w = window(&s, "general");
    assert!(w.at_latest() && w.unseen() == 0);
    assert_eq!(span(&s, "general"), (384, 503, PAGE));
    assert!(!s.want_present("general"), "already there");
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
        s.want_older("general");
        serve(&mut s, &c, &mut next);
    }
    // Scrolling up while jumping back: the jump wins.
    s.want_older("general");
    let older = send(&mut s, &mut next);
    s.want_present("general");
    let latest = send(&mut s, &mut next);
    s.replied(latest[0].0, &Ok(c.page(&latest[0].1)));
    s.replied(older[0].0, &Ok(c.page(&older[0].1)));
    assert_eq!(span(&s, "general"), (881, 1_000, PAGE));
    assert!(!window(&s, "general").loading_older());

    // A failed page says why, and may be asked again.
    s.want_older("general");
    let sent = send(&mut s, &mut next);
    s.replied(
        sent[0].0,
        &Err(ApiError::new(ErrorCode::Forbidden, messages::CANNOT_READ).into()),
    );
    let w = window(&s, "general");
    assert_eq!(w.error(), Some((Page::Older, messages::CANNOT_READ)));
    assert!(!w.loading_older());
    assert!(s.want_older("general"));
    serve(&mut s, &c, &mut next);
    assert_eq!(window(&s, "general").error(), None);

    // The first page failing: tried again by jumping to the present.
    let mut s = Messages::default();
    s.opened("general");
    let sent = send(&mut s, &mut next);
    s.replied(
        sent[0].0,
        &Err(ApiError::new(ErrorCode::Forbidden, messages::CANNOT_READ).into()),
    );
    let w = window(&s, "general");
    assert!(!w.is_loaded());
    assert_eq!(w.error(), Some((Page::Latest, messages::CANNOT_READ)));
    s.opened("general");
    assert!(s.take_pages().is_empty(), "not again by itself");
    assert!(s.want_present("general"));
    serve(&mut s, &c, &mut next);
    assert!(window(&s, "general").is_loaded());
}

#[test]
fn messages_keep_the_channel_s_order_and_arrive_once() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    s.take_changed();
    for (id, seq) in [("c", 3), ("a", 1), ("b", 2), ("c", 3)] {
        s.pushed(&Push::MessagePosted(message("general", id, seq)));
    }
    assert_eq!(seqs(&s, "general"), [1, 2, 3]);
    assert!(s.get("random").is_empty());
    let changed = s.take_changed();
    assert_eq!(changed["general"], ["c", "a", "b"], "each once");
    assert!(s.take_changed().is_empty());
    s.take_pages();

    // The reply to a send, then its push: once, by you.
    let local = s.asked_send(7, "general", "mine".into(), "me".into(), 5);
    assert!(s.sending_to("general"));
    s.replied(7, &sent("d", 4));
    s.pushed(&Push::MessagePosted(message("general", "d", 4)));
    assert_eq!(seqs(&s, "general"), [1, 2, 3, 4]);
    let d = &s.get("general")[3];
    assert_eq!(
        (d.author_id.as_str(), d.text()),
        ("me", Some("mine")),
        "the first to arrive stays"
    );
    assert!(!s.sending_to("general"));
    assert_eq!(s.outgoing("general").count(), 0);
    assert_eq!(
        s.take_sent(),
        [("general".to_owned(), local, "d".to_owned())]
    );
}

/// The reply to send `id`: message `message`, `seq`.
fn sent(message: &str, seq: u64) -> Result<Reply, BackendError> {
    Ok(Reply::MessageSent {
        id: message.into(),
        seq,
        created_at_ms: 9,
    })
}

fn outgoing(s: &Messages, channel: &str) -> Vec<(String, Delivery)> {
    s.outgoing(channel)
        .map(|o| (o.text.clone(), o.delivery.clone()))
        .collect()
}

/// Slice 6.3: a message shows at once, sending; the reply makes it the
/// real message in its place, and it leaves the outbox.
#[test]
fn a_send_shows_at_once_then_becomes_the_message() {
    let c = Channel {
        name: "general",
        last: 2,
    };
    let (mut s, _) = opened(&c);
    s.take_changed();
    let local = s.asked_send(7, "general", "hello".into(), "me".into(), 5);
    assert!(local.starts_with(LOCAL_PREFIX));
    let o = s.outgoing_message(&local).unwrap();
    assert_eq!(
        (o.channel.as_str(), o.author.as_str(), o.written_at_ms),
        ("general", "me", 5)
    );
    assert_eq!(
        outgoing(&s, "general"),
        [("hello".to_owned(), Delivery::Sending)]
    );
    assert!(s.outgoing("random").next().is_none());
    assert_eq!(
        s.take_changed()["general"],
        std::slice::from_ref(&local),
        "shown as arrived live"
    );

    s.replied(7, &sent("m3", 3));
    assert_eq!(seqs(&s, "general"), [1, 2, 3]);
    assert_eq!(s.get("general")[2].author_id, "me");
    assert!(s.outgoing_message(&local).is_none());
    assert_eq!(s.take_changed()["general"], ["m3"]);
    assert_eq!(
        s.take_sent(),
        [("general".to_owned(), local, "m3".to_owned())]
    );
    assert!(s.take_failed().is_empty());
    // Its push, after: still once.
    s.pushed(&Push::MessagePosted(message("general", "m3", 3)));
    assert_eq!(seqs(&s, "general"), [1, 2, 3]);
    assert!(s.take_changed().is_empty());
}

/// Slice 6.3: the push of your message may come before the reply: the
/// message shows once, and the reply only takes it out of the outbox.
#[test]
fn your_push_before_the_reply_is_kept_once() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let local = s.asked_send(7, "general", "hi".into(), "me".into(), 5);
    let mut mine = message("general", "m1", 1);
    mine.author_id = "me".into();
    mine.kind = MessageKind::Text("hi".into());
    s.pushed(&Push::MessagePosted(mine));
    s.take_changed();
    s.replied(7, &sent("m1", 1));
    assert_eq!(seqs(&s, "general"), [1]);
    assert_eq!(s.outgoing("general").count(), 0);
    assert_eq!(
        s.take_changed()["general"],
        Vec::<String>::new(),
        "the outbox changed; nothing arrived twice"
    );
    assert_eq!(s.take_sent().len(), 1);
    assert!(s.outgoing_message(&local).is_none());
}

/// Slice 6.3: refused, it stays failed with why; Retry goes again under
/// the same command (the same idempotency key) and the answer makes it the
/// message; a failed one can be discarded, never sent.
#[test]
fn a_failed_send_is_retried_under_its_command_or_discarded() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let first = s.asked_send(7, "general", "one".into(), "me".into(), 5);
    let second = s.asked_send(8, "general", "two".into(), "me".into(), 6);
    let unavailable = BackendError::Api(ApiError::new(
        ErrorCode::Unavailable,
        "The server couldn't take it just now.",
    ));
    s.replied(7, &Err(unavailable.clone()));
    s.replied(
        8,
        &Err(BackendError::Api(
            ApiError::new(ErrorCode::RateLimited, "Slow down")
                .with_retry_after(std::time::Duration::from_secs(1)),
        )),
    );
    assert_eq!(
        outgoing(&s, "general")[0],
        ("one".to_owned(), Delivery::Failed(unavailable.clone()))
    );
    assert!(!s.sending_to("general"), "failed isn't on its way");
    assert_eq!(s.take_failed().len(), 2);
    assert!(s.get("general").is_empty());
    // A second answer to the same command changes nothing.
    s.replied(7, &sent("x", 1));
    assert!(s.get("general").is_empty());

    // Retry: the same command, the same request.
    s.take_changed();
    assert_eq!(
        s.retry(&first),
        Some((
            7,
            Command::SendMessage {
                channel: "general".into(),
                text: "one".into()
            }
        ))
    );
    assert_eq!(outgoing(&s, "general")[0].1, Delivery::Sending);
    assert!(s.take_changed().contains_key("general"));
    assert_eq!(s.retry(&first), None, "not failed now");
    assert!(!s.discard(&first), "on its way: can't be deleted");
    // Refused again, then sent.
    s.replied(7, &Err(unavailable.clone()));
    assert!(s.retry(&first).is_some());
    s.replied(7, &sent("m1", 1));
    assert_eq!(seqs(&s, "general"), [1]);
    assert_eq!(s.take_sent()[0].1, first);

    // Delete draft: gone, never sent.
    s.take_changed();
    assert!(s.discard(&second));
    assert!(s.outgoing("general").next().is_none());
    assert!(s.take_changed().contains_key("general"));
    assert!(!s.discard(&second));
    assert_eq!(s.retry(&second), None);
    assert_eq!(s.retry("local-99"), None);
}

/// Slice 6.3: several sends show in the order written; answers out of
/// order put each message in the channel's order, and the rest stay.
#[test]
fn several_sends_keep_their_order() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let ids: Vec<String> = ["a", "b", "c"]
        .iter()
        .zip(10..)
        .map(|(text, command)| s.asked_send(command, "general", (*text).into(), "me".into(), 1))
        .collect();
    let texts =
        |s: &Messages| -> Vec<String> { outgoing(s, "general").into_iter().map(|o| o.0).collect() };
    assert_eq!(texts(&s), ["a", "b", "c"]);
    assert!(ids[0] < ids[1] && ids[1] < ids[2]);
    s.replied(11, &sent("mb", 2));
    assert_eq!(texts(&s), ["a", "c"]);
    s.replied(10, &sent("ma", 1));
    s.replied(12, &sent("mc", 3));
    let shown: Vec<_> = s.get("general").iter().map(|m| m.id.as_str()).collect();
    assert_eq!(shown, ["ma", "mb", "mc"]);
    assert!(texts(&s).is_empty());
}

/// Slice 6.3: written while not connected, a send shows queued, then
/// sending once connected; signing out forgets your messages too (their
/// answers are ignored).
#[test]
fn queued_sends_go_out_on_connecting_and_signing_out_forgets_them() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let local = s.asked_send(7, "general", "later".into(), "me".into(), 1);
    s.queued(99);
    assert_eq!(outgoing(&s, "general")[0].1, Delivery::Sending);
    s.queued(7);
    assert_eq!(outgoing(&s, "general")[0].1, Delivery::Queued);
    assert!(s.sending_to("general"));
    s.connected();
    assert_eq!(outgoing(&s, "general")[0].1, Delivery::Sending);

    assert_eq!(s.clear(), ["general"]);
    assert!(s.outgoing_message(&local).is_none());
    s.replied(7, &sent("m1", 1));
    assert!(s.take_sent().is_empty());
    // Local ids stay unique.
    let next = s.asked_send(8, "general", "again".into(), "me".into(), 1);
    assert_ne!(next, local);
}

#[test]
fn messages_pushed_before_the_first_page_are_kept_with_it() {
    let mut c = Channel {
        name: "general",
        last: 200,
    };
    let mut s = Messages::default();
    let mut next = 100;
    s.opened("general");
    let sent = send(&mut s, &mut next);
    // Read at 200; 201 is pushed before the page arrives.
    let page = c.page(&sent[0].1);
    c.last = 201;
    s.pushed(&Push::MessagePosted(c.message(201)));
    s.replied(sent[0].0, &Ok(page));
    assert_eq!(span(&s, "general"), (81, 201, PAGE + 1));
    assert!(s.take_pages().is_empty(), "nothing missing");
}

#[test]
fn the_open_channel_and_the_last_twenty_are_subscribed() {
    let mut s = Messages::default();
    assert!(s.opened("c0"));
    assert!(!s.opened("c0"), "already open");
    for n in 1..=RECENT {
        assert!(s.opened(&format!("c{n}")));
    }
    assert_eq!(s.wanted().len(), RECENT + 1);
    assert!(s.wanted().len() <= messages::SUBSCRIBE_MAX);
    // Back to one already wanted: the order changes, the set doesn't.
    assert!(!s.opened("c0"));
    assert_eq!(s.open(), Some("c0"));
    // A new one pushes out the least recently opened (c1), and its window.
    assert!(s.window("c1").is_some());
    assert!(s.opened("new"));
    let wanted = s.wanted();
    assert_eq!(wanted.len(), RECENT + 1);
    assert_eq!(&wanted[..2], ["new", "c0"]);
    assert!(!wanted.contains(&"c1".to_owned()));
    assert!(s.window("c1").is_none());
}

#[test]
fn the_latest_subscribe_answer_and_head_win() {
    let mut s = Messages::default();
    s.asked_subscribe(1);
    s.asked_subscribe(2);
    let answer = |channels: &[&str]| {
        Ok(Reply::Subscribed {
            channels: channels.iter().map(|c| (*c).to_owned()).collect(),
            refused: vec!["gone".into()],
        })
    };
    s.replied(1, &answer(&["old"]));
    assert!(s.subscribed().is_empty(), "superseded");
    s.replied(2, &answer(&["general"]));
    assert_eq!(
        (s.subscribed(), s.refused()),
        (&["general".to_owned()][..], &["gone".to_owned()][..])
    );

    let head = |seq: u64| ChannelHead {
        workspace_id: "w".into(),
        channel_id: "general".into(),
        last_seq: seq,
        last_message_seq: seq,
        last_message_id: Some(format!("m{seq}")),
        last_message_at_ms: 1,
    };
    s.pushed(&Push::ChannelHeadAdvanced(head(5)));
    s.pushed(&Push::ChannelHeadAdvanced(head(4)));
    assert_eq!(s.head("general").map(|h| h.last_seq), Some(5), "never back");
    assert_eq!(s.take_heads().into_iter().collect::<Vec<_>>(), ["general"]);

    s.opened("general");
    s.pushed(&Push::MessagePosted(message("general", "a", 1)));
    assert_eq!(s.clear(), ["general"]);
    assert!(s.get("general").is_empty() && s.head("general").is_none());
    assert!(s.wanted().is_empty() && s.subscribed().is_empty());
}
