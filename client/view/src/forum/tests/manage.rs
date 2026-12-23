//! What you may do with a forum and its posts, changing a post, and the
//! forum's tags.

use kizuna_client_core::backend::{
    AccessReply, ChannelPermissions, EffectivePermissions, ForumPostChange, TagDraft,
};
use kizuna_client_engine::AccessIntent;

use super::super::{EditPostArgs, EditPostModel, manages, pin, tags as tag_list};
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
        (model.manages, rows)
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
fn an_edit_sends_only_what_changed() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let (edit, title) = EditPostArgs::of(&w.engine, ideas(), id("search")).unwrap();
    assert_eq!(title, "Search as you type");
    assert!(EditPostArgs::of(&w.engine, ideas(), id("nowhere")).is_none());
    let on: Vec<String> = EditPostModel::build(&w.engine, &edit)
        .tags
        .into_iter()
        .filter(|t| t.on)
        .map(|t| t.name)
        .collect();
    assert_eq!(on, ["Design", "Performance"], "the post's, chosen");
    assert!(EditPostModel::topics(&w.engine, &edit).contains(&Topic::Forum(ideas())));

    assert_eq!(edit.change(&w.engine, " Search as you type "), Ok(None));
    assert_eq!(edit.change(&w.engine, ""), Err(post_rules::NO_TITLE));
    assert_eq!(
        edit.change(&w.engine, "Search"),
        Ok(Some(ForumPostChange {
            title: Some("Search".into()),
            ..ForumPostChange::of(id("search"))
        }))
    );
    let fewer = EditPostArgs {
        chosen: edit.toggled(id("tag-Design")),
        ..edit
    };
    let more = EditPostArgs {
        chosen: fewer.toggled(id("tag-Bug")),
        ..fewer
    };
    assert_eq!(
        more.change(&w.engine, "Search as you type"),
        Ok(Some(ForumPostChange {
            tags: Some(vec![id("tag-Performance"), id("tag-Bug")]),
            ..ForumPostChange::of(id("search"))
        })),
        "whole, in the forum's order"
    );
    assert_eq!(pin(id("search"), false).pinned, Some(false));
}

#[test]
fn a_forums_tags_are_changed_whole_and_checked() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let mut draft = tag_list::draft(&w.engine, ideas());
    assert_eq!(draft.len(), 6);
    assert_eq!(tag_list::change(&w.engine, ideas(), &draft), None);
    assert_eq!(tag_list::problem(&draft), None);

    draft.swap(0, 1);
    draft[2].name = " Crash ".into();
    let sent = tag_list::change(&w.engine, ideas(), &draft).unwrap();
    assert_eq!(sent[0].name, "Performance");
    assert_eq!(
        (sent[2].id, sent[2].name.as_str()),
        (Some(id("tag-Bug")), "Crash")
    );

    let new = |name: &str| TagDraft {
        id: None,
        name: name.into(),
        emoji: String::new(),
    };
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
