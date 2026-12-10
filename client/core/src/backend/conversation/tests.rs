//! Conversation's shapes and their contract checks (C21).

use super::*;
use crate::backend::{
    Category, ChannelKind, ChannelList, ForumTagId, Id, WorkspaceChannels, channels,
};

fn id<T>(n: u8) -> Id<T> {
    Id::from_bytes([n; 16])
}

#[test]
fn a_channel_change_is_checked_by_the_contract() {
    let mut change = ChannelChange::of(id(1));
    assert_eq!(change.check(), Ok(()), "nothing to change is fine");
    change.name = Some("Plan 2027".into());
    assert_eq!(
        change.check(),
        Err("Use lowercase letters, digits and hyphens only (no spaces).")
    );
    change.name = Some("plan-2027".into());
    change.topic = Some("x".repeat(channels::TOPIC_MAX + 1));
    assert_eq!(change.check(), Err(channels::TOPIC_TOO_LONG));
    change.topic = Some(format!("  {}  ", "x".repeat(channels::TOPIC_MAX)));
    assert_eq!(change.check(), Ok(()), "trimmed first");
    change.slowmode_seconds = Some(7);
    assert_eq!(change.check(), Err(limits::BAD_SLOWMODE));
    change.slowmode_seconds = Some(30);
    assert_eq!(change.check(), Ok(()));
}

#[test]
fn queries_are_checked_by_the_contract() {
    assert_eq!(browse_query("  gen "), Ok("gen"));
    assert_eq!(
        browse_query(&"a".repeat(limits::BROWSE_QUERY_MAX + 1)),
        Err(limits::BROWSE_QUERY_TOO_LONG)
    );
    assert_eq!(search_query(" #Dev "), Ok("dev".into()));
    assert_eq!(
        search_query(&"a".repeat(limits::SEARCH_QUERY_MAX + 1)),
        Err(limits::SEARCH_TOO_LONG)
    );
    let mut dms = DmQuery::default();
    assert!(dms.is_list() && dms.check().is_ok());
    dms.query = "a".repeat(limits::DM_QUERY_MAX + 1);
    assert_eq!(dms.check(), Err(limits::DM_QUERY_TOO_LONG));
    dms.query = "  ".into();
    assert!(dms.is_list(), "spaces are no search");
}

#[test]
fn a_dm_is_with_someone_and_a_group_holds_at_most_ten() {
    let (me, mei, kofi) = (id(1), id(2), id(3));
    assert_eq!(group_people(&[], Some(me)), Err(limits::ONE_PERSON));
    assert_eq!(group_people(&[me, me], Some(me)), Err(limits::ONE_PERSON));
    assert_eq!(group_people(&[mei, mei, me], Some(me)), Ok(()));
    let nine: Vec<_> = (10..19).map(id).collect();
    assert_eq!(group_people(&nine, Some(me)), Ok(()));
    let ten: Vec<_> = (10..20).map(id).collect();
    assert_eq!(group_people(&ten, Some(me)), Err(limits::TOO_MANY_PEOPLE));

    let dm = Dm {
        channel: id(9),
        participants: vec![kofi, mei],
        created_by: None,
        created_at_ms: 0,
        last_seq: 0,
        last_message: None,
        activity_ms: 0,
        group: true,
        name: String::new(),
    };
    assert!(dm.is_with(&[mei, kofi, mei]), "in any order, once each");
    assert!(!dm.is_with(&[mei]));
    let one = Dm {
        participants: vec![mei],
        group: false,
        ..dm.clone()
    };
    assert!(one.is_with(&[mei]));
    let group_of_one = Dm {
        participants: vec![mei],
        ..dm
    };
    assert!(
        !group_of_one.is_with(&[mei]),
        "a group left with one isn't the DM"
    );
}

#[test]
fn forum_tags_and_posts_are_checked_by_the_contract() {
    let draft = |name: &str| TagDraft {
        id: None,
        name: name.into(),
        emoji: String::new(),
    };
    assert_eq!(check_tags(&[draft("Bug"), draft(" Idea ")]), Ok(()));
    assert_eq!(
        check_tags(&[draft("Bug"), draft("BUG")]),
        Err(limits::TAG_TAKEN)
    );
    assert_eq!(check_tags(&[draft(" ")]), Err(limits::NO_TAG_NAME));
    let many: Vec<_> = (0..=limits::FORUM_TAGS_MAX)
        .map(|i| draft(&format!("t{i}")))
        .collect();
    assert_eq!(check_tags(&many), Err(limits::TOO_MANY_TAGS));

    let mut change = ForumPostChange::of(id(1));
    assert_eq!(change.check(), Ok(()));
    change.title = Some("  ".into());
    assert_eq!(change.check(), Err(limits::NO_TITLE));
    change.title = Some("Dark mode".into());
    change.tags = Some(
        (0..=limits::POST_TAGS_MAX)
            .map(|n| id::<ForumTag>(n as u8))
            .collect(),
    );
    assert_eq!(change.check(), Err(limits::TOO_MANY_POST_TAGS));
    change.tags = Some(Vec::<ForumTagId>::new());
    assert_eq!(change.check(), Ok(()));
    assert_eq!(ForumQuery::first(id(4)).sort, ForumSort::Activity);
}

