use std::time::Duration;

use gpui::TestAppContext;
use kizuna_client_core::backend::Command;
use kizuna_ui_kit::screen::{self, ScreenState};

use super::*;

fn start(cx: &mut TestAppContext) -> Entity<Session> {
    cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        init_mock(cx)
    })
}

fn wait(cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

fn said(session: &Entity<Session>, cx: &mut TestAppContext) -> Option<String> {
    session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()))
}

fn post() -> Command {
    Command::Post {
        conversation: "design".into(),
        text: "hi".into(),
    }
}

/// It connects by itself; screens show content throughout (what was saved
/// while connecting), and nothing is announced at start.
#[gpui::test]
fn it_connects_at_start(cx: &mut TestAppContext) {
    let session = start(cx);
    assert_eq!(session.read_with(cx, |s, _| s.status()), Status::Connecting);
    wait(cx, 300);
    assert!(session.read_with(cx, |s, _| s.status().is_connected()));
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Populated);
    assert_eq!(said(&session, cx), None);
}

/// Offline: screens show the offline banner, screen readers hear it, posts
/// wait; back online, they go out and that is announced too.
#[gpui::test]
fn offline_and_back(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Offline), cx)
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Offline);
    assert!(said(&session, cx).unwrap().starts_with("You're offline."));

    let id = session.update(cx, |s, cx| s.send(post(), cx));
    assert_eq!(session.read_with(cx, |s, _| s.waiting()), 1);

    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Normal), cx)
    });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|cx| screen::state(cx)),
        ScreenState::Reconnecting,
        "connecting again after being down"
    );
    let replies = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let heard = replies.clone();
    let _sub = cx.update(|cx| {
        cx.subscribe(&session, move |_, e: &SessionEvent, _| {
            heard.borrow_mut().push(e.clone())
        })
    });
    wait(cx, 300);
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Populated);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Connected again. Sending 1 waiting message.")
    );
    wait(cx, 12);
    assert!(
        replies
            .borrow()
            .contains(&SessionEvent::Reply(id, Ok(Reply::Posted { seq: 1001 })))
    );
    assert_eq!(session.read_with(cx, |s, _| s.unanswered()), 0);
}

/// A server restart: reconnecting (announced once), backing off, then back.
#[gpui::test]
fn a_server_restart(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    session.update(cx, |s, cx| s.simulate(Simulation::RestartServer, cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Reconnecting);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Lost the connection to the server. Reconnecting…")
    );
    wait(cx, 1000);
    let status = session.read_with(cx, |s, _| s.status());
    assert_eq!(status_label(status), "Reconnecting (try 2)…");
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Lost the connection to the server. Reconnecting…"),
        "said once, not per attempt"
    );
    wait(cx, 2000);
    assert!(session.read_with(cx, |s, _| s.status().is_connected()));
    assert_eq!(said(&session, cx).as_deref(), Some("Connected again."));
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Populated);
}

/// Developer → Screen state wins over the connection until "Follow the
/// connection".
#[gpui::test]
fn a_forced_state_wins_until_released(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    cx.update(|cx| screen::set_state(ScreenState::Empty, cx));
    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Offline), cx)
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Empty);
    cx.update(screen::follow_connection);
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Offline);
}

/// The same words can be said twice (a second failure).
#[gpui::test]
fn announcements_count(cx: &mut TestAppContext) {
    let session = start(cx);
    session.update(cx, |s, cx| s.announce("Couldn't send.", true, cx));
    session.update(cx, |s, cx| s.announce("Couldn't send.", true, cx));
    let a = session
        .read_with(cx, |s, _| s.announcement().cloned())
        .unwrap();
    assert_eq!((a.serial, a.urgent), (2, true));
}

