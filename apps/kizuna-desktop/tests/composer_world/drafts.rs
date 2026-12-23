//! What the draft tests ask of the server and tell it, with the numbers it really gives: a save
//! is answered with the next number, a clearing with the number the draft had
//! (`modules/messaging/src/drafts.rs`).

use std::time::Duration;

use gpui::VisualTestContext;
use kizuna_client_core::backend::{
    Draft as ServerDraft, DraftHead, DraftPushed, DraftUpdate, ServerInfo, SessionStart,
};
use kizuna_client_view::composer::draft::{self, Draft, ReplyTo};
use kizuna_feature_messaging::Clock;
use kizuna_rich_text::Fragment;
use kizuna_session::{Command, MessagingCommand, MessagingReply, Push};

use super::{Desk, ada};
use crate::support::NOW_MS;
use crate::support::world::id;

pub fn is_save(c: &Command) -> bool {
    matches!(c, Command::Messaging(MessagingCommand::UpdateDraft(_)))
}

pub fn is_ask(c: &Command) -> bool {
    matches!(c, Command::Messaging(MessagingCommand::FetchDraft { .. }))
}

/// The drafts saved to the server, as they read.
pub fn saves(desk: &Desk) -> Vec<Draft> {
    let draft = |c| match c {
        Command::Messaging(MessagingCommand::UpdateDraft(d)) => draft::unpack(&d.update),
        _ => None,
    };
    desk.commands(is_save)
        .into_iter()
        .filter_map(draft)
        .collect()
}

pub fn written(words: &str, reply_to: Option<ReplyTo>) -> Draft {
    Draft {
        words: Fragment::from_plain(words),
        reply_to,
    }
}

/// The server's draft of #general, `seq`, changed at `at_ms`.
pub fn servers(draft: Option<&Draft>, seq: u64, at_ms: i64) -> MessagingReply {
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

/// The server has the last save, as number `seq`.
pub fn saved(desk: &Desk, seq: u64, cx: &mut VisualTestContext) {
    let done = MessagingReply::DraftSaved {
        seq,
        compact: false,
    };
    desk.answer(is_save, done, cx);
}

/// The server greets the new connection.
pub fn welcome(desk: &Desk, cx: &mut VisualTestContext) {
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

/// The clearings sent to the server.
pub fn clears(desk: &Desk) -> usize {
    let clear =
        |c: &Command| matches!(c, Command::Messaging(MessagingCommand::UpdateDraft(d)) if d.clear);
    desk.commands(clear).len()
}

/// The questions for a draft sent to the server.
pub fn asks(desk: &Desk) -> usize {
    desk.commands(is_ask).len()
}

/// Another device saved `words` in #general as number `seq`.
pub fn pushed(desk: &Desk, words: &str, seq: u64, cx: &mut VisualTestContext) {
    let pushed = DraftPushed {
        channel: id("general"),
        seq,
        update: draft::pack(&written(words, None)).unwrap(),
        replaces_seq: seq - 1,
        cleared: false,
    };
    desk.push(Push::DraftUpdated(pushed), cx);
}

/// Another device emptied #general's draft, at the number `seq` it had.
pub fn emptied_elsewhere(desk: &Desk, seq: u64, cx: &mut VisualTestContext) {
    let pushed = DraftPushed {
        channel: id("general"),
        seq,
        update: Vec::new(),
        replaces_seq: 0,
        cleared: true,
    };
    desk.push(Push::DraftUpdated(pushed), cx);
}

/// #general's draft emptied at number `seq`, at `at_ms`.
pub fn emptied(seq: u64, at_ms: i64) -> MessagingReply {
    let head = DraftHead {
        channel: id("general"),
        workspace: Some(id("acme")),
        last_seq: seq,
        cleared_seq: seq,
        updated_at_ms: at_ms,
        empty: true,
    };
    MessagingReply::Draft(ServerDraft {
        head: Some(head),
        updates: Vec::new(),
    })
}

/// The connection drops and comes back, said in the order a connection says it.
pub fn reconnect(desk: &Desk, cx: &mut VisualTestContext) {
    desk.offline(cx);
    welcome(desk, cx);
    desk.online(cx);
}

/// This computer's clock says `after_ms` past the tests' time.
pub fn clock(after_ms: i64, cx: &mut VisualTestContext) {
    let clock = Clock::fixed(NOW_MS + after_ms, Default::default());
    cx.update(|_, cx| kizuna_feature_messaging::set_clock(clock, cx));
}

/// The words this device keeps of `channel`'s draft until the server has them.
pub fn kept(desk: &Desk, channel: &str, cx: &mut VisualTestContext) -> Option<String> {
    desk.session.read_with(cx, |s, _| {
        let kept = s.engine().kept_draft(id(channel))?;
        Some(draft::unpack(&kept.bytes)?.words.plain_text())
    })
}
