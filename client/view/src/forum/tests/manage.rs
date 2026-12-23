//! What you may do with a forum and its posts, changing a post, and the
//! forum's tags, also while someone else changes them.

use std::time::Duration;

use kizuna_client_core::backend::{
    AccessReply, ChannelId, ChannelPermissions, EffectivePermissions, ForumPostChange,
    ForumPostUpdated, ForumTag, ForumTagId, ForumTags, Refusal, ServerInfo, SessionStart, TagDraft,
};
use kizuna_client_engine::AccessIntent;

use super::super::{EditPostArgs, EditPostModel, anchor, manages, pin, tags as tag_list};
use super::*;

/// The server says what you may do in the forum.
fn may(w: &mut World, allowed: &[&str]) {
    w.handle(Intent::Access(AccessIntent::FetchPermissions {
        workspace: ws(),
    }));
    let asked = w.script.0.borrow().last_id;
    let permissions = EffectivePermissions {
        workspace: ws(),
        owner: false,
        my_position: 0,
        capabilities: Vec::new(),
        denied: Vec::new(),
        channels: vec![ChannelPermissions {
            channel: ideas(),
            allowed: allowed.iter().map(|p| (*p).to_owned()).collect(),
            denied: Vec::new(),
        }],
    };
    w.reply(
        asked,
        Ok(Reply::Access(AccessReply::Permissions(permissions))),
    );
}

#[test]
fn its_author_edits_a_post_and_a_manager_pins_too() {
    let mut w = World::new();
    let mut first = page();
    first.posts[1].thread.created_by = Some(ada());
    w.load(ForumQuery::first(ideas()), first);
    let rights = |w: &World| {
        let model = ForumModel::build(&w.engine, &args());
        let rows: Vec<(bool, bool)> = model
            .cards
            .rows
            .iter()
            .map(|c| (c.rights.edit, c.rights.pin))
            .collect();
        (model.set_tags, rows)
    };
    let (no, yours) = ((false, false), (true, false));
    assert_eq!(
        rights(&w),
        (false, vec![no, yours, no]),
        "not known: not offered"
    );
    may(&mut w, &["view", "post"]);
    assert_eq!(rights(&w), (false, vec![no, yours, no]));
    may(&mut w, &["view", "post", "manage"]);
    assert_eq!(rights(&w), (true, vec![(true, true); 3]));
    assert!(!manages(&w.engine, None, ideas()));
}

#[test]
fn the_tags_are_set_only_once_they_are_known() {
    let mut w = World::new();
    may(&mut w, &["view", "post", "manage"]);
    let offered = |w: &World| {
        let known = tag_list::draft(&w.engine, ideas()).is_some();
        let model = ForumModel::build(&w.engine, &args());
        assert_eq!(known, model.set_tags);
        known
    };
    assert!(!offered(&w), "not asked for");
    w.load(ForumQuery::first(ideas()), page());
    assert!(offered(&w));
    // Another sort is on its way: still known.
    w.handle(Intent::Conversation(ConversationIntent::FetchForumPosts {
        query: ForumQuery {
            sort: ForumSort::Votes,
            ..ForumQuery::first(ideas())
        },
    }));
    assert!(!w.engine.forums().loaded(ideas()) && offered(&w));
}

/// The post now, as someone else left it.
fn now(w: &mut World, title: &str, tags: &[&str]) {
    w.say(Push::ForumPostUpdated(ForumPostUpdated {
        forum: ideas(),
        post: id("search"),
        title: title.into(),
        tags: tag_ids(tags),
        pinned_at_ms: Some(1),
    }));
}

fn tag_ids(names: &[&str]) -> Vec<ForumTagId> {
    names.iter().map(|n| id(&format!("tag-{n}"))).collect()
}

