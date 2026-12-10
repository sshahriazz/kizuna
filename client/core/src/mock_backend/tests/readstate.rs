//! Read state (C23): marks, positions, mentions, the inbox and the
//! preferences, as the server keeps them.

use super::*;
use crate::backend::readstate::limits;
use crate::backend::{
    AlertKind, DirectoryReply, DndSchedule, EmailDigest, Level, LevelPref, NotificationKind,
    NotificationPref, NotificationPrefs, NotificationTarget, NotificationsQuery, PrefScope, Push,
    ReadMark, ReadState, ReadStateCommand, ReadStatePush, ReadStateReply,
};

fn at(ms: u64) -> Moment {
    Moment::ZERO + Duration::from_millis(ms)
}

fn readstate(b: &mut MockBackend, command: ReadStateCommand, t: u64) -> ReadStateReply {
    match ask(b, command, at(t)) {
        Ok(Reply::ReadState(reply)) => reply,
        other => panic!("read state's answer, got {other:?}"),
    }
}

fn mark(channel: ChannelId, seq: u64) -> ReadStateCommand {
    ReadStateCommand::MarkRead {
        marks: vec![ReadMark { channel, seq }],
    }
}

fn states(b: &mut MockBackend, t: u64) -> Vec<ReadState> {
    let fetch = ReadStateCommand::FetchReadStates { workspace: None };
    match readstate(b, fetch, t) {
        ReadStateReply::ReadStates(s) => s,
        other => panic!("states, got {other:?}"),
    }
}

/// A new team of the mock person's and its #general and #random.
fn team(b: &mut MockBackend) -> (WorkspaceId, ChannelId, ChannelId) {
    let w = make(b, "Studio", WorkspaceKind::Team);
    let list = fetch(b, w.id);
    let named = |name: &str| list.channels.iter().find(|c| c.name == name).map(|c| c.id);
    (
        w.id,
        named("general").expect("#general"),
        named("random").expect("#random"),
    )
}

/// What read state pushed up to `t`.
fn pushed(b: &mut MockBackend, t: u64) -> Vec<ReadStatePush> {
    b.poll(at(t))
        .into_iter()
        .filter_map(|e| match e {
            Event::Pushed(Push::ReadState(p)) => Some(p),
            _ => None,
        })
        .collect()
}

#[test]
fn marks_move_forward_clamped_to_the_newest_message() {
    let mut b = MockBackend::connected();
    let (_, general, random) = team(&mut b);
    // Messages after joining: unread, read up to the join (nothing then).
    ask(&mut b, say(general, "one"), at(10)).expect("sent");
    let Ok(Reply::Messaging(MessagingReply::MessageSent { id: second, .. })) =
        ask(&mut b, say(general, "two"), at(20))
    else {
        panic!("sent")
    };
    let fetched = states(&mut b, 30);
    let of = |c: ChannelId| fetched.iter().find(|s| s.channel == c).copied();
    assert_eq!(of(general).map(|s| s.last_read_seq), Some(0));
    assert_eq!(of(random).map(|s| s.last_read_seq), Some(0), "nothing yet");

    let ReadStateReply::Marked(moved) = readstate(&mut b, mark(general, 1), 40) else {
        panic!("marked")
    };
    assert_eq!(
        moved
            .iter()
            .map(|s| (s.channel, s.last_read_seq, s.last_read_message))
            .collect::<Vec<_>>(),
        [(general, 1, None)],
        "behind the head: no message id"
    );
    assert_eq!(
        readstate(&mut b, mark(general, 1), 50),
        ReadStateReply::Marked(Vec::new()),
        "not forward"
    );
    let ReadStateReply::Marked(moved) = readstate(&mut b, mark(general, 99), 60) else {
        panic!("marked")
    };
    assert_eq!(
        moved
            .first()
            .map(|s| (s.last_read_seq, s.last_read_message)),
        Some((2, Some(second))),
        "clamped to the head, with its id"
    );
    // Nothing to read in #random; a channel nobody sees: dropped.
    let nothing = ReadStateCommand::MarkRead {
        marks: vec![
            ReadMark {
                channel: random,
                seq: 5,
            },
            ReadMark {
                channel: foreign_id(9),
                seq: 5,
            },
        ],
    };
    assert_eq!(
        readstate(&mut b, nothing, 70),
        ReadStateReply::Marked(Vec::new())
    );
    let too_many = ReadStateCommand::MarkRead {
        marks: vec![
            ReadMark {
                channel: general,
                seq: 1
            };
            limits::MARKS_MAX + 1
        ],
    };
    assert_eq!(
        ask(&mut b, too_many, at(80)),
        refused(ErrorCode::Invalid, limits::TOO_MANY_MARKS)
    );
    let again = states(&mut b, 90);
    assert_eq!(
        again
            .iter()
            .find(|s| s.channel == general)
            .map(|s| s.last_read_seq),
        Some(2)
    );
}

