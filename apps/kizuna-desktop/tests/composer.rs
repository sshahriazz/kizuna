//! The composer (S5), headless: under #general's messages, named for the channel; typing in it
//! redraws neither the message list nor its screen, and a long draft draws other regions only
//! as the field grows a line (never the rail, the sidebar or the right panel); Enter sends, and the message shows at once
//! (sending); reply mode names the author and sends a reply; ↑ in an empty field edits your
//! last message and Esc gives the draft back; each channel keeps its own text and syncs it as a
//! draft; `@` lists the people known; a file shows as a tile with its progress; and the tree
//! matches its snapshot.

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::Body;
use kizuna_client_engine::MediaIntent;
use kizuna_client_view::composer::Mode;
use kizuna_desktop::shell::names::{DETAILS_VIEW, HEADER_VIEW, RAIL_VIEW, SIDEBAR_VIEW};
use kizuna_desktop::shell::{Place, Shell};
use kizuna_feature_composer::ComposerView;
use kizuna_feature_composer::names::COMPOSER_VIEW;
use kizuna_feature_messaging::names::ROW_VIEW;
use kizuna_session::{
    ChatMessage, Command, Event, History, IdentityCommand, IdentityReply, Intent, MessageId,
    MessageKind, MessagingCommand, MessagingReply, PersonId, Profile, RenderCounts, Reply, Session,
};
use kizuna_ui_kit::ActiveTheme as _;
use support::world::{id, no_drafts, shell, shell_window};
use support::{NOW_MS, TestServer, baseline, find, poke, snapshot, wait};

const MINUTE: i64 = 60_000;

/// Ada, the signed-in person (`support::signed_in`).
fn ada() -> PersonId {
    "00000000-0000-7000-8000-000000000001".parse().unwrap()
}

fn said(name: &str, seq: u64, author: PersonId, words: &str) -> ChatMessage {
    ChatMessage::new(
        id("general"),
        id(name),
        seq,
        author,
        MessageKind::Text(Body::plain(words)),
        NOW_MS - 10 * MINUTE + i64::try_from(seq).unwrap() * MINUTE,
    )
}

/// #general: Aiko asks, you answer.
fn history() -> History {
    let messages = vec![
        said("m1", 1, id("aiko"), "Is the build green?"),
        said("m2", 2, ada(), "First words"),
    ];
    History {
        last_seq: 2,
        messages,
        more_before: false,
        more_after: false,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    }
}

/// The server answers #general's first page, and who its people are.
fn answer_history(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory { channel, .. })
                    if *channel == id("general")
            )
        })
        .expect("the open channel asked for its history");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(history()))),
    ));
    poke(session, cx);
    if let Some(asked) =
        server.sent(|c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })))
    {
        let profiles = vec![
            Profile::new(ada(), "ada", "Ada"),
            Profile::new(id("aiko"), "aiko", "Aiko Tanaka"),
        ];
        server.say(Event::Reply(
            asked,
            Ok(Reply::Identity(IdentityReply::Profiles(profiles))),
        ));
        poke(session, cx);
    }
}

/// #general open with its history, and the composer.
fn open(
    cx: &mut TestAppContext,
) -> (
    TestServer,
    Entity<Session>,
    Entity<Shell>,
    Entity<ComposerView>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1000.0)));
    answer_history(&server, &session, cx);
    let shell = shell(&view, cx);
    let composer = shell.read_with(cx, |s, _| s.composer().clone());
    (server, session, shell, composer, cx)
}

/// The field takes focus.
fn focus(composer: &Entity<ComposerView>, cx: &mut VisualTestContext) {
    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
}

/// The field's words.
fn words(composer: &Entity<ComposerView>, cx: &mut VisualTestContext) -> String {
    composer.read_with(cx, |c, cx| c.editor().read(cx).editor().plain_text())
}

