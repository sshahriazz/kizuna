//! When a forum's first page is asked for again by itself, scripted: a post pinned that isn't
//! among those loaded, and a tag filtered by that was deleted.

use kizuna_client_core::backend::{
    ForumPage, ForumPost, ForumPostUpdated, ForumQuery, ForumTag, ForumTagId, ForumTags, Thread,
};

use super::*;

pub(super) fn forum() -> ChannelId {
    ch("ideas")
}

pub(super) fn post(name: &str, activity_ms: i64, tags: &[&str]) -> ForumPost {
    ForumPost {
        thread: Thread {
            id: ch(name),
            channel: forum(),
            root: None,
            workspace: Some(team()),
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

pub(super) fn tags(names: &[&str]) -> Vec<ForumTag> {
    names
        .iter()
        .zip(0..)
        .map(|(name, position)| ForumTag {
            id: id(name),
            channel: forum(),
            name: (*name).into(),
            emoji: String::new(),
            position,
        })
        .collect()
}

/// The forum fetches sent since last asked.
pub(super) fn fetches(script: &Script) -> Vec<(CommandId, ForumQuery)> {
    script
        .take_sent()
        .into_iter()
        .filter_map(|(id, c)| match c {
            Command::Conversation(ConversationCommand::FetchForumPosts(query)) => Some((id, query)),
            _ => None,
        })
        .collect()
}

/// `query`'s first page answered with `posts`, more under them.
pub(super) fn loaded(query: &ForumQuery, posts: Vec<ForumPost>) -> (Engine, Script) {
    let (mut e, script) = signed_in();
    e.handle(
        conversation(ConversationIntent::FetchForumPosts {
            query: query.clone(),
        }),
        at(1),
    );
    let (asked, _) = fetches(&script).pop().unwrap();
    say_page(&script, asked, posts, &["bug", "idea"]);
    e.poll(at(2));
    (e, script)
}

pub(super) fn say_page(script: &Script, asked: CommandId, posts: Vec<ForumPost>, names: &[&str]) {
    let next = posts
        .last()
        .map(|p| p.cursor(ForumQuery::first(forum()).sort));
    script.say(Event::Reply(
        asked,
        answer(ConversationReply::ForumPosts(ForumPage {
            posts,
            tags: tags(names),
            next,
        })),
    ));
}

fn pin(script: &Script, name: &str) {
    script.say(Event::Pushed(Push::ForumPostUpdated(ForumPostUpdated {
        forum: forum(),
        post: ch(name),
        title: name.into(),
        tags: Vec::new(),
        pinned_at_ms: Some(1),
    })));
}

fn titles(e: &Engine) -> Vec<&str> {
    let posts = e.forums().posts(forum());
    posts.iter().map(|p| p.title.as_str()).collect()
}

#[test]
fn a_pin_not_loaded_asks_for_the_first_page_once() {
    let first = ForumQuery::first(forum());
    let (mut e, script) = loaded(&first, vec![post("a", 50, &[]), post("b", 40, &[])]);
    // Three pinned together: one request.
    for name in ["x", "y", "z"] {
        pin(&script, name);
    }
    e.poll(at(3));
    let asked = fetches(&script);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].1, first);
    let on_top = ["x", "y", "z"].map(|name| ForumPost {
        pinned_at_ms: Some(1),
        ..post(name, 1, &[])
    });
    let mut page = on_top.to_vec();
    page.extend([post("a", 50, &[]), post("b", 40, &[])]);
    say_page(&script, asked[0].0, page, &["bug", "idea"]);
    e.poll(at(4));
    assert_eq!(titles(&e).len(), 5);
    assert!(fetches(&script).is_empty(), "every pin is in");

    // One pinned after the page was read is asked for once that page is in; a page without it
    // asks for no other.
    pin(&script, "v");
    e.poll(at(5));
    let (one, _) = fetches(&script).pop().expect("asked");
    pin(&script, "w");
    e.poll(at(6));
    assert!(fetches(&script).is_empty(), "one at a time");
    say_page(&script, one, vec![post("a", 50, &[])], &["bug"]);
    e.poll(at(7));
    let (two, _) = fetches(&script).pop().expect("w is still missing");
    say_page(&script, two, vec![post("a", 50, &[])], &["bug"]);
    e.poll(at(8));
    assert!(fetches(&script).is_empty(), "not asked for over and over");
}

#[test]
fn a_change_to_a_post_not_loaded_that_belongs_further_down_asks_nothing() {
    let first = ForumQuery::first(forum());
    let (mut e, script) = loaded(&first, vec![post("a", 50, &[])]);
    script.say(Event::Pushed(Push::ForumPostUpdated(ForumPostUpdated {
        forum: forum(),
        post: ch("far"),
        title: "Far".into(),
        tags: Vec::new(),
        pinned_at_ms: None,
    })));
    e.poll(at(3));
    assert!(fetches(&script).is_empty());
}

#[test]
fn a_deleted_tag_leaves_the_filter_which_is_asked_for_again() {
    let both: Vec<ForumTagId> = vec![id("bug"), id("idea")];
    let filtered = ForumQuery {
        tags: both,
        ..ForumQuery::first(forum())
    };
    let (mut e, script) = loaded(&filtered, vec![post("a", 50, &["bug"])]);
    let gone = |names: &[&str]| {
        Event::Pushed(Push::ForumTagsUpdated(ForumTags {
            forum: forum(),
            tags: tags(names),
        }))
    };
    script.say(gone(&["bug"]));
    e.poll(at(3));
    let bug = ForumQuery {
        tags: vec![id("bug")],
        ..filtered
    };
    let asked = fetches(&script);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].1, bug, "what is left of the filter");
    // The last one goes before that is answered: every post, and the older answer is dropped.
    script.say(gone(&[]));
    e.poll(at(4));
    let again = fetches(&script);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].1, ForumQuery::first(forum()));
    say_page(&script, asked[0].0, vec![post("old", 1, &[])], &["bug"]);
    say_page(&script, again[0].0, vec![post("a", 50, &[])], &[]);
    e.poll(at(5));
    assert_eq!(titles(&e), ["a"]);
    assert_eq!(e.forums().query(forum()), Some(&ForumQuery::first(forum())));
    assert!(fetches(&script).is_empty());

    // A page that comes without the tag says the same.
    let (mut e, script) = loaded(&bug, vec![post("a", 50, &["bug"])]);
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(3));
    let (asked, _) = fetches(&script).pop().unwrap();
    say_page(&script, asked, Vec::new(), &["idea"]);
    e.poll(at(4));
    let asked = fetches(&script);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].1, ForumQuery::first(forum()));
}
