//! A signed-in window on the shell, with what the test server says about the person's
//! workspaces and channels: workspace "acme" with #general (its default) and #design.

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Draft, WorkspaceAbout};
use kizuna_desktop::app_view::{AppView, Stage};
use kizuna_desktop::shell::Shell;
use kizuna_session::{
    Channel, ChannelKind, ChannelList, ChannelRef, Command, ConversationCommand, ConversationReply,
    Event, Id, MessagingCommand, MessagingReply, Push, Reply, Session, Status, Workspace,
    WorkspaceChannels, WorkspaceKind, WorkspaceVisibility,
};

use super::{TestServer, kit, poke, signed_in, signed_in_at, stage, window};

/// An id made from `name` (at most 16 bytes), the same each time.
pub fn id<T>(name: &str) -> Id<T> {
    let mut bytes = [0; 16];
    for (byte, letter) in bytes.iter_mut().zip(name.bytes()) {
        *byte = letter;
    }
    Id::from_bytes(bytes)
}

/// The server has none of the drafts it was asked for: until it says so, none goes to it.
pub fn no_drafts(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let asks =
        server.all_sent(|c| matches!(c, Command::Messaging(MessagingCommand::FetchDraft { .. })));
    for ask in asks {
        let none = MessagingReply::Draft(Draft {
            head: None,
            updates: Vec::new(),
        });
        server.say(Event::Reply(ask, Ok(Reply::Messaging(none))));
    }
    poke(session, cx);
}

pub fn workspace(name: &str) -> Workspace {
    Workspace {
        id: id(name),
        slug: name.into(),
        name: name.into(),
        kind: WorkspaceKind::Team,
        owner_id: id("owner"),
        default_channel: Some(ChannelRef {
            id: id("general"),
            name: "general".into(),
        }),
        member_count: 3,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
        about: WorkspaceAbout::default(),
    }
}

pub fn channel(workspace: &str, name: &str, position: i32) -> Channel {
    Channel {
        id: id(name),
        workspace_id: id(workspace),
        kind: ChannelKind::Text,
        category_id: None,
        name: name.into(),
        topic: format!("All about {name}"),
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

pub fn connected(ms: u64) -> Status {
    Status::Connected {
        rtt: Duration::from_millis(ms),
    }
}

/// The server answers the last request for a workspace's channels: #general and #design.
pub fn answer_channels(
    server: &TestServer,
    session: &Entity<Session>,
    workspace: &str,
    cx: &mut VisualTestContext,
) {
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchChannels { .. })
            )
        })
        .expect("the shell asked for the channels");
    let list = WorkspaceChannels {
        workspace_id: id(workspace),
        categories: Vec::new(),
        channels: vec![
            channel(workspace, "general", 0),
            channel(workspace, "design", 1),
        ],
        channel_list: ChannelList::Joined,
        may_create_channels: true,
        may_create_categories: false,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::Channels(list))),
    ));
    poke(session, cx);
}

/// A signed-in window on the shell, connected, with "acme" open at #general.
pub fn shell_window(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    kit(cx);
    let (session, server) = signed_in(cx);
    on_shell(session, server, cx)
}

/// [`shell_window`], with HTTP calls (file downloads) going to `base`.
pub fn shell_window_at<'a>(
    cx: &'a mut TestAppContext,
    base: &str,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &'a mut VisualTestContext,
) {
    kit(cx);
    let (session, server) = signed_in_at(cx, base);
    on_shell(session, server, cx)
}

/// `session`'s window, connected, on the shell with "acme" open at #general.
pub fn on_shell(
    session: Entity<Session>,
    server: TestServer,
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, cx) = window(&session, cx);
    // The app's window is titled (`lib.rs`); a test window isn't until told.
    cx.update(|window, _| window.set_window_title("Kizuna"));
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    server.say(Event::Pushed(Push::WorkspaceCreated(workspace("acme"))));
    poke(&session, cx);
    answer_channels(&server, &session, "acme", cx);
    (view, server, session, cx)
}

/// The shell the window shows.
pub fn shell(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<Shell> {
    view.read_with(cx, |v, _| match v.stage() {
        Stage::Main(shell) => shell.clone(),
        _ => panic!("the window isn't on the shell"),
    })
}

/// The F6 region holding focus, by name.
pub fn region(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<&'static str> {
    cx.update(|window, cx| shell.read(cx).region(window, cx))
}
