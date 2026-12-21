//! DMs and group DMs, live (S8), headless: the sidebar lists the person's DMs under "Direct
//! messages" with their faces, presence and marks, and the rail's tile counts the unread; ⌘⇧K
//! shows every DM as a list box (↓ from its search field, Enter opens one); ⌘N opens the new
//! message picker, which finds people, chooses them by keys and goes to the DM with exactly
//! them (found, or made by the server); an open group's header renames and leaves it; the
//! composer (S5's) writes to the open DM. Each
//! screen's tree matches its snapshot, and a presence change or a connection update redraws
//! only what shows it.

#![allow(clippy::unwrap_used)]

mod dms_world;
mod support;

use dms_world::{answer, dm, dm_window, focused, found, place, presence, type_in};
use gpui::TestAppContext;
use kizuna_client_core::backend::PresenceState;
use kizuna_desktop::shell::Place;
use kizuna_desktop::shell::names::{RAIL_VIEW, SIDEBAR_VIEW, STATUS_BAR_VIEW};
use kizuna_feature_dms::names::{LIST_VIEW, NEW_MESSAGE};
use kizuna_feature_dms::{AllDirectMessages, LeaveGroup, NewMessage, RenameGroup};
use kizuna_session::{
    ChannelId, Command, ConversationCommand, ConversationReply, Event, MessagingCommand, PersonId,
    Push, RenderCounts, Reply,
};
use kizuna_ui_kit::shortcuts::ShortcutRegistry;
use support::world::{connected, id, shell};
use support::{activate, baseline, find, poke, snapshot};

#[gpui::test]
fn the_sidebar_lists_the_dms_and_the_rail_counts_the_unread(cx: &mut TestAppContext) {
    let (_view, _server, _session, cx) = dm_window(cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("TreeItem", "Direct messages"),
        ("TreeItem", "Aiko, online, 2 mentions"),
        ("TreeItem", "Mateo, away"),
        ("TreeItem", "Mei, Priya"),
        ("TreeItem", "Lars, offline"),
    ] {
        assert!(
            find(&tree, role, |l| l == name).is_some(),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(
        find(&tree, "Button", |l| l == "Direct messages, 1 unread").is_some(),
        "the rail's tile counts one unread DM:\n{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
}

#[gpui::test]
fn the_sidebar_opens_a_dm_by_keys(cx: &mut TestAppContext) {
    let (view, server, session, cx) = dm_window(cx);
    let shell = shell(&view, cx);
    // F6 to the sidebar lands on #general; ↓ past #design and the section's header.
    cx.simulate_keystrokes("f6 f6");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("option:general"));
    cx.simulate_keystrokes("down down down");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("option:Aiko"));
    activate(cx, "enter");
    assert_eq!(place(&shell, cx), Some(Place::Dm(id("with-aiko"))));
    let opened = server.sent(|c| {
        matches!(c, Command::Messaging(kizuna_session::MessagingCommand::FetchHistory { channel, .. }) if *channel == id("with-aiko"))
    });
    assert!(opened.is_some(), "the DM's history was asked for");
    poke(&session, cx);

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Heading", |l| l == "Aiko, online").is_some(),
        "the header names the person with their presence, heard once:\n{outline}"
    );
    assert!(
        find(&tree, "Label", |l| l == "Online").is_none(),
        "the presence isn't heard a second time:\n{outline}"
    );
    for button in ["Add people", "Call", "Details"] {
        assert!(
            find(&tree, "Button", |l| l == button).is_some(),
            "{button} is missing:\n{outline}"
        );
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("dm-conversation", &outline);
}

#[gpui::test]
fn all_direct_messages_lists_them_and_enter_opens_one(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = dm_window(cx);
    let shell = shell(&view, cx);
    cx.simulate_keystrokes("secondary-shift-k");
    cx.run_until_parked();
    assert_eq!(place(&shell, cx), Some(Place::DirectMessages));
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "ListBox", |l| l == "Direct messages").is_some(),
        "{outline}"
    );
    for name in [
        "Aiko, online, Still on for Friday?, 2 mentions",
        "Mateo, away, You: See you there",
        "Mei, Priya, Mei: Booked the table",
        "Lars, offline",
    ] {
        assert!(
            find(&tree, "ListBoxOption", |l| l == name).is_some(),
            "{name:?} is missing:\n{outline}"
        );
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("dm-list", &outline);

    // Into the main pane: F6 lands on its search field; ↓ goes on to the rows.
    cx.simulate_keystrokes("f6 f6 f6");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("field:Find a direct message"));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("option:Aiko"));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("option:Mateo"));
    activate(cx, "enter");
    assert_eq!(place(&shell, cx), Some(Place::Dm(id("with-mateo"))));
}

