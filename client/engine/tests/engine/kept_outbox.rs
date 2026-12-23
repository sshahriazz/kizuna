//! The outbox kept across quitting (O4): sends kept as they are queued,
//! sent again after a restart under the key they went with, in the order
//! written; failed ones back as "Not sent"; another person's never shown
//! or sent; damaged rows dropped; bounded; a failing store falls back to
//! memory.

use std::sync::{Arc, Mutex};

use kizuna_client_core::backend::{
    ApiError, BackendError, ErrorCode, History, MessagingCommand, MessagingReply, Refusal, Reply,
    messages,
};
use kizuna_client_engine::local_store::{Batch, Entry, LocalStore, MemoryStore, StoreError, Table};
use kizuna_client_engine::{Effect, Intent, OUTBOX_BYTES_MAX, OUTBOX_FULL, OUTBOX_MAX, Outcome};
use kizuna_client_store::{Delivery, LocalId};

use crate::support::*;

/// This computer's time when the tests write and start (ms since the
/// epoch).
const WALL: i64 = 1_800_000_000_000;

/// A day and a bit, in ms: past the server's key window.
const PAST_THE_WINDOW: i64 = 25 * 3_600_000;

/// The store on disk, shared by the runs of the app (each gets a handle).
#[derive(Clone, Default)]
pub(crate) struct Disk(Arc<Mutex<(MemoryStore, bool)>>);

impl Disk {
    /// The outbox's rows.
    pub(crate) fn rows(&self) -> Vec<Entry> {
        self.0.lock().unwrap().0.scan(Table::Outbox, &[]).unwrap()
    }

    /// The drafts' rows (G97).
    pub(crate) fn drafts(&self) -> Vec<Entry> {
        self.0.lock().unwrap().0.scan(Table::Drafts, &[]).unwrap()
    }

    /// The snapshots' rows (O5).
    pub(crate) fn snapshots(&self) -> Vec<Entry> {
        self.0
            .lock()
            .unwrap()
            .0
            .scan(Table::Snapshots, &[])
            .unwrap()
    }

    fn put(&self, key: Vec<u8>, value: &[u8]) {
        self.put_in(Table::Outbox, key, value);
    }

    pub(crate) fn put_in(&self, table: Table, key: Vec<u8>, value: &[u8]) {
        let mut batch = Batch::new();
        batch.put(table, key, value);
        self.0.lock().unwrap().0.apply(&batch).unwrap();
    }

    pub(crate) fn wiped(&self) -> bool {
        self.0.lock().unwrap().1
    }
}

impl LocalStore for Disk {
    fn format(&self) -> Result<u32, StoreError> {
        self.0.lock().unwrap().0.format()
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
        self.0.lock().unwrap().0.get(table, key)
    }

    fn scan(&self, table: Table, prefix: &[u8]) -> Result<Vec<Entry>, StoreError> {
        self.0.lock().unwrap().0.scan(table, prefix)
    }

    fn apply(&mut self, batch: &Batch) -> Result<(), StoreError> {
        self.0.lock().unwrap().0.apply(batch)
    }

    fn wipe(self: Box<Self>) -> Result<(), StoreError> {
        *self.0.lock().unwrap() = (MemoryStore::new(), true);
        Ok(())
    }
}

/// A store that can't be written (a locked file, a full disk).
pub(crate) struct Locked;

impl LocalStore for Locked {
    fn format(&self) -> Result<u32, StoreError> {
        Ok(0)
    }

    fn get(&self, _: Table, _: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(None)
    }

    fn scan(&self, _: Table, _: &[u8]) -> Result<Vec<Entry>, StoreError> {
        Ok(Vec::new())
    }

    fn apply(&mut self, _: &Batch) -> Result<(), StoreError> {
        Err(StoreError::Unavailable("locked".into()))
    }

    fn wipe(self: Box<Self>) -> Result<(), StoreError> {
        Ok(())
    }
}

