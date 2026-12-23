//! Channels and categories (slice 5.1).

use kizuna_contract_conversation as conversation;

use super::*;
use crate::backend::{ChannelList, Invite, WorkspaceVisibility};

/// Slice 5.1: a team is Slack-shaped: #general and #random, no
/// categories; its owner creates channels, checked as the server does.
#[test]
fn a_team_starts_with_general_and_random_and_makes_channels() {
    let mut b = MockBackend::connected();
    let team = make(&mut b, "Acme", WorkspaceKind::Team);
    assert_eq!(team.visibility, WorkspaceVisibility::Private);
    let list = fetch(&mut b, team.id);
    assert_eq!(names(&list), ["general", "random"]);
    assert!(list.categories.is_empty());
    assert_eq!(list.channel_list, ChannelList::Joined);
    assert!(list.may_create_channels && list.may_create_categories);
    assert!(
        list.channels
            .iter()
            .all(|c| c.can_post && c.member_count == 1)
    );
    // The workspace opens on its #general.
    assert_eq!(
        team.default_channel.as_ref().map(|c| c.id),
        list.channel_named("general").map(|c| c.id)
    );

    // Made at the end; once only.
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(made))) =
        answer(&mut b, text(team.id, " plan-2027 ", None))
    else {
        panic!("made")
    };
    assert_eq!((made.name.as_str(), made.position), ("plan-2027", 2));
    assert_eq!(made.created_by, Some(crate::mock::ME_ID));
    assert_eq!(
        answer(&mut b, text(team.id, "plan-2027", None)),
        refused(
            ErrorCode::Invalid,
            &conversation::channel_taken("plan-2027")
        )
    );
    assert_eq!(
        answer(&mut b, text(team.id, "Plan 2027", None)),
        refused(
            ErrorCode::Invalid,
            "Use lowercase letters, digits and hyphens only (no spaces)."
        )
    );
    assert_eq!(
        answer(&mut b, text(team.id, "x", Some(foreign_id(9)))),
        refused(
            ErrorCode::NotFound,
            crate::backend::channels::NO_SUCH_CATEGORY
        )
    );
    // The kinds the server creates: an announcement channel is its maker's
    // to post in, too.
    let news = with(team.id, "news", ChannelKind::Announcement, false, "");
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(news))) = answer(&mut b, news)
    else {
        panic!("an announcement channel")
    };
    assert_eq!(
        (news.kind, news.can_post),
        (ChannelKind::Announcement, true)
    );
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(forum))) = answer(
        &mut b,
        with(team.id, "ideas", ChannelKind::Forum, false, ""),
    ) else {
        panic!("a forum")
    };
    assert_eq!(forum.kind, ChannelKind::Forum);
    // A private channel: its maker's alone (C32: as the server).
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(secret))) = answer(
        &mut b,
        with(team.id, "secret", ChannelKind::Text, true, " "),
    ) else {
        panic!("a private channel")
    };
    assert_eq!(
        (
            secret.is_private,
            secret.member_count,
            secret.topic.as_str()
        ),
        (true, 1, "")
    );
    let topic = "a".repeat(conversation::TOPIC_MAX + 1);
    let long = with(team.id, "long", ChannelKind::Text, false, &topic);
    assert_eq!(
        answer(&mut b, long),
        refused(ErrorCode::Invalid, crate::backend::channels::TOPIC_TOO_LONG)
    );
    assert_eq!(
        names(&fetch(&mut b, team.id)),
        ["general", "random", "plan-2027", "news", "ideas", "secret"]
    );

    // Not a member: nothing.
    assert_eq!(
        answer(
            &mut b,
            Command::Conversation(ConversationCommand::FetchChannels {
                workspace: foreign_id(8)
            })
        ),
        refused(ErrorCode::Forbidden, conversation::NOT_A_MEMBER)
    );
    assert_eq!(
        answer(&mut b, text(foreign_id(8), "hi", None)),
        refused(ErrorCode::Forbidden, conversation::NOT_A_MEMBER)
    );
}