fn mode(composer: &Entity<ComposerView>, cx: &mut VisualTestContext) -> Mode {
    composer.read_with(cx, |c, _| c.mode())
}

/// The last message sent, and what it carried.
fn last_send(server: &TestServer) -> Option<Command> {
    server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })))
        .and_then(|id| server.command(id))
}

#[gpui::test]
fn it_shows_under_the_channel_named_for_it(cx: &mut TestAppContext) {
    let (_server, _session, _shell, composer, cx) = open(cx);
    assert_eq!(
        composer.read_with(cx, |c, _| c.channel()),
        Some(id("general"))
    );
    assert!(composer.read_with(cx, |c, _| c.height()) > gpui::px(0.));
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("MultilineTextInput", "Message #general"),
        ("Button", "Send"),
        ("Button", "Mention"),
        ("Button", "Emoji"),
        ("Button", "Attach"),
        ("Button", "Add"),
    ] {
        assert!(
            find(&tree, role, |l| l == name).is_some(),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
}

#[gpui::test]
fn typing_redraws_no_message_row_and_no_other_region(cx: &mut TestAppContext) {
    let (_server, _session, _shell, composer, cx) = open(cx);
    focus(&composer, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = counts.snapshot();
    assert!(drawn.contains_key(COMPOSER_VIEW), "{drawn:?}");

    // The first key turns on keyboard modality, which GPUI answers by drawing the whole window
    // once (focus rings show, hover hides); measure the typing after it.
    cx.simulate_input("S");
    cx.run_until_parked();
    let before = counts.snapshot();
    cx.simulate_input("hipping");
    cx.run_until_parked();
    let redrawn = counts.since(&before);
    assert_eq!(words(&composer, cx), "Shipping");
    assert!(!redrawn.contains_key(ROW_VIEW), "{redrawn:?}");
    assert!(!redrawn.contains_key(HEADER_VIEW), "{redrawn:?}");
    // Only the composer: no other region either (the thin views above it draw with any).
    assert_eq!(support::regions(redrawn), [COMPOSER_VIEW]);
}

#[gpui::test]
fn a_long_draft_and_its_sync_redraw_other_regions_only_as_the_field_grows(cx: &mut TestAppContext) {
    let (_server, _session, _shell, composer, cx) = open(cx);
    focus(&composer, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    // The first key's whole-window redraw (keyboard modality), as above; then 200 keys, as the
    // app bench's typing phase types them.
    cx.simulate_input("T");
    cx.run_until_parked();
    let before = counts.snapshot();
    let typed = "he launch checklist is ready for review, see the notes in design. ".repeat(3);
    let start = composer.read_with(cx, |c, _| c.height());
    let mut keys_drawing_others = Vec::new();
    for (i, c) in typed.chars().enumerate() {
        let at = counts.snapshot();
        cx.simulate_input(&c.to_string());
        cx.run_until_parked();
        // The thin views (banner, main, screen, list) draw with any frame; count cached regions.
        if support::regions(counts.since(&at))
            .iter()
            .any(|v| *v != COMPOSER_VIEW)
        {
            keys_drawing_others.push(i);
        }
    }
    // A line more (the field measures itself as it draws: the main column follows a key later).
    let line = cx.update(|_, cx| cx.theme().text.body.line_height);
    let grown = composer.read_with(cx, |c, _| c.height()) - start;
    let grew = (grown / line).round() as usize;
    assert!(
        keys_drawing_others.len() <= grew,
        "keys {keys_drawing_others:?} drew other regions; the field grew {grew} lines"
    );
    // The draft syncs a moment after the last key: nothing on screen changes.
    let at = counts.snapshot();
    wait(Duration::from_secs(2), cx);
    assert!(counts.since(&at).is_empty(), "{:?}", counts.since(&at));
    let redrawn = counts.since(&before);
    assert!(grew > 0, "the field grew a line ({grown:?}): {redrawn:?}");
    // The field growing lays the main column out again (the header draws with it; the banner is
    // a thin view, drawn with any frame); the rail, the sidebar and the right panel never draw.
    for region in [RAIL_VIEW, SIDEBAR_VIEW, DETAILS_VIEW] {
        assert!(!redrawn.contains_key(region), "{region}: {redrawn:?}");
    }
    let times = redrawn.get(HEADER_VIEW).copied().unwrap_or(0);
    assert!(
        times <= grew as u64,
        "the header drew {times} times, the field grew {grew}"
    );
}

#[gpui::test]
fn enter_sends_and_the_message_shows_at_once(cx: &mut TestAppContext) {
    let (server, _session, _shell, composer, cx) = open(cx);
    focus(&composer, cx);
    cx.simulate_input("Shipping it");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    let Some(Command::Messaging(MessagingCommand::SendMessage { channel, text, .. })) =
        last_send(&server)
    else {
        panic!("the message went")
    };
    assert_eq!((channel, text.as_str()), (id("general"), "Shipping it"));
    assert_eq!(words(&composer, cx), "", "the field empties at once");
    let tree = snapshot(cx);
    assert!(
        tree.root.walk().into_iter().any(|(_, n)| n
            .label
            .as_deref()
            .is_some_and(|l| l.contains("Shipping it"))),
        "yours shows, sending:\n{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn reply_mode_names_the_author_and_sends_a_reply(cx: &mut TestAppContext) {
    let (server, _session, _shell, composer, cx) = open(cx);
    let asked: MessageId = id("m1");
    composer.update_in(cx, |c, window, cx| c.reply_to(asked, window, cx));
    cx.run_until_parked();
    assert_eq!(mode(&composer, cx), Mode::Reply(asked));
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Label", |l| l == "Replying to Aiko Tanaka").is_some(),
        "{}",
        tree.root.outline()
    );
    assert!(find(&tree, "Button", |l| l == "Cancel reply").is_some());

    cx.simulate_input("Yes, green");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let Some(Command::Messaging(MessagingCommand::SendMessage { options, .. })) =
        last_send(&server)
    else {
        panic!("the reply went")
    };
    assert_eq!(options.reply_to, Some(asked));
    assert_eq!(mode(&composer, cx), Mode::Write, "back to writing");
}

#[gpui::test]
fn up_edits_your_last_message_and_esc_gives_the_draft_back(cx: &mut TestAppContext) {
    let (server, _session, _shell, composer, cx) = open(cx);
    focus(&composer, cx);
    cx.simulate_keystrokes("up");
    cx.run_until_parked();
    assert_eq!(mode(&composer, cx), Mode::Edit(id("m2")));
    assert_eq!(words(&composer, cx), "First words");
    let tree = snapshot(cx);
    assert!(find(&tree, "Label", |l| l == "Editing message").is_some());
    assert!(find(&tree, "Button", |l| l == "Save").is_some());

    cx.simulate_input(", changed");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let edit = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::EditMessage { .. })))
        .and_then(|id| server.command(id));
    let Some(Command::Messaging(MessagingCommand::EditMessage { message, text, .. })) = edit else {
        panic!("the edit went")
    };
    assert_eq!((message, text.as_str()), (id("m2"), "First words, changed"));
    assert_eq!(mode(&composer, cx), Mode::Write);

    // A draft is set aside while editing, and comes back with Esc.
    cx.simulate_input("my draft");
    composer.update_in(cx, |c, window, cx| c.edit(id("m2"), window, cx));
    cx.run_until_parked();
    assert_ne!(words(&composer, cx), "my draft");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(mode(&composer, cx), Mode::Write);
    assert_eq!(words(&composer, cx), "my draft");

    // Not empty: ↑ moves in the text, it edits nothing.
    cx.simulate_keystrokes("up");
    cx.run_until_parked();
    assert_eq!(mode(&composer, cx), Mode::Write);
}