/// Refused for going too fast: screen readers hear it once, and the
/// countdown runs until commands may go again.
#[gpui::test]
fn going_too_fast_says_slow_down_and_counts_down(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    assert!(session.update(cx, |s, cx| s.simulate(Simulation::RateLimit, cx)));
    let id = session.update(cx, |s, cx| s.send(post(), cx));
    let replies = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = replies.clone();
    let _sub = cx.update(|cx| {
        cx.subscribe(&session, move |_, event: &SessionEvent, _| {
            seen.borrow_mut().push(event.clone());
        })
    });
    wait(cx, 20);
    assert!(matches!(
        replies.borrow().as_slice(),
        [SessionEvent::Reply(got, Err(BackendError::RateLimited { .. }))] if *got == id
    ));
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Slow down. You can send again in 5 seconds.")
    );
    let left = |cx: &mut TestAppContext| {
        session.read_with(cx, |s, cx| s.slow_down(cx.background_executor().now()))
    };
    assert_eq!(left(cx).map(seconds), Some(5));

    // A second refusal while slowed isn't announced again.
    session.update(cx, |s, cx| s.send(post(), cx));
    wait(cx, 20);
    let serial = session.read_with(cx, |s, _| s.announcement().map(|a| a.serial));
    assert_eq!(serial, Some(1));

    wait(cx, 2000);
    assert_eq!(left(cx).map(seconds), Some(3));
    wait(cx, 3000);
    assert_eq!(left(cx), None);
}

#[test]
fn countdowns_round_up() {
    assert_eq!(seconds(Duration::from_millis(4001)), 5);
    assert_eq!(seconds(Duration::from_secs(4)), 4);
    assert_eq!(seconds(Duration::ZERO), 0);
}

