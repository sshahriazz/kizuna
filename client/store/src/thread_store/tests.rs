use kizuna_client_core::backend::{ApiError, ErrorCode, FollowedThreads};

use super::*;
use crate::test_id as id;

fn thread(name: &str) -> Thread {
    Thread {
        id: id(name),
        channel: id("general"),
        root: Some(id(&format!("root-{name}"))),
        workspace: Some(id("w")),
        created_by: None,
        created_at_ms: 1,
        following: true,
    }
}

fn row(name: &str, activity_ms: i64, unread: bool) -> FollowedThread {
    FollowedThread {
        thread: thread(name),
        reply_count: 1,
        last_reply_at_ms: activity_ms,
        recent_authors: Vec::new(),
        last_message_seq: 2,
        last_read_seq: 1,
        unread,
        activity_ms,
        root: None,
    }
}

fn page(threads: Vec<FollowedThread>, more: bool, unread: u32) -> Result<Reply, BackendError> {
    Ok(Reply::Conversation(ConversationReply::FollowedThreads(
        FollowedThreads {
            threads,
            more,
            unread_count: unread,
        },
    )))
}

fn ids(t: &Threads) -> Vec<kizuna_client_core::backend::ChannelId> {
    t.inbox().iter().map(|r| r.thread.id).collect()
}

#[test]
fn the_inbox_pages_and_unfollowing_takes_a_thread_off() {
    let mut t = Threads::default();
    let all = ThreadsQuery::default();
    assert!(t.asked(1, &all));
    assert!(t.replied(1, &page(vec![row("a", 30, true)], true, 2)));
    let next = t.next_page().expect("more");
    assert_eq!(next.before, Some((30, id("a"))));
    t.asked(2, &next);
    t.replied(2, &page(vec![row("b", 20, false)], false, 2));
    assert_eq!(ids(&t), [id("a"), id("b")]);
    assert_eq!((t.unread_count(), t.next_page()), (2, None));
    assert_eq!(t.under(id("root-a")).map(|x| x.id), Some(id("a")));
    // Known by its own channel too (where a notification happened).
    assert_eq!(t.get(id("b")).map(|x| x.channel), Some(id("general")));
    assert_eq!(t.get(id("general")), None, "a channel isn't a thread");

    // Unfollowed on another device: off, one fewer unread.
    let off = ThreadFollowing {
        thread: id("a"),
        following: false,
    };
    assert!(t.pushed(&Push::ThreadFollowing(off)));
    assert!(!t.pushed(&Push::ThreadFollowing(off)), "the same");
    assert_eq!((ids(&t), t.unread_count()), (vec![id("b")], 1));
    assert_eq!(t.under(id("root-a")).map(|x| x.following), Some(false));
    assert!(!t.take_stale());
    // Followed again: the inbox hasn't got it.
    let on = Ok(Reply::Conversation(ConversationReply::ThreadFollowing(
        ThreadFollowing {
            following: true,
            ..off
        },
    )));
    assert!(t.replied(3, &on));
    assert!(t.take_stale());
    assert!(!t.take_stale(), "once");

    // One workspace's inbox starts over; a failure keeps it.
    let one = ThreadsQuery {
        workspace: Some(id("w")),
        ..ThreadsQuery::default()
    };
    t.asked(4, &one);
    assert!(!t.loaded() && t.inbox().is_empty());
    let down: Result<Reply, BackendError> =
        Err(ApiError::new(ErrorCode::Unavailable, "down").into());
    assert!(t.replied(4, &down));
    assert_eq!(t.error(), Some("down"));
    assert_eq!(t.first_page(), one);
    t.clear();
    assert!(!t.wanted());
}

#[test]
fn the_next_page_and_the_first_asked_again_are_told_apart() {
    let mut t = Threads::default();
    let all = ThreadsQuery::default();
    t.asked(1, &all);
    t.replied(1, &page(vec![row("a", 30, true)], true, 1));
    // The first page again (a thread followed since): not "more".
    t.asked(2, &all);
    assert!(t.fetching() && !t.fetching_more());
    let down: Result<Reply, BackendError> =
        Err(ApiError::new(ErrorCode::Unavailable, "down").into());
    t.replied(2, &down);
    assert!(
        t.error().is_some() && !t.failed_more(),
        "the first page failed"
    );
    let next = t.next_page().expect("more");
    t.asked(3, &next);
    assert!(t.fetching_more());
    t.replied(3, &down);
    assert!(t.failed_more(), "the next page failed");
    t.asked(4, &next);
    t.replied(4, &page(vec![row("b", 20, false)], false, 1));
    assert!(t.error().is_none() && !t.failed_more());
}