#[gpui::test]
fn saving_an_unchanged_edit_sends_nothing(cx: &mut TestAppContext) {
    let (server, _session, _shell, composer, cx) = open(cx);
    focus(&composer, cx);
    cx.simulate_keystrokes("up");
    cx.run_until_parked();
    assert_eq!(mode(&composer, cx), Mode::Edit(id("m2")));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let edit =
        server.sent(|c| matches!(c, Command::Messaging(MessagingCommand::EditMessage { .. })));
    assert!(edit.is_none(), "nothing changed, nothing went");
    assert_eq!(mode(&composer, cx), Mode::Write);
    assert_eq!(words(&composer, cx), "");
}

#[gpui::test]
fn an_edit_started_from_a_reply_goes_back_to_the_reply(cx: &mut TestAppContext) {
    let (_server, _session, _shell, composer, cx) = open(cx);
    let asked: MessageId = id("m1");
    composer.update_in(cx, |c, window, cx| c.reply_to(asked, window, cx));
    focus(&composer, cx);
    let editing = composer.update_in(cx, |c, window, cx| c.edit(id("m2"), window, cx));
    cx.run_until_parked();
    assert!(editing);
    assert_eq!(mode(&composer, cx), Mode::Edit(id("m2")));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(
        mode(&composer, cx),
        Mode::Reply(asked),
        "the reply comes back"
    );
}