#[test]
fn an_edit_sends_only_what_this_person_changed() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let edit = EditPostArgs::of(&w.engine, ideas(), id("search")).unwrap();
    assert_eq!(edit.title, "Search as you type");
    assert!(EditPostArgs::of(&w.engine, ideas(), id("nowhere")).is_none());
    let on: Vec<String> = EditPostModel::build(&w.engine, &edit)
        .tags
        .into_iter()
        .filter(|t| t.on)
        .map(|t| t.name)
        .collect();
    assert_eq!(on, ["Design", "Performance"], "the post's, chosen");
    assert!(EditPostModel::topics(&w.engine, &edit).contains(&Topic::Forum(ideas())));

    let none = ForumPostChange::of(id("search"));
    assert_eq!(edit.change(&w.engine, " Search as you type "), Ok(None));
    assert_eq!(edit.change(&w.engine, ""), Err(post_rules::NO_TITLE));
    let toggled = |e: &EditPostArgs, w: &World, tag: &str| EditPostArgs {
        chosen: e.toggled(&w.engine, id(&format!("tag-{tag}"))),
        ..e.clone()
    };
    let chose = toggled(&toggled(&edit, &w, "Design"), &w, "Bug");
    let tags = |names: &[&str]| {
        Ok(Some(ForumPostChange {
            tags: Some(tag_ids(names)),
            ..none.clone()
        }))
    };
    let asked = chose.change(&w.engine, "Search as you type");
    assert_eq!(asked, tags(&["Performance", "Bug"]), "in the forum's order");

    // Someone renames it and changes its tags while the dialog is open.
    now(&mut w, "Theirs", &["Performance", "Web"]);
    assert_eq!(edit.change(&w.engine, "Search as you type"), Ok(None));
    let title = Ok(Some(ForumPostChange {
        title: Some("Search".into()),
        ..none.clone()
    }));
    assert_eq!(edit.change(&w.engine, "Search"), title, "not their tags");
    let asked = chose.change(&w.engine, "Search as you type");
    assert_eq!(asked, tags(&["Performance", "Bug", "Web"]), "with theirs");
    // They did the same: nothing to send. With theirs it may be too many.
    now(&mut w, "Theirs", &["Performance", "Bug"]);
    assert_eq!(chose.change(&w.engine, "Search as you type"), Ok(None));
    now(&mut w, "Theirs", &["Performance", "Docs", "Mobile", "Web"]);
    let one_more = toggled(&chose, &w, "Design");
    assert!(one_more.change(&w.engine, "Search as you type").is_ok());
    let mut added = edit.clone();
    added.tags = Vec::new();
    added.chosen = tag_ids(&["Bug", "Design"]);
    assert_eq!(
        added.change(&w.engine, "Search as you type"),
        Err(post_rules::TOO_MANY_POST_TAGS)
    );
    assert_eq!(pin(id("search"), false).pinned, Some(false));
}

fn new(name: &str) -> TagDraft {
    TagDraft {
        id: None,
        name: name.into(),
        emoji: String::new(),
    }
}

#[test]
fn a_forums_tags_are_changed_whole_and_checked() {
    let mut w = World::new();
    w.handle(Intent::OpenChannel { channel: ideas() });
    w.load(ForumQuery::first(ideas()), page());
    let opened = tag_list::draft(&w.engine, ideas()).unwrap();
    let mut draft = opened.clone();
    assert_eq!(draft.len(), 6);
    let sent = |draft: &[TagDraft]| tag_list::change(&w.engine, ideas(), &opened, draft).unwrap();
    assert_eq!(sent(&draft), None);
    assert_eq!(tag_list::problem(&draft), None);

    draft.swap(0, 1);
    draft[2].name = " Crash ".into();
    let went = sent(&draft).unwrap();
    assert_eq!(went.len(), 6);
    assert_eq!(went[0].name, "Performance");
    assert_eq!(
        (went[2].id, went[2].name.as_str()),
        (Some(id("tag-Bug")), "Crash")
    );

    draft.push(new("crash"));
    assert_eq!(
        tag_list::problem(&draft),
        Some((6, post_rules::TAG_TAKEN)),
        "the second of one name"
    );
    draft[6].name = "  ".into();
    assert_eq!(tag_list::problem(&draft).map(|(i, _)| i), Some(6));
    assert!(tag_list::room(19) && !tag_list::room(20));
    assert_eq!(words::tag_named(" ", 6), "tag 7");
    assert_eq!(words::tag_emoji("Bug", 2, "🐛"), "Emoji for Bug: 🐛");
    assert_eq!(words::tag_emoji("", 2, ""), "Emoji for tag 3: none");
    assert_eq!(words::tag_moved("Bug", 0, 6), "Bug, 1 of 6");
}

