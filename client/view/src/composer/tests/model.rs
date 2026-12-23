//! The model: the channel's name and rights, the modes, slow mode,
//! offline, your last message, and the topics it is built from.

use std::time::Duration;

use kizuna_client_core::backend::{
    ApiError, Command, ErrorCode, MessageGone, MessageKind, MessagingCommand, MessagingReply, Push,
    Reply, Status,
};
use kizuna_client_engine::{Intent, MessagingIntent, Topic};
use kizuna_rich_text::Fragment;

use super::super::{ContextBar, Mode, StatusKind, wire, words};
use super::{Desk, NOW_MS, ada, general, mei, mid, msg};
use crate::tests::ws;
use crate::{Refresh, ViewModel};

#[test]
fn it_names_the_channel_and_offers_send() {
    let desk = Desk::new(vec![]);
    let model = desk.model();
    assert_eq!(model.placeholder, "Message #general");
    assert_eq!(model.read_only, None);
    assert_eq!(model.send_label, "Send");
    assert_eq!(model.context, None);
    assert!(model.tiles.is_empty() && !model.has_files && model.settled);
    assert_eq!(model.status, None);
    assert!(model.may_send());
}

#[test]
fn a_channel_you_may_only_read_shows_the_strip() {
    let desk = Desk::with_channel(vec![], false);
    let model = desk.model();
    assert_eq!(
        model.read_only.as_deref(),
        Some("You can read #general but not post.")
    );
    assert!(!model.may_send());
}

#[test]
fn reply_mode_names_the_author() {
    let mut desk = Desk::new(vec![msg(1, mei(), "hello")]);
    desk.args.mode = Mode::Reply(mid(1));
    let model = desk.model();
    assert_eq!(
        model.context,
        Some(ContextBar::Reply {
            name: "Mei Chen".into(),
            label: "Replying to Mei Chen".into(),
        })
    );
    let bar = model
        .context
        .as_ref()
        .map(|b| (b.label(), b.cancel_label()));
    assert_eq!(bar, Some(("Replying to Mei Chen", "Cancel reply")));
    assert!(!model.mode_gone);
    assert_eq!(model.send_label, "Send");
}

#[test]
fn a_drafts_reply_names_its_author_before_the_message_is_loaded() {
    let mut desk = Desk::new(vec![]);
    desk.args.mode = Mode::Reply(mid(1));
    assert!(desk.model().mode_gone, "nobody known to name");
    desk.args.reply_author = Some(mei());
    let model = desk.model();
    assert!(!model.mode_gone);
    assert_eq!(
        model.context.as_ref().map(ContextBar::label),
        Some("Replying to Mei Chen")
    );

    // Loaded, and deleted: there is nothing to reply to.
    let mut desk = Desk::new(vec![msg(1, mei(), "hello")]);
    desk.args.mode = Mode::Reply(mid(1));
    desk.args.reply_author = Some(mei());
    desk.say(Push::MessageDeleted(MessageGone {
        channel: general(),
        message: mid(1),
    }));
    assert!(desk.model().mode_gone);
}

#[test]
fn edit_mode_says_so_and_saves() {
    let mut desk = Desk::new(vec![msg(1, ada(), "mine")]);
    desk.args.mode = Mode::Edit(mid(1));
    let model = desk.model();
    assert_eq!(
        model
            .context
            .as_ref()
            .map(|b| (b.label(), b.cancel_label())),
        Some(("Editing message", "Cancel editing"))
    );
    assert_eq!(model.send_label, "Save");
}

#[test]
fn a_threads_composer_edits_its_root_in_the_roots_channel() {
    // The composer is on the thread's own channel; the root (yours) is in #general.
    let mut desk = Desk::new(vec![msg(1, ada(), "mine")]);
    desk.args.channel = crate::tests::id("thread");
    desk.args.mode = Mode::Edit(mid(1));
    assert!(desk.model().mode_gone, "not in the thread's channel");

    desk.args.edit_in = Some(general());
    let model = desk.model();
    assert!(!model.mode_gone, "{model:?}");
    assert_eq!(
        model.context.as_ref().map(ContextBar::label),
        Some("Editing message")
    );
    let topics = super::super::ComposerModel::topics(&desk.engine, &desk.args);
    assert!(topics.contains(&Topic::Messages(general())), "the root's");
    assert!(topics.contains(&Topic::Messages(crate::tests::id("thread"))));
}

