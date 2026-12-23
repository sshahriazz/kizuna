//! Opening a search result (S15), headless: a result in another workspace's channel is named
//! as its channel once the lists load and opens in that workspace (never as a DM); a channel
//! no list here has is found by its details first; a result in a DM past the DM list's first
//! page opens that DM; a jump whose page fails in a channel already loaded says so; a jump
//! called off by leaving its channel leaves the window as it was when its page comes late.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    Body, ChannelDetails, ChannelId, MessageHit, MessageMatches, WorkspaceChannels,
};
use kizuna_client_view::channel::words::JUMP_FAILED;
use kizuna_client_view::search::SearchRow;
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Place;
use kizuna_feature_search::SearchHost;
use kizuna_session::{
    ApiError, BackendError, ChannelList, ChatMessage, Command, ConversationCommand,
    ConversationReply, ErrorCode, Event, History, HistoryAnchor, MessageKind, MessagingCommand,
    MessagingReply, Profile, Push, Reply, Session,
};
use support::world::{channel, id, shell, shell_window, workspace};
use support::{NOW_MS, TestServer, poke, snapshot};

const MINUTE: i64 = 60_000;

fn host(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<SearchHost> {
    let shell = shell(view, cx);
    shell.read_with(cx, |s, _| s.search().clone())
}

fn place(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Option<Place> {
    let shell = shell(view, cx);
    shell.read_with(cx, |s, cx| s.nav().read(cx).place())
}

/// Message `name` of `channel` at `seq`, by Mateo, saying `words`.
fn message(channel: &str, name: &str, seq: u64, words: &str) -> ChatMessage {
    let kind = MessageKind::Text(Body::plain(words));
    let at = NOW_MS - 60 * MINUTE + i64::try_from(seq).unwrap() * MINUTE;
    ChatMessage::new(id(channel), id(name), seq, id("mateo"), kind, at)
}

/// The server answers the last history request for `channel` with `messages`.
fn answer_history(
    channel: &str,
    messages: Vec<ChatMessage>,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let want: ChannelId = id(channel);
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory { channel, .. })
                    if *channel == want
            )
        })
        .expect("the channel asked for its history");
    let last_seq = messages.last().map_or(0, |m| m.seq);
    let history = History {
        messages,
        more_before: true,
        more_after: false,
        last_seq,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(history))),
    ));
    poke(session, cx);
}

/// Mateo is known, and #general shows its newest messages (none of them "old").
fn newest(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    server.say(Event::Pushed(Push::ProfileUpdated(Profile::new(
        id("mateo"),
        "mateo",
        "Mateo",
    ))));
    let messages = (40..=50)
        .map(|seq| message("general", &format!("m{seq}"), seq, "Morning"))
        .collect();
    answer_history("general", messages, server, session, cx);
}

/// ⌘F, "rail", Enter; the server finds `hit` (message "old" of `channel`).
fn search_finds(
    channel: &str,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    cx.simulate_keystrokes("secondary-f");
    cx.run_until_parked();
    cx.simulate_input("rail");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::SearchMessages(_))))
        .expect("Enter searches");
    let hit = MessageHit {
        message: message(channel, "old", 5, "Fixed the rail spacing"),
        snippet: "Fixed the rail spacing".into(),
        highlights: vec![(10, 14)],
        channel: id(channel),
    };
    let matches = MessageMatches {
        hits: vec![hit],
        next_cursor: None,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::Matches(matches))),
    ));
    poke(session, cx);
}

/// The page around "old" in #general was asked for.
fn around_asked(server: &TestServer) -> Option<kizuna_session::CommandId> {
    server.sent(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::FetchHistory {
                anchor: HistoryAnchor::AroundId(m),
                ..
            }) if *m == id("old")
        )
    })
}

#[gpui::test]
fn a_result_in_another_workspace_is_named_and_opens_there(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    newest(&server, &session, cx);
    server.say(Event::Pushed(Push::WorkspaceCreated(workspace("zen"))));
    poke(&session, cx);
    search_finds("zen-chat", &server, &session, cx);

    // ⌘F asked for every workspace's channels: zen's come.
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchChannels { workspace })
                    if *workspace == id("zen")
            )
        })
        .expect("the overlay asks for zen's channels");
    let list = WorkspaceChannels {
        workspace_id: id("zen"),
        categories: Vec::new(),
        channels: vec![channel("zen", "zen-chat", 0)],
        channel_list: ChannelList::Joined,
        may_create_channels: true,
        may_create_categories: false,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::Channels(list))),
    ));
    poke(&session, cx);
    let search = host(&view, cx)
        .read_with(cx, |h, _| h.search().cloned())
        .unwrap();
    let heading = search.read_with(cx, |s, _| match s.model().rows.first() {
        Some(SearchRow::Heading(h)) => h.a11y_label.clone(),
        _ => String::new(),
    });
    assert!(heading.starts_with("#zen-chat, "), "{heading}");

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let shell = shell(&view, cx);
    let workspace = shell.read_with(cx, |s, cx| s.nav().read(cx).workspace());
    assert_eq!(workspace, Some(id("zen")));
    assert_eq!(place(&view, cx), Some(Place::Channel(id("zen-chat"))));
}