#[gpui::test]
fn the_picker_chooses_people_by_keys_and_opens_their_group(cx: &mut TestAppContext) {
    let (view, server, session, cx) = dm_window(cx);
    let shell = shell(&view, cx);
    let registered = cx.update(|_, cx| {
        cx.try_global::<ShortcutRegistry>()
            .is_some_and(|r| r.get(NEW_MESSAGE).is_some())
    });
    assert!(registered, "⌘N is in the registry");
    cx.simulate_keystrokes("secondary-n");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Dialog", |l| l == "New message").is_some(),
        "{}",
        tree.root.outline()
    );

    type_in("me", cx);
    found(&server, &session, &["mei", "mateo"], cx);
    // ↓ to Mateo, ↑ back to Mei; Enter chooses her and clears the field.
    cx.simulate_keystrokes("down up enter");
    cx.run_until_parked();
    type_in("pri", cx);
    found(&server, &session, &["priya"], cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for chip in ["Remove Mei", "Remove Priya"] {
        assert!(
            find(&tree, "Button", |l| l == chip).is_some(),
            "{chip} is missing:\n{outline}"
        );
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("new-dm", &outline);

    // Enter in the empty field goes: the group with exactly them is open already.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(place(&shell, cx), Some(Place::Dm(id("plans"))));
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Dialog", |l| l == "New message").is_none(),
        "the picker closed:\n{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn a_new_person_is_messaged_once_the_server_made_the_dm(cx: &mut TestAppContext) {
    let (view, server, session, cx) = dm_window(cx);
    let shell = shell(&view, cx);
    cx.dispatch_action(NewMessage);
    cx.run_until_parked();
    type_in("noor", cx);
    found(&server, &session, &["noor"], cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    // Backspace in the empty field drops her; Enter then goes nowhere.
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(find(&tree, "Button", |l| l == "Remove Noor").is_none());
    type_in("noor", cx);
    found(&server, &session, &["noor"], cx);
    cx.simulate_keystrokes("enter enter");
    cx.run_until_parked();

    let noor: PersonId = id("noor");
    let asked = server.sent(|c| {
        matches!(c, Command::Conversation(ConversationCommand::OpenDm { people }) if *people == [noor])
    });
    assert!(asked.is_some(), "the server was asked for the DM");
    let made = dm("with-noor", &["noor"], 0, None);
    answer(
        &server,
        &session,
        |c| matches!(c, Command::Conversation(ConversationCommand::OpenDm { .. })),
        Reply::Conversation(ConversationReply::Dm(made)),
        cx,
    );
    assert_eq!(place(&shell, cx), Some(Place::Dm(id("with-noor"))));
}

#[gpui::test]
fn a_group_is_renamed_and_left_from_its_header(cx: &mut TestAppContext) {
    let (view, server, session, cx) = dm_window(cx);
    let shell = shell(&view, cx);
    let plans: ChannelId = id("plans");
    shell.update(cx, |s, cx| {
        s.nav().update(cx, |nav, cx| nav.open(Place::Dm(plans), cx));
    });
    cx.run_until_parked();
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Heading", |l| l == "Mei, Priya, 3 people").is_some(),
        "{outline}"
    );
    for button in ["Add people", "Rename group", "Leave group"] {
        assert!(
            find(&tree, "Button", |l| l == button).is_some(),
            "{button} is missing:\n{outline}"
        );
    }

    cx.dispatch_action(RenameGroup);
    cx.run_until_parked();
    type_in("Dinner", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let renamed = server.sent(|c| {
        matches!(c, Command::Conversation(ConversationCommand::RenameGroupDm { channel, name }) if *channel == plans && name == "Dinner")
    });
    assert!(renamed.is_some(), "the new name went to the server");
    let mut named = dm("plans", &["mei", "priya"], 60, None);
    named.name = "Dinner".into();
    answer(
        &server,
        &session,
        |c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::RenameGroupDm { .. })
            )
        },
        Reply::Conversation(ConversationReply::Dm(named)),
        cx,
    );

    // The alert starts on Cancel; Tab to the danger action, Enter leaves.
    cx.dispatch_action(LeaveGroup);
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        find(&tree, "AlertDialog", |l| l == "Leave Dinner?").is_some()
            || find(&tree, "Dialog", |l| l == "Leave Dinner?").is_some(),
        "{}",
        tree.root.outline()
    );
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    activate(cx, "enter");
    let left = server.sent(|c| {
        matches!(c, Command::Conversation(ConversationCommand::LeaveGroupDm { channel }) if *channel == plans)
    });
    assert!(left.is_some(), "leaving went to the server");
    answer(
        &server,
        &session,
        |c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::LeaveGroupDm { .. })
            )
        },
        Reply::Conversation(ConversationReply::LeftDm { channel: plans }),
        cx,
    );
    assert_eq!(place(&shell, cx), Some(Place::DirectMessages));
}