#[test]
fn a_mode_whose_message_is_gone_says_so() {
    let mut desk = Desk::new(vec![msg(1, ada(), "mine")]);
    desk.args.mode = Mode::Edit(mid(9));
    let model = desk.model();
    assert!(model.mode_gone && model.context.is_none());

    // Deleted while you were editing it.
    desk.args.mode = Mode::Edit(mid(1));
    desk.say(Push::MessageDeleted(MessageGone {
        channel: general(),
        message: mid(1),
    }));
    let model = desk.model();
    assert!(model.mode_gone, "{model:?}");
}

#[test]
fn up_edits_your_newest_message_with_words() {
    let mut system = msg(4, ada(), "");
    system.kind = MessageKind::Joined;
    let desk = Desk::new(vec![
        msg(1, ada(), "first"),
        msg(2, ada(), "second"),
        msg(3, mei(), "hers"),
        system,
    ]);
    assert_eq!(desk.model().last_mine, Some(mid(2)));

    let none = Desk::new(vec![msg(1, mei(), "hers")]);
    assert_eq!(none.model().last_mine, None);
}

#[test]
fn up_waits_for_a_message_still_in_the_outbox() {
    let mut desk = Desk::new(vec![msg(1, ada(), "first")]);
    let hello = Fragment::from_plain("hello");
    let send = |at| wire::send(Some(ws()), general(), &hello, Vec::new(), None, at);
    desk.handle(send(NOW_MS));
    let model = desk.model();
    assert_eq!(
        (model.last_mine, model.last_waits),
        (None, Some(words::STILL_SENDING)),
        "never the older one"
    );

    // Refused: it still is your newest.
    let sent = |desk: &Desk| {
        let sends =
            |c: &Command| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. }));
        desk.script.last(sends).expect("the message went").0
    };
    let refused = ApiError::new(ErrorCode::Forbidden, "No.");
    desk.reply(sent(&desk), Err(refused.into()));
    assert_eq!(desk.model().last_waits, Some(words::NOT_SENT));

    // One sent after it, and in: ↑ edits that one.
    desk.handle(send(NOW_MS + 1_000));
    let ok = MessagingReply::MessageSent {
        id: mid(2),
        seq: 2,
        created_at_ms: NOW_MS + 1_000,
        channel: general(),
        next_post_at_ms: None,
    };
    desk.reply(sent(&desk), Ok(Reply::Messaging(ok)));
    let model = desk.model();
    assert_eq!((model.last_mine, model.last_waits), (Some(mid(2)), None));
}

#[test]
fn only_words_of_a_new_message_can_be_scheduled() {
    let desk = Desk::new(vec![]);
    let model = desk.model();
    let why = |mode, empty| model.cannot_schedule(mode, empty);
    assert_eq!(why(Mode::Write, false), None);
    assert_eq!(why(Mode::Write, true), Some(words::SCHEDULE_EMPTY));
    assert_eq!(why(Mode::Reply(mid(1)), false), Some(words::SCHEDULE_REPLY));
    assert_eq!(
        why(Mode::Edit(mid(1)), false),
        Some(words::SCHEDULE_EDITING)
    );
    let mut post = model.clone();
    post.new_post = true;
    assert_eq!(
        post.cannot_schedule(Mode::Write, false),
        Some(words::SCHEDULE_POST)
    );
}