#[gpui::test]
fn a_result_in_a_channel_no_list_has_is_found_by_its_details(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    newest(&server, &session, cx);
    search_finds("elsewhere", &server, &session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchChannelDetails { channel })
                    if *channel == id("elsewhere")
            )
        })
        .expect("its details are asked for, not a DM opened");
    assert_eq!(place(&view, cx), Some(Place::Channel(id("general"))));
    let details = ChannelDetails {
        channel: channel("acme", "elsewhere", 5),
        created_by_name: String::new(),
        can_manage: false,
        everyone: true,
        members: Vec::new(),
        next_post_at_ms: None,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::Details(Box::new(
            details,
        )))),
    ));
    poke(&session, cx);
    let shell = shell(&view, cx);
    let workspace = shell.read_with(cx, |s, cx| s.nav().read(cx).workspace());
    assert_eq!(workspace, Some(id("acme")), "in its workspace");
}

#[gpui::test]
fn a_jump_whose_page_fails_in_a_loaded_channel_says_so(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    newest(&server, &session, cx);
    search_finds("general", &server, &session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let around = around_asked(&server).expect("the page around it is asked for");
    let screen = shell(&view, cx)
        .read_with(cx, |s, cx| s.channel_screen(cx))
        .unwrap();
    assert!(screen.read_with(cx, |s, _| s.is_jumping()));
    let error = ApiError::new(ErrorCode::NotFound, "That message is gone.");
    server.say(Event::Reply(around, Err(BackendError::Api(error))));
    poke(&session, cx);
    assert!(!screen.read_with(cx, |s, _| s.is_jumping()));
    let toasts: Vec<String> = snapshot(cx)
        .root
        .walk()
        .into_iter()
        .filter_map(|(_, n)| n.label.clone())
        .filter(|l| l.contains(JUMP_FAILED))
        .collect();
    assert_eq!(toasts.len(), 1, "one toast: {toasts:?}");
    assert!(toasts[0].contains("That message is gone."), "and why");
    assert_eq!(
        host(&view, cx).read_with(cx, |h, _| h.said().to_string()),
        "",
        "said once"
    );
}

#[gpui::test]
fn a_jump_called_off_by_leaving_keeps_the_window_when_its_page_comes(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    newest(&server, &session, cx);
    search_finds("general", &server, &session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let around = around_asked(&server).expect("the page around it is asked for");

    // Elsewhere before the page comes: the jump is off, in the store too.
    let shell = shell(&view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Channel(id("design")), cx));
    cx.run_until_parked();
    let jumping = session.read_with(cx, |s, _| {
        s.messages()
            .window(id("general"))
            .is_some_and(kizuna_session::Window::jumping)
    });
    assert!(!jumping, "called off");
    let late = (1..=9)
        .map(|seq| match seq {
            5 => message("general", "old", 5, "Fixed the rail spacing"),
            _ => message("general", &format!("a{seq}"), seq, "Earlier"),
        })
        .collect();
    let history = History {
        messages: late,
        more_before: false,
        more_after: true,
        last_seq: 50,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    server.say(Event::Reply(
        around,
        Ok(Reply::Messaging(MessagingReply::History(history))),
    ));
    poke(&session, cx);
    let has_old = session.read_with(cx, |s, _| {
        s.messages()
            .get(id("general"))
            .iter()
            .any(|m| m.id == id("old"))
    });
    assert!(!has_old, "the late page didn't replace the window");
}

#[gpui::test]
fn a_result_in_a_dm_past_the_lists_first_page_opens_that_dm(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    newest(&server, &session, cx);
    search_finds("old-dm", &server, &session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchChannelDetails { channel })
                    if *channel == id("old-dm")
            )
        })
        .expect("its details are asked for first");
    // Not a workspace's channel: a DM the list hasn't loaded.
    let error = ApiError::new(ErrorCode::NotFound, "No such channel.");
    server.say(Event::Reply(asked, Err(BackendError::Api(error))));
    poke(&session, cx);
    assert_eq!(place(&view, cx), Some(Place::Dm(id("old-dm"))));
    assert_eq!(
        host(&view, cx).read_with(cx, |h, _| h.said().to_string()),
        ""
    );
    let around = server.sent(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::FetchHistory {
                channel,
                anchor: HistoryAnchor::AroundId(m),
                ..
            }) if *channel == id("old-dm") && *m == id("old")
        )
    });
    assert!(around.is_some(), "the page around it is asked for");
}
