use std::time::Duration;

use gpui::TestAppContext;
use kizuna_client_core::backend::Command;

use super::*;

mod guards;

fn start(cx: &mut TestAppContext) -> Entity<Session> {
    cx.update(init_mock)
}

fn wait(cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

/// What screens show, as the session says.
fn shown(session: &Entity<Session>, cx: &mut TestAppContext) -> ScreenState {
    session.read_with(cx, |s, _| s.screen_state())
}

fn said(session: &Entity<Session>, cx: &mut TestAppContext) -> Option<String> {
    session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()))
}

/// The server's code and words in `e`, once checked for the error id the
/// server sends with every error.
fn coded(e: &BackendError) -> Option<(ErrorCode, String)> {
    let BackendError::Api(e) = e else {
        return None;
    };
    assert!(e.error_id.is_some(), "an error id: {e:?}");
    Some((e.code.known()?, e.message.clone()))
}

/// The signed-in test person's id ("Ada").
const ME: &str = "00000000-0000-7000-8000-0000000000ae";

fn me() -> PersonId {
    PersonId::parse(ME).unwrap()
}

/// An id for `name` (here, the mock's way: stable per name).
fn person(name: &str) -> PersonId {
    kizuna_client_core::mock::person_id(name)
}

fn post() -> Command {
    Command::Messaging(MessagingCommand::Post {
        conversation: "design".into(),
        text: "hi".into(),
    })
}

/// It connects by itself; screens show content throughout (what was saved
/// while connecting), and nothing is announced at start.
#[gpui::test]
fn it_connects_at_start(cx: &mut TestAppContext) {
    let session = start(cx);
    assert_eq!(session.read_with(cx, |s, _| s.status()), Status::Connecting);
    wait(cx, 300);
    assert!(session.read_with(cx, |s, _| s.status().is_connected()));
    assert_eq!(shown(&session, cx), ScreenState::Populated);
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
    assert_eq!(shown(&session, cx), ScreenState::Offline);
    assert!(said(&session, cx).unwrap().starts_with("You're offline."));

    let id = session.update(cx, |s, cx| s.send(post(), cx));
    assert_eq!(session.read_with(cx, |s, _| s.waiting()), 1);

    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Normal), cx)
    });
    cx.run_until_parked();
    assert_eq!(
        shown(&session, cx),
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
    assert_eq!(shown(&session, cx), ScreenState::Populated);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Connected again. Sending 1 waiting message.")
    );
    wait(cx, 12);
    assert!(replies.borrow().contains(&SessionEvent::Reply(
        id,
        Ok(Reply::Messaging(MessagingReply::Posted { seq: 1001 }))
    )));
    assert_eq!(session.read_with(cx, |s, _| s.unanswered()), 0);
}

/// A server restart: reconnecting (announced once), backing off, then back.
#[gpui::test]
fn a_server_restart(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    session.update(cx, |s, cx| s.simulate(Simulation::RestartServer, cx));
    cx.run_until_parked();
    assert_eq!(shown(&session, cx), ScreenState::Reconnecting);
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
    assert_eq!(shown(&session, cx), ScreenState::Populated);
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
        [SessionEvent::Reply(got, Err(e))] if *got == id && e.is_rate_limited()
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
    let id = session.update(cx, |s, cx| {
        s.accept_invite("https://chat.example.org/invite/8XK2-PQ7M-4D9R", cx)
    });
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
    let made = session.update(cx, |s, cx| s.create_invite(mine, expires, uses, cx));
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
    let listed = session.update(cx, |s, cx| s.fetch_invites(mine, cx));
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
    cx.update(|cx| init(Box::new(MockBackend::connected()), cx))
}

/// The workspace made through the session.
fn made(
    session: &Entity<Session>,
    name: &str,
    kind: WorkspaceKind,
    cx: &mut TestAppContext,
) -> WorkspaceId {
    let (heard, _sub) = listen(session, cx);
    let id = session.update(cx, |s, cx| s.create_workspace(name, kind, cx));
    wait(cx, 20);
    let made = heard.borrow().iter().find_map(|e| match e {
        SessionEvent::Reply(got, Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(w))))
            if *got == id =>
        {
            Some(w.id)
        }
        _ => None,
    });
    made.expect("made")
}

