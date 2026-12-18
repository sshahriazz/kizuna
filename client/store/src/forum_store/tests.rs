//! The forums store's tests.

use kizuna_client_core::backend::{ApiError, ErrorCode, ForumPage, ForumSort, ForumTagId, Thread};

use super::*;
use crate::test_id as id;

fn forum() -> ChannelId {
    id("ideas")
}

fn post(name: &str, activity_ms: i64, tags: &[&str]) -> ForumPost {
    ForumPost {
        thread: Thread {
            id: id(name),
            channel: forum(),
            root: None,
            workspace: Some(id("w")),
            created_by: None,
            created_at_ms: activity_ms,
            following: false,
        },
        title: name.into(),
        tags: tags.iter().map(|t| id(t)).collect(),
        pinned_at_ms: None,
        reply_count: 0,
        last_activity_ms: activity_ms,
        votes: 0,
        recent_authors: Vec::new(),
        last_message_seq: 1,
        first: None,
    }
}

fn tag(name: &str, position: i32) -> ForumTag {
    ForumTag {
        id: id(name),
        channel: forum(),
        name: name.into(),
        emoji: String::new(),
        position,
    }
}

fn page(posts: Vec<ForumPost>, next: Option<&ForumPost>) -> Result<Reply, BackendError> {
    Ok(Reply::Conversation(ConversationReply::ForumPosts(
        ForumPage {
            posts,
            tags: vec![tag("bug", 0), tag("idea", 1)],
            next: next.map(|p| p.cursor(ForumSort::Activity)),
        },
    )))
}

fn titles(f: &Forums) -> Vec<&str> {
    f.posts(forum()).iter().map(|p| p.title.as_str()).collect()
}

#[test]
fn posts_page_in_order_and_a_new_sort_starts_over() {
    let mut f = Forums::default();
    assert!(f.asked(1, &ForumQuery::first(forum())));
    assert!(!f.asked(2, &ForumQuery::first(forum())), "already loading");
    assert_eq!(f.replied(1, &page(Vec::new(), None)), None, "superseded");
    let b = post("b", 20, &[]);
    assert_eq!(
        f.replied(2, &page(vec![post("a", 30, &["bug"]), b.clone()], Some(&b))),
        Some(forum())
    );
    assert!(f.loaded(forum()) && !f.fetching(forum()));
    assert_eq!(f.tags(forum()).len(), 2);
    let next = f.next_page(forum()).expect("more");
    assert_eq!(next.after.map(|c| c.post), Some(id("b")));
    f.asked(3, &next);
    assert!(f.loaded(forum()), "the next page keeps what is shown");
    assert!(f.fetching_next(forum()));
    f.replied(3, &page(vec![post("c", 10, &["idea"])], None));
    assert_eq!(titles(&f), ["a", "b", "c"]);
    assert!(f.next_page(forum()).is_none());

    // Made: newest first among those loaded.
    let made = Push::ForumPostCreated(Box::new(post("d", 40, &[])));
    assert_eq!(f.pushed(&made), Some(forum()));
    assert_eq!(f.pushed(&made), None, "once");
    assert_eq!(titles(&f), ["d", "a", "b", "c"]);
    assert_eq!(f.post(id("d")).map(|p| p.title.as_str()), Some("d"));
    assert!(
        f.post(forum()).is_none(),
        "the forum isn't one of its posts"
    );

    // Filtered by a tag: starts over.
    let ideas = ForumQuery {
        tags: vec![id("idea")],
        ..ForumQuery::first(forum())
    };
    f.asked(4, &ideas);
    assert!(!f.loaded(forum()) && f.posts(forum()).is_empty());
    f.replied(4, &page(vec![post("c", 10, &["idea"])], None));
    assert_eq!(f.first_page(forum()), Some(ideas));
    assert_eq!(f.pushed(&made), None, "not under the filter");
    let down: Result<Reply, BackendError> =
        Err(ApiError::new(ErrorCode::Unavailable, "down").into());
    f.asked(5, &f.first_page(forum()).unwrap());
    assert!(!f.fetching_next(forum()), "the first page again");
    assert_eq!(f.replied(5, &down), Some(forum()));
    assert_eq!((f.error(forum()), titles(&f)), (Some("down"), vec!["c"]));
    assert!(!f.failed_next(forum()), "the first page failed");
    assert_eq!(f.forums().collect::<Vec<_>>(), [forum()]);
    assert!(f.forget(forum()));
    assert!(f.clear().is_empty());
}

#[test]
fn tags_and_post_changes_apply_in_place() {
    let mut f = Forums::default();
    f.asked(1, &ForumQuery::first(forum()));
    f.replied(
        1,
        &page(
            vec![post("a", 30, &["bug", "idea"]), post("b", 20, &["idea"])],
            None,
        ),
    );
    // Pinned: first.
    let pin = ForumPostUpdated {
        forum: forum(),
        post: id("b"),
        title: "B!".into(),
        tags: vec![id("idea")],
        pinned_at_ms: Some(99),
    };
    let answer = Ok(Reply::Conversation(ConversationReply::ForumPostUpdated(
        pin.clone(),
    )));
    assert_eq!(f.replied(2, &answer), Some(forum()));
    assert_eq!(f.pushed(&Push::ForumPostUpdated(pin)), None, "the same");
    assert_eq!(titles(&f), ["B!", "a"]);

    // "idea" goes: off every post.
    let now = ForumTags {
        forum: forum(),
        tags: vec![tag("bug", 0)],
    };
    assert_eq!(f.pushed(&Push::ForumTagsUpdated(now)), Some(forum()));
    let tags: Vec<Vec<ForumTagId>> = f.posts(forum()).iter().map(|p| p.tags.clone()).collect();
    assert_eq!(tags, [vec![], vec![id("bug")]]);
    // Another forum's: not known here.
    let elsewhere = ForumTags {
        forum: id("other"),
        tags: Vec::new(),
    };
    assert_eq!(f.pushed(&Push::ForumTagsUpdated(elsewhere)), None);
}

#[test]
fn a_failed_next_page_is_told_from_a_failed_first_page() {
    let mut f = Forums::default();
    f.asked(1, &ForumQuery::first(forum()));
    let b = post("b", 20, &[]);
    f.replied(1, &page(vec![b.clone()], Some(&b)));
    let next = f.next_page(forum()).expect("more");
    f.asked(2, &next);
    let down: Result<Reply, BackendError> =
        Err(ApiError::new(ErrorCode::Unavailable, "down").into());
    f.replied(2, &down);
    assert!(f.failed_next(forum()));
    assert_eq!(
        f.next_page(forum()),
        Some(next),
        "Try again asks for it again"
    );
    f.asked(3, &f.first_page(forum()).unwrap());
    f.replied(3, &page(vec![b], None));
    assert!(!f.failed_next(forum()), "answered: no failure");
}
