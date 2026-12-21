//! The channel menus, headless (S14): a section's menu renames it and removes it (asking
//! first), and a rename the server refuses is announced and put back; leaving a private
//! channel from its menu asks first; the browser's rows have a Shift+F10 menu; a Saved row's
//! menu acts on its own message even when a row above it goes while the menu is open; a
//! channel's Notifications sets its level and opens the notification settings, as the workspace
//! menu's Notification settings does.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    Category, LayoutPatch, LayoutState, Level, PrefScope, ReadStateCommand, SavedEntry, SavedItem,
    SavedPage, SavedUpdate, SectionEdit,
};
use kizuna_desktop::shell::Place;
use kizuna_session::{
    ApiError, BackendError, ChannelList, ChatMessage, Command, ConversationCommand,
    ConversationReply, ErrorCode, Event, IdentityCommand, MessageKind, MessagingCommand,
    MessagingReply, Push, Reply, Session, WorkspaceChannels,
};
use support::steps::{answer, down_to, me, outline, tab_to};
use support::world::{channel, id, shell, shell_window};
use support::{NOW_MS, TestServer, activate, find, poke, snapshot};

/// The server says Ada's layout has her section "Projects" holding #design.
fn projects(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let mut layout = session.read_with(cx, |s, _| s.engine().layout().layout().clone());
    let edits = [
        SectionEdit::Add {
            id: id("projects"),
            workspace: id("acme"),
            name: "Projects".into(),
        },
        SectionEdit::Place {
            workspace: id("acme"),
            channel: id("design"),
            section: Some(id("projects")),
        },
    ];
    layout.apply(&LayoutPatch::sections(&edits)).unwrap();
    layout.0.version += 1;
    server.say(Event::Pushed(Push::LayoutUpdated(LayoutState(layout.0))));
    poke(session, cx);
}

/// The sidebar's rows are one Tab stop: from #general, ↑ until the row named starting
/// `name` has focus, then its menu (Shift+F10).
fn row_menu(name: &str, cx: &mut VisualTestContext) {
    tab_to("TreeItem", |l| l == "general", cx);
    for _ in 0..8 {
        if find(&snapshot(cx), "TreeItem", |l| l.starts_with(name)).is_some_and(|n| n.focused) {
            break;
        }
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
    }
    cx.simulate_keystrokes("shift-f10");
    cx.run_until_parked();
}

fn is_layout(c: &Command) -> bool {
    matches!(c, Command::Identity(IdentityCommand::UpdateLayout(_)))
}

#[gpui::test]
fn a_sections_menu_renames_it_and_a_refusal_puts_it_back(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    projects(&server, &session, cx);
    row_menu("Projects", cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Menu", |l| l == "Section actions: Projects").is_some(),
        "{}",
        tree.root.outline()
    );
    down_to("Rename section…", cx);
    activate(cx, "enter");
    cx.simulate_keystrokes("secondary-a backspace");
    cx.simulate_input("Work");
    activate(cx, "enter");
    // Shown at once.
    assert!(
        find(&snapshot(cx), "TreeItem", |l| l.starts_with("Work")).is_some(),
        "{}",
        outline(cx)
    );
    let sent = server.sent(is_layout).expect("the rename went");
    let error = ApiError::new(ErrorCode::Forbidden, "Couldn't rename the section.");
    server.say(Event::Reply(sent, Err(BackendError::Api(error))));
    poke(&session, cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "TreeItem", |l| l.starts_with("Projects")).is_some(),
        "put back:\n{}",
        tree.root.outline()
    );
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert!(said.is_some(), "the refusal is said");
}