fn channel_names(
    session: &Entity<Session>,
    workspace: WorkspaceId,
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

    let id = session.update(cx, |s, cx| {
        s.create_channel(team, "plan-2027", None, "Next year", cx)
    });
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
    let again = session.update(cx, |s, cx| {
        s.create_channel(team, "plan-2027", None, "", cx)
    });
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
    let id = session.update(cx, |s, cx| s.create_category(club, "Projects", cx));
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

/// The mock, with events a test slips in (a `Welcome`, a sign-out) and the
/// commands it was sent; the answers (and pushes) of the commands in
/// `lost` are lost on the way back, as if the connection dropped after the
/// server committed them.
struct Injecting {
    mock: MockBackend,
    inject: std::rc::Rc<std::cell::RefCell<Vec<Event>>>,
    sent: std::rc::Rc<std::cell::RefCell<Vec<Command>>>,
    lost: Shared<CommandId>,
    /// Commands sent again (Retry), by id.
    resent: Shared<CommandId>,
}

impl Backend for Injecting {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        self.sent.borrow_mut().push(command.clone());
        self.mock.send(command, now)
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        self.resent.borrow_mut().push(id);
        self.sent.borrow_mut().push(command.clone());
        self.mock.resend(id, command, now);
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let mut events = std::mem::take(&mut *self.inject.borrow_mut());
        let mut gone = Vec::new();
        let mut lost = self.lost.borrow_mut();
        for event in self.mock.poll(now) {
            match event {
                Event::Reply(
                    id,
                    Ok(Reply::Messaging(MessagingReply::MessageSent { id: message, .. })),
                ) if lost.contains(&id) => {
                    lost.retain(|l| *l != id);
                    gone.push(message);
                    events.push(Event::Reply(
                        id,
                        Err(BackendError::Api(ApiError::new(
                            ErrorCode::Unavailable,
                            "The connection dropped before the answer came.",
                        ))),
                    ));
                }
                Event::Pushed(Push::MessagePosted(m)) if gone.contains(&m.id) => {}
                other => events.push(other),
            }
        }
        events
    }

    fn next_wake(&self) -> Option<Moment> {
        self.mock.next_wake()
    }

    fn status(&self) -> Status {
        self.mock.status()
    }

    fn simulate(&mut self, simulation: Simulation, now: Moment) -> bool {
        self.mock.simulate(simulation, now)
    }
}

