//! Drafts that aren't lost (G97), headless: the message a draft replies to is kept with it, here
//! and across devices; a draft typed offline, or a moment before quitting, is there at the next
//! launch and goes to the server then, without its channel being opened; one another device
//! changed later wins; one too long to sync is kept on this device, said once; and another
//! person signing in never sees any.

#![allow(clippy::unwrap_used)]

mod composer_world;
mod support;

use std::sync::Arc;
use std::time::Duration;

use composer_world::{Desk, ada, open};
use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Draft as ServerDraft, DraftHead, DraftPushed, DraftUpdate};
use kizuna_client_view::composer::draft::{self, Draft, ReplyTo};
use kizuna_client_view::composer::{Mode, words};
use kizuna_rich_text::Fragment;
use kizuna_session::{
    Command, CommandId, MemoryStores, MessagingCommand, MessagingReply, Push, Session,
    init_as_server_keeping,
};
use support::world::{answer_channels, id, shell, workspace};
use support::{NOW_MS, TestServer, kit, poke, wait, window};

fn is_save(c: &Command) -> bool {
    matches!(c, Command::Messaging(MessagingCommand::UpdateDraft(_)))
}

fn is_ask(c: &Command) -> bool {
    matches!(c, Command::Messaging(MessagingCommand::FetchDraft { .. }))
}

/// The drafts saved to the server, as they read.
fn saves(desk: &Desk) -> Vec<Draft> {
    let draft = |c| match c {
        Command::Messaging(MessagingCommand::UpdateDraft(d)) => draft::unpack(&d.update),
        _ => None,
    };
    desk.commands(is_save)
        .into_iter()
        .filter_map(draft)
        .collect()
}

fn written(words: &str, reply_to: Option<ReplyTo>) -> Draft {
    Draft {
        words: Fragment::from_plain(words),
        reply_to,
    }
}

/// The server's draft of #general, `seq`, changed at `at_ms`.
fn servers(draft: Option<&Draft>, seq: u64, at_ms: i64) -> MessagingReply {
    let head = DraftHead {
        channel: id("general"),
        workspace: Some(id("acme")),
        last_seq: seq,
        cleared_seq: 0,
        updated_at_ms: at_ms,
        empty: draft.is_none(),
    };
    let updates = draft.map(|draft| DraftUpdate {
        seq,
        update: draft::pack(draft).unwrap(),
    });
    MessagingReply::Draft(ServerDraft {
        head: (seq > 0).then_some(head),
        updates: updates.into_iter().collect(),
    })
}

/// A run of the app keeping what it must in `stores`, with "acme" open at #general; `online`
/// or not.
fn run<'a>(
    stores: &MemoryStores,
    online: bool,
    cx: &'a mut TestAppContext,
) -> (Desk, &'a mut VisualTestContext) {
    let server = TestServer::default();
    let session: Entity<Session> = cx.update(|cx| {
        init_as_server_keeping(Box::new(server.clone()), Arc::new(stores.clone()), cx)
    });
    let (view, cx) = window(&session, cx);
    let connected = support::world::connected(10);
    server.say(kizuna_session::Event::Status(connected));
    poke(&session, cx);
    server.say(kizuna_session::Event::Pushed(Push::WorkspaceCreated(
        workspace("acme"),
    )));
    poke(&session, cx);
    answer_channels(&server, &session, "acme", cx);
    let shell = shell(&view, cx);
    let composer = shell.read_with(cx, |s, _| s.composer().clone());
    let desk = Desk {
        server,
        session,
        shell,
        composer,
    };
    if !online {
        desk.offline(cx);
    }
    desk.focus(cx);
    (desk, cx)
}

/// What quitting does (the app's hook; GPUI then waits for the future).
fn quit(desk: &Desk, cx: &mut VisualTestContext) {
    drop(desk.composer.update(cx, |c, cx| c.at_quit(cx)));
    cx.run_until_parked();
}