#[test]
fn news_moves_a_followed_thread_up() {
    let mut t = Threads::default();
    t.asked(1, &ThreadsQuery::default());
    t.replied(
        1,
        &page(vec![row("a", 30, false), row("b", 20, false)], false, 0),
    );
    // A reply in b: its head moves it to the top.
    let head = |seq: u64, at: i64| ChannelHead {
        workspace_id: Some(id("w")),
        channel_id: id("b"),
        last_seq: seq,
        last_message_seq: seq,
        last_message_id: None,
        last_message_at_ms: at,
        pin_count: 0,
    };
    assert!(t.pushed(&Push::ChannelHeadAdvanced(head(3, 40))));
    assert_eq!(ids(&t), [id("b"), id("a")]);
    assert_eq!(t.inbox()[0].last_message_seq, 3);
    assert!(
        !t.pushed(&Push::ChannelHeadAdvanced(head(3, 40))),
        "not again"
    );
    assert!(
        !t.pushed(&Push::ChannelHeadAdvanced(head(2, 50))),
        "never back"
    );
    // Its summary: the count and who replied.
    let summary = ThreadSummary {
        thread: id("b"),
        channel: id("general"),
        root: id("root-b"),
        reply_count: 4,
        last_reply_at_ms: 40,
        recent_authors: vec![id("mei")],
        last_message_seq: 3,
    };
    assert!(t.pushed(&Push::ThreadUpdated(summary.clone())));
    assert_eq!(t.inbox()[0].reply_count, 4);
    assert_eq!(t.inbox()[0].recent_authors, [id("mei")]);
    // Threads not followed don't change the inbox.
    let other = ThreadSummary {
        thread: id("z"),
        ..summary
    };
    assert!(!t.pushed(&Push::ThreadUpdated(other)));
    // a moves back up.
    let summary_a = ThreadSummary {
        thread: id("a"),
        root: id("root-a"),
        reply_count: 2,
        last_reply_at_ms: 60,
        recent_authors: Vec::new(),
        last_message_seq: 5,
        channel: id("general"),
    };
    t.pushed(&Push::ThreadUpdated(summary_a));
    assert_eq!(ids(&t), [id("a"), id("b")]);
}

#[test]
fn posting_in_a_known_thread_follows_it() {
    let mut t = Threads::default();
    let unfollowed = Thread {
        following: false,
        ..thread("c")
    };
    t.replied(
        1,
        &Ok(Reply::Conversation(ConversationReply::Thread(unfollowed))),
    );
    assert_eq!(t.following(id("c")), Some(false));
    assert_eq!(t.following(id("x")), None, "not known");
    let sent = |channel: &str| {
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id("m"),
            seq: 3,
            created_at_ms: 1,
            channel: id(channel),
            next_post_at_ms: None,
        }))
    };
    assert!(!t.replied(2, &sent("general")), "not a thread");
    assert!(t.replied(3, &sent("c")));
    assert_eq!(t.following(id("c")), Some(true));
}

#[test]
fn a_thread_made_is_known_by_its_root() {
    let mut t = Threads::default();
    let made = Ok(Reply::Conversation(ConversationReply::Thread(thread("c"))));
    assert!(t.replied(1, &made));
    assert!(!t.take_stale(), "no inbox to miss it");
    assert_eq!(t.under(id("root-c")), Some(&thread("c")));
    t.asked(2, &ThreadsQuery::default());
    t.replied(2, &page(Vec::new(), false, 0));
    let again = Ok(Reply::Conversation(ConversationReply::Thread(thread("d"))));
    t.replied(3, &again);
    assert!(t.take_stale(), "the inbox misses it");
}

fn summary(name: &str) -> ThreadSummary {
    ThreadSummary {
        thread: id(name),
        channel: id("general"),
        root: id(&format!("root-{name}")),
        reply_count: 1,
        last_reply_at_ms: 1,
        recent_authors: Vec::new(),
        last_message_seq: 1,
    }
}

/// G107: a page says which of its threads you follow (by their roots;
/// one not listed isn't followed), a resync's deltas too, and the toggle's
/// answer and push keep it.
#[test]
fn posting_in_a_thread_known_only_from_a_page_follows_it() {
    use kizuna_client_core::backend::History;
    let sent = |channel: &str| {
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id("reply"),
            seq: 1,
            created_at_ms: 3,
            channel: id(channel),
            next_post_at_ms: None,
        }))
    };
    let mut t = Threads::default();
    t.paged(&MessagingReply::History(History {
        threads: vec![summary("a")],
        ..History::default()
    }));
    assert_eq!(t.following(id("a")), Some(false));
    assert!(t.replied(5, &sent("a")));
    assert_eq!(t.following(id("a")), Some(true));
    // A send in a channel no page names as a thread says nothing.
    assert!(!t.replied(6, &sent("general")));
    assert_eq!(t.following(id("general")), None);
}

#[test]
fn pages_say_which_of_their_threads_you_follow() {
    use kizuna_client_core::backend::{ChannelDelta, ChannelDeltas, ChannelHead, History};
    let mut t = Threads::default();
    assert_eq!(t.following(id("a")), None, "not known yet");
    let page = MessagingReply::History(History {
        threads: vec![summary("a"), summary("b")],
        followed: vec![id("root-a")],
        ..History::default()
    });
    assert!(t.paged(&page));
    assert_eq!(
        (t.following(id("a")), t.following(id("b"))),
        (Some(true), Some(false))
    );
    assert!(!t.paged(&page), "the same again changes nothing");

    // The toggle's answer, then a push from another device.
    let set = |thread: &str, following| {
        Ok(Reply::Conversation(ConversationReply::ThreadFollowing(
            ThreadFollowing {
                thread: id(thread),
                following,
            },
        )))
    };
    t.replied(5, &set("b", true));
    assert_eq!(t.following(id("b")), Some(true));
    t.pushed(&Push::ThreadFollowing(ThreadFollowing {
        thread: id("b"),
        following: false,
    }));
    assert_eq!(t.following(id("b")), Some(false));

    // A resync's delta: no longer following "a".
    let deltas = MessagingReply::Deltas(ChannelDeltas {
        channels: vec![ChannelDelta {
            head: ChannelHead {
                workspace_id: None,
                channel_id: id("general"),
                last_seq: 2,
                last_message_seq: 2,
                last_message_id: None,
                last_message_at_ms: 1,
                pin_count: 0,
            },
            messages: Vec::new(),
            reload: false,
            quoted: Vec::new(),
            updated: Vec::new(),
            threads: vec![summary("a")],
            saved: Vec::new(),
            followed: Vec::new(),
        }],
        ..ChannelDeltas::default()
    });
    assert!(t.paged(&deltas));
    assert_eq!(t.following(id("a")), Some(false));
}