/// Slice 4.2: an invite made, listed and accepted through the session; the
/// workspace joined is in the list at once.
#[gpui::test]
fn invites_go_through_the_session(cx: &mut TestAppContext) {
    let garden = Workspace {
        id: "0192e0a0-0000-7000-8000-00000000000a".into(),
        slug: "garden".into(),
        name: "Garden".into(),
        kind: WorkspaceKind::Team,
        owner_id: "someone".into(),
        default_channel: None,
        member_count: 3,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
    };
    let session = cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        let mut backend = MockBackend::connected();
        backend.add_invite_to(
            garden.clone(),
            Invite {
                code: "8XK2PQ7M4D9R".into(),
                workspace_id: garden.id.clone(),
                created_by: "someone".into(),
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
    let id = session.update(cx, |s, cx| {
        s.accept_invite("https://chat.example.org/invite/8XK2-PQ7M-4D9R", cx)
    });
    wait(cx, 300);
    assert!(heard.borrow().iter().any(|e| matches!(
        e,
        SessionEvent::Reply(got, Ok(Reply::Joined(w))) if *got == id && w.name == "Garden"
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
    let mine = session.read_with(cx, |s, _| s.workspaces().list()[1].id.clone());
    let made = session.update(cx, |s, cx| s.create_invite(mine.clone(), expires, uses, cx));
    wait(cx, 300);
    let code = heard.borrow().iter().find_map(|e| match e {
        SessionEvent::Reply(got, Ok(Reply::Invite(i))) if *got == made => Some(i.code.clone()),
        _ => None,
    });
    let code = code.expect("an invite");
    let listed = session.update(cx, |s, cx| s.fetch_invites(mine, cx));
    wait(cx, 300);
    assert!(heard.borrow().iter().any(|e| matches!(
        e,
        SessionEvent::Reply(got, Ok(Reply::Invites(list))) if *got == listed && list[0].code == code
    )));

    // The simulation has no server to preview at, nor links to share.
    let preview = session.read_with(cx, |s, cx| s.preview_invite("8XK2-PQ7M-4D9R", cx));
    let failed = cx.foreground_executor().block_on(preview).unwrap_err();
    assert_eq!(failed.code, Some(InviteErrorCode::Unavailable));
    assert_eq!(session.read_with(cx, |s, _| s.invite_link(&code)), None);
}

/// Everything the session told views, from now on.
fn listen(
    session: &Entity<Session>,
    cx: &mut TestAppContext,
) -> (
    std::rc::Rc<std::cell::RefCell<Vec<SessionEvent>>>,
    gpui::Subscription,
) {
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = heard.clone();
    let sub = cx.update(|cx| {
        cx.subscribe(session, move |_, e: &SessionEvent, _| {
            seen.borrow_mut().push(e.clone());
        })
    });
    (heard, sub)
}

fn connected_mock(cx: &mut TestAppContext) -> Entity<Session> {
    cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        init(Box::new(MockBackend::connected()), cx)
    })
}

/// The workspace made through the session.
fn made(
    session: &Entity<Session>,
    name: &str,
    kind: WorkspaceKind,
    cx: &mut TestAppContext,
) -> String {
    let (heard, _sub) = listen(session, cx);
    let id = session.update(cx, |s, cx| s.create_workspace(name, kind, cx));
    wait(cx, 20);
    let made = heard.borrow().iter().find_map(|e| match e {
        SessionEvent::Reply(got, Ok(Reply::WorkspaceCreated(w))) if *got == id => {
            Some(w.id.clone())
        }
        _ => None,
    });
    made.expect("made")
}

fn channel_names(
    session: &Entity<Session>,
    workspace: &str,
    cx: &mut TestAppContext,
) -> Vec<String> {
    session.read_with(cx, |s, _| {
        s.channels()
            .get(workspace)
            .map(|l| l.channels.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default()
    })
}

/// Slice 5.1: a team's channels fetched through the session; one made here
/// appears once, at the end.
#[gpui::test]
fn a_team_s_channels_go_through_the_session(cx: &mut TestAppContext) {
    let session = connected_mock(cx);
    let team = made(&session, "Acme", WorkspaceKind::Team, cx);
    let (heard, _sub) = listen(&session, cx);
    session.update(cx, |s, cx| s.fetch_channels(team.clone(), cx));
    assert!(session.read_with(cx, |s, _| s.channels().fetching(&team)));
    wait(cx, 20);
    assert!(heard.borrow().contains(&SessionEvent::Channels {
        workspace: team.clone()
    }));
    assert_eq!(channel_names(&session, &team, cx), ["general", "random"]);
    let (list, may) = session.read_with(cx, |s, _| {
        let l = s.channels().get(&team).unwrap();
        (
            l.channel_list,
            (l.may_create_channels, l.may_create_categories),
        )
    });
    assert_eq!((list, may), (ChannelList::Joined, (true, true)));

    let id = session.update(cx, |s, cx| {
        s.create_channel(team.clone(), "plan-2027", None, "Next year", cx)
    });
    wait(cx, 20);
    assert!(heard.borrow().iter().any(|e| matches!(
        e,
        SessionEvent::Reply(got, Ok(Reply::ChannelCreated(c))) if *got == id && c.topic == "Next year"
    )));
    assert_eq!(
        channel_names(&session, &team, cx),
        ["general", "random", "plan-2027"]
    );
    // Fetched again: still once.
    session.update(cx, |s, cx| s.fetch_channels(team.clone(), cx));
    wait(cx, 20);
    assert_eq!(
        channel_names(&session, &team, cx),
        ["general", "random", "plan-2027"]
    );

    // Refused in the server's words; nothing changes.
    let again = session.update(cx, |s, cx| {
        s.create_channel(team.clone(), "plan-2027", None, "", cx)
    });
    wait(cx, 20);
    assert!(heard.borrow().contains(&SessionEvent::Reply(
        again,
        Err(BackendError::Server(channels::channel_taken("plan-2027")))
    )));
    assert_eq!(channel_names(&session, &team, cx).len(), 3);

    // Not a member: the reason, kept per workspace.
    session.update(cx, |s, cx| s.fetch_channels("elsewhere", cx));
    wait(cx, 20);
    assert_eq!(
        session.read_with(cx, |s, _| s
            .channels()
            .error("elsewhere")
            .map(str::to_owned)),
        Some(channels::NOT_A_MEMBER.to_owned())
    );
    assert!(session.read_with(cx, |s, _| s.channels().loaded(&team)));
}

/// Slice 5.1: a community's categories in order, and a new one last with
/// its channel.
#[gpui::test]
fn a_community_s_categories_come_in_order(cx: &mut TestAppContext) {
    let session = connected_mock(cx);
    let club = made(&session, "Book club", WorkspaceKind::Community, cx);
    let visibility = session.read_with(cx, |s, _| s.workspaces().get(&club).map(|w| w.visibility));
    assert_eq!(visibility, Some(WorkspaceVisibility::Public));
    session.update(cx, |s, cx| s.fetch_channels(club.clone(), cx));
    wait(cx, 20);
    let (heard, _sub) = listen(&session, cx);
    let id = session.update(cx, |s, cx| s.create_category(club.clone(), "Projects", cx));
    wait(cx, 20);
    let projects = heard.borrow().iter().find_map(|e| match e {
        SessionEvent::Reply(got, Ok(Reply::CategoryCreated(c))) if *got == id => Some(c.id.clone()),
        _ => None,
    });
    let projects = projects.expect("a category");
    session.update(cx, |s, cx| {
        s.create_channel(club.clone(), "roadmap", Some(projects), "", cx)
    });
    session.update(cx, |s, cx| {
        s.create_channel(club.clone(), "lobby", None, "", cx)
    });
    wait(cx, 20);
    let sections: Vec<(Option<String>, Vec<String>)> = session.read_with(cx, |s, _| {
        s.channels()
            .get(&club)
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
            .filter(|e| **e
                == SessionEvent::Channels {
                    workspace: club.clone()
                })
            .count(),
        3,
        "the category and both channels"
    );
}

/// The mock, with events a test slips in (a `Welcome`, a sign-out) and the
/// commands it was sent.
struct Injecting {
    mock: MockBackend,
    inject: std::rc::Rc<std::cell::RefCell<Vec<Event>>>,
    sent: std::rc::Rc<std::cell::RefCell<Vec<Command>>>,
}

impl Backend for Injecting {
    fn send(&mut self, command: Command, now: std::time::Instant) -> CommandId {
        self.sent.borrow_mut().push(command.clone());
        self.mock.send(command, now)
    }

    fn poll(&mut self, now: std::time::Instant) -> Vec<Event> {
        let mut events = std::mem::take(&mut *self.inject.borrow_mut());
        events.extend(self.mock.poll(now));
        events
    }

    fn next_wake(&self) -> Option<std::time::Instant> {
        self.mock.next_wake()
    }

    fn status(&self) -> Status {
        self.mock.status()
    }
}

/// Slice 5.1: every workspace opened is fetched again when a signed-in
/// connection opens; signing out forgets them all, and says so for each.
#[gpui::test]
fn channels_are_fetched_again_on_welcome_and_forgotten_on_sign_out(cx: &mut TestAppContext) {
    let inject = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sent = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let session = cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        init(
            Box::new(Injecting {
                mock: MockBackend::connected(),
                inject: inject.clone(),
                sent: sent.clone(),
            }),
            cx,
        )
    });
    let team = made(&session, "Acme", WorkspaceKind::Team, cx);
    let club = made(&session, "Club", WorkspaceKind::Community, cx);
    for w in [&team, &club] {
        session.update(cx, |s, cx| s.fetch_channels(w.clone(), cx));
    }
    wait(cx, 20);
    let fetches = |sent: &std::rc::Rc<std::cell::RefCell<Vec<Command>>>| {
        sent.borrow()
            .iter()
            .filter(|c| matches!(c, Command::FetchChannels { .. }))
            .count()
    };
    assert_eq!(fetches(&sent), 2);

    inject.borrow_mut().push(Event::Welcome(ServerInfo {
        server_version: "1".into(),
        protocol: 1,
        min_client_version: "0".into(),
        heartbeat_interval: Duration::from_secs(25),
        session_id: "s".into(),
        principal_id: Some("00000000-0000-7000-8000-000000000001".into()),
    }));
    session.update(cx, |s, cx| s.retry_now(cx));
    assert_eq!(fetches(&sent), 4, "both again");
    assert!(session.read_with(cx, |s, _| s.channels().fetching(&team)));
    wait(cx, 20);
    assert_eq!(channel_names(&session, &team, cx), ["general", "random"]);

    let (heard, _sub) = listen(&session, cx);
    inject
        .borrow_mut()
        .push(Event::SignedOut(SignedOutReason::Revoked));
    session.update(cx, |s, cx| s.retry_now(cx));
    for w in [&team, &club] {
        assert!(heard.borrow().contains(&SessionEvent::Channels {
            workspace: w.clone()
        }));
        assert!(!session.read_with(cx, |s, _| s.channels().loaded(w)));
    }
    assert_eq!(
        session.read_with(cx, |s, _| s.channels().workspaces().count()),
        0
    );
}