fn channel(n: u8, category: Option<u8>, position: i32) -> Channel {
    Channel {
        id: id(n),
        workspace_id: id(100),
        kind: ChannelKind::Text,
        category_id: category.map(id),
        name: format!("c{n}"),
        topic: String::new(),
        position,
        member_count: 3,
        is_private: false,
        created_by: None,
        created_at_ms: 1,
        can_post: true,
        can_mention_everyone: false,
        joined: true,
        hidden: false,
        slowmode_seconds: 0,
    }
}

fn names(list: &WorkspaceChannels) -> Vec<&str> {
    list.channels.iter().map(|c| c.name.as_str()).collect()
}

/// The catalog's `workspace_channels`: the sidebar's order; a channel's
/// settings, a move, an archive and a hide applied to the list.
#[test]
fn a_list_takes_changes_moves_and_archives_in_the_sidebar_s_order() {
    let mut list = WorkspaceChannels {
        workspace_id: id(100),
        categories: vec![Category {
            id: id(50),
            workspace_id: id(100),
            name: "Work".into(),
            position: 0,
        }],
        channels: vec![
            channel(1, None, 0),
            channel(2, Some(50), 0),
            channel(3, Some(50), 1),
        ],
        channel_list: ChannelList::All,
        may_create_channels: true,
        may_create_categories: true,
    };
    list.sort();
    let update = ChannelUpdate {
        workspace: id(100),
        channel: id(3),
        name: "plans".into(),
        topic: "Next year".into(),
        // c3 moved to the top of Work; c2 shifted down.
        places: vec![
            PlacedChannel {
                channel: id(3),
                category: Some(id(50)),
                position: 0,
            },
            PlacedChannel {
                channel: id(2),
                category: Some(id(50)),
                position: 1,
            },
        ],
        slowmode_seconds: 30,
    };
    assert!(list.apply_update(&update));
    assert!(
        !list.apply_update(&update),
        "the same again changes nothing"
    );
    assert_eq!(names(&list), ["c1", "plans", "c2"]);
    assert_eq!(list.channel(id(3)).map(|c| c.slowmode_seconds), Some(30));
    let elsewhere = ChannelUpdate {
        workspace: id(101),
        ..update
    };
    assert!(!list.apply_update(&elsewhere), "another workspace's");

    // Hidden: still listed, out of the sidebar.
    let mut hidden = channel(1, None, 0);
    hidden.hidden = true;
    assert!(list.refresh_channel(&hidden));
    assert!(!list.refresh_channel(&channel(9, None, 0)), "never added");
    let sidebar: Vec<(Option<&str>, Vec<&str>)> = list
        .sidebar()
        .into_iter()
        .map(|(c, chans)| {
            (
                c.map(|c| c.name.as_str()),
                chans.iter().map(|c| c.name.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(sidebar, [(Some("Work"), vec!["plans", "c2"])]);
    assert_eq!(list.sections().len(), 2, "the order has it");

    assert!(list.remove_channel(id(2)));
    assert!(!list.remove_channel(id(2)));
    assert_eq!(names(&list), ["c1", "plans"]);

    // A community lists every channel: a private one left goes, one
    // added to comes.
    let mut secret = channel(7, None, 1);
    secret.is_private = true;
    assert!(list.apply_membership(&secret));
    assert_eq!(names(&list), ["c1", "c7", "plans"]);
    secret.joined = false;
    assert!(list.apply_membership(&secret));
    assert_eq!(names(&list), ["c1", "plans"]);
    // A team lists the channels joined.
    list.channel_list = ChannelList::Joined;
    let mut left = channel(1, None, 0);
    left.joined = false;
    assert!(list.apply_membership(&left));
    assert!(!list.apply_membership(&left), "gone already");
    assert_eq!(names(&list), ["plans"]);
    assert!(list.apply_membership(&channel(1, None, 0)), "joined again");
    assert_eq!(names(&list), ["c1", "plans"]);
}
