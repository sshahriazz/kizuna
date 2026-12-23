//! Read state (C23), scripted: marks show at once and go together a
//! moment later; the "New messages" divider; the inbox, alerts and the
//! notification preferences; what a signed-in connection fetches again;
//! the heads of conversations not known yet.
//! Each intent sends the command spelled out here, checked first by the
//! contract's rules; each answer and push marks exactly the topics whose
//! state it changed.

use kizuna_client_core::backend::readstate::limits;
use kizuna_client_core::backend::{
    Alert, AlertKind, BackendError, ChannelCursor, ChannelDelta, ChannelDeltas, IdentityCommand,
    InboxCounts, MessagingCommand, MessagingReply, Notification, NotificationKind,
    NotificationPref, NotificationPrefs, NotificationTarget, NotificationsPage, NotificationsQuery,
    PrefScope, Push, ReadMark, ReadState, ReadStateCommand, ReadStatePush, ReadStateReply, Refusal,
    Reply,
};
use kizuna_client_engine::{Intent, Notice, Outcome, ReadStateIntent, Topic};

use crate::support::*;

pub(super) fn readstate(intent: ReadStateIntent) -> Intent {
    Intent::ReadState(intent)
}

fn answer(r: ReadStateReply) -> Result<Reply, BackendError> {
    Ok(Reply::ReadState(r))
}

pub(super) fn state(channel: &str, read: u64, mentions: u32, last_mention: u64) -> ReadState {
    ReadState {
        channel: ch(channel),
        workspace: Some(id("team")),
        last_read_seq: read,
        last_read_message: None,
        mention_count: mentions,
        last_mention_seq: last_mention,
    }
}

/// The one command sent since last asked.
fn sent_one(script: &Script) -> (CommandId, Command) {
    let sent = script.take_sent();
    let [one] = &sent[..] else {
        panic!("one command, got {sent:?}")
    };
    one.clone()
}

/// `command` among what was sent since last asked: its id.
fn fetched(script: &Script, command: &Command) -> CommandId {
    let sent = script.take_sent();
    sent.iter()
        .find(|(_, c)| c == command)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{command:?} in {sent:?}"))
}

fn fetch_states() -> Command {
    Command::ReadState(ReadStateCommand::FetchReadStates { workspace: None })
}

/// Signed in, the read states fetched: `states`; their heads asked for
/// (sent, not answered: the id).
fn fetched_states(states: Vec<ReadState>) -> (Engine, Script, CommandId) {
    let (mut e, script) = signed_in();
    let fetch = readstate(ReadStateIntent::FetchReadStates);
    let Outcome::Sent(fetch) = e.handle(fetch, at(1)) else {
        panic!("sent")
    };
    assert_eq!(sent_one(&script), (fetch, fetch_states()));
    assert_eq!(
        e.poll(at(1)).topics,
        [Topic::Outbox, Topic::ReadStates],
        "loading"
    );
    let mut channels: Vec<ChannelId> = states.iter().map(|s| s.channel).collect();
    channels.sort();
    script.say(Event::Reply(
        fetch,
        answer(ReadStateReply::ReadStates(states)),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::ReadStates]);
    let heads = channels
        .into_iter()
        .map(|channel| ChannelCursor {
            channel,
            last_seq: 0,
            open: false,
        })
        .collect();
    let (asked, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Messaging(MessagingCommand::FetchChannelDeltas { cursors: heads }),
        "the heads not known, from nothing"
    );
    (e, script, asked)
}

/// Signed in, the read states fetched: `states` (their heads not yet).
pub(super) fn loaded(states: Vec<ReadState>) -> (Engine, Script) {
    let (mut e, script, heads) = fetched_states(states);
    let none = ChannelDeltas {
        channels: Vec::new(),
        refused: Vec::new(),
        saved: Vec::new(),
    };
    script.say(Event::Reply(
        heads,
        Ok(Reply::Messaging(MessagingReply::Deltas(none))),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox]);
    (e, script)
}