/// Slice 5.1: a community is Discord-shaped: Information (#rules,
/// #announcements) and Text channels (#general, and #moderators, private,
/// which its Admins see); categories are unique whatever their case, and
/// new ones go last.
#[test]
fn a_community_starts_with_its_categories_and_makes_more() {
    let mut b = MockBackend::connected();
    let club = make(&mut b, "Book club", WorkspaceKind::Community);
    assert_eq!(club.visibility, WorkspaceVisibility::Public);
    let list = fetch(&mut b, club.id);
    assert_eq!(list.channel_list, ChannelList::All);
    let sections: Vec<(Option<&str>, Vec<&str>)> = list
        .sections()
        .into_iter()
        .map(|(cat, chans)| {
            (
                cat.map(|c| c.name.as_str()),
                chans.iter().map(|c| c.name.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        sections,
        [
            (Some("Information"), vec!["rules", "announcements"]),
            (Some("Text channels"), vec!["general", "moderators"]),
        ]
    );
    let moderators = list.channel_named("moderators").expect("its moderators'");
    assert!(moderators.is_private);
    assert!(
        list.channels.iter().all(|c| c.can_post),
        "the owner posts everywhere"
    );

    let Ok(Reply::Conversation(ConversationReply::CategoryCreated(projects))) = answer(
        &mut b,
        Command::Conversation(ConversationCommand::CreateCategory {
            workspace: club.id,
            name: "  Projects ".into(),
        }),
    ) else {
        panic!("made")
    };
    assert_eq!((projects.name.as_str(), projects.position), ("Projects", 2));
    assert_eq!(
        answer(
            &mut b,
            Command::Conversation(ConversationCommand::CreateCategory {
                workspace: club.id,
                name: "PROJECTS".into(),
            })
        ),
        refused(
            ErrorCode::Invalid,
            &conversation::category_taken("PROJECTS")
        ),
        "in the words asked"
    );
    assert_eq!(
        answer(
            &mut b,
            Command::Conversation(ConversationCommand::CreateCategory {
                workspace: club.id,
                name: " ".into(),
            })
        ),
        refused(ErrorCode::Invalid, "Give the category a name.")
    );
    // In a category, at its end; uncategorised, before every category.
    let info = list.categories[0].id;
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(faq))) =
        answer(&mut b, text(club.id, "faq", Some(info)))
    else {
        panic!("made")
    };
    assert_eq!(faq.position, 2);
    answer(&mut b, text(club.id, "lobby", None)).unwrap();
    answer(&mut b, text(club.id, "plans", Some(projects.id))).unwrap();
    let list = fetch(&mut b, club.id);
    assert_eq!(
        names(&list),
        [
            "lobby",
            "rules",
            "announcements",
            "faq",
            "general",
            "moderators",
            "plans"
        ]
    );
}

/// Slice 5.1: in someone else's community the mock person holds the
/// base role: no creating, and #rules and #announcements aren't theirs
/// to post in; in someone else's team they may create channels.
#[test]
fn a_member_sees_what_the_base_role_may_do() {
    let mut b = MockBackend::connected();
    let mine = make(&mut b, "Mine", WorkspaceKind::Team);
    let invite = |code: &str, workspace: &Workspace| Invite {
        code: code.into(),
        workspace_id: workspace.id,
        created_by: crate::mock::person_id("someone"),
        created_by_name: "Grace".into(),
        uses: 0,
        max_uses: None,
        expires_at_ms: None,
        created_at_ms: 1,
        revoked: false,
    };
    let theirs = |kind: WorkspaceKind, n: u32| Workspace {
        id: foreign_id(n),
        owner_id: crate::mock::person_id("someone"),
        kind,
        member_count: 4,
        default_channel: None,
        ..mine.clone()
    };
    let community = theirs(WorkspaceKind::Community, 3);
    assert_ne!(community.id, mine.id);
    b.add_invite_to(community.clone(), invite("8XK2PQ7M4D9R", &community));
    assert_eq!(
        answer(
            &mut b,
            Command::Conversation(ConversationCommand::FetchChannels {
                workspace: community.id
            })
        ),
        refused(ErrorCode::Forbidden, conversation::NOT_A_MEMBER),
        "not before joining"
    );
    answer(
        &mut b,
        Command::Directory(DirectoryCommand::AcceptInvite {
            code: "8XK2PQ7M4D9R".into(),
        }),
    )
    .unwrap();
    let list = fetch(&mut b, community.id);
    assert!(!list.may_create_channels && !list.may_create_categories);
    // #moderators isn't the base role's to see.
    let posts: Vec<(&str, bool, u32)> = list
        .channels
        .iter()
        .map(|c| (c.name.as_str(), c.can_post, c.member_count))
        .collect();
    assert_eq!(
        posts,
        [
            ("rules", false, 5),
            ("announcements", false, 5),
            ("general", true, 5)
        ]
    );
    assert_eq!(
        answer(&mut b, text(community.id, "mine", None)),
        refused(ErrorCode::Forbidden, conversation::NO_CHANNELS)
    );
    assert_eq!(
        answer(
            &mut b,
            Command::Conversation(ConversationCommand::CreateCategory {
                workspace: community.id,
                name: "Mine".into(),
            })
        ),
        refused(ErrorCode::Forbidden, conversation::NO_CATEGORIES)
    );

    let team = theirs(WorkspaceKind::Team, 4);
    assert_ne!(team.id, mine.id);
    b.add_invite_to(team.clone(), invite("3RTY0000EXPD", &team));
    answer(
        &mut b,
        Command::Directory(DirectoryCommand::AcceptInvite {
            code: "3RTY0000EXPD".into(),
        }),
    )
    .unwrap();
    let list = fetch(&mut b, team.id);
    assert!(list.may_create_channels && !list.may_create_categories);
    assert!(answer(&mut b, text(team.id, "mine", None)).is_ok());
}
