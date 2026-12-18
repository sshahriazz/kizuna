//! Workspaces, invites and channels on the simulation (slices 4.1, 4.2,
//! 5.1).

use kizuna_client_core::backend::{
    ChannelKind, ChannelList, ConversationCommand, ConversationReply, DirectoryReply, Invite,
    Reply, SignedOutReason, Workspace, WorkspaceVisibility, channels, invite_defaults,
};
use kizuna_client_engine::Topic;

use super::*;

/// Slice 4.2: an invite accepted, then one made and listed; the
/// workspace joined is in the list at once.
#[test]
fn invites_are_accepted_made_and_listed() {
    let garden = Workspace {
        id: Id::parse("0192e0a0-0000-7000-8000-00000000000a").unwrap(),
        slug: "garden".into(),
        name: "Garden".into(),
        kind: WorkspaceKind::Team,
        owner_id: person("someone"),
        default_channel: None,
        member_count: 3,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
        about: kizuna_client_core::backend::WorkspaceAbout::default(),
    };
    let mut backend = MockBackend::connected();
    backend.add_invite_to(
        garden.clone(),
        Invite {
            code: "8XK2PQ7M4D9R".into(),
            workspace_id: garden.id,
            created_by: person("someone"),
            created_by_name: "Grace".into(),
            uses: 0,
            max_uses: None,
            expires_at_ms: None,
            created_at_ms: 1,
            revoked: false,
        },
    );
    let mut h = Host::start(Box::new(backend), Mode::Sample);
    let joined = h.ask(Intent::AcceptInvite {
        code: "https://chat.example.org/invite/8XK2-PQ7M-4D9R".into(),
    });
    h.wait(300);
    assert!(matches!(
        h.replied(joined),
        Some(Ok(Reply::Directory(DirectoryReply::Joined(w)))) if w.name == "Garden"
    ));
    assert!(h.heard(Topic::Workspaces) > 0);
    let names: Vec<String> = h
        .workspaces()
        .list()
        .iter()
        .map(|w| w.name.clone())
        .collect();
    assert_eq!(names, ["Garden"]);

    // The defaults are offered choices; made, then listed.
    let (expires, uses) = invite_defaults(WorkspaceKind::Team);
    h.handle(Intent::CreateWorkspace {
        name: "Mine".into(),
        kind: WorkspaceKind::Team,
    });
    h.wait(300);
    let mine = h.workspaces().list()[1].id;
    let invited = h.ask(Intent::CreateInvite {
        workspace: mine,
        expires_in_s: expires,
        max_uses: uses,
    });
    h.wait(300);
    let code = match h.replied(invited) {
        Some(Ok(Reply::Directory(DirectoryReply::Invite(i)))) => i.code.clone(),
        other => panic!("an invite: {other:?}"),
    };
    let listed = h.ask(Intent::FetchInvites { workspace: mine });
    h.wait(300);
    assert!(matches!(
        h.replied(listed),
        Some(Ok(Reply::Directory(DirectoryReply::Invites(list)))) if list[0].code == code
    ));
}

/// Slice 5.1: a team's channels fetched; one made here appears once, at
/// the end; a refusal in the server's words; not a member, kept per
/// workspace.
#[test]
fn a_team_s_channels_are_fetched_and_made() {
    let mut h = sample_connected();
    let team = made(&mut h, "Acme", WorkspaceKind::Team);
    h.forget();
    h.handle(Intent::FetchChannels { workspace: team });
    assert!(h.channels().fetching(team));
    h.wait(20);
    assert!(h.heard(Topic::Channels(team)) > 0);
    assert_eq!(channel_names(&h, team), ["general", "random"]);
    let l = h.channels().get(team).unwrap();
    assert_eq!(
        (
            l.channel_list,
            (l.may_create_channels, l.may_create_categories)
        ),
        (ChannelList::Joined, (true, true))
    );

    let id = h.ask(Intent::CreateChannel {
        workspace: team,
        name: "plan-2027".into(),
        kind: ChannelKind::Text,
        category: None,
        topic: "Next year".into(),
        private: false,
        members: Vec::new(),
    });
    h.wait(20);
    assert!(matches!(
        h.replied(id),
        Some(Ok(Reply::Conversation(ConversationReply::ChannelCreated(c)))) if c.topic == "Next year"
    ));
    assert_eq!(channel_names(&h, team), ["general", "random", "plan-2027"]);
    // Fetched again: still once.
    h.handle(Intent::FetchChannels { workspace: team });
    h.wait(20);
    assert_eq!(channel_names(&h, team), ["general", "random", "plan-2027"]);

    // Refused in the server's words; nothing changes.
    let again = h.ask(Intent::CreateChannel {
        workspace: team,
        name: "plan-2027".into(),
        kind: ChannelKind::Text,
        category: None,
        topic: String::new(),
        private: false,
        members: Vec::new(),
    });
    h.wait(20);
    let Some(Err(refused)) = h.replied(again) else {
        panic!("refused")
    };
    assert_eq!(
        coded(refused),
        Some((ErrorCode::Invalid, channels::channel_taken("plan-2027")))
    );
    assert_eq!(channel_names(&h, team).len(), 3);

    // Not a member: the reason, kept per workspace.
    let elsewhere = Id::from_u128(0xe15e);
    h.handle(Intent::FetchChannels {
        workspace: elsewhere,
    });
    h.wait(20);
    assert_eq!(h.channels().error(elsewhere), Some(channels::NOT_A_MEMBER));
    assert!(h.channels().loaded(team));
}