/// Unread needs each conversation's newest message: the heads not known
/// come with the read states (C22's deltas, heads only), and aren't
/// asked for again once known.
#[test]
fn heads_not_known_come_with_the_read_states() {
    let (mut e, script, heads) = fetched_states(vec![state("general", 3, 0, 0)]);
    assert!(!e.channel_unread(ch("general")), "not known yet");
    let deltas = ChannelDeltas {
        channels: vec![ChannelDelta {
            head: head("general", 6),
            messages: Vec::new(),
            reload: false,
            quoted: Vec::new(),
            updated: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        }],
        refused: Vec::new(),
        saved: Vec::new(),
    };
    script.say(Event::Reply(
        heads,
        Ok(Reply::Messaging(MessagingReply::Deltas(deltas))),
    ));
    assert_eq!(
        e.poll(at(3)).topics,
        [Topic::Outbox, Topic::Head(ch("general"))]
    );
    assert!(e.channel_unread(ch("general")));
    assert!(e.workspace_unread(id("team"), 0));

    e.handle(readstate(ReadStateIntent::FetchReadStates), at(4));
    let again = fetched(&script, &fetch_states());
    script.say(Event::Reply(
        again,
        answer(ReadStateReply::ReadStates(vec![state("general", 3, 0, 0)])),
    ));
    e.poll(at(5));
    assert!(script.take_sent().is_empty(), "known now");
}

#[test]
fn marks_show_at_once_and_go_together_a_moment_later() {
    let (mut e, script) = loaded(vec![state("general", 3, 1, 5), state("random", 1, 0, 0)]);
    script.say(Event::Pushed(Push::ChannelHeadAdvanced(head("general", 6))));
    e.poll(at(3));
    assert!(e.channel_unread(ch("general")));
    assert!(e.workspace_unread(id("team"), 0));

    let mark = |channel: &str, seq| {
        readstate(ReadStateIntent::MarkRead {
            channel: ch(channel),
            seq,
        })
    };
    assert_eq!(e.handle(mark("general", 6), at(10)), Outcome::Done);
    let update = e.poll(at(10));
    assert_eq!(update.topics, [Topic::ReadStates], "shown at once");
    assert_eq!(update.next_wake, Some(at(1010)), "and goes then");
    assert!(script.take_sent().is_empty(), "not yet");
    assert!(!e.channel_unread(ch("general")));
    assert_eq!(e.read_states().channel_mention_count(ch("general")), 0);
    assert_eq!(e.handle(mark("random", 2), at(500)), Outcome::Done);
    assert_eq!(e.handle(mark("general", 4), at(500)), Outcome::Unchanged);
    e.poll(at(500));

    let update = e.poll(at(1010));
    let (went, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::ReadState(ReadStateCommand::MarkRead {
            marks: vec![
                ReadMark {
                    channel: ch("general"),
                    seq: 6
                },
                ReadMark {
                    channel: ch("random"),
                    seq: 2
                },
            ],
        }),
        "together"
    );
    assert_eq!(update.topics, [Topic::Outbox]);
    script.say(Event::Reply(
        went,
        answer(ReadStateReply::Marked(vec![state("general", 6, 0, 5)])),
    ));
    let topics = e.poll(at(1020)).topics;
    assert_eq!(topics, [Topic::Outbox, Topic::ReadStates]);
    assert_eq!(e.read_states().read_seq(ch("random")), Some(2), "still");

    // Another device read further; a mention arrives.
    let pushed = vec![state("random", 4, 0, 0), state("general", 6, 1, 7)];
    script.say(Event::Pushed(Push::ReadState(ReadStatePush::ReadStates(
        pushed,
    ))));
    assert_eq!(e.poll(at(1030)).topics, [Topic::ReadStates]);
    assert_eq!(e.read_states().read_seq(ch("random")), Some(4));
    assert_eq!(e.read_states().workspace_mention_count(id("team")), 1);
}