/// Slice 5.1: every workspace opened is fetched again when a signed-in
/// connection opens; signing out forgets them all, and says so for each.
#[gpui::test]
fn channels_are_fetched_again_on_welcome_and_forgotten_on_sign_out(cx: &mut TestAppContext) {
    let inject = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sent = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let session = cx.update(|cx| {
        init(
            Box::new(Injecting {
                mock: MockBackend::connected(),
                inject: inject.clone(),
                sent: sent.clone(),
                lost: Shared::default(),
                resent: Shared::default(),
            }),
            cx,
        )
    });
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

type Shared<T> = std::rc::Rc<std::cell::RefCell<Vec<T>>>;

/// A session standing in for one signed in to a server (the mock as the
/// server, with events a test slips in), and the commands it sent.
fn signed_in(cx: &mut TestAppContext) -> (Entity<Session>, Shared<Event>, Shared<Command>) {
    signed_in_with(MockBackend::connected(), cx)
}

/// As [`signed_in`], on `mock`.
fn signed_in_with(
    mock: MockBackend,
    cx: &mut TestAppContext,
) -> (Entity<Session>, Shared<Event>, Shared<Command>) {
    let inject = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sent = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let session = cx.update(|cx| {
        init(
            Box::new(Injecting {
                mock,
                inject: inject.clone(),
                sent: sent.clone(),
                lost: Shared::default(),
                resent: Shared::default(),
            }),
            cx,
        )
    });
    sign_in_as_me(&session, cx);
    (session, inject, sent)
}

/// Live, signed in as "me" (Ada).
fn sign_in_as_me(session: &Entity<Session>, cx: &mut TestAppContext) {
    session.update(cx, |s, cx| {
        s.live = true;
        s.account = Some(StoredSession {
            token: "t".into(),
            session_id: "s".into(),
            device_id: "d".into(),
            principal: kizuna_client_core::sign_in::Principal {
                id: ME.into(),
                username: "ada".into(),
                username_confirmed: true,
                display_name: "Ada".into(),
            },
        });
        s.sync_me(cx);
    });
}

/// A workspace made and its channels loaded: (workspace, #general, #random).
fn team_with_channels(
    session: &Entity<Session>,
    cx: &mut TestAppContext,
) -> (WorkspaceId, ChannelId, ChannelId) {
    let team = made(session, "Acme", WorkspaceKind::Team, cx);
    session.update(cx, |s, cx| s.fetch_channels(team, cx));
    wait(cx, 20);
    let (general, random) = session.read_with(cx, |s, _| {
        let list = s.channels().get(team).unwrap();
        (
            list.channel_named("general").unwrap().id,
            list.channel_named("random").unwrap().id,
        )
    });
    (team, general, random)
}

fn subscribes(sent: &Shared<Command>) -> Vec<Vec<ChannelId>> {
    sent.borrow()
        .iter()
        .filter_map(|c| match c {
            Command::Messaging(MessagingCommand::SubscribeChannels { channels }) => {
                Some(channels.clone())
            }
            _ => None,
        })
        .collect()
}

fn texts(
    session: &Entity<Session>,
    channel: ChannelId,
    cx: &mut TestAppContext,
) -> Vec<(u64, String)> {
    session.read_with(cx, |s, _| {
        s.messages()
            .get(channel)
            .iter()
            .map(|m| (m.seq, m.text().unwrap_or("(joined)").to_owned()))
            .collect()
    })
}

fn posted(channel: ChannelId, id: u128, seq: u64, author: &str, text: &str) -> Event {
    let author = if author == "me" { me() } else { person(author) };
    Event::Pushed(Push::MessagePosted(ChatMessage {
        channel_id: channel,
        id: Id::from_u128(id),
        seq,
        author_id: author,
        kind: MessageKind::Text(text.into()),
        created_at_ms: 1,
    }))
}

/// Slice 6.1: opening a channel subscribes; a send comes back as the
/// message (once, though the push follows the reply), by the signed-in
/// person; others' messages take their place by seq, and their authors are
/// asked for in one request.
#[gpui::test]
fn messages_are_sent_and_received_in_order_once(cx: &mut TestAppContext) {
    let (session, inject, sent) = signed_in(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    session.update(cx, |s, cx| s.open_channel(general, cx));
    assert_eq!(subscribes(&sent), [vec![general]], "once");
    wait(cx, 20);
    assert_eq!(
        session.read_with(cx, |s, _| s.messages().subscribed().to_vec()),
        [general]
    );

    let (heard, _sub) = listen(&session, cx);
    let local = session
        .update(cx, |s, cx| s.send_message(team, general, "  hello \n", cx))
        .expect("on its way");
    assert!(session.read_with(cx, |s, _| s.messages().sending_to(general)));
    // Shown at once, as written (trimmed), by you.
    let shown = session.read_with(cx, |s, _| s.messages().outgoing_message(local).cloned());
    let shown = shown.expect("in the outbox");
    assert_eq!(
        (shown.text.as_str(), shown.author, shown.delivery),
        ("hello", me(), Delivery::Sending)
    );
    assert!(heard.borrow().contains(&SessionEvent::Messages {
        channel: general,
        added: vec![MessageKey::Local(local)],
    }));
    wait(cx, 20);
    let mine = session.read_with(cx, |s, _| s.messages().get(general)[0].clone());
    assert_eq!(
        (mine.seq, mine.text(), mine.author_id),
        (1, Some("hello"), me())
    );
    assert!(session.read_with(cx, |s, _| s.messages().outgoing(general).next().is_none()));
    // The mock pushed it to this (subscribed) connection too: still once.
    assert_eq!(texts(&session, general, cx), [(1, "hello".to_owned())]);
    assert!(heard.borrow().contains(&SessionEvent::Messages {
        channel: general,
        added: vec![MessageKey::Server(mine.id)],
    }));
    assert!(heard.borrow().contains(&SessionEvent::Sent {
        channel: general,
        local,
        id: mine.id,
    }));
    assert!(
        heard
            .borrow()
            .iter()
            .any(|e| matches!(e, SessionEvent::ChannelHead { channel } if *channel == general))
    );
    assert_eq!(
        session.read_with(cx, |s, _| s
            .messages()
            .head(general)
            .map(|h| h.last_message_seq)),
        Some(1)
    );
    let name = session.read_with(cx, |s, _| s.people().name(me()));
    assert_eq!(name, "Ada", "the signed-in person, never fetched");

    // Others' messages, out of order and one twice: in order, once; one
    // request for both authors.
    heard.borrow_mut().clear();
    inject.borrow_mut().extend([
        posted(general, 3, 3, "noah", "third"),
        posted(general, 2, 2, "mei", "second"),
        posted(general, 3, 3, "noah", "third"),
    ]);
    session.update(cx, |s, cx| s.retry_now(cx));
    assert_eq!(
        texts(&session, general, cx),
        [
            (1, "hello".to_owned()),
            (2, "second".to_owned()),
            (3, "third".to_owned())
        ]
    );
    let messages_events: Vec<SessionEvent> = heard
        .borrow()
        .iter()
        .filter(|e| matches!(e, SessionEvent::Messages { .. }))
        .cloned()
        .collect();
    assert_eq!(
        messages_events,
        [SessionEvent::Messages {
            channel: general,
            added: vec![
                MessageKey::Server(Id::from_u128(3)),
                MessageKey::Server(Id::from_u128(2))
            ],
        }],
        "one event for what arrived together"
    );
    let fetches: Vec<Vec<PersonId>> = sent
        .borrow()
        .iter()
        .filter_map(|c| match c {
            Command::Identity(IdentityCommand::FetchProfiles { ids }) => Some(ids.clone()),
            _ => None,
        })
        .collect();
    let mut both = vec![person("mei"), person("noah")];
    both.sort();
    assert_eq!(fetches, [both]);
    assert!(session.read_with(cx, |s, _| s.people().pending(person("mei"))));
    wait(cx, 20);
    assert!(heard.borrow().contains(&SessionEvent::People));
    let names = session.read_with(cx, |s, _| {
        (
            s.people().name(person("mei")),
            s.people().name(person("noah")),
        )
    });
    assert_eq!(names, ("Mei Chen".to_owned(), "Noah Williams".to_owned()));

    // More from them: not asked again.
    inject
        .borrow_mut()
        .push(posted(general, 4, 4, "mei", "fourth"));
    session.update(cx, |s, cx| s.retry_now(cx));
    wait(cx, 20);
    let asked = sent
        .borrow()
        .iter()
        .filter(|c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })))
        .count();
    assert_eq!(asked, 1);

    // Signing out forgets them.
    inject
        .borrow_mut()
        .push(Event::SignedOut(SignedOutReason::Revoked));
    session.update(cx, |s, cx| s.retry_now(cx));
    assert!(texts(&session, general, cx).is_empty());
    assert_eq!(
        session.read_with(cx, |s, _| s.people().name(person("mei"))),
        SOMEONE
    );
}