/// Slice 5.1: a community's categories in order, and a new one last with
/// its channel.
#[test]
fn a_community_s_categories_come_in_order() {
    let mut h = sample_connected();
    let club = made(&mut h, "Book club", WorkspaceKind::Community);
    assert_eq!(
        h.workspaces().get(club).map(|w| w.visibility),
        Some(WorkspaceVisibility::Public)
    );
    h.handle(Intent::FetchChannels { workspace: club });
    h.wait(20);
    h.forget();
    let id = h.ask(Intent::CreateCategory {
        workspace: club,
        name: "Projects".into(),
    });
    h.wait(20);
    let projects = match h.replied(id) {
        Some(Ok(Reply::Conversation(ConversationReply::CategoryCreated(c)))) => c.id,
        other => panic!("a category: {other:?}"),
    };
    h.handle(Intent::CreateChannel {
        workspace: club,
        name: "roadmap".into(),
        kind: ChannelKind::Text,
        category: Some(projects),
        topic: String::new(),
        private: false,
        members: Vec::new(),
    });
    // Replies that land in one poll are one `Channels` topic; apart, each
    // change is heard.
    h.wait(20);
    h.handle(Intent::CreateChannel {
        workspace: club,
        name: "lobby".into(),
        kind: ChannelKind::Text,
        category: None,
        topic: String::new(),
        private: false,
        members: Vec::new(),
    });
    h.wait(20);
    let sections: Vec<(Option<String>, Vec<String>)> = h
        .channels()
        .get(club)
        .unwrap()
        .sections()
        .into_iter()
        .map(|(cat, chans)| {
            (
                cat.map(|c| c.name.clone()),
                chans.iter().map(|c| c.name.clone()).collect(),
            )
        })
        .collect();
    let want: Vec<(Option<String>, Vec<String>)> = vec![
        (None, vec!["lobby".into()]),
        (
            Some("Information".into()),
            vec!["rules".into(), "announcements".into()],
        ),
        // Its moderators' private channel, which its owner (an Admin)
        // sees.
        (
            Some("Text channels".into()),
            vec!["general".into(), "moderators".into()],
        ),
        (Some("Projects".into()), vec!["roadmap".into()]),
    ];
    assert_eq!(sections, want);
    assert_eq!(
        h.heard(Topic::Channels(club)),
        3,
        "the category and both channels"
    );
}

/// Slice 5.1: every workspace opened is fetched again when a signed-in
/// connection opens; signing out forgets them all, and says so for each.
#[test]
fn channels_are_fetched_again_on_welcome_and_forgotten_on_sign_out() {
    let (mut h, wire) = signed_in_live();
    let team = made(&mut h, "Acme", WorkspaceKind::Team);
    let club = made(&mut h, "Club", WorkspaceKind::Community);
    for w in [team, club] {
        h.handle(Intent::FetchChannels { workspace: w });
    }
    h.wait(20);
    let fetches = |wire: &Wire| {
        wire.sent()
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    Command::Conversation(ConversationCommand::FetchChannels { .. })
                )
            })
            .count()
    };
    assert_eq!(fetches(&wire), 2);

    wire.inject([Event::Welcome(welcome(true))]);
    h.poll();
    assert_eq!(fetches(&wire), 4, "both again");
    assert!(h.channels().fetching(team));
    h.wait(20);
    assert_eq!(channel_names(&h, team), ["general", "random"]);

    h.forget();
    wire.inject([Event::SignedOut(SignedOutReason::Revoked)]);
    h.poll();
    for w in [team, club] {
        assert!(h.heard(Topic::Channels(w)) > 0);
        assert!(!h.channels().loaded(w));
    }
    assert_eq!(h.channels().workspaces().count(), 0);
}