#[test]
fn signed_out_marks_show_but_never_go() {
    let (mut e, script) = signed_out();
    let mark = ReadStateIntent::MarkRead {
        channel: ch("general"),
        seq: 2,
    };
    assert_eq!(e.handle(readstate(mark), at(1)), Outcome::Done);
    e.poll(at(1001));
    assert!(script.take_sent().is_empty());
    assert_eq!(e.next_wake(), None, "nothing waits");
}

#[test]
fn the_divider_stays_where_the_conversation_was_read_when_opened() {
    let (mut e, script) = loaded(vec![state("general", 3, 0, 0)]);
    script.say(Event::Pushed(Push::ChannelHeadAdvanced(head("general", 7))));
    e.poll(at(3));
    let viewing = |channel: Option<&str>| {
        readstate(ReadStateIntent::Viewing {
            channel: channel.map(ch),
        })
    };
    assert_eq!(e.handle(viewing(Some("general")), at(4)), Outcome::Done);
    let mark = ReadStateIntent::MarkRead {
        channel: ch("general"),
        seq: 7,
    };
    e.handle(readstate(mark), at(4));
    assert_eq!(e.poll(at(4)).topics, [Topic::ReadStates]);
    let marker = |e: &Engine| e.read_states().new_messages_marker(ch("general"));
    assert_eq!(marker(&e), Some(3), "where it was read");
    assert_eq!(
        e.handle(viewing(Some("general")), at(5)),
        Outcome::Unchanged
    );
    assert_eq!(e.handle(viewing(None), at(6)), Outcome::Done, "left");
    assert_eq!(marker(&e), None);
}

fn note(name: &str) -> Notification {
    Notification {
        id: id(name),
        kind: NotificationKind::Mention,
        workspace: Some(id("team")),
        channel: ch("general"),
        message: id(name),
        actor: id("kai"),
        emoji: String::new(),
        created_at_ms: 10,
        read: false,
        text: "Over to you.".into(),
        unreadable: false,
    }
}

#[test]
fn the_inbox_loads_counts_and_comes_back_after_a_reconnect() {
    let (mut e, script) = signed_in();
    let fetch = ReadStateIntent::FetchNotifications { kind: None };
    let Outcome::Sent(asked) = e.handle(readstate(fetch), at(1)) else {
        panic!("sent")
    };
    let first = Command::ReadState(ReadStateCommand::FetchNotifications(
        NotificationsQuery::default(),
    ));
    assert_eq!(sent_one(&script), (asked, first.clone()));
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Inbox]);
    let unread = InboxCounts {
        all: 1,
        mentions: 1,
        ..InboxCounts::default()
    };
    let page = NotificationsPage {
        notifications: vec![note("a")],
        more: false,
        unread,
    };
    script.say(Event::Reply(
        asked,
        answer(ReadStateReply::Notifications(page)),
    ));
    // Who mentioned you: their name is asked for (S10).
    assert_eq!(
        e.poll(at(2)).topics,
        [Topic::Outbox, Topic::People, Topic::Inbox]
    );
    assert_eq!(
        sent_one(&script).1,
        Command::Identity(IdentityCommand::FetchProfiles {
            ids: vec![id("kai")]
        })
    );
    assert_eq!(e.notifications().inbox_unread_count(None), 1);
    assert_eq!(
        e.handle(readstate(ReadStateIntent::FetchMoreNotifications), at(3)),
        Outcome::Unchanged,
        "no more"
    );

    let none = ReadStateIntent::SetNotificationsRead {
        target: NotificationTarget::Ids(Vec::new()),
        read: true,
    };
    assert_eq!(
        e.handle(readstate(none), at(3)),
        Outcome::Refused(Refusal::Invalid(limits::ONE_TARGET.into()))
    );
    let created = ReadStatePush::NotificationCreated(Box::new(note("b")));
    script.say(Event::Pushed(Push::ReadState(created)));
    assert_eq!(e.poll(at(4)).topics, [Topic::Inbox]);
    assert_eq!(e.notifications().inbox_unread_count(None), 2);

    // A reconnect: its first page again; signing out forgets it.
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(5));
    fetched(&script, &first);
    e.handle(Intent::SignOut, at(6));
    let topics = e.poll(at(6)).topics;
    assert!(topics.contains(&Topic::Inbox), "{topics:?}");
    assert_eq!(e.notifications().inbox_unread_count(None), 0);
}