#[gpui::test]
fn a_sections_menu_removes_it_after_asking(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    projects(&server, &session, cx);
    row_menu("Projects", cx);
    down_to("Remove section", cx);
    activate(cx, "enter");
    assert!(
        find(&snapshot(cx), "AlertDialog", |l| l == "Remove Projects?").is_some(),
        "{}",
        outline(cx)
    );
    // Focus starts on Cancel; Remove section is next.
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    activate(cx, "enter");
    assert!(server.sent(is_layout).is_some(), "{}", outline(cx));
    let tree = snapshot(cx);
    assert!(
        find(&tree, "TreeItem", |l| l.starts_with("Projects")).is_none(),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn leaving_a_private_channel_from_its_menu_asks_first(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    let mut secret = channel("acme", "secret", 2);
    secret.is_private = true;
    session.update(cx, |s, cx| {
        s.handle(
            kizuna_session::Intent::FetchChannels {
                workspace: id("acme"),
            },
            cx,
        );
    });
    let list = WorkspaceChannels {
        workspace_id: id("acme"),
        categories: Vec::new(),
        channels: vec![
            channel("acme", "general", 0),
            channel("acme", "design", 1),
            secret,
        ],
        channel_list: ChannelList::Joined,
        may_create_channels: true,
        may_create_categories: false,
    };
    answer(
        &server,
        &session,
        |c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchChannels { .. })
            )
        },
        Reply::Conversation(ConversationReply::Channels(list)),
        cx,
    );
    tab_to("TreeItem", |l| l == "general", cx);
    for _ in 0..3 {
        if find(&snapshot(cx), "TreeItem", |l| l.starts_with("secret")).is_some_and(|n| n.focused) {
            break;
        }
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    cx.simulate_keystrokes("shift-f10");
    cx.run_until_parked();
    down_to("Leave channel", cx);
    activate(cx, "enter");
    let left = |c: &Command| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::LeaveChannel { channel })
                if *channel == id("secret")
        )
    };
    assert!(server.sent(left).is_none(), "not before asking");
    assert!(
        find(&snapshot(cx), "AlertDialog", |l| l == "Leave #secret?").is_some(),
        "{}",
        outline(cx)
    );
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    activate(cx, "enter");
    assert!(server.sent(left).is_some(), "{}", outline(cx));
}

#[gpui::test]
fn a_browser_rows_menu_offers_its_action_by_keyboard(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    shell.update(cx, |s, cx| {
        s.nav()
            .update(cx, |n, cx| n.open(Place::BrowseChannels, cx));
    });
    cx.run_until_parked();
    answer(
        &server,
        &session,
        |c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::BrowseChannels { .. })
            )
        },
        Reply::Conversation(ConversationReply::Browsed {
            workspace: id("acme"),
            channels: vec![channel("acme", "design", 1), channel("acme", "general", 0)],
        }),
        cx,
    );
    tab_to("ListBoxOption", |l| l.starts_with("design"), cx);
    cx.simulate_keystrokes("shift-f10");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Menu", |l| l == "Channel actions: #design").is_some(),
        "{}",
        tree.root.outline()
    );
    down_to("Leave", cx);
    activate(cx, "enter");
    let left = server.sent(|c| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::LeaveChannel { channel })
                if *channel == id("design")
        )
    });
    assert!(left.is_some(), "{}", outline(cx));
}

/// A saved item: message `name` of #general, saved `ago_ms` before now.
fn saved(name: &str, ago_ms: i64) -> SavedEntry {
    let at = NOW_MS - ago_ms;
    let words = MessageKind::Text(kizuna_client_core::backend::Body::plain(name));
    SavedEntry {
        item: SavedItem {
            channel: id("general"),
            message: id(name),
            remind_at_ms: None,
            reminded_at_ms: None,
            done_at_ms: None,
            saved_at_ms: at,
        },
        message: Some(ChatMessage::new(
            id("general"),
            id(name),
            1,
            me(),
            words,
            at,
        )),
    }
}

#[gpui::test]
fn a_saved_rows_menu_acts_on_its_own_message_when_a_row_above_goes(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    shell.update(cx, |s, cx| {
        s.nav().update(cx, |n, cx| n.open(Place::Saved, cx))
    });
    cx.run_until_parked();
    let (first, second) = (saved("first", 60_000), saved("second", 120_000));
    let gone = first.item.clone();
    let page = SavedPage {
        entries: vec![first, second],
        more: false,
    };
    answer(
        &server,
        &session,
        |c| matches!(c, Command::Messaging(MessagingCommand::FetchSaved(_))),
        Reply::Messaging(MessagingReply::SavedPage(page)),
        cx,
    );
    // The second row's menu.
    for _ in 0..30 {
        let tree = snapshot(cx);
        // (The rail's workspaces are options too: the saved list's first row.)
        if find(&tree, "ListBoxOption", |l| l.contains("first")).is_some_and(|n| n.focused) {
            break;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    cx.simulate_keystrokes("down shift-f10");
    cx.run_until_parked();
    assert!(
        find(&snapshot(cx), "Menu", |l| l.contains("second")).is_some(),
        "{}",
        outline(cx)
    );
    // The first goes (marked elsewhere) while the menu is open.
    server.say(Event::Pushed(Push::SavedUpdated(SavedUpdate {
        item: gone,
        removed: true,
        reminder: false,
    })));
    poke(&session, cx);
    down_to("Remove from saved", cx);
    activate(cx, "enter");
    let removed = server.sent(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::SetSaved(change))
                if change.message == id("second") && !change.saved
        )
    });
    assert!(removed.is_some(), "{}", outline(cx));
}