#[test]
fn changes_to_the_tags_are_made_to_the_list_as_it_is_now() {
    let mut w = World::new();
    w.handle(Intent::OpenChannel { channel: ideas() });
    w.load(ForumQuery::first(ideas()), page());
    let opened = tag_list::draft(&w.engine, ideas()).unwrap();
    assert!(!tag_list::others_changed(&w.engine, ideas(), &opened));
    // Someone renames Mobile, deletes Docs and adds Extra at the top.
    let tag = |name: &str, called: &str| ForumTag {
        id: id(&format!("tag-{name}")),
        channel: ideas(),
        name: called.into(),
        emoji: String::new(),
        position: 0,
    };
    let theirs = vec![
        tag("Extra", "Extra"),
        tag("Design", "Design"),
        tag("Performance", "Performance"),
        tag("Bug", "Bug"),
        tag("Mobile", "Phones"),
        tag("Web", "Web"),
    ];
    w.say(Push::ForumTagsUpdated(ForumTags {
        forum: ideas(),
        tags: theirs,
    }));
    assert!(tag_list::others_changed(&w.engine, ideas(), &opened));
    let names = |mine: &[TagDraft]| -> Option<Vec<String>> {
        let went = tag_list::change(&w.engine, ideas(), &opened, mine).unwrap()?;
        Some(went.into_iter().map(|t| t.name).collect())
    };
    let want = |names: &[&str]| Some(names.iter().map(|n| (*n).to_owned()).collect());
    assert_eq!(names(&opened), None, "nothing changed here");

    // Bug removed, Web renamed, one added (and one that they added too).
    let mut mine = opened.clone();
    mine.retain(|t| t.name != "Bug");
    mine.last_mut().unwrap().name = "Browser".into();
    mine.push(new("Desktop"));
    mine.push(new("extra"));
    let all = ["Extra", "Design", "Performance", "Phones", "Browser"];
    let mut expected = all.to_vec();
    expected.push("Desktop");
    assert_eq!(names(&mine), want(&expected));

    // Moved here: this person's order, what they never saw after it.
    let mut mine = opened.clone();
    mine.reverse();
    let order = ["Web", "Phones", "Bug", "Performance", "Design", "Extra"];
    assert_eq!(names(&mine), want(&order));
    // What they removed is gone already: nothing to send.
    let mut mine = opened.clone();
    mine.retain(|t| t.name != "Docs");
    assert_eq!(names(&mine), None);
}

