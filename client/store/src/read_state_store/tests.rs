//! The read state store's tests.

use kizuna_client_core::backend::{ApiError, ErrorCode};

use super::*;
use crate::test_id as id;

fn state(channel: &str, read: u64, mentions: u32, last_mention: u64) -> ReadState {
    ReadState {
        channel: id(channel),
        workspace: Some(id("w")),
        last_read_seq: read,
        last_read_message: None,
        mention_count: mentions,
        last_mention_seq: last_mention,
    }
}

fn head(channel: &str, seq: u64) -> ChannelHead {
    ChannelHead {
        workspace_id: Some(id("w")),
        channel_id: id(channel),
        last_seq: seq,
        last_message_seq: seq,
        last_message_id: None,
        last_message_at_ms: 0,
        pin_count: 0,
    }
}

fn fetched(states: Vec<ReadState>) -> ReadStates {
    let mut r = ReadStates::default();
    assert!(r.asked(1), "loading shows");
    let answer = Ok(Reply::ReadState(ReadStateReply::ReadStates(states)));
    assert!(r.replied(1, &answer));
    r
}

fn at(ms: u64) -> Moment {
    Moment::from_millis(ms)
}

#[test]
fn a_fetch_loads_and_a_failed_one_says_why() {
    let r = fetched(vec![state("general", 3, 1, 3)]);
    assert!(r.loaded() && r.wanted() && !r.fetching());
    assert_eq!(r.read_seq(id("general")), Some(3));
    assert_eq!(r.channel_mention_count(id("general")), 1);
    assert_eq!(r.read_seq(id("random")), None, "not known");

    let mut failed = ReadStates::default();
    failed.asked(2);
    let refused = Err(ApiError::new(ErrorCode::Unavailable, "Try again.").into());
    assert!(failed.replied(2, &refused));
    assert_eq!(failed.error(), Some("Try again."));
    assert!(!failed.loaded());
}

#[test]
fn marks_show_at_once_and_go_together_after_a_moment() {
    let mut r = fetched(vec![state("general", 3, 2, 5), state("random", 1, 0, 0)]);
    assert!(r.mark(id("general"), 4, at(100)));
    assert_eq!(r.channel_mention_count(id("general")), 2, "not past 5 yet");
    assert!(r.mark(id("general"), 6, at(400)));
    assert!(!r.mark(id("general"), 5, at(500)), "never back");
    assert!(r.mark(id("random"), 2, at(600)));
    assert_eq!(r.read_seq(id("general")), Some(6));
    assert_eq!(r.channel_mention_count(id("general")), 0, "read past them");
    assert_eq!(r.due(), Some(at(1100)), "the first mark's moment");

    assert!(r.take_due(at(1000)).is_empty(), "not yet");
    let sent = r.take_due(at(1100));
    assert_eq!(
        sent,
        vec![vec![
            ReadMark {
                channel: id("general"),
                seq: 6
            },
            ReadMark {
                channel: id("random"),
                seq: 2
            },
        ]]
    );
    assert_eq!(r.due(), None);

    // The answer: the rows the server moved; local marks it caught up
    // with are dropped, and what it says never moves one back.
    let moved = Ok(Reply::ReadState(ReadStateReply::Marked(vec![state(
        "general", 6, 0, 5,
    )])));
    assert!(r.replied(7, &moved));
    assert_eq!(r.read_seq(id("random")), Some(2), "still shown");
    let stale = Push::ReadState(ReadStatePush::ReadStates(vec![state("general", 4, 0, 5)]));
    r.pushed(&stale);
    assert_eq!(r.read_seq(id("general")), Some(6), "never back");
}

#[test]
fn many_marks_go_at_most_the_limit_at_a_time() {
    let mut r = ReadStates::default();
    for n in 0..=limits::MARKS_MAX {
        let name = format!("c{n}");
        r.mark(id(&name), 1, at(0));
    }
    let sent = r.take_due(at(1000));
    let sizes: Vec<usize> = sent.iter().map(Vec::len).collect();
    assert_eq!(sizes, vec![limits::MARKS_MAX, 1]);
    assert_eq!(r.read_seq(id("c0")), Some(1), "read here, not known yet");
}

#[test]
fn a_mention_pushed_counts_and_unread_follows_the_heads() {
    let mut r = fetched(vec![state("general", 3, 0, 0), state("random", 2, 0, 0)]);
    let general = head("general", 3);
    assert!(!r.channel_unread(id("general"), Some(&general)));
    let pushed = Push::ReadState(ReadStatePush::ReadStates(vec![state("general", 3, 1, 4)]));
    assert!(r.pushed(&pushed));
    assert!(r.channel_unread(id("general"), Some(&head("general", 4))));
    assert_eq!(r.workspace_mention_count(id("w")), 1);
    assert_eq!(r.workspace_mention_count(id("other")), 0);

    let heads = |c: ChannelId| (c == id("random")).then_some(5);
    assert!(r.workspace_unread(id("w"), |_| true, heads));
    assert!(
        !r.workspace_unread(id("w"), |c| c != id("random"), heads),
        "a muted channel doesn't count"
    );
    assert!(!r.channel_unread(id("nowhere"), Some(&head("nowhere", 9))));
}

#[test]
fn the_divider_stays_where_it_was_read_until_left() {
    let mut r = fetched(vec![state("general", 3, 0, 0), state("random", 5, 0, 0)]);
    assert!(r.viewing(Some(id("general")), Some(7)));
    r.mark(id("general"), 7, at(0));
    assert_eq!(
        r.new_messages_marker(id("general")),
        Some(3),
        "kept once read"
    );
    assert_eq!(r.new_messages_marker(id("random")), None);
    assert!(!r.viewing(Some(id("general")), Some(8)), "the same one");

    assert!(r.viewing(Some(id("random")), Some(5)));
    assert_eq!(r.new_messages_marker(id("random")), None, "nothing unread");
    assert_eq!(r.new_messages_marker(id("general")), None, "left");
    assert!(r.viewing(None, None));
    r.clear();
    assert_eq!(r, ReadStates::default());
}

#[test]
fn followed_threads_count_their_reads_here() {
    use kizuna_client_core::backend::{
        ConversationReply, FollowedThread, FollowedThreads, Thread, ThreadsQuery,
    };
    let row = |name: &str, head: u64, read: u64| FollowedThread {
        thread: Thread {
            id: id(name),
            channel: id("general"),
            root: None,
            workspace: Some(id("w")),
            created_by: None,
            created_at_ms: 0,
            following: true,
        },
        reply_count: 1,
        last_reply_at_ms: 0,
        recent_authors: Vec::new(),
        last_message_seq: head,
        last_read_seq: read,
        unread: head > read,
        activity_ms: 0,
        root: None,
    };
    let mut threads = Threads::default();
    threads.asked(1, &ThreadsQuery::default());
    let page = FollowedThreads {
        threads: vec![row("t1", 4, 2), row("t2", 3, 3)],
        more: false,
        unread_count: 1,
    };
    threads.replied(
        1,
        &Ok(Reply::Conversation(ConversationReply::FollowedThreads(
            page,
        ))),
    );

    let mut r = ReadStates::default();
    assert_eq!(r.followed_threads_unread_count(&threads, |_| None), 1);
    r.mark(id("t1"), 4, at(0));
    assert_eq!(
        r.followed_threads_unread_count(&threads, |_| None),
        0,
        "read here"
    );
    let newer = |c: ChannelId| (c == id("t2")).then_some(5);
    assert_eq!(
        r.followed_threads_unread_count(&threads, newer),
        1,
        "a new reply"
    );
}
