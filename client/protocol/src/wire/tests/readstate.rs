//! Read state, the inbox, alerts and notification preferences, in and out
//! of the wire (C23).

use kizuna_client_core::backend::{
    Alert, AlertKind, DndSchedule, EmailDigest, InboxCounts, Level, LevelPref, Notification,
    NotificationKind, NotificationPref, NotificationPrefs, NotificationTarget, NotificationsPage,
    NotificationsQuery, NotificationsUpdated, PrefScope, ReadMark, ReadState, ReadStateCommand,
    ReadStatePush, ReadStateReply,
};
use kizuna_contract_envelope::Message as _;
use kizuna_contract_readstate as readstate;

use super::*;

const TEAM: [u8; 16] = [1; 16];
const GENERAL: [u8; 16] = [2; 16];
const MESSAGE: [u8; 16] = [3; 16];
const MEI: [u8; 16] = [4; 16];
const NOTE: [u8; 16] = [5; 16];

fn rs(command: ReadStateCommand) -> Command {
    Command::ReadState(command)
}

fn wire_state() -> readstate::ReadState {
    readstate::ReadState {
        channel_id: GENERAL.to_vec(),
        workspace_id: TEAM.to_vec(),
        last_read_seq: 4,
        last_read_message_id: MESSAGE.to_vec(),
        mention_count: 2,
        last_mention_seq: 6,
    }
}

fn app_state() -> ReadState {
    ReadState {
        channel: id(&GENERAL),
        workspace: Some(id(&TEAM)),
        last_read_seq: 4,
        last_read_message: Some(id(&MESSAGE)),
        mention_count: 2,
        last_mention_seq: 6,
    }
}

fn wire_note(kind: readstate::NotificationKind) -> readstate::Notification {
    readstate::Notification {
        id: NOTE.to_vec(),
        kind: kind.into(),
        workspace_id: Vec::new(),
        channel_id: GENERAL.to_vec(),
        message_id: MESSAGE.to_vec(),
        actor_id: MEI.to_vec(),
        emoji: String::new(),
        created_at_ms: 9,
        read: false,
        text: "Over to you".into(),
        unreadable: false,
    }
}

fn app_note() -> Notification {
    Notification {
        id: id(&NOTE),
        kind: NotificationKind::Reply,
        workspace: None,
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        actor: id(&MEI),
        emoji: String::new(),
        created_at_ms: 9,
        read: false,
        text: "Over to you".into(),
        unreadable: false,
    }
}

#[test]
fn marks_and_read_states_go_out_and_come_back() {
    let marks = rs(ReadStateCommand::MarkRead {
        marks: vec![ReadMark {
            channel: id(&GENERAL),
            seq: 7,
        }],
    });
    let asked: readstate::MarkRead = sent(&marks, readstate::MARK_READ);
    assert_eq!(
        asked.marks,
        [readstate::ReadMark {
            channel_id: GENERAL.to_vec(),
            seq: 7
        }]
    );
    let moved = readstate::ReadStates {
        states: vec![wire_state()],
    };
    assert_eq!(
        result(&marks, yes(readstate::READ_STATES_TYPE, &moved)),
        Ok(Reply::ReadState(ReadStateReply::Marked(vec![app_state()])))
    );
    // Every conversation, or one workspace's.
    let every = rs(ReadStateCommand::FetchReadStates { workspace: None });
    let asked: readstate::FetchReadStates = sent(&every, readstate::FETCH_READ_STATES);
    assert!(asked.workspace_ids.is_empty());
    let one = rs(ReadStateCommand::FetchReadStates {
        workspace: Some(id(&TEAM)),
    });
    let asked: readstate::FetchReadStates = sent(&one, readstate::FETCH_READ_STATES);
    assert_eq!(asked.workspace_ids, [TEAM.to_vec()]);
    let dm = readstate::ReadStates {
        states: vec![readstate::ReadState {
            workspace_id: Vec::new(),
            last_read_message_id: Vec::new(),
            ..wire_state()
        }],
    };
    assert_eq!(
        result(&every, yes(readstate::READ_STATES_TYPE, &dm)),
        Ok(Reply::ReadState(ReadStateReply::ReadStates(vec![
            ReadState {
                workspace: None,
                last_read_message: None,
                ..app_state()
            }
        ])))
    );
    // A bad id, or another answer: not understood.
    let broken = readstate::ReadStates {
        states: vec![readstate::ReadState {
            channel_id: vec![1],
            ..wire_state()
        }],
    };
    assert_eq!(
        result(&every, yes(readstate::READ_STATES_TYPE, &broken)),
        Err(BackendError::NotUnderstood)
    );
    assert_eq!(
        result(&every, yes(readstate::NOTIFICATIONS_TYPE, &moved)),
        Err(BackendError::NotUnderstood)
    );
    // Others' marks and counted mentions, pushed.
    assert_eq!(
        pushed(readstate::READ_STATE_UPDATED, &moved.encode_to_vec()),
        Some(Push::ReadState(ReadStatePush::ReadStates(
            vec![app_state()]
        )))
    );
    assert_eq!(
        pushed(readstate::READ_STATE_UPDATED, &broken.encode_to_vec()),
        None,
        "a bad id: skipped"
    );
}