/// The tags as they were are never sent again: offline, and just back, until a page says what
/// they are, there is nothing to make this person's changes to.
#[test]
fn nothing_goes_while_the_tags_may_have_changed() {
    let mut w = World::new();
    w.handle(Intent::OpenChannel { channel: ideas() });
    w.load(ForumQuery::first(ideas()), page());
    let opened = tag_list::draft(&w.engine, ideas()).unwrap();
    let mut mine = opened.clone();
    mine.push(new("Desktop"));
    let change = |w: &World| tag_list::change(&w.engine, ideas(), &opened, &mine);
    let why = |w: &World| change(w).unwrap_err().message().to_owned();
    let event = |w: &mut World, event: Event| {
        w.script.0.borrow_mut().events.push_back(event);
        w.poll();
    };
    assert_eq!(change(&w).unwrap().map(|t| t.len()), Some(7));
    assert_eq!(tag_list::to_ask(&w.engine, ideas()), None, "known");

    event(&mut w, Event::Status(Status::Offline));
    assert_eq!(why(&w), words::TAGS_OFFLINE);
    assert_eq!(tag_list::to_ask(&w.engine, ideas()), None, "nobody to ask");
    let untouched = tag_list::change(&w.engine, ideas(), &opened, &opened);
    assert_eq!(untouched, Ok(None), "it can still close");

    // Back, in a new session: a page is on its way; it fails, and may be asked for.
    let welcome = ServerInfo {
        server_version: "test".into(),
        protocol: 1,
        min_client_version: "0.0.0".into(),
        heartbeat_interval: Duration::from_secs(30),
        session_id: "test-session".into(),
        principal_id: Some(ada()),
        start: SessionStart::New,
        presence_kept: false,
    };
    event(&mut w, Event::Welcome(welcome));
    let rtt = Duration::from_millis(12);
    event(&mut w, Event::Status(Status::Connected { rtt }));
    let (fetch, _) = w.script.fetch();
    assert_eq!(why(&w), words::TAGS_UNSURE);
    assert_eq!(tag_list::to_ask(&w.engine, ideas()), None, "on its way");
    w.reply(
        fetch,
        Err(ApiError::new(ErrorCode::Forbidden, "No.").into()),
    );
    assert_eq!(why(&w), words::TAGS_UNSURE);
    let first = tag_list::to_ask(&w.engine, ideas()).expect("it can be asked for");
    assert_eq!(first, ForumQuery::first(ideas()));

    // The page has a tag someone added: it stays.
    let mut theirs = page();
    theirs.tags.push(ForumTag {
        id: id("tag-Urgent"),
        name: "Urgent".into(),
        ..theirs.tags[0].clone()
    });
    w.load(first, theirs);
    let sent = change(&w).unwrap().expect("it goes");
    let names: Vec<&str> = sent.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names[6..], ["Urgent", "Desktop"]);

    let dropped = BackendError::from(Refusal::NotConnected);
    assert_eq!(tag_list::failed(&dropped), words::TAGS_DROPPED);
    let no = BackendError::from(ApiError::new(ErrorCode::Forbidden, "No."));
    assert_eq!(tag_list::failed(&no), "No.");
}

#[test]
fn the_card_that_stays_on_screen_is_one_that_did_not_move() {
    let list = |names: &[&str]| -> Vec<ChannelId> { names.iter().map(|n| id(n)).collect() };
    let before = list(&["a", "b", "c", "d", "e", "f"]);
    let stays = |now: &[&str]| anchor(&before, &list(now), &(2..6));
    assert_eq!(stays(&["a", "b", "c", "d", "e", "f"]), Some((2, 2)));
    let above = ["x", "a", "b", "c", "d", "e", "f"];
    assert_eq!(stays(&above), Some((2, 3)), "one above: the first there");
    let pinned = ["c", "a", "b", "d", "e", "f"];
    assert_eq!(stays(&pinned), Some((3, 3)), "the first went to the top");
    assert_eq!(stays(&["a", "b", "d", "e", "f"]), Some((3, 2)), "it went");
    let bumped = ["f", "a", "b", "c", "d", "e"];
    assert_eq!(stays(&bumped), Some((2, 3)), "another went to the top");
    assert_eq!(stays(&["a", "b"]), None, "nothing on screen is left");
    assert_eq!(anchor(&[], &before, &(0..2)), None);
    // Two would do: the one that went up is the one that moved.
    let swapped = list(&["b", "a", "c"]);
    let two = list(&["a", "b", "c"]);
    assert_eq!(anchor(&two, &swapped, &(0..3)), Some((0, 1)));
}
