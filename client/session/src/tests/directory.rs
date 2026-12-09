//! Workspaces, invites and channels through the session (slices 4.1,
//! 4.2, 5.1).

use super::*;

/// Slice 4.2: an invite made, listed and accepted through the session; the
/// workspace joined is in the list at once.
#[gpui::test]
fn invites_go_through_the_session(cx: &mut TestAppContext) {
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
    };
    let session = cx.update(|cx| {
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
        init(Box::new(backend), cx)
    });
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = heard.clone();
    let _sub = cx.update(|cx| {
        cx.subscribe(&session, move |_, e: &SessionEvent, _| {
            seen.borrow_mut().push(e.clone())
        })
    });
    let id = session
        .update(cx, |s, cx| s.accept_invite(GARDEN, cx))
        .expect("sent");
    wait(cx, 300);
    assert!(heard.borrow().iter().any(|e| matches!(
        e,
        SessionEvent::Reply(got, Ok(Reply::Directory(DirectoryReply::Joined(w))))
            if *got == id && w.name == "Garden"
    )));
    assert!(heard.borrow().contains(&SessionEvent::Workspaces));
    let names: Vec<String> = session.read_with(cx, |s, _| {
        s.workspaces()
            .list()
            .iter()
            .map(|w| w.name.clone())
            .collect()
    });
    assert_eq!(names, ["Garden"]);

    // The defaults are offered choices; made, then listed.
    let (expires, uses) = invite_defaults(WorkspaceKind::Team);
    session.update(cx, |s, cx| {
        s.create_workspace("Mine", WorkspaceKind::Team, cx)
    });
    wait(cx, 300);
    let mine = session.read_with(cx, |s, _| s.workspaces().list()[1].id);
    let made = session
        .update(cx, |s, cx| s.create_invite(mine, expires, uses, cx))
        .expect("sent");
    wait(cx, 300);
    let code = heard.borrow().iter().find_map(|e| match e {
        SessionEvent::Reply(got, Ok(Reply::Directory(DirectoryReply::Invite(i))))
            if *got == made =>
        {
            Some(i.code.clone())
        }
        _ => None,
    });
    let code = code.expect("an invite");
    let listed = session
        .update(cx, |s, cx| s.fetch_invites(mine, cx))
        .expect("sent");
    wait(cx, 300);
    assert!(heard.borrow().iter().any(|e| matches!(
        e,
        SessionEvent::Reply(got, Ok(Reply::Directory(DirectoryReply::Invites(list))))
            if *got == listed && list[0].code == code
    )));

    // The simulation has no server to preview at, nor links to share.
    let preview = session.read_with(cx, |s, cx| s.preview_invite("8XK2-PQ7M-4D9R", cx));
    let failed = cx.foreground_executor().block_on(preview).unwrap_err();
    assert_eq!(failed.code, Some(InviteErrorCode::Unavailable));
    assert_eq!(session.read_with(cx, |s, _| s.invite_link(&code)), None);
}

/// Slice 5.1: a team's channels fetched through the session; one made here
/// appears once, at the end.
#[gpui::test]
fn a_team_s_channels_go_through_the_session(cx: &mut TestAppContext) {
    let session = connected_mock(cx);
    let team = made(&session, "Acme", WorkspaceKind::Team, cx);
    let (heard, _sub) = listen(&session, cx);
    session.update(cx, |s, cx| s.fetch_channels(team, cx));
    assert!(session.read_with(cx, |s, _| s.channels().fetching(team)));
    wait(cx, 20);
    assert!(
        heard
            .borrow()
            .contains(&SessionEvent::Channels { workspace: team })
    );
    assert_eq!(channel_names(&session, team, cx), ["general", "random"]);
    let (list, may) = session.read_with(cx, |s, _| {
        let l = s.channels().get(team).unwrap();
        (
            l.channel_list,
            (l.may_create_channels, l.may_create_categories),
        )
    });
    assert_eq!((list, may), (ChannelList::Joined, (true, true)));

    let id = session
        .update(cx, |s, cx| {
            s.create_channel(team, "plan-2027", None, "Next year", cx)
        })
        .expect("sent");
    wait(cx, 20);
    assert!(heard.borrow().iter().any(|e| matches!(
        e,
        SessionEvent::Reply(got, Ok(Reply::Conversation(ConversationReply::ChannelCreated(c))))
            if *got == id && c.topic == "Next year"
    )));
    assert_eq!(
        channel_names(&session, team, cx),
        ["general", "random", "plan-2027"]
    );
    // Fetched again: still once.
    session.update(cx, |s, cx| s.fetch_channels(team, cx));
    wait(cx, 20);
    assert_eq!(
        channel_names(&session, team, cx),
        ["general", "random", "plan-2027"]
    );

    // Refused in the server's words; nothing changes.
    let again = session
        .update(cx, |s, cx| {
            s.create_channel(team, "plan-2027", None, "", cx)
        })
        .expect("sent");
    wait(cx, 20);
    assert!(heard.borrow().iter().any(|e| matches!(
        e,
        SessionEvent::Reply(got, Err(e)) if *got == again
            && coded(e) == Some((ErrorCode::Invalid, channels::channel_taken("plan-2027")))
    )));
    assert_eq!(channel_names(&session, team, cx).len(), 3);

    // Not a member: the reason, kept per workspace.
    session.update(cx, |s, cx| s.fetch_channels(Id::from_u128(0xe15e), cx));
    wait(cx, 20);
    assert_eq!(
        session.read_with(cx, |s, _| s
            .channels()
            .error(Id::from_u128(0xe15e))
            .map(str::to_owned)),
        Some(channels::NOT_A_MEMBER.to_owned())
    );
    assert!(session.read_with(cx, |s, _| s.channels().loaded(team)));
}