#[gpui::test]
fn presence_redraws_the_sidebar_but_not_the_rail_and_the_list_skips_the_connection(
    cx: &mut TestAppContext,
) {
    let (_view, server, session, cx) = dm_window(cx);
    cx.dispatch_action(AllDirectMessages);
    cx.run_until_parked();
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = counts.snapshot();
    assert!(drawn.contains_key(LIST_VIEW), "{drawn:?}");

    let before = counts.snapshot();
    server.say(Event::Pushed(Push::PresenceChanged(presence(
        "aiko",
        PresenceState::Idle,
    ))));
    poke(&session, cx);
    let redrawn = counts.since(&before);
    assert!(redrawn.contains_key(SIDEBAR_VIEW), "{redrawn:?}");
    assert!(redrawn.contains_key(LIST_VIEW), "{redrawn:?}");
    assert!(!redrawn.contains_key(RAIL_VIEW), "{redrawn:?}");

    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn = support::regions(counts.since(&before));
    assert_eq!(redrawn, [STATUS_BAR_VIEW]);
}

#[gpui::test]
fn the_composer_writes_to_the_open_dm(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = dm_window(cx);
    let shell = shell(&view, cx);
    let aiko: ChannelId = id("with-aiko");
    shell.update(cx, |s, cx| {
        s.nav().update(cx, |nav, cx| nav.open(Place::Dm(aiko), cx));
    });
    cx.run_until_parked();
    let composer = shell.read_with(cx, |s, _| s.composer().clone());
    assert_eq!(composer.read_with(cx, |c, _| c.channel()), Some(aiko));

    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    type_in("See you Friday", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let sent = server.sent(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::SendMessage { channel, text, .. })
                if *channel == aiko && text == "See you Friday"
        )
    });
    assert!(sent.is_some(), "the message went to the DM");
}

