//! The composer's drafts (S5), headless: your own save answered after a send doesn't put the
//! sent words back; a draft from another device replaces an untouched field; a save that
//! failed goes again with the next sync; and the drafts still waiting go as the app quits,
//! which waits for their answers.

#![allow(clippy::unwrap_used)]

mod support;

use std::future::Future as _;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{BackendError, DraftPushed, Refusal};
use kizuna_client_view::composer::draft;
use kizuna_desktop::shell::{Place, Shell};
use kizuna_feature_composer::ComposerView;
use kizuna_rich_text::{Block, Fragment, Line, Marks};
use kizuna_session::{
    Command, CommandId, Event, MessagingCommand, MessagingReply, Push, Reply, Session,
};
use support::world::{id, no_drafts, shell, shell_window};
use support::{TestServer, poke, wait};

/// #general open with no draft, and the composer with the field focused.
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
    cx.run_until_parked();
    let shell = shell(&view, cx);
    let composer = shell.read_with(cx, |s, _| s.composer().clone());
    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    no_drafts(&server, &session, cx);
    (server, session, shell, composer, cx)
}

/// The field's words.
fn words(composer: &Entity<ComposerView>, cx: &mut VisualTestContext) -> String {
    composer.read_with(cx, |c, cx| c.editor().read(cx).editor().plain_text())
}

/// The draft saves sent for #general: `clear` picks the clearings or the others.
fn saves(server: &TestServer, clear: bool) -> Vec<CommandId> {
    server.all_sent(|c| {
        matches!(c, Command::Messaging(MessagingCommand::UpdateDraft(d))
            if d.channel == id("general") && d.clear == clear)
    })
}

/// What the server says, taken in.
fn say(server: &TestServer, session: &Entity<Session>, event: Event, cx: &mut VisualTestContext) {
    server.say(event);
    poke(session, cx);
}

/// The server answers draft save `asked` with number `seq`.
fn saved(
    server: &TestServer,
    session: &Entity<Session>,
    asked: CommandId,
    seq: u64,
    cx: &mut VisualTestContext,
) {
    let answer = Ok(Reply::Messaging(MessagingReply::DraftSaved {
        seq,
        compact: false,
    }));
    say(server, session, Event::Reply(asked, answer), cx);
}

/// `words` as a draft's update, as another device would write it.
fn draft_of(words: &str) -> Vec<u8> {
    let mut line = Line::new(Block::Paragraph);
    line.push_text(words, &Marks::default());
    let draft = draft::Draft {
        words: Fragment { lines: vec![line] },
        reply_to: None,
    };
    draft::pack(&draft).unwrap()
}

#[gpui::test]
fn your_own_save_answered_after_a_send_doesnt_come_back(cx: &mut TestAppContext) {
    let (server, session, _shell, composer, cx) = open(cx);
    cx.simulate_input("hello");
    wait(Duration::from_secs(2), cx);
    let [hello] = saves(&server, false)[..] else {
        panic!("the draft synced once")
    };
    // Sent before the save is answered: the field empties, and the draft is cleared.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(words(&composer, cx), "");
    let [clearing] = saves(&server, true)[..] else {
        panic!("the send cleared the draft")
    };

    // The save before it is answered: its words don't come back.
    saved(&server, &session, hello, 1, cx);
    assert_eq!(words(&composer, cx), "");
    saved(&server, &session, clearing, 1, cx);
    assert_eq!(words(&composer, cx), "");
    assert_eq!(saves(&server, false).len(), 1, "nothing saved again");
}

#[gpui::test]
fn a_draft_from_another_device_replaces_an_untouched_field(cx: &mut TestAppContext) {
    let (server, session, _shell, composer, cx) = open(cx);
    let pushed = |seq, words| {
        Event::Pushed(Push::DraftUpdated(DraftPushed {
            channel: id("general"),
            seq,
            update: draft_of(words),
            replaces_seq: seq - 1,
            cleared: false,
        }))
    };
    say(&server, &session, pushed(1, "from my phone"), cx);
    assert_eq!(words(&composer, cx), "from my phone");

    // Typed here and not saved yet: what you typed wins.
    cx.simulate_input(", and here");
    say(&server, &session, pushed(2, "from my tablet"), cx);
    assert_eq!(words(&composer, cx), "from my phone, and here");
}

/// An error answer means the save is no longer on its way: the next sync sends it again (one
/// still on its way, with the same words, isn't sent twice).
#[gpui::test]
fn a_save_that_failed_goes_again_with_the_next_sync(cx: &mut TestAppContext) {
    let (server, session, shell, composer, cx) = open(cx);
    cx.simulate_input("keep me");
    wait(Duration::from_secs(2), cx);
    let [first] = saves(&server, false)[..] else {
        panic!("the draft synced once")
    };
    let refused = Err(BackendError::Refused(Refusal::NotConnected));
    say(&server, &session, Event::Reply(first, refused), cx);

    // Leaving the channel syncs what wasn't acknowledged.
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |n, cx| n.open(Place::Channel(id("design")), cx));
    cx.run_until_parked();
    assert_eq!(
        composer.read_with(cx, |c, _| c.channel()),
        Some(id("design"))
    );
    assert_eq!(saves(&server, false).len(), 2, "the save went again");
}

#[gpui::test]
fn quitting_sends_the_drafts_waiting_and_waits_for_their_answers(cx: &mut TestAppContext) {
    let (server, _session, _shell, composer, cx) = open(cx);
    cx.simulate_input("half a thought");
    cx.run_until_parked();
    assert!(
        saves(&server, false).is_empty(),
        "not synced yet: typing just paused"
    );
    // What the app's quit hook runs; GPUI then waits for it (up to its shutdown timeout),
    // and no poll comes.
    let mut quit = Box::pin(composer.update(cx, |c, cx| c.at_quit(cx)));
    let [save] = saves(&server, false)[..] else {
        panic!("synced on the way out")
    };
    let mut task = Context::from_waker(Waker::noop());
    assert!(
        quit.as_mut().poll(&mut task).is_pending(),
        "not answered yet"
    );
    server.say(Event::Reply(
        save,
        Ok(Reply::Messaging(MessagingReply::DraftSaved {
            seq: 1,
            compact: false,
        })),
    ));
    assert_eq!(quit.as_mut().poll(&mut task), Poll::Ready(()));
}

/// The test's end quits the app (`gpui::test` does, after the body; quitting twice isn't
/// possible): with this save never answered, the quit hook's future stays pending, and GPUI's
/// shutdown goes on after its timeout, or this test would never end.
#[gpui::test]
fn a_quit_whose_saves_are_never_answered_still_ends(cx: &mut TestAppContext) {
    let (server, _session, _shell, composer, cx) = open(cx);
    cx.simulate_input("lost in the dark");
    cx.run_until_parked();
    let mut quit = Box::pin(composer.update(cx, |c, cx| c.at_quit(cx)));
    assert_eq!(saves(&server, false).len(), 1, "synced on the way out");
    let mut task = Context::from_waker(Waker::noop());
    assert!(quit.as_mut().poll(&mut task).is_pending());
}