/// Slice 5.1: a community's categories in order, and a new one last with
/// its channel.
#[gpui::test]
fn a_community_s_categories_come_in_order(cx: &mut TestAppContext) {
    let session = connected_mock(cx);
    let club = made(&session, "Book club", WorkspaceKind::Community, cx);
    let visibility = session.read_with(cx, |s, _| s.workspaces().get(club).map(|w| w.visibility));
    assert_eq!(visibility, Some(WorkspaceVisibility::Public));
    session.update(cx, |s, cx| s.fetch_channels(club, cx));
    wait(cx, 20);
    let (heard, _sub) = listen(&session, cx);
    let id = session
        .update(cx, |s, cx| s.create_category(club, "Projects", cx))
        .expect("sent");
    wait(cx, 20);
    let projects = heard.borrow().iter().find_map(|e| match e {
        SessionEvent::Reply(
            got,
            Ok(Reply::Conversation(ConversationReply::CategoryCreated(c))),
        ) if *got == id => Some(c.id),
        _ => None,
    });
    let projects = projects.expect("a category");
    session.update(cx, |s, cx| {
        s.create_channel(club, "roadmap", Some(projects), "", cx)
    });
    // Replies that land in one poll are one `Channels` topic; apart, each
    // change is heard.
    wait(cx, 20);
    session.update(cx, |s, cx| s.create_channel(club, "lobby", None, "", cx));
    wait(cx, 20);
    let sections: Vec<(Option<String>, Vec<String>)> = session.read_with(cx, |s, _| {
        s.channels()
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
            .collect()
    });
    let want: Vec<(Option<String>, Vec<String>)> = vec![
        (None, vec!["lobby".into()]),
        (
            Some("Information".into()),
            vec!["rules".into(), "announcements".into()],
        ),
        (Some("Text channels".into()), vec!["general".into()]),
        (Some("Projects".into()), vec!["roadmap".into()]),
    ];
    assert_eq!(sections, want);
    assert_eq!(
        heard
            .borrow()
            .iter()
            .filter(|e| **e == SessionEvent::Channels { workspace: club })
            .count(),
        3,
        "the category and both channels"
    );
}

/// Slice 5.1: every workspace opened is fetched again when a signed-in
/// connection opens; signing out forgets them all, and says so for each.
#[gpui::test]
fn channels_are_fetched_again_on_welcome_and_forgotten_on_sign_out(cx: &mut TestAppContext) {
    let (session, inject, sent) = signed_in(cx);
    let team = made(&session, "Acme", WorkspaceKind::Team, cx);
    let club = made(&session, "Club", WorkspaceKind::Community, cx);
    for w in [team, club] {
        session.update(cx, |s, cx| s.fetch_channels(w, cx));
    }
    wait(cx, 20);
    let fetches = |sent: &std::rc::Rc<std::cell::RefCell<Vec<Command>>>| {
        sent.borrow()
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    Command::Conversation(ConversationCommand::FetchChannels { .. })
                )
            })
            .count()
    };
    assert_eq!(fetches(&sent), 2);

    inject.borrow_mut().push(Event::Welcome(ServerInfo {
        server_version: "1".into(),
        protocol: 1,
        min_client_version: "0".into(),
        heartbeat_interval: Duration::from_secs(25),
        session_id: "s".into(),
        principal_id: Some(Id::parse("00000000-0000-7000-8000-000000000001").unwrap()),
    }));
    session.update(cx, |s, cx| s.retry_now(cx));
    assert_eq!(fetches(&sent), 4, "both again");
    assert!(session.read_with(cx, |s, _| s.channels().fetching(team)));
    wait(cx, 20);
    assert_eq!(channel_names(&session, team, cx), ["general", "random"]);

    let (heard, _sub) = listen(&session, cx);
    inject
        .borrow_mut()
        .push(Event::SignedOut(SignedOutReason::Revoked));
    session.update(cx, |s, cx| s.retry_now(cx));
    for w in [team, club] {
        assert!(
            heard
                .borrow()
                .contains(&SessionEvent::Channels { workspace: w })
        );
        assert!(!session.read_with(cx, |s, _| s.channels().loaded(w)));
    }
    assert_eq!(
        session.read_with(cx, |s, _| s.channels().workspaces().count()),
        0
    );
}