#[gpui::test]
fn the_message_a_draft_replies_to_is_kept_here_and_on_the_server(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    desk.composer
        .update_in(cx, |c, window, cx| c.reply_to(id("m1"), window, cx));
    cx.simulate_input("yes");
    desk.go("design", cx);
    assert_eq!(desk.mode(cx), Mode::Write);
    let to = ReplyTo {
        message: id("m1"),
        author: id("aiko"),
    };
    let saved = saves(&desk);
    assert_eq!(saved.last().and_then(|d| d.reply_to), Some(to));
    desk.go("general", cx);
    assert_eq!(desk.mode(cx), Mode::Reply(id("m1")), "it comes back");
    assert_eq!(desk.words(cx), "yes");
    assert!(desk.reads("Replying to Aiko Tanaka", cx));
}

#[gpui::test]
fn a_reply_begun_on_another_device_comes_with_its_message(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let to = ReplyTo {
        message: id("old"),
        author: id("aiko"),
    };
    let update = draft::pack(&written("from my phone", Some(to))).unwrap();
    let pushed = DraftPushed {
        channel: id("general"),
        seq: 1,
        update,
        replaces_seq: 0,
        cleared: false,
    };
    desk.push(Push::DraftUpdated(pushed), cx);
    assert_eq!(desk.words(cx), "from my phone");
    assert_eq!(desk.mode(cx), Mode::Reply(id("old")));
    // The message isn't loaded here, and the bar names its author all the same.
    assert!(desk.reads("Replying to Aiko Tanaka", cx));
}

#[gpui::test]
fn a_draft_typed_offline_is_there_after_quitting_and_goes_when_online(cx: &mut TestAppContext) {
    kit(cx);
    let stores = MemoryStores::default();
    {
        let (desk, cx) = run(&stores, false, cx);
        cx.simulate_input("half a thought");
        quit(&desk, cx);
        assert!(saves(&desk).is_empty(), "offline: nothing went");
    }
    let (desk, cx) = run(&stores, true, cx);
    assert_eq!(desk.words(cx), "half a thought", "at once");
    assert!(
        saves(&desk).is_empty(),
        "the server is asked for its own first"
    );
    desk.answer(is_ask, servers(None, 0, 0), cx);
    let sent = saves(&desk);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].same(&written("half a thought", None)));
    // Taken: this device no longer keeps it.
    saved(&desk, 1, cx);
    let kept = |cx: &mut VisualTestContext| {
        desk.session
            .read_with(cx, |s, _| s.engine().kept_draft(id("general")).is_some())
    };
    assert!(!kept(cx));
}

/// The server has the last save, as number `seq`.
fn saved(desk: &Desk, seq: u64, cx: &mut VisualTestContext) {
    let done = MessagingReply::DraftSaved {
        seq,
        compact: false,
    };
    desk.answer(is_save, done, cx);
}

#[gpui::test]
fn the_one_changed_last_wins(cx: &mut TestAppContext) {
    kit(cx);
    for (at_ms, shown) in [
        (NOW_MS + 60_000, "from my phone"),
        (NOW_MS - 60_000, "half a thought"),
    ] {
        let stores = MemoryStores::default();
        {
            let (desk, cx) = run(&stores, false, cx);
            cx.simulate_input("half a thought");
            quit(&desk, cx);
        }
        let (desk, cx) = run(&stores, true, cx);
        let phone = written("from my phone", None);
        desk.answer(is_ask, servers(Some(&phone), 4, at_ms), cx);
        assert_eq!(desk.words(cx), shown);
        let went = saves(&desk).len();
        assert_eq!(went, usize::from(shown == "half a thought"), "{shown}");
    }
}

#[gpui::test]
fn a_draft_of_another_channel_goes_without_opening_it(cx: &mut TestAppContext) {
    kit(cx);
    let stores = MemoryStores::default();
    {
        let (desk, cx) = run(&stores, false, cx);
        desk.go("design", cx);
        desk.focus(cx);
        cx.simulate_input("about the rail");
        desk.go("general", cx);
        quit(&desk, cx);
    }
    let (desk, cx) = run(&stores, true, cx);
    // #general's own question, then #design's.
    for _ in 0..3 {
        let ask = desk.server.all_sent(is_ask).last().copied().unwrap();
        answer_empty(&desk, ask, cx);
    }
    let sent = saves(&desk);
    assert!(
        sent.iter()
            .any(|d| d.same(&written("about the rail", None))),
        "{sent:?}"
    );
}