/// A run of the app as `who`, its keys starting `run`, keeping its
/// outbox in `disk` (the warnings that gave are in the next poll).
pub(crate) fn start(status: Status, run: u8, who: StoredSession, disk: &Disk) -> (Engine, Script) {
    let script = Script::run(status, run);
    let mut e = Engine::new(Box::new(script.clone()), Mode::Live { account: Some(who) });
    e.poll(at(0));
    assert!(e.keep_outbox(Box::new(disk.clone()), WALL, at(0)));
    (e, script)
}

/// Bob, signed in on the same device.
pub(crate) fn bob() -> StoredSession {
    let mut bob = account();
    let who: PersonId = id("bob");
    bob.principal.id = who.to_string();
    bob.principal.username = "bob".into();
    bob
}

/// You write `text` to `channel`, at `written`.
fn write_at(e: &mut Engine, channel: &str, text: &str, written: i64) -> Outcome {
    e.handle(
        Intent::SendMessage {
            workspace: id("team"),
            channel: ch(channel),
            text: text.into(),
            written_at_ms: written,
        },
        at(1),
    )
}

pub(crate) fn write(e: &mut Engine, channel: &str, text: &str) -> LocalId {
    let Outcome::Posted(local) = write_at(e, channel, text, WALL) else {
        panic!("posted")
    };
    local
}

/// The sends that went since last asked: (id, channel, text).
pub(crate) fn sends(script: &Script) -> Vec<(CommandId, ChannelId, String)> {
    script
        .take_sent()
        .into_iter()
        .filter_map(|(id, c)| match c {
            Command::Messaging(MessagingCommand::SendMessage { channel, text, .. }) => {
                Some((id, channel, text))
            }
            _ => None,
        })
        .collect()
}

/// The server's answer: the send is message `message`, `seq`.
fn landed(channel: &str, message: &str, seq: u64) -> Result<Reply, BackendError> {
    Ok(Reply::Messaging(MessagingReply::MessageSent {
        id: id(message),
        seq,
        created_at_ms: 50,
        channel: ch(channel),
        next_post_at_ms: None,
    }))
}

fn forbidden() -> BackendError {
    BackendError::Api(ApiError::new(ErrorCode::Forbidden, "You can't post here."))
}

/// What the log got in the next poll.
pub(crate) fn warnings(e: &mut Engine) -> Vec<String> {
    e.poll(at(1))
        .effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Warn(line) => Some(line),
            _ => None,
        })
        .collect()
}

#[test]
fn a_send_queued_offline_goes_after_a_restart_under_its_key() {
    let disk = Disk::default();
    let (mut e, script) = start(Status::Connecting, 1, account(), &disk);
    let local = write(&mut e, "general", "see you <!here>");
    let [(first, ..)] = sends(&script).try_into().unwrap();
    assert_eq!(disk.rows().len(), 1, "kept as it was queued");
    script.say(Event::Queued(first));
    e.poll(at(1));
    let shown = e.messages().outgoing_message(local).unwrap();
    assert_eq!(shown.delivery, Delivery::Queued);
    let key = script.key_of(first).unwrap();
    drop(e);

    // The app starts again, still offline: it goes again, under the key.
    let (mut e, script) = start(Status::Connecting, 2, account(), &disk);
    let [(again, channel, text)] = sends(&script).try_into().unwrap();
    assert_eq!((channel, text.as_str()), (ch("general"), "see you <!here>"));
    assert_eq!(script.key_of(again), Some(key), "the first run's key");
    let shown = e.messages().outgoing(ch("general")).next().unwrap().clone();
    assert_eq!(shown.delivery, Delivery::Sending);
    assert_eq!(shown.written_at_ms, WALL);
    assert_eq!(
        shown.body.form().mentions().count(),
        1,
        "its form, built once"
    );
    e.poll(at(1));

    script.say(Event::Reply(again, landed("general", "m1", 1)));
    e.poll(at(2));
    assert!(e.messages().outgoing(ch("general")).next().is_none());
    assert!(disk.rows().is_empty(), "answered: no longer kept");
}

