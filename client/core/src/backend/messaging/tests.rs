//! Messaging's checks are the contract's: the same words the server says.

use kizuna_contract_conversation::forums as forum_rules;

use super::*;
use crate::backend::{Id, messages};

const NOW: i64 = 1_800_000_000_000;

#[test]
fn a_forum_post_needs_a_title_and_few_tags() {
    assert_eq!(SendOptions::default().check(), Ok(()));
    assert_eq!(SendOptions::reply_to(Id::from_u128(1)).check(), Ok(()));
    let post = |title: &str, tags: usize| SendOptions {
        new_post: Some(NewPost {
            title: title.into(),
            tags: (0..tags).map(|n| Id::from_u128(n as u128 + 1)).collect(),
        }),
        ..SendOptions::default()
    };
    assert_eq!(post("Release plan", 5).check(), Ok(()));
    assert_eq!(post("  ", 0).check(), Err(forum_rules::NO_TITLE));
    assert_eq!(
        post(&"t".repeat(forum_rules::POST_TITLE_MAX + 1), 0).check(),
        Err(forum_rules::TITLE_TOO_LONG)
    );
    assert_eq!(
        post("Release plan", 6).check(),
        Err(forum_rules::TOO_MANY_POST_TAGS)
    );
}

#[test]
fn a_send_carries_at_most_ten_files_each_once() {
    let files = |ids: &[u128]| SendOptions {
        files: ids.iter().map(|n| Id::from_u128(*n)).collect(),
        ..SendOptions::default()
    };
    let ten: Vec<u128> = (1..=10).collect();
    assert_eq!(files(&ten).check(), Ok(()));
    let eleven: Vec<u128> = (1..=11).collect();
    assert_eq!(
        files(&eleven).check(),
        Err(media_rules::TOO_MANY_ATTACHMENTS)
    );
    assert_eq!(files(&[1, 2, 1]).check(), Err(limits::MALFORMED), "twice");
}

#[test]
fn with_files_the_words_may_be_left_out() {
    assert_eq!(body_with_files("  \n ", true), Ok(String::new()));
    assert_eq!(body_with_files(" hi ", true), Ok("hi".to_owned()));
    assert_eq!(body_with_files("  ", false), Err(messages::EMPTY_BODY));
    assert_eq!(body_with_files(" hi ", false), messages::body("hi"));
}

#[test]
fn a_reminder_is_within_the_next_year_and_unsaving_takes_none() {
    let change = |saved: bool, remind_at_ms: Option<i64>| SavedChange {
        channel: Id::from_u128(1),
        message: Id::from_u128(2),
        saved,
        remind_at_ms,
        done: false,
    };
    assert_eq!(change(true, None).check(NOW), Ok(()));
    assert_eq!(change(true, Some(NOW + 60_000)).check(NOW), Ok(()));
    for bad in [
        Some(0),
        Some(NOW),
        Some(NOW + limits::REMIND_AHEAD_MAX_MS + 1),
    ] {
        assert_eq!(
            change(true, bad).check(NOW),
            Err(limits::BAD_REMIND_AT),
            "{bad:?}"
        );
    }
    assert_eq!(
        change(false, Some(0)).check(NOW),
        Ok(()),
        "unsaving ignores the rest"
    );
}

#[test]
fn a_scheduled_message_is_a_body_a_minute_to_120_days_ahead() {
    assert_eq!(
        check_send_at("  later  ", NOW + 60_000, NOW),
        Ok("later".to_owned())
    );
    assert_eq!(
        check_send_at(" ", NOW + 60_000, NOW),
        Err(messages::EMPTY_BODY)
    );
    assert_eq!(
        check_send_at("later", NOW + 59_999, NOW),
        Err(limits::BAD_SEND_AT)
    );
    assert_eq!(
        check_send_at("later", NOW + limits::SEND_AT_MAX_AHEAD_MS + 1, NOW),
        Err(limits::BAD_SEND_AT)
    );
    assert_eq!(check_reschedule_at(NOW + 60_000, NOW), Ok(NOW + 60_000));
    assert_eq!(check_reschedule_at(NOW, NOW), Err(limits::BAD_SEND_AT));
}

#[test]
fn a_draft_change_is_an_update_or_a_clear() {
    let change = |update: Vec<u8>, replaces_seq: u64, clear: bool| DraftChange {
        channel: Id::from_u128(1),
        update,
        replaces_seq,
        clear,
    };
    assert_eq!(change(vec![1], 0, false).check(), Ok(()));
    assert_eq!(change(vec![1], 4, false).check(), Ok(()), "a snapshot");
    assert_eq!(change(Vec::new(), 0, true).check(), Ok(()));
    for bad in [
        change(Vec::new(), 0, false),
        change(vec![0; limits::DRAFT_UPDATE_MAX + 1], 0, false),
        change(vec![1], 0, true),
        change(Vec::new(), 3, true),
    ] {
        assert_eq!(bad.check(), Err(limits::MALFORMED), "{bad:?}");
    }
}

#[test]
fn emoji_and_searches_follow_the_contract() {
    assert_eq!(check_emoji("👍"), Ok("👍"));
    assert_eq!(check_emoji("ok"), Err(limits::NOT_AN_EMOJI));
    let search = |query: &str| SearchQuery {
        query: query.into(),
        ..SearchQuery::default()
    };
    assert_eq!(search("release from:me").check(), Ok(()));
    assert_eq!(search("  ").check(), Err(limits::NOTHING_TO_FIND));
    assert_eq!(
        search(&"a".repeat(limits::SEARCH_QUERY_MAX + 1)).check(),
        Err(limits::QUERY_TOO_LONG)
    );
}