/// A send that can't go says why, before or after the server.
#[gpui::test]
fn refused_sends_say_why(cx: &mut TestAppContext) {
    let (session, _, sent) = signed_in(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    let blank = session.update(cx, |s, cx| s.send_message(team, general, " \n\t", cx));
    assert_eq!(blank, Err(Refusal::Invalid(messages::EMPTY_BODY.into())));
    assert!(
        !sent
            .borrow()
            .iter()
            .any(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. }))),
        "checked here first"
    );
    // A channel this person can't post in, known to the store: refused
    // here. (The store takes a list from a fetch: ask, then answer it.)
    session.update(cx, |s, cx| s.fetch_channels(team, cx));
    let fetch_id = session.read_with(cx, |s, _| *s.pending.iter().last().unwrap());
    session.update(cx, |s, _| {
        let mut list = s.channels.get(team).unwrap().clone();
        let mut ch = list.channel(general).unwrap().clone();
        ch.can_post = false;
        list.add_channel(&ch);
        s.channels.replied(
            fetch_id,
            &Ok(Reply::Conversation(ConversationReply::Channels(list))),
        );
    });
    let read_only = session.update(cx, |s, cx| s.send_message(team, general, "hi", cx));
    assert_eq!(
        read_only,
        Err(Refusal::Forbidden(messages::CANNOT_POST.into()))
    );
    assert!(
        session.read_with(cx, |s, _| s.messages().outgoing(general).next().is_none()),
        "refused here: nothing shows"
    );
    // Unknown to the store: the server's refusal, kept failed with why
    // (Slice 6.3), and heard once.
    let unknown = session
        .update(cx, |s, cx| {
            s.send_message(team, Id::from_u128(0x0e1e), "hi", cx)
        })
        .expect("on its way");
    wait(cx, 20);
    let failed = session.read_with(cx, |s, _| {
        s.messages()
            .outgoing_message(unknown)
            .map(|o| o.delivery.clone())
    });
    let Some(Delivery::Failed(why)) = failed else {
        panic!("failed, got {failed:?}")
    };
    assert_eq!(
        coded(&why),
        Some((ErrorCode::Forbidden, messages::CANNOT_POST.into()))
    );
    let heard = session.read_with(cx, |s, _| s.announcement().cloned());
    let heard = heard.expect("announced");
    assert_eq!(heard.text.as_ref(), NOT_SENT);
    assert!(!heard.urgent, "politely");
    // Deleted: gone, never sent.
    assert!(session.update(cx, |s, cx| s.discard_message(unknown, cx)));
    assert!(session.read_with(cx, |s, _| {
        s.messages()
            .outgoing(Id::from_u128(0x0e1e))
            .next()
            .is_none()
    }));
}