/// The server has no draft where command `ask` asked.
fn answer_empty(desk: &Desk, ask: CommandId, cx: &mut VisualTestContext) {
    let reply = kizuna_session::Reply::Messaging(servers(None, 0, 0));
    desk.say(kizuna_session::Event::Reply(ask, Ok(reply)), cx);
}

#[gpui::test]
fn one_too_long_to_sync_stays_here_and_is_said_once(cx: &mut TestAppContext) {
    kit(cx);
    let stores = MemoryStores::default();
    // Words that don't compress much, past the 256 KiB the server keeps.
    let long: String = (0..40_000_u32)
        .map(|n| format!("{n:x}-{} ", n.wrapping_mul(2_654_435_761)))
        .collect();
    {
        let (desk, cx) = run(&stores, true, cx);
        let editor = desk.composer.read_with(cx, |c, _| c.editor().clone());
        editor.update(cx, |e, cx| e.update_editor(cx, |e| e.insert_text(&long)));
        cx.run_until_parked();
        wait(Duration::from_secs(2), cx);
        assert!(saves(&desk).is_empty(), "the server would refuse it");
        assert!(desk.reads(words::TOO_BIG_TO_SYNC, cx));
        cx.simulate_input("x");
        wait(Duration::from_secs(2), cx);
        assert!(!desk.reads(words::TOO_BIG_TO_SYNC, cx), "once");
        quit(&desk, cx);
    }
    let (desk, cx) = run(&stores, true, cx);
    assert_eq!(desk.words(cx).len(), long.len() + 1, "and is there again");
}

#[gpui::test]
fn after_a_send_nothing_comes_back_at_the_next_launch(cx: &mut TestAppContext) {
    kit(cx);
    let stores = MemoryStores::default();
    {
        let (desk, cx) = run(&stores, true, cx);
        cx.simulate_input("sent it");
        wait(Duration::from_secs(2), cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        quit(&desk, cx);
    }
    let (desk, cx) = run(&stores, false, cx);
    assert_eq!(desk.words(cx), "");
}

#[gpui::test]
fn signing_out_leaves_no_draft_behind(cx: &mut TestAppContext) {
    kit(cx);
    let stores = MemoryStores::default();
    {
        let (desk, cx) = run(&stores, false, cx);
        cx.simulate_input("private");
        wait(Duration::from_secs(2), cx);
        desk.session.update(cx, |s, cx| s.sign_out(cx));
        cx.run_until_parked();
    }
    let (desk, cx) = run(&stores, true, cx);
    assert_eq!(desk.words(cx), "");
    assert_eq!(
        ada(),
        desk.session.read_with(cx, |s, _| s.engine().me()).unwrap()
    );
}

#[gpui::test]
fn a_connection_that_drops_mid_save_sends_the_draft_again(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("keep me");
    wait(Duration::from_secs(2), cx);
    assert_eq!(saves(&desk).len(), 1);
    desk.offline(cx);
    desk.online(cx);
    welcome(&desk, cx);
    assert_eq!(saves(&desk).len(), 2, "the first may never be answered");
    saved(&desk, 1, cx);
    welcome(&desk, cx);
    assert_eq!(saves(&desk).len(), 2, "the server has it");
}

/// The server greets the new connection.
fn welcome(desk: &Desk, cx: &mut VisualTestContext) {
    use kizuna_client_core::backend::{ServerInfo, SessionStart};
    let info = ServerInfo {
        server_version: "1".into(),
        protocol: 1,
        min_client_version: String::new(),
        heartbeat_interval: Duration::from_secs(30),
        session_id: "1".into(),
        principal_id: Some(ada()),
        start: SessionStart::Resync,
        presence_kept: false,
    };
    desk.say(kizuna_session::Event::Welcome(info), cx);
}