#[test]
fn a_mention_counts_tells_and_alerts_until_read_or_muted() {
    let mut b = MockBackend::connected();
    let (team, general, _) = team(&mut b);
    let invite = Command::Directory(DirectoryCommand::CreateInvite {
        workspace: team,
        expires_in_s: 0,
        max_uses: 0,
    });
    let Ok(Reply::Directory(DirectoryReply::Invite(invite))) = ask(&mut b, invite, at(10)) else {
        panic!("an invite")
    };
    let who = b
        .someone_mentions_me(&invite.code, general)
        .expect("joined and mentioned");
    let heard = pushed(&mut b, 20);
    let [
        ReadStatePush::ReadStates(counted),
        ReadStatePush::NotificationCreated(told),
        ReadStatePush::Alert(alert),
    ] = &heard[..]
    else {
        panic!("counted, told and alerted: {heard:?}")
    };
    assert_eq!(
        counted
            .iter()
            .map(|s| (
                s.channel,
                s.last_read_seq,
                s.mention_count,
                s.last_mention_seq
            ))
            .collect::<Vec<_>>(),
        [(general, 0, 1, 2)],
        "after their \"joined\""
    );
    assert_eq!(
        (told.kind, told.actor, told.read),
        (NotificationKind::Mention, who, false)
    );
    assert_eq!(
        (alert.kind, alert.notification, alert.seq),
        (AlertKind::Mention, Some(told.id), 2)
    );

    // The inbox has it, unread; read all: none left.
    let page = readstate(
        &mut b,
        ReadStateCommand::FetchNotifications(NotificationsQuery::default()),
        30,
    );
    let ReadStateReply::Notifications(page) = page else {
        panic!("a page")
    };
    assert_eq!(page.notifications.len(), 1);
    assert_eq!(
        (page.unread.all, page.unread.mentions, page.more),
        (1, 1, false)
    );
    let none = ReadStateCommand::SetNotificationsRead {
        target: NotificationTarget::Ids(Vec::new()),
        read: true,
    };
    assert_eq!(
        ask(&mut b, none, at(40)),
        refused(ErrorCode::Invalid, limits::ONE_TARGET)
    );
    let all = ReadStateCommand::SetNotificationsRead {
        target: NotificationTarget::All,
        read: true,
    };
    let ReadStateReply::NotificationsUpdated(done) = readstate(&mut b, all, 50) else {
        panic!("updated")
    };
    assert!(done.all && done.read && done.unread.is_some_and(|u| u.all == 0));

    // Read past it: the count goes.
    let ReadStateReply::Marked(moved) = readstate(&mut b, mark(general, 2), 60) else {
        panic!("marked")
    };
    assert_eq!(moved.first().map(|s| s.mention_count), Some(0));

    // Muted: told, not alerted.
    let mute = NotificationPrefs {
        mutes: vec![NotificationPref {
            scope: PrefScope::Channel(general),
            muted: true,
            muted_until_ms: 0,
        }],
        ..NotificationPrefs::default()
    };
    readstate(&mut b, ReadStateCommand::SetNotificationPrefs(mute), 70);
    b.someone_mentions_me(&invite.code, general).expect("again");
    let heard = pushed(&mut b, 80);
    assert!(
        heard
            .iter()
            .any(|p| matches!(p, ReadStatePush::NotificationCreated(_)))
    );
    assert!(
        !heard.iter().any(|p| matches!(p, ReadStatePush::Alert(_))),
        "muted: {heard:?}"
    );
}