/// Sample mode has no account: you are the mock's person, so a send goes,
/// by them.
#[gpui::test]
fn sample_mode_sends_as_the_mock_s_person(cx: &mut TestAppContext) {
    let session = connected_mock(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    wait(cx, 20);
    let local = session
        .update(cx, |s, cx| s.send_message(team, general, "hi", cx))
        .expect("on its way");
    let author = session.read_with(cx, |s, _| {
        s.messages().outgoing_message(local).map(|o| o.author)
    });
    assert_eq!(author, Some(kizuna_client_core::mock::ME_ID));
    wait(cx, 20);
    let last = session.read_with(cx, |s, _| {
        s.messages()
            .get(general)
            .last()
            .map(|m| (m.author_id, m.text().map(str::to_owned)))
    });
    assert_eq!(
        last,
        Some((kizuna_client_core::mock::ME_ID, Some("hi".to_owned())))
    );
}

/// Live with nobody signed in (no account, no welcomed person): a send has
/// no author, so it is refused here, never sent with an empty one.
#[gpui::test]
fn live_with_nobody_signed_in_refuses_to_send(cx: &mut TestAppContext) {
    let (session, _, sent) = signed_in(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| {
        s.account = None;
        s.sync_me(cx);
    });
    let refused = session.update(cx, |s, cx| s.send_message(team, general, "hi", cx));
    assert_eq!(refused, Err(Refusal::NotSignedIn));
    assert!(
        !sent
            .borrow()
            .iter()
            .any(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. }))),
        "nothing sent"
    );
    assert!(session.read_with(cx, |s, _| s.messages().outgoing(general).next().is_none()));
}

