//! The channels store's tests.

use kizuna_client_core::backend::{ApiError, ChannelKind, ChannelList, ErrorCode};

use super::*;
use crate::test_id;

/// The workspace.
fn w() -> WorkspaceId {
    test_id("w")
}

fn category(id: &str, name: &str, position: i32) -> Category {
    Category {
        id: test_id(id),
        workspace_id: w(),
        name: name.into(),
        position,
    }
}

fn channel(id: &str, category: Option<&str>, position: i32) -> Channel {
    Channel {
        id: test_id(id),
        workspace_id: w(),
        kind: ChannelKind::Text,
        category_id: category.map(test_id),
        name: id.into(),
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

fn list(categories: Vec<Category>, channels: Vec<Channel>) -> WorkspaceChannels {
    let mut list = WorkspaceChannels {
        workspace_id: w(),
        categories,
        channels,
        channel_list: ChannelList::All,
        may_create_channels: true,
        may_create_categories: true,
    };
    list.sort();
    list
}

fn names(store: &Channels) -> Vec<&str> {
    store
        .get(w())
        .unwrap()
        .channels
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

#[test]
fn the_list_is_the_server_s_and_each_channel_appears_once_in_order() {
    let mut s = Channels::default();
    assert!(!s.loaded(w()) && !s.fetching(w()), "nothing assumed");
    s.asked(w(), 1);
    assert!(s.fetching(w()));
    // Another command's answer isn't the list.
    assert_eq!(s.replied(9, &Ok(Reply::Pong)), None);
    let fetched = list(
        vec![
            category("info", "Information", 0),
            category("text", "Text", 1),
        ],
        vec![
            channel("general", Some("text"), 0),
            channel("rules", Some("info"), 0),
            channel("announcements", Some("info"), 1),
        ],
    );
    assert_eq!(
        s.replied(
            1,
            &Ok(Reply::Conversation(ConversationReply::Channels(fetched)))
        ),
        Some(w())
    );
    assert!(s.loaded(w()) && !s.fetching(w()));
    assert_eq!(names(&s), ["rules", "announcements", "general"]);

    // Made here, then pushed too: once, in its place.
    let faq = channel("faq", Some("info"), 2);
    assert_eq!(
        s.replied(
            2,
            &Ok(Reply::Conversation(ConversationReply::ChannelCreated(
                faq.clone()
            )))
        ),
        Some(w())
    );
    assert_eq!(s.pushed(&Push::ChannelCreated(faq)), None);
    // Someone else's: uncategorised goes first.
    assert_eq!(
        s.pushed(&Push::ChannelCreated(channel("lobby", None, 0))),
        Some(w())
    );
    assert_eq!(
        names(&s),
        ["lobby", "rules", "announcements", "faq", "general"]
    );

    // A category first in order moves its channels up.
    assert_eq!(
        s.pushed(&Push::CategoryCreated(category("a", "Alpha", -1))),
        Some(w())
    );
    s.pushed(&Push::ChannelCreated(channel("alpha-1", Some("a"), 0)));
    assert_eq!(
        names(&s),
        [
            "lobby",
            "alpha-1",
            "rules",
            "announcements",
            "faq",
            "general"
        ]
    );
    let sections: Vec<Option<&str>> = s
        .get(w())
        .unwrap()
        .sections()
        .iter()
        .map(|(c, _)| c.map(|c| c.name.as_str()))
        .collect();
    assert_eq!(
        sections,
        [None, Some("Alpha"), Some("Information"), Some("Text")]
    );

    // Another workspace's, never fetched here: ignored.
    let elsewhere = Channel {
        workspace_id: test_id("other"),
        ..channel("x", None, 0)
    };
    assert_eq!(s.pushed(&Push::ChannelCreated(elsewhere)), None);
}

#[test]
fn a_newer_fetch_supersedes_and_what_was_made_meanwhile_is_kept() {
    let mut s = Channels::default();
    s.asked(w(), 1);
    s.asked(w(), 2);
    // Made while the fetch was on its way.
    assert_eq!(
        s.pushed(&Push::ChannelCreated(channel("new", None, 5))),
        None,
        "nothing to show yet"
    );
    // The superseded answer is ignored.
    let old = list(Vec::new(), vec![channel("stale", None, 0)]);
    assert_eq!(
        s.replied(
            1,
            &Ok(Reply::Conversation(ConversationReply::Channels(old)))
        ),
        None
    );
    assert!(s.fetching(w()) && !s.loaded(w()));
    // The list was read before "new" committed: kept.
    let fresh = list(Vec::new(), vec![channel("general", None, 0)]);
    s.replied(
        2,
        &Ok(Reply::Conversation(ConversationReply::Channels(fresh))),
    );
    assert_eq!(names(&s), ["general", "new"]);

    // Listed as a forum after a push called it text, or before one does:
    // a forum either way (a kind never changes).
    s.asked(w(), 20);
    s.pushed(&Push::ChannelCreated(channel("new", None, 5)));
    let forum = Channel {
        kind: ChannelKind::Forum,
        ..channel("new", None, 5)
    };
    let fresh = list(Vec::new(), vec![channel("general", None, 0), forum]);
    s.replied(
        20,
        &Ok(Reply::Conversation(ConversationReply::Channels(fresh))),
    );
    let kind = |s: &Channels| {
        s.get(w())
            .and_then(|l| l.channel_named("new"))
            .map(|c| c.kind)
    };
    assert_eq!(kind(&s), Some(ChannelKind::Forum));
    s.pushed(&Push::ChannelCreated(channel("new", None, 5)));
    assert_eq!(kind(&s), Some(ChannelKind::Forum));

    // A failure keeps the list and says why.
    s.asked(w(), 3);
    assert_eq!(
        s.replied(
            3,
            &Err(ApiError::new(ErrorCode::Unavailable, "down").into())
        ),
        Some(w())
    );
    assert_eq!(s.error(w()), Some("down"));
    assert_eq!(names(&s), ["general", "new"], "kept");
    s.asked(w(), 4);
    s.replied(
        4,
        &Ok(Reply::Conversation(ConversationReply::Channels(list(
            Vec::new(),
            Vec::new(),
        )))),
    );
    assert_eq!(s.error(w()), None);

    assert_eq!(s.workspaces().collect::<Vec<_>>(), [w()]);
    // Left: forgotten, and not fetched again on reconnecting.
    assert!(s.forget(w()));
    assert!(!s.forget(w()), "nothing left");
    assert!(!s.loaded(w()) && s.workspaces().next().is_none());
    s.asked(w(), 5);
    assert_eq!(s.clear(), [w()]);
    assert!(!s.loaded(w()) && s.workspaces().next().is_none());
}

/// C21: what changes a channel, answered or pushed, changes the list;
/// what came while a fetch was on its way is kept when it lands.
#[test]
fn settings_archiving_joining_and_details_change_the_list() {
    use kizuna_client_core::backend::{ChannelDetails, ChannelGone, ChannelUpdate, PlacedChannel};

    let mut s = Channels::default();
    s.asked(w(), 1);
    let team = WorkspaceChannels {
        channel_list: ChannelList::Joined,
        ..list(
            Vec::new(),
            vec![
                channel("general", None, 0),
                channel("random", None, 1),
                channel("design", None, 2),
            ],
        )
    };
    s.replied(
        1,
        &Ok(Reply::Conversation(ConversationReply::Channels(team))),
    );
    let renamed = ChannelUpdate {
        workspace: w(),
        channel: test_id("design"),
        name: "aaa-design".into(),
        topic: "Pixels".into(),
        places: vec![PlacedChannel {
            channel: test_id("design"),
            category: None,
            position: 0,
        }],
        slowmode_seconds: 10,
    };
    let answer = Ok(Reply::Conversation(ConversationReply::ChannelUpdated(
        renamed.clone(),
    )));
    assert_eq!(s.replied(2, &answer), Some(w()));
    assert_eq!(s.pushed(&Push::ChannelUpdated(renamed)), None, "the same");
    assert_eq!(names(&s), ["aaa-design", "general", "random"]);

    // Left (here), then joined on another device.
    let mut left = channel("random", None, 1);
    left.joined = false;
    let answer = Ok(Reply::Conversation(ConversationReply::Membership(left)));
    assert_eq!(s.replied(3, &answer), Some(w()));
    assert_eq!(names(&s), ["aaa-design", "general"]);
    assert_eq!(
        s.pushed(&Push::ChannelJoined(channel("random", None, 1))),
        Some(w())
    );
    assert_eq!(names(&s), ["aaa-design", "general", "random"]);

    // Details say how the person sees it now; never add one.
    let mut slow = channel("general", None, 0);
    slow.slowmode_seconds = 30;
    let details = |c: Channel| {
        Ok(Reply::Conversation(ConversationReply::Details(Box::new(
            ChannelDetails {
                channel: c,
                created_by_name: String::new(),
                can_manage: false,
                everyone: true,
                members: Vec::new(),
                next_post_at_ms: None,
            },
        ))))
    };
    assert_eq!(s.replied(4, &details(slow)), Some(w()));
    let unjoined = Channel {
        joined: false,
        ..channel("browsed", None, 9)
    };
    assert_eq!(s.replied(5, &details(unjoined)), None, "not listed");
    assert_eq!(
        s.get(w())
            .and_then(|l| l.channel(test_id("general")))
            .map(|c| c.slowmode_seconds),
        Some(30)
    );

    // Archived while a fetch was on its way: still gone when it lands.
    s.asked(w(), 6);
    let gone = ChannelGone {
        workspace: w(),
        channel: test_id("random"),
    };
    assert_eq!(s.pushed(&Push::ChannelArchived(gone)), Some(w()));
    let stale = list(
        Vec::new(),
        vec![channel("general", None, 0), channel("random", None, 1)],
    );
    s.replied(
        6,
        &Ok(Reply::Conversation(ConversationReply::Channels(stale))),
    );
    assert_eq!(names(&s), ["general"]);
}