#[test]
fn slow_mode_counts_down_and_holds_the_send() {
    let mut desk = Desk::new(vec![]);
    let text = Fragment::from_plain("hello");
    desk.handle(wire::send(
        Some(ws()),
        general(),
        &text,
        Vec::new(),
        None,
        NOW_MS,
    ));
    let (sent, _) = desk
        .script
        .last(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })))
        .expect("the message went");
    desk.reply(
        sent,
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: mid(1),
            seq: 1,
            created_at_ms: NOW_MS,
            channel: general(),
            next_post_at_ms: Some(NOW_MS + 12_000),
        })),
    );
    let started = desk.moment();
    desk.args.now = started;
    let model = desk.model();
    let status = model.status.as_ref().expect("slow mode");
    assert_eq!(status.kind, StatusKind::Slow);
    assert_eq!(status.text, "12 s");
    assert_eq!(
        status.spoken,
        "Slow mode is on. You can send again in 12 s."
    );
    assert_eq!(model.slow_seconds(), 12);
    assert!(!model.may_send());

    // Rounded up: 11.5 s left reads 12 s; 0.2 s reads 1 s.
    desk.args.now = started + Duration::from_millis(500);
    assert_eq!(desk.model().slow_seconds(), 12);
    desk.args.now = started + Duration::from_millis(11_800);
    assert_eq!(desk.model().slow_seconds(), 1);
    desk.args.now = started + Duration::from_secs(12);
    let model = desk.model();
    assert_eq!((model.status.clone(), model.slow_seconds()), (None, 0));
}

#[test]
fn offline_says_what_you_send_waits() {
    let mut desk = Desk::new(vec![]);
    desk.status(Status::Offline);
    let model = desk.model();
    let status = model.status.as_ref().expect("offline");
    assert_eq!(status.kind, StatusKind::Offline);
    assert_eq!(status.text, "Will send when you're back online");
    // What you send waits in the outbox: it may still go.
    assert!(model.may_send());
}

#[test]
fn it_reads_only_the_topics_it_names() {
    let desk = Desk::new(vec![]);
    let topics = super::super::ComposerModel::topics(&desk.engine, &desk.args);
    for topic in [
        Topic::Connection,
        Topic::People,
        Topic::Channels(ws()),
        Topic::Messages(general()),
        Topic::Uploads,
    ] {
        assert!(topics.contains(&topic), "{topic:?}");
    }
    assert!(!topics.contains(&Topic::Drafts), "drafts are the host's");
    assert!(!topics.contains(&Topic::Typing(general())));
}

#[test]
fn a_new_message_from_someone_else_redraws_nothing() {
    let mut desk = Desk::new(vec![msg(1, ada(), "mine")]);
    let mut memo = desk.memo();
    let mut theirs = msg(2, mei(), "hi");
    theirs.created_at_ms = NOW_MS;
    desk.say(Push::MessagePosted(Box::new(theirs), None));
    assert_eq!(memo.refresh(&desk.engine, &desk.args), Refresh::Same);

    // Your own does: ↑ edits it now.
    let mut mine = msg(3, ada(), "again");
    mine.created_at_ms = NOW_MS;
    desk.say(Push::MessagePosted(Box::new(mine), None));
    assert_eq!(memo.refresh(&desk.engine, &desk.args), Refresh::Changed);
    assert_eq!(memo.model().last_mine, Some(mid(3)));
}

#[test]
fn an_edit_goes_as_the_engines_intent() {
    let mut desk = Desk::new(vec![msg(1, ada(), "mine")]);
    let text = Fragment::from_plain("changed");
    let intent = wire::edit(general(), mid(1), &text);
    let Intent::Messaging(MessagingIntent::Edit { formatted, .. }) = &intent else {
        panic!("an edit: {intent:?}")
    };
    assert!(formatted.is_some());
    desk.handle(intent);
    let edit = desk
        .script
        .last(|c| matches!(c, Command::Messaging(MessagingCommand::EditMessage { .. })));
    let Some((
        _,
        Command::Messaging(MessagingCommand::EditMessage {
            text, formatted, ..
        }),
    )) = edit
    else {
        panic!("the edit went")
    };
    // Plain words go as plain text.
    assert_eq!((text.as_str(), formatted), ("changed", None));
}