#[gpui::test]
fn each_channel_keeps_its_text_and_syncs_it_as_a_draft(cx: &mut TestAppContext) {
    let (server, session, shell, composer, cx) = open(cx);
    no_drafts(&server, &session, cx);
    focus(&composer, cx);
    cx.simulate_input("for general");
    wait(Duration::from_secs(2), cx);
    let synced = server.sent(|c| {
        matches!(c, Command::Messaging(MessagingCommand::UpdateDraft(d))
            if d.channel == id("general") && !d.clear)
    });
    assert!(synced.is_some(), "the draft synced a moment after typing");

    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |n, cx| n.open(Place::Channel(id("design")), cx));
    cx.run_until_parked();
    assert_eq!(
        composer.read_with(cx, |c, _| c.channel()),
        Some(id("design"))
    );
    assert_eq!(words(&composer, cx), "");
    nav.update(cx, |n, cx| n.open(Place::Channel(id("general")), cx));
    cx.run_until_parked();
    assert_eq!(words(&composer, cx), "for general");
}

#[gpui::test]
fn at_lists_the_people_known(cx: &mut TestAppContext) {
    let (_server, _session, _shell, composer, cx) = open(cx);
    focus(&composer, cx);
    cx.simulate_input("@ai");
    cx.run_until_parked();
    let options = composer.read_with(cx, |c, cx| c.editor().read(cx).popup_options());
    assert!(
        options.iter().any(|o| o.contains("Aiko Tanaka")),
        "{options:?}"
    );
    assert!(
        !options.iter().any(|o| o.contains("Ada")),
        "you aren't offered: {options:?}"
    );
}

#[gpui::test]
fn a_file_shows_as_a_tile_and_the_tree_matches_its_snapshot(cx: &mut TestAppContext) {
    let (_server, session, _shell, composer, cx) = open(cx);
    let attach = MediaIntent::AttachFile {
        channel: id("general"),
        source: "/tmp/design.fig".into(),
        filename: "design.fig".into(),
        size_bytes: 4_800_000,
        preview: None,
        made_here: false,
    };
    session.update(cx, |s, cx| {
        s.handle(Intent::Media(attach), cx);
    });
    cx.run_until_parked();
    composer.update_in(cx, |c, window, cx| c.reply_to(id("m1"), window, cx));
    cx.run_until_parked();
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Group", |l| l == "design.fig, 0.0 of 4.8 MB").is_some(),
        "{outline}"
    );
    assert!(find(&tree, "Button", |l| l == "Remove design.fig").is_some());
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("composer", &outline);
}
