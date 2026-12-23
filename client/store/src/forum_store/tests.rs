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

#[test]
fn the_first_page_again_keeps_the_pages_that_follow_it() {
    let mut f = Forums::default();
    let (a, b, c, d) = (
        post("a", 40, &[]),
        post("b", 30, &[]),
        post("c", 20, &[]),
        post("d", 10, &[]),
    );
    f.asked(1, &ForumQuery::first(forum()));
    f.replied(1, &page(vec![a.clone(), b.clone()], Some(&b)));
    let next = f.next_page(forum()).unwrap();
    f.asked(2, &next);
    f.replied(2, &page(vec![c.clone(), d.clone()], Some(&d)));
    assert_eq!(titles(&f), ["a", "b", "c", "d"]);
    let after_d = f.next_page(forum());

    // Reconnected: "new" was made, "a" is gone, "b" is where it was.
    f.asked(3, &f.first_page(forum()).unwrap());
    f.replied(3, &page(vec![post("new", 50, &[]), b.clone()], Some(&b)));
    assert_eq!(titles(&f), ["new", "b", "c", "d"], "the rest stays");
    assert_eq!(f.next_page(forum()), after_d, "and pages on from its end");

    // So much was made that the page has nothing known: over again.
    let (e, g) = (post("e", 70, &[]), post("g", 60, &[]));
    f.asked(4, &f.first_page(forum()).unwrap());
    f.replied(4, &page(vec![e, g.clone()], Some(&g)));
    assert_eq!(titles(&f), ["e", "g"]);
    assert_eq!(
        f.next_page(forum()).and_then(|q| q.after).map(|c| c.post),
        Some(id("g"))
    );
    // The whole forum in one page: nothing under it.
    f.asked(5, &f.first_page(forum()).unwrap());
    f.replied(5, &page(vec![g], None));
    assert_eq!(titles(&f), ["g"]);
    assert_eq!(f.next_page(forum()), None);
}

#[test]
fn an_opened_post_is_known_while_its_forum_shows_others() {
    let mut f = Forums::default();
    f.asked(1, &ForumQuery::first(forum()));
    f.replied(1, &page(vec![post("a", 30, &["bug"])], None));
    f.opened(id("a"));
    f.opened(id("later"));
    let ideas = ForumQuery {
        tags: vec![id("idea")],
        ..ForumQuery::first(forum())
    };
    f.asked(2, &ideas);
    f.replied(2, &page(Vec::new(), None));
    assert!(f.posts(forum()).is_empty());
    assert_eq!(f.post(id("a")).map(|p| p.title.as_str()), Some("a"));

    // A change reaches it, though the grid shows none of it.
    let now = ForumPostUpdated {
        forum: forum(),
        post: id("a"),
        title: "A!".into(),
        tags: vec![id("bug")],
        pinned_at_ms: Some(9),
    };
    assert_eq!(
        f.pushed(&Push::ForumPostUpdated(now.clone())),
        Some(forum())
    );
    assert_eq!(f.pushed(&Push::ForumPostUpdated(now)), None, "the same");
    let tags = ForumTags {
        forum: forum(),
        tags: vec![tag("idea", 0)],
    };
    f.pushed(&Push::ForumTagsUpdated(tags));
    let a = f.post(id("a")).cloned().unwrap();
    assert_eq!((a.title.as_str(), a.tags.len()), ("A!", 0));
    // A page with it, fresher.
    f.asked(3, &ForumQuery::first(forum()));
    f.replied(3, &page(vec![post("a", 90, &[])], None));
    f.asked(4, &ideas);
    assert_eq!(f.post(id("a")).map(|p| p.last_activity_ms), Some(90));

    // Opened before any page had it: known once one does, then kept.
    assert!(f.post(id("later")).is_none());
    f.asked(6, &ForumQuery::first(forum()));
    f.replied(6, &page(vec![post("later", 80, &[])], None));
    f.asked(4, &ideas);
    assert!(f.post(id("later")).is_some());

    // Only the last ones are kept; an archived forum's go, and all at sign-out.
    let many: Vec<ForumPost> = (0..=OPENED_MAX)
        .map(|n| post(&format!("p{n}"), 1, &["idea"]))
        .collect();
    f.replied(4, &page(many, None));
    for n in 0..=OPENED_MAX {
        f.opened(id(&format!("p{n}")));
    }
    f.asked(5, &ForumQuery::first(forum()));
    assert!(f.post(id("a")).is_none() && f.post(id("p0")).is_none());
    assert!(f.post(id("p1")).is_some());
    assert!(f.forget(forum()));
    assert!(f.post(id("p1")).is_none());
}

#[test]
fn a_new_posts_title_and_tags_are_kept_until_it_goes() {
    let mut f = Forums::default();
    let written = |title: &str, tags: &[&str]| NewPost {
        title: title.into(),
        tags: tags.iter().map(|t| id(t)).collect(),
    };
    f.keep_unsent(forum(), Some(written("Dark mode", &["idea"])));
    assert_eq!(f.unsent(forum()), Some(&written("Dark mode", &["idea"])));
    f.keep_unsent(forum(), Some(written("", &[])));
    assert_eq!(f.unsent(forum()), None, "nothing written");
    for n in 0..=UNSENT_MAX {
        f.keep_unsent(id(&format!("f{n}")), Some(written("x", &[])));
    }
    assert_eq!(f.unsent(id("f0")), None, "only the last forums'");
    assert!(f.unsent(id("f1")).is_some());
    f.forget(id("f1"));
    assert_eq!(f.unsent(id("f1")), None, "archived");
    f.clear();
    assert_eq!(f.unsent(id("f2")), None, "signed out");
}