#[test]
fn the_inbox_goes_out_and_comes_back() {
    let fetch = rs(ReadStateCommand::FetchNotifications(NotificationsQuery {
        kind: Some(NotificationKind::Reply),
        before: Some(id(&NOTE)),
        limit: 20,
    }));
    let asked: readstate::FetchNotifications = sent(&fetch, readstate::FETCH_NOTIFICATIONS);
    assert_eq!(
        (asked.kind(), asked.before_id, asked.limit),
        (readstate::NotificationKind::Reply, NOTE.to_vec(), 20)
    );
    let counts = readstate::InboxCounts {
        all: 3,
        mentions: 1,
        replies: 2,
        reactions: 0,
    };
    let page = readstate::Notifications {
        notifications: vec![
            wire_note(readstate::NotificationKind::Reply),
            // A kind from a newer server: left out.
            wire_note(readstate::NotificationKind::Unspecified),
        ],
        more: true,
        unread: Some(counts),
    };
    let app_counts = InboxCounts {
        all: 3,
        mentions: 1,
        replies: 2,
        reactions: 0,
    };
    assert_eq!(
        result(&fetch, yes(readstate::NOTIFICATIONS_TYPE, &page)),
        Ok(Reply::ReadState(ReadStateReply::Notifications(
            NotificationsPage {
                notifications: vec![app_note()],
                more: true,
                unread: app_counts,
            }
        )))
    );

    // One target each.
    for (target, ids, all, channel) in [
        (
            NotificationTarget::Ids(vec![id(&NOTE)]),
            vec![NOTE.to_vec()],
            false,
            Vec::new(),
        ),
        (NotificationTarget::All, Vec::new(), true, Vec::new()),
        (
            NotificationTarget::Channel(id(&GENERAL)),
            Vec::new(),
            false,
            GENERAL.to_vec(),
        ),
    ] {
        let set = rs(ReadStateCommand::SetNotificationsRead { target, read: true });
        let asked: readstate::SetNotificationsRead = sent(&set, readstate::SET_NOTIFICATIONS_READ);
        assert_eq!(
            (asked.ids, asked.all, asked.channel_id, asked.read),
            (ids, all, channel, true)
        );
    }
    let set = rs(ReadStateCommand::SetNotificationsRead {
        target: NotificationTarget::All,
        read: true,
    });
    let done = readstate::NotificationsUpdated {
        all: true,
        read: true,
        removed_ids: vec![MESSAGE.to_vec()],
        unread: Some(readstate::InboxCounts::default()),
        ..readstate::NotificationsUpdated::default()
    };
    let changed = NotificationsUpdated {
        all: true,
        read: true,
        removed: vec![id(&MESSAGE)],
        unread: Some(InboxCounts::default()),
        ..NotificationsUpdated::default()
    };
    assert_eq!(
        result(&set, yes(readstate::NOTIFICATIONS_UPDATED_TYPE, &done)),
        Ok(Reply::ReadState(ReadStateReply::NotificationsUpdated(
            changed.clone()
        )))
    );
    assert_eq!(
        pushed(readstate::NOTIFICATION_UPDATED, &done.encode_to_vec()),
        Some(Push::ReadState(ReadStatePush::NotificationsUpdated(
            changed
        )))
    );
    assert_eq!(
        pushed(
            readstate::NOTIFICATION_CREATED,
            &wire_note(readstate::NotificationKind::Reply).encode_to_vec()
        ),
        Some(Push::ReadState(ReadStatePush::NotificationCreated(
            Box::new(app_note())
        )))
    );
    assert_eq!(
        pushed(
            readstate::NOTIFICATION_CREATED,
            &wire_note(readstate::NotificationKind::Unspecified).encode_to_vec()
        ),
        None,
        "a kind this build doesn't know"
    );
}

#[test]
fn alerts_are_read_from_the_wire() {
    let alert = readstate::Alert {
        kind: readstate::AlertKind::Summary.into(),
        summary: Some(readstate::AlertSummary {
            mentions: 2,
            reactions: 1,
            direct_messages: 3,
            from_ms: 10,
            to_ms: 20,
        }),
        urgent: true,
        ..readstate::Alert::default()
    };
    let Some(Push::ReadState(ReadStatePush::Alert(got))) =
        pushed(readstate::ALERT, &alert.encode_to_vec())
    else {
        panic!("an alert")
    };
    assert_eq!(
        (got.kind, got.channel, got.urgent),
        (AlertKind::Summary, None, true)
    );
    assert_eq!(
        got.summary.map(|s| (s.direct_messages, s.to_ms)),
        Some((3, 20))
    );
    let mention = readstate::Alert {
        kind: readstate::AlertKind::Mention.into(),
        channel_id: GENERAL.to_vec(),
        message_id: MESSAGE.to_vec(),
        seq: 6,
        actor_id: MEI.to_vec(),
        notification_id: NOTE.to_vec(),
        text: "hi".into(),
        ..readstate::Alert::default()
    };
    assert_eq!(
        pushed(readstate::ALERT, &mention.encode_to_vec()),
        Some(Push::ReadState(ReadStatePush::Alert(Box::new(Alert {
            kind: AlertKind::Mention,
            workspace: None,
            channel: Some(id(&GENERAL)),
            message: Some(id(&MESSAGE)),
            seq: 6,
            actor: Some(id(&MEI)),
            emoji: String::new(),
            text: "hi".into(),
            unreadable: false,
            notification: Some(id(&NOTE)),
            created_at_ms: 0,
            summary: None,
            urgent: false,
        }))))
    );
    let unknown = readstate::Alert::default();
    assert_eq!(pushed(readstate::ALERT, &unknown.encode_to_vec()), None);
}