#[test]
fn kept_sends_go_again_in_the_order_written() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    write(&mut e, "general", "one");
    write(&mut e, "random", "two");
    write(&mut e, "general", "three");
    drop(e);

    let (e, script) = start(Status::Connecting, 2, account(), &disk);
    let went: Vec<(ChannelId, String)> = sends(&script)
        .into_iter()
        .map(|(_, channel, text)| (channel, text))
        .collect();
    assert_eq!(
        went,
        [
            (ch("general"), "one".to_owned()),
            (ch("random"), "two".to_owned()),
            (ch("general"), "three".to_owned()),
        ]
    );
    let general: Vec<&str> = e
        .messages()
        .outgoing(ch("general"))
        .map(|o| o.body.text())
        .collect();
    assert_eq!(general, ["one", "three"]);
}

#[test]
fn a_failed_send_comes_back_not_sent_retries_under_its_key_and_discards() {
    let disk = Disk::default();
    let (mut e, script) = start(connected(), 1, account(), &disk);
    write(&mut e, "general", "nope");
    let [(first, ..)] = sends(&script).try_into().unwrap();
    let key = script.key_of(first).unwrap();
    script.say(Event::Reply(first, Err(forbidden())));
    e.poll(at(1));
    drop(e);

    let (mut e, script) = start(connected(), 2, account(), &disk);
    assert!(sends(&script).is_empty(), "failed: it doesn't go by itself");
    let o = e.messages().outgoing(ch("general")).next().unwrap().clone();
    assert_eq!(o.delivery, Delivery::Failed(forbidden()));

    assert_eq!(
        e.handle(Intent::RetryMessage { local: o.local_id }, at(1)),
        Outcome::Done
    );
    let [(again, ..)] = sends(&script).try_into().unwrap();
    assert_eq!(script.key_of(again), Some(key), "Retry: the kept key");
    script.say(Event::Reply(again, Err(forbidden())));
    e.poll(at(2));
    assert_eq!(disk.rows().len(), 1);

    assert_eq!(
        e.handle(Intent::DiscardMessage { local: o.local_id }, at(3)),
        Outcome::Done
    );
    e.poll(at(3));
    assert!(disk.rows().is_empty(), "discarded: no longer kept");
    drop(e);
    let (e, script) = start(connected(), 3, account(), &disk);
    assert!(sends(&script).is_empty());
    assert!(e.messages().outgoing(ch("general")).next().is_none());
}

#[test]
fn one_older_than_the_key_window_comes_back_not_sent() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    let Outcome::Posted(_) = write_at(&mut e, "general", "old", WALL - PAST_THE_WINDOW) else {
        panic!("posted")
    };
    write(&mut e, "general", "new");
    drop(e);

    let (e, script) = start(Status::Connecting, 2, account(), &disk);
    let went: Vec<String> = sends(&script).into_iter().map(|s| s.2).collect();
    assert_eq!(went, ["new"], "only the one within the window");
    let old = e.messages().outgoing(ch("general")).next().unwrap();
    assert_eq!(
        old.delivery,
        Delivery::Failed(BackendError::Refused(Refusal::NotConnected))
    );
}

#[test]
fn another_person_never_sees_or_sends_them_and_signing_out_wipes() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    write(&mut e, "general", "ada's");
    drop(e);

    let (mut e, script) = start(Status::Connecting, 2, bob(), &disk);
    assert!(sends(&script).is_empty());
    assert!(e.messages().outgoing(ch("general")).next().is_none());
    assert!(disk.rows().is_empty(), "dropped");
    assert!(warnings(&mut e).iter().any(|w| w.contains("someone else")));
    drop(e);

    let (mut e, _) = start(Status::Connecting, 3, account(), &disk);
    write(&mut e, "general", "again");
    assert_eq!(e.handle(Intent::SignOut, at(2)), Outcome::Done);
    e.poll(at(2));
    assert!(
        disk.wiped() && disk.rows().is_empty(),
        "wiped with the rest"
    );
    let Outcome::Refused(Refusal::NotSignedIn) = write_at(&mut e, "general", "x", WALL) else {
        panic!("nobody to send as")
    };
}