/// The server lists acme with a category "Product" holding #roadmap; Ada may create channels.
fn product(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let mut roadmap = channel("acme", "roadmap", 2);
    roadmap.category_id = Some(id("product"));
    session.update(cx, |s, cx| {
        s.handle(
            kizuna_session::Intent::FetchChannels {
                workspace: id("acme"),
            },
            cx,
        );
    });
    let list = WorkspaceChannels {
        workspace_id: id("acme"),
        categories: vec![Category {
            id: id("product"),
            workspace_id: id("acme"),
            name: "Product".into(),
            position: 0,
        }],
        channels: vec![
            channel("acme", "general", 0),
            channel("acme", "design", 1),
            roadmap,
        ],
        channel_list: ChannelList::Joined,
        may_create_channels: true,
        may_create_categories: true,
    };
    answer(
        server,
        session,
        |c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchChannels { .. })
            )
        },
        Reply::Conversation(ConversationReply::Channels(list)),
        cx,
    );
}

#[gpui::test]
fn a_categorys_menu_creates_a_channel_in_it(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    product(&server, &session, cx);
    tab_to("TreeItem", |l| l == "general", cx);
    for _ in 0..4 {
        if find(&snapshot(cx), "TreeItem", |l| l.starts_with("Product")).is_some_and(|n| n.focused)
        {
            break;
        }
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    cx.simulate_keystrokes("shift-f10");
    cx.run_until_parked();
    down_to("Create channel", cx);
    activate(cx, "enter");
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Dialog", |l| l.contains("channel")).is_some(),
        "Create channel opened:\n{}",
        tree.root.outline()
    );
    assert!(
        find(&tree, "ComboBox", |l| l.ends_with(": Product")).is_some(),
        "with Product chosen:\n{}",
        tree.root.outline()
    );
}

/// ↓ in the open menu until the level `name` (a radio item) is current.
fn down_to_level(name: &str, cx: &mut VisualTestContext) {
    for _ in 0..8 {
        if find(&snapshot(cx), "MenuItemRadio", |l| l == name).is_some_and(|n| n.focused) {
            return;
        }
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    panic!("{name} never current:\n{}", outline(cx));
}

#[gpui::test]
fn a_channels_menu_sets_its_notification_level_and_opens_the_settings(cx: &mut TestAppContext) {
    let (_view, server, _session, cx) = shell_window(cx);
    row_menu("general", cx);
    down_to("Notifications", cx);
    activate(cx, "right");
    down_to_level("Nothing", cx);
    activate(cx, "enter");
    let set = server.sent(|c| {
        matches!(
            c,
            Command::ReadState(ReadStateCommand::SetNotificationPrefs(p))
                if p.levels.iter().any(|l| l.scope == PrefScope::Channel(id("general"))
                    && l.level == Level::Nothing)
        )
    });
    assert!(set.is_some(), "the level was set:\n{}", outline(cx));
    // Notification settings… opens the settings dialog.
    row_menu("general", cx);
    down_to("Notifications", cx);
    activate(cx, "right");
    down_to("Notification settings", cx);
    activate(cx, "enter");
    assert!(
        find(&snapshot(cx), "Dialog", |l| l == "Notification settings").is_some(),
        "{}",
        outline(cx)
    );
}

#[gpui::test]
fn the_workspace_menu_opens_the_notification_settings(cx: &mut TestAppContext) {
    let (_view, _server, _session, cx) = shell_window(cx);
    tab_to("Button", |l| l == "acme: workspace menu", cx);
    activate(cx, "enter");
    down_to("Notification settings", cx);
    activate(cx, "enter");
    assert!(
        find(&snapshot(cx), "Dialog", |l| l == "Notification settings").is_some(),
        "{}",
        outline(cx)
    );
}