#[test]
fn preferences_go_out_and_come_back() {
    let schedule = DndSchedule {
        enabled: true,
        from_minute: 1320,
        to_minute: 420,
        days: 0b001_1111,
        urgent_bypass: true,
        timezone: "Asia/Tokyo".into(),
    };
    let change = NotificationPrefs {
        mutes: vec![NotificationPref {
            scope: PrefScope::Channel(id(&GENERAL)),
            muted: true,
            muted_until_ms: 99,
        }],
        levels: vec![
            LevelPref {
                scope: PrefScope::Workspace(id(&TEAM)),
                level: Level::Nothing,
            },
            LevelPref {
                scope: PrefScope::Global,
                level: Level::Default,
            },
        ],
        schedule: Some(schedule.clone()),
        digest: None,
    };
    let set = rs(ReadStateCommand::SetNotificationPrefs(change.clone()));
    let asked: readstate::SetNotificationPrefs = sent(&set, readstate::SET_NOTIFICATION_PREFS);
    assert_eq!(asked.prefs.len(), 1);
    let mute = asked.prefs.first().expect("a mute");
    assert_eq!(
        (
            mute.scope_kind(),
            mute.scope_id.clone(),
            mute.muted_until_ms
        ),
        (readstate::ScopeKind::Channel, GENERAL.to_vec(), 99)
    );
    assert_eq!(
        asked
            .levels
            .iter()
            .map(|l| (l.scope_kind(), l.level()))
            .collect::<Vec<_>>(),
        [
            (
                readstate::ScopeKind::Workspace,
                readstate::NotifyLevel::Nothing
            ),
            (
                readstate::ScopeKind::Global,
                readstate::NotifyLevel::Default
            ),
        ]
    );
    assert_eq!(asked.dnd_schedule, Some(schedule.to_wire()));
    assert_eq!(
        asked.email_digest(),
        readstate::EmailDigest::Unspecified,
        "not asked"
    );
    let answer = readstate::NotificationPrefs {
        prefs: asked.prefs.clone(),
        levels: asked.levels.clone(),
        dnd_schedule: asked.dnd_schedule.clone(),
        email_digest: readstate::EmailDigest::Unspecified.into(),
    };
    assert_eq!(
        result(&set, yes(readstate::NOTIFICATION_PREFS_TYPE, &answer)),
        Ok(Reply::ReadState(ReadStateReply::NotificationPrefsSet(
            change
        )))
    );

    let fetch = rs(ReadStateCommand::FetchNotificationPrefs);
    let _: readstate::FetchNotificationPrefs = sent(&fetch, readstate::FETCH_NOTIFICATION_PREFS);
    let now = readstate::NotificationPrefs {
        prefs: vec![readstate::NotificationPref {
            scope_kind: readstate::ScopeKind::Global.into(),
            scope_id: Vec::new(),
            muted: true,
            muted_until_ms: 0,
        }],
        levels: Vec::new(),
        dnd_schedule: None,
        email_digest: readstate::EmailDigest::Weekly.into(),
    };
    let kept = NotificationPrefs {
        mutes: vec![NotificationPref {
            scope: PrefScope::Global,
            muted: true,
            muted_until_ms: 0,
        }],
        digest: Some(EmailDigest::Weekly),
        ..NotificationPrefs::default()
    };
    assert_eq!(
        result(&fetch, yes(readstate::NOTIFICATION_PREFS_TYPE, &now)),
        Ok(Reply::ReadState(ReadStateReply::NotificationPrefs(
            kept.clone()
        )))
    );
    assert_eq!(
        pushed(readstate::NOTIFICATION_PREFS_UPDATED, &now.encode_to_vec()),
        Some(Push::ReadState(ReadStatePush::Prefs(kept)))
    );
    // A scope this build doesn't know is left out.
    let newer = readstate::NotificationPrefs {
        prefs: vec![readstate::NotificationPref {
            scope_kind: 9,
            ..readstate::NotificationPref::default()
        }],
        ..now
    };
    assert_eq!(
        result(&fetch, yes(readstate::NOTIFICATION_PREFS_TYPE, &newer)),
        Ok(Reply::ReadState(ReadStateReply::NotificationPrefs(
            NotificationPrefs {
                digest: Some(EmailDigest::Weekly),
                ..NotificationPrefs::default()
            }
        )))
    );
}