#[test]
fn a_damaged_row_is_dropped_with_a_line_in_the_log() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    write(&mut e, "general", "fine");
    drop(e);
    let mut key = ada().as_bytes().to_vec();
    key.extend_from_slice(&99_u64.to_be_bytes());
    disk.put(key, b"{not json");
    let mut short = ada().as_bytes().to_vec();
    short.push(1);
    disk.put(short, b"{}");

    let (mut e, script) = start(Status::Connecting, 2, account(), &disk);
    let went: Vec<String> = sends(&script).into_iter().map(|s| s.2).collect();
    assert_eq!(went, ["fine"]);
    assert_eq!(disk.rows().len(), 1, "the damaged ones are gone");
    let log = warnings(&mut e);
    assert!(log.iter().any(|w| w.contains("can't be read")), "{log:?}");
    assert!(!log.iter().any(|w| w.contains("fine")), "never its words");
}

#[test]
fn the_outbox_refuses_past_its_bounds() {
    let disk = Disk::default();
    let (mut e, _) = start(Status::Connecting, 1, account(), &disk);
    for n in 0..OUTBOX_MAX {
        write(&mut e, "general", &format!("message {n}"));
    }
    assert_eq!(
        write_at(&mut e, "general", "one more", WALL),
        Outcome::Refused(Refusal::Invalid(OUTBOX_FULL.to_owned()))
    );
    assert_eq!(disk.rows().len(), OUTBOX_MAX);

    // The longest bodies reach the bytes' bound first.
    let (mut e, _) = start(Status::Connecting, 2, bob(), &Disk::default());
    let long = "語".repeat(messages::BODY_MAX);
    let fit = OUTBOX_BYTES_MAX / long.len();
    for _ in 0..fit {
        write(&mut e, "general", &long);
    }
    assert_eq!(
        write_at(&mut e, "general", &long, WALL),
        Outcome::Refused(Refusal::Invalid(OUTBOX_FULL.to_owned()))
    );
}

/// The server ran a send whose answer was lost when the app quit: sent
/// again under its key, the server answers with what it did (it runs it
/// once), and the message shows once, the copy a page brought too.
#[test]
fn a_send_answered_while_the_app_was_closed_shows_once() {
    let disk = Disk::default();
    let (mut e, script) = start(connected(), 1, account(), &disk);
    write(&mut e, "general", "hello");
    let [(first, ..)] = sends(&script).try_into().unwrap();
    let key = script.key_of(first);
    drop(e);

    let (mut e, script) = start(connected(), 2, account(), &disk);
    let [(again, ..)] = sends(&script).try_into().unwrap();
    assert_eq!(script.key_of(again), key);
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(1),
    );
    e.poll(at(1));
    let (page, _) = script
        .take_sent()
        .into_iter()
        .find(|(_, c)| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })))
        .unwrap();
    let mut mine = message("general", 1, ada());
    mine.id = id("m1");
    let history = History {
        messages: vec![mine],
        more_before: false,
        more_after: false,
        last_seq: 1,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    script.say(Event::Reply(
        page,
        Ok(Reply::Messaging(MessagingReply::History(history))),
    ));
    script.say(Event::Reply(again, landed("general", "m1", 1)));
    e.poll(at(2));
    let ids: Vec<_> = e
        .messages()
        .get(ch("general"))
        .iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids, [id("m1")], "once");
    assert!(e.messages().outgoing(ch("general")).next().is_none());
    assert!(disk.rows().is_empty());
}

#[test]
fn a_store_that_fails_leaves_the_outbox_in_memory_and_says_so_once() {
    let script = Script::new(Status::Connecting);
    let mut e = Engine::new(
        Box::new(script.clone()),
        Mode::Live {
            account: Some(account()),
        },
    );
    e.poll(at(0));
    assert!(!e.keep_outbox(Box::new(Locked), WALL, at(0)));
    let log = warnings(&mut e);
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].contains("in memory"), "{log:?}");
    write(&mut e, "general", "still goes");
    assert_eq!(sends(&script).len(), 1);
    assert!(warnings(&mut e).is_empty(), "said once");

    // Nobody signed in: nothing is kept.
    let (mut e, _) = signed_out();
    assert!(!e.keep_outbox(Box::new(Disk::default()), WALL, at(0)));
}