#[gpui::test]
fn a_slow_search_says_searching_in_the_list_and_the_picker(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = dm_window(cx);
    let said = |cx: &mut gpui::VisualTestContext| {
        session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()))
    };
    let wait = |cx: &mut gpui::VisualTestContext| {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
    };

    // The DM list's filter: the server hasn't answered after delay-pending (the window's
    // motion is zeroed, so at once; the kit's form tests time the wait).
    cx.simulate_keystrokes("secondary-shift-k");
    cx.run_until_parked();
    cx.simulate_keystrokes("f6 f6 f6");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("field:Find a direct message"));
    type_in("ai", cx);
    wait(cx);
    assert_eq!(said(cx).as_deref(), Some("Searching…"));

    // The new-DM picker: the same, and the answer ends it.
    cx.simulate_keystrokes("secondary-n");
    cx.run_until_parked();
    let before = session.read_with(cx, |s, _| s.announcement().map(|a| a.serial));
    type_in("me", cx);
    wait(cx);
    let now = session.read_with(cx, |s, _| {
        s.announcement().map(|a| (a.serial, a.text.to_string()))
    });
    assert!(
        now.as_ref()
            .is_some_and(|(serial, text)| Some(*serial) != before && text == "Searching…"),
        "the picker said it too: {now:?}"
    );
    found(&server, &session, &["mei"], cx);
}

#[gpui::test]
fn nearing_the_sidebars_end_loads_the_next_page_of_dms(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = support::world::shell_window(cx);
    let page = kizuna_client_core::backend::DmPage {
        dms: dms_world::dms(),
        more: true,
    };
    let fetched = answer(
        &server,
        &session,
        |c| matches!(c, Command::Conversation(ConversationCommand::FetchDms(_))),
        Reply::Conversation(ConversationReply::Dms(page)),
        cx,
    );
    assert!(fetched);
    let more = |server: &support::TestServer| {
        server.all_sent(|c| {
            matches!(c, Command::Conversation(ConversationCommand::FetchDms(q)) if q.after.is_some())
        })
    };
    assert!(more(&server).is_empty(), "not until it nears the end");
    // The DMs are the sidebar's last rows: End there asks for the next page, once (G146).
    cx.simulate_keystrokes("f6 f6 end");
    cx.run_until_parked();
    assert_eq!(more(&server).len(), 1, "the next page");
    cx.simulate_keystrokes("up");
    cx.run_until_parked();
    assert_eq!(more(&server).len(), 1, "one on its way at a time");
}

/// G47: an empty DM says whose conversation it starts under the DM glyph, as v1's did, never a
/// channel's words; a group says its title.
#[gpui::test]
fn an_empty_dm_says_whose_conversation_it_starts(cx: &mut TestAppContext) {
    use kizuna_session::{History, MessagingReply};

    let (view, server, session, cx) = dm_window(cx);
    let shell = shell(&view, cx);
    for (channel, sentence) in [
        (
            "with-lars",
            "This is the start of your conversation with Lars.",
        ),
        ("plans", "This is the start of Mei, Priya."),
    ] {
        shell.update(cx, |s, cx| {
            s.nav()
                .update(cx, |nav, cx| nav.open(Place::Dm(id(channel)), cx));
        });
        cx.run_until_parked();
        let asked = server
            .sent(|c| {
                matches!(
                    c,
                    Command::Messaging(MessagingCommand::FetchHistory { channel: at, .. })
                        if *at == id(channel)
                )
            })
            .expect("its history was asked for");
        let empty = History {
            messages: Vec::new(),
            more_before: false,
            more_after: false,
            last_seq: 0,
            quoted: Vec::new(),
            threads: Vec::new(),
        };
        server.say(Event::Reply(
            asked,
            Ok(Reply::Messaging(MessagingReply::History(empty))),
        ));
        poke(&session, cx);
        let tree = snapshot(cx);
        let outline = tree.root.outline();
        assert!(outline.contains(sentence), "{channel}:\n{outline}");
        assert!(outline.contains("No messages yet"), "{channel}:\n{outline}");
    }
}