/// Slice 6.3: Retry sends a failed message again under its command id, so
/// with the same idempotency key: the server (here the mock, which keeps
/// each send by id) answers a send that did commit, its answer lost, with
/// that same message: shown once, never posted twice.
#[gpui::test]
fn retry_sends_again_with_the_same_key(cx: &mut TestAppContext) {
    let lost: Shared<CommandId> = Shared::default();
    let resent: Shared<CommandId> = Shared::default();
    let session = cx.update(|cx| {
        init(
            Box::new(Injecting {
                mock: MockBackend::connected(),
                inject: Shared::default(),
                sent: Shared::default(),
                lost: lost.clone(),
                resent: resent.clone(),
            }),
            cx,
        )
    });
    sign_in_as_me(&session, cx);
    let (team, general, _) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    wait(cx, 20);

    let local = session
        .update(cx, |s, cx| s.send_message(team, general, "once", cx))
        .unwrap();
    let command = session.read_with(cx, |s, _| *s.pending.iter().last().unwrap());
    lost.borrow_mut().push(command);
    wait(cx, 20);
    let delivery = |cx: &mut TestAppContext| {
        session.read_with(cx, |s, _| {
            s.messages()
                .outgoing_message(local)
                .map(|o| o.delivery.clone())
        })
    };
    assert!(matches!(delivery(cx), Some(Delivery::Failed(_))));
    assert!(
        texts(&session, general, cx).is_empty(),
        "nothing heard back"
    );
    assert_eq!(said(&session, cx).as_deref(), Some(NOT_SENT));

    // Retry: the same command id (the same key); the stored answer.
    assert!(session.update(cx, |s, cx| s.retry_message(local, cx)));
    assert_eq!(delivery(cx), Some(Delivery::Sending));
    assert!(
        !session.update(cx, |s, cx| s.retry_message(local, cx)),
        "on its way"
    );
    wait(cx, 20);
    assert_eq!(*resent.borrow(), [command]);
    assert_eq!(delivery(cx), None, "the message now");
    assert_eq!(texts(&session, general, cx), [(1, "once".to_owned())]);
    // Posted once: the next message is the second.
    session
        .update(cx, |s, cx| s.send_message(team, general, "next", cx))
        .unwrap();
    wait(cx, 20);
    assert_eq!(
        texts(&session, general, cx),
        [(1, "once".to_owned()), (2, "next".to_owned())]
    );
}

/// Slice 6.3: written while not connected, your message shows queued, and
/// sending once the connection is back.
#[gpui::test]
fn a_send_waits_queued_while_offline(cx: &mut TestAppContext) {
    let (session, _, _) = signed_in(cx);
    let (team, general, _) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    wait(cx, 20);
    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Offline), cx);
    });
    let local = session
        .update(cx, |s, cx| s.send_message(team, general, "later", cx))
        .unwrap();
    let delivery = |cx: &mut TestAppContext| {
        session.read_with(cx, |s, _| {
            s.messages()
                .outgoing_message(local)
                .map(|o| o.delivery.clone())
        })
    };
    assert_eq!(delivery(cx), Some(Delivery::Queued));
    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Normal), cx);
    });
    wait(cx, 2_000);
    assert_eq!(delivery(cx), None);
    assert_eq!(texts(&session, general, cx), [(1, "later".to_owned())]);
}

/// The open channel and the 20 most recently opened are subscribed; on
/// every signed-in connection they are subscribed again, and authors the
/// server didn't know are asked for again.
#[gpui::test]
fn subscriptions_follow_what_is_opened_and_come_back_on_welcome(cx: &mut TestAppContext) {
    let (session, inject, sent) = signed_in(cx);
    let (_, general, random) = team_with_channels(&session, cx);
    session.update(cx, |s, cx| {
        s.open_channel(general, cx);
        s.open_channel(random, cx);
        // Back to #general: the same set, nothing sent.
        s.open_channel(general, cx);
    });
    assert_eq!(subscribes(&sent), [vec![general], vec![random, general]]);
    for n in 0..RECENT {
        session.update(cx, |s, cx| {
            s.open_channel(Id::from_u128(0xc00 + n as u128), cx)
        });
    }
    let last = subscribes(&sent).pop().unwrap();
    assert_eq!(last.len(), RECENT + 1);
    assert!(last.len() <= messages::SUBSCRIBE_MAX);
    assert_eq!(last[0], Id::from_u128(0xc00 + (RECENT as u128 - 1)));
    assert!(
        last.contains(&general) && !last.contains(&random),
        "the least recent goes"
    );

    // Someone the server doesn't know.
    inject
        .borrow_mut()
        .push(posted(general, 1, 1, "stranger", "hi"));
    session.update(cx, |s, cx| s.retry_now(cx));
    wait(cx, 20);
    assert_eq!(
        session.read_with(cx, |s, _| s.people().name(person("stranger"))),
        SOMEONE
    );

    let before = subscribes(&sent).len();
    inject.borrow_mut().push(Event::Welcome(ServerInfo {
        server_version: "1".into(),
        protocol: 1,
        min_client_version: "0".into(),
        heartbeat_interval: Duration::from_secs(25),
        session_id: "s".into(),
        principal_id: Some(me()),
    }));
    session.update(cx, |s, cx| s.retry_now(cx));
    let again = subscribes(&sent);
    assert_eq!(again.len(), before + 1, "subscribed again");
    assert_eq!(again.last(), Some(&last));
    assert!(
        sent.borrow().iter().rev().any(|c| matches!(
            c,
            Command::Identity(IdentityCommand::FetchProfiles { ids })
                if ids == &[person("stranger")]
        )),
        "asked for again"
    );
}