#[test]
fn preferences_are_checked_set_and_read_back_in_force() {
    let mut b = MockBackend::connected();
    let (team, general, _) = team(&mut b);
    let fetched = readstate(&mut b, ReadStateCommand::FetchNotificationPrefs, 10);
    assert_eq!(
        fetched,
        ReadStateReply::NotificationPrefs(NotificationPrefs {
            digest: Some(EmailDigest::Never),
            ..NotificationPrefs::default()
        }),
        "nothing set: the digest never"
    );
    let set = |prefs: NotificationPrefs| ReadStateCommand::SetNotificationPrefs(prefs);
    let mute = |scope| NotificationPref {
        scope,
        muted: true,
        muted_until_ms: 0,
    };
    let many = NotificationPrefs {
        levels: vec![
            LevelPref {
                scope: PrefScope::Global,
                level: Level::All,
            };
            limits::PREFS_MAX + 1
        ],
        ..NotificationPrefs::default()
    };
    assert_eq!(
        ask(&mut b, set(many), at(20)),
        refused(ErrorCode::Invalid, limits::TOO_MANY_PREFS)
    );
    let elsewhere = NotificationPrefs {
        mutes: vec![mute(PrefScope::Workspace(foreign_id(3)))],
        ..NotificationPrefs::default()
    };
    assert_eq!(
        ask(&mut b, set(elsewhere), at(30)),
        refused(ErrorCode::Forbidden, limits::CANT_MUTE)
    );
    let schedule = DndSchedule {
        enabled: false,
        from_minute: 22 * 60,
        to_minute: 7 * 60,
        days: limits::ALL_DAYS,
        urgent_bypass: true,
        timezone: String::new(),
    };
    let bad = NotificationPrefs {
        schedule: Some(DndSchedule {
            days: limits::ALL_DAYS + 1,
            ..schedule.clone()
        }),
        ..NotificationPrefs::default()
    };
    assert_eq!(
        ask(&mut b, set(bad), at(40)),
        refused(ErrorCode::Invalid, limits::BAD_SCHEDULE)
    );
    let wanted = NotificationPrefs {
        mutes: vec![
            mute(PrefScope::Channel(general)),
            NotificationPref {
                muted_until_ms: 1,
                ..mute(PrefScope::Workspace(team))
            },
        ],
        levels: vec![LevelPref {
            scope: PrefScope::Workspace(team),
            level: Level::Nothing,
        }],
        schedule: Some(schedule.clone()),
        digest: Some(EmailDigest::Weekly),
    };
    let ReadStateReply::NotificationPrefsSet(was_set) = readstate(&mut b, set(wanted), 50) else {
        panic!("set")
    };
    assert_eq!(
        was_set.schedule.as_ref().map(|s| s.timezone.as_str()),
        Some("UTC"),
        "no time zone: UTC"
    );
    assert_eq!(was_set.mutes.len(), 2, "what was asked, ended or not");
    let ReadStateReply::NotificationPrefs(now) =
        readstate(&mut b, ReadStateCommand::FetchNotificationPrefs, 60)
    else {
        panic!("fetched")
    };
    assert_eq!(
        now.mutes,
        [mute(PrefScope::Channel(general))],
        "the ended mute isn't in force"
    );
    assert_eq!(
        (now.level_in(general, Some(team)), now.digest),
        (Level::Nothing, Some(EmailDigest::Weekly))
    );
}