#[test]
fn preferences_are_checked_fetched_and_set() {
    let (mut e, script) = signed_in();
    let mute = |n: usize| NotificationPref {
        scope: PrefScope::Channel(ch(&format!("c{n}"))),
        muted: true,
        muted_until_ms: 0,
    };
    let too_many = NotificationPrefs {
        mutes: (0..=limits::PREFS_MAX).map(mute).collect(),
        ..NotificationPrefs::default()
    };
    let set = readstate(ReadStateIntent::SetNotificationPrefs { prefs: too_many });
    assert_eq!(
        e.handle(set, at(1)),
        Outcome::Refused(Refusal::Invalid(limits::TOO_MANY_PREFS.into()))
    );
    let fetch = readstate(ReadStateIntent::FetchNotificationPrefs);
    let Outcome::Sent(fetch) = e.handle(fetch, at(1)) else {
        panic!("sent")
    };
    let prefs = Command::ReadState(ReadStateCommand::FetchNotificationPrefs);
    assert_eq!(sent_one(&script), (fetch, prefs.clone()));
    assert_eq!(
        e.poll(at(1)).topics,
        [Topic::Outbox, Topic::NotificationPrefs]
    );
    script.say(Event::Reply(
        fetch,
        answer(ReadStateReply::NotificationPrefs(
            NotificationPrefs::default(),
        )),
    ));
    assert_eq!(
        e.poll(at(2)).topics,
        [Topic::Outbox, Topic::NotificationPrefs]
    );

    let general = NotificationPrefs {
        mutes: vec![NotificationPref {
            scope: PrefScope::Channel(ch("general")),
            muted: true,
            muted_until_ms: 0,
        }],
        ..NotificationPrefs::default()
    };
    let set = ReadStateIntent::SetNotificationPrefs {
        prefs: general.clone(),
    };
    let Outcome::Sent(went) = e.handle(readstate(set), at(3)) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::ReadState(ReadStateCommand::SetNotificationPrefs(general.clone()))
    );
    script.say(Event::Reply(
        went,
        answer(ReadStateReply::NotificationPrefsSet(general)),
    ));
    assert_eq!(
        e.poll(at(4)).topics,
        [Topic::Outbox, Topic::NotificationPrefs]
    );
    assert!(
        e.notifications()
            .channel_muted(ch("general"), Some(id("team")), 0)
    );

    // An alert there now stays quiet here; elsewhere it shows unless
    // focused.
    let alert = |channel: &str| Alert {
        kind: AlertKind::Mention,
        workspace: Some(id("team")),
        channel: Some(ch(channel)),
        message: Some(id("m")),
        seq: 2,
        actor: Some(id("kai")),
        emoji: String::new(),
        text: "Over to you.".into(),
        unreadable: false,
        notification: None,
        created_at_ms: 0,
        summary: None,
        urgent: false,
    };
    let random = alert("random");
    script.say(Event::Pushed(Push::ReadState(ReadStatePush::Alert(
        Box::new(random.clone()),
    ))));
    let update = e.poll(at(5));
    // Nothing kept; who sent it is asked for, to name them (S10).
    assert_eq!(update.topics, [Topic::Outbox, Topic::People]);
    assert_eq!(update.notices, [Notice::Alerted(Box::new(random.clone()))]);
    assert!(e.should_notify(&random, &[], true, 0, None));
    assert!(!e.should_notify(&random, &[ch("random")], true, 0, None));
    assert!(
        !e.should_notify(&random, &[ch("general"), ch("random")], true, 0, None),
        "focused in a thread beside the main pane"
    );
    assert!(
        !e.should_notify(&alert("general"), &[], true, 0, None),
        "muted"
    );

    // A reconnect fetches them again.
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(6));
    fetched(&script, &prefs);
}