fn history_asked(sent: &Shared<Command>) -> Vec<HistoryAnchor> {
    sent.borrow()
        .iter()
        .filter_map(|c| match c {
            Command::Messaging(MessagingCommand::FetchHistory { anchor, .. }) => {
                Some(anchor.clone())
            }
            _ => None,
        })
        .collect()
}

fn loaded(
    session: &Entity<Session>,
    channel: ChannelId,
    cx: &mut TestAppContext,
) -> (u64, u64, usize) {
    session.read_with(cx, |s, _| {
        let all = s.messages().get(channel);
        (
            all.first().map_or(0, |m| m.seq),
            all.last().map_or(0, |m| m.seq),
            all.len(),
        )
    })
}

/// Slice 6.2: opening a channel loads its newest page (once) and its
/// authors; scrolling up loads older pages; a reconnect catches up.
#[gpui::test]
fn history_loads_through_the_session(cx: &mut TestAppContext) {
    let (session, inject, sent) = signed_in_with(MockBackend::connected().with_history(500), cx);
    let (_, general, random) = team_with_channels(&session, cx);
    let (events, _sub) = listen(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    assert!(session.read_with(cx, |s, _| {
        let w = s.messages().window(general).unwrap();
        !w.is_loaded() && w.loading_newer()
    }));
    wait(cx, 20);
    assert_eq!(loaded(&session, general, cx), (381, 500, 120));
    assert_eq!(history_asked(&sent), [HistoryAnchor::Latest]);
    assert!(events.borrow().iter().any(
        |e| matches!(e, SessionEvent::Messages { channel, added } if *channel == general && added.is_empty())
    ));
    // The authors are asked for, and named.
    wait(cx, 20);
    assert!(
        sent.borrow()
            .iter()
            .any(|c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })))
    );
    let author = session.read_with(cx, |s, _| s.messages().get(general)[0].author_id);
    assert_ne!(
        session.read_with(cx, |s, _| s.people().name(author)),
        SOMEONE
    );

    // Scrolling up: one page at a time.
    let asked = session.update(cx, |s, cx| {
        (s.load_older(general, cx), s.load_older(general, cx))
    });
    assert_eq!(asked, (true, false));
    wait(cx, 20);
    assert_eq!(loaded(&session, general, cx), (261, 500, 240));
    // Another channel and back: kept, nothing asked again.
    session.update(cx, |s, cx| {
        s.open_channel(random, cx);
        s.open_channel(general, cx);
    });
    wait(cx, 20);
    assert_eq!(history_asked(&sent).len(), 3, "#random's newest only");
    assert_eq!(loaded(&session, general, cx).2, 240);

    // A reconnect: what came after, for each window at the newest.
    inject.borrow_mut().push(Event::Welcome(ServerInfo {
        server_version: "1".into(),
        protocol: 1,
        min_client_version: "0".into(),
        heartbeat_interval: Duration::from_secs(25),
        session_id: "s".into(),
        principal_id: Some(me()),
    }));
    session.update(cx, |s, cx| s.retry_now(cx));
    wait(cx, 20);
    let asked = history_asked(&sent);
    assert!(asked[3..].contains(&HistoryAnchor::After(500)), "{asked:?}");
    assert_eq!(loaded(&session, general, cx), (261, 500, 240));
    assert!(session.read_with(cx, |s, _| {
        s.messages().window(general).unwrap().at_latest()
    }));
    // Nothing more to jump to.
    assert!(!session.update(cx, |s, cx| s.jump_to_present(general, cx)));
}