/// Post `name`, pinned.
fn pinned(name: &str, activity_ms: i64) -> ForumPost {
    ForumPost {
        pinned_at_ms: Some(1),
        ..post(name, activity_ms, &[])
    }
}

/// `name` changed: pinned or not, with `tags`.
fn change(name: &str, pinned: bool, tags: &[&str]) -> Push {
    Push::ForumPostUpdated(ForumPostUpdated {
        forum: forum(),
        post: id(name),
        title: name.into(),
        tags: tags.iter().map(|t| id(t)).collect(),
        pinned_at_ms: pinned.then_some(9),
    })
}

#[test]
fn a_quiet_pin_does_not_hide_the_posts_missing_under_it() {
    let mut f = Forums::default();
    let pin = pinned("pin", 1);
    let (b, d) = (post("b", 30, &[]), post("d", 10, &[]));
    f.asked(1, &ForumQuery::first(forum()));
    let first = vec![pin.clone(), post("a", 40, &[]), b.clone()];
    f.replied(1, &page(first, Some(&b)));
    f.asked(2, &f.next_page(forum()).unwrap());
    f.replied(2, &page(vec![post("c", 20, &[]), d.clone()], Some(&d)));

    // More than a page was made while away: the pin alone is where it was, and the page under
    // this one is not known here.
    let y = post("y", 80, &[]);
    f.asked(3, &f.first_page(forum()).unwrap());
    f.replied(
        3,
        &page(vec![pin.clone(), post("z", 90, &[]), y.clone()], Some(&y)),
    );
    assert_eq!(titles(&f), ["pin", "z", "y"], "over again");
    let next = f.next_page(forum()).and_then(|q| q.after);
    assert_eq!(next.map(|c| c.post), Some(id("y")), "on from this page");
    f.asked(4, &f.next_page(forum()).unwrap());
    f.replied(4, &page(vec![post("x", 70, &[]), post("a", 40, &[])], None));
    assert_eq!(titles(&f), ["pin", "z", "y", "x", "a"], "none is missing");

    // With a post under the pin where it was, the rest stays.
    f.asked(5, &f.first_page(forum()).unwrap());
    f.replied(
        5,
        &page(vec![pin, post("new", 95, &[]), y.clone()], Some(&y)),
    );
    assert_eq!(titles(&f), ["pin", "new", "y", "x", "a"]);
}

#[test]
fn a_post_opened_shows_on_top_once_it_is_pinned() {
    let mut f = Forums::default();
    let bugs = ForumQuery {
        tags: vec![id("bug")],
        ..ForumQuery::first(forum())
    };
    f.asked(1, &bugs);
    f.replied(1, &page(vec![post("old", 5, &["bug"])], None));
    f.opened(id("old"));
    // Among the forum's posts it is far under the first page.
    let b = post("b", 20, &["bug"]);
    f.asked(2, &ForumQuery::first(forum()));
    f.replied(2, &page(vec![post("a", 30, &["bug"]), b.clone()], Some(&b)));
    assert_eq!(titles(&f), ["a", "b"]);
    assert_eq!(f.pushed(&change("old", true, &["bug"])), Some(forum()));
    assert_eq!(titles(&f), ["old", "a", "b"]);
    // Unpinned it goes back under what is loaded: its page brings it.
    f.pushed(&change("old", false, &["bug"]));
    // Not one the filter hides.
    f.asked(3, &bugs);
    f.replied(3, &page(vec![b], None));
    f.pushed(&change("old", true, &["idea"]));
    assert_eq!(titles(&f), ["b"]);
}

#[test]
fn the_tags_are_current_from_a_page_until_changes_may_be_missed() {
    let mut f = Forums::default();
    f.asked(1, &ForumQuery::first(forum()));
    f.pushed(&Push::ForumTagsUpdated(ForumTags {
        forum: forum(),
        tags: vec![tag("bug", 0)],
    }));
    assert!(!f.tags_current(forum()), "no page yet");
    f.replied(1, &page(Vec::new(), None));
    assert!(f.tags_current(forum()));
    f.tags_missed(&[forum()]);
    assert!(f.tags_current(forum()), "heard");
    f.tags_missed(&[]);
    assert!(!f.tags_current(forum()));
    assert!(f.tags_known(forum()), "still offered");
    // A page that failed says nothing of them; one that comes does.
    f.asked(2, &ForumQuery::first(forum()));
    f.replied(
        2,
        &Err(ApiError::new(ErrorCode::Unavailable, "down").into()),
    );
    assert!(!f.tags_current(forum()));
    f.asked(3, &ForumQuery::first(forum()));
    f.replied(3, &page(Vec::new(), None));
    assert!(f.tags_current(forum()));
}
