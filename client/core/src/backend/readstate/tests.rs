//! Read state's shapes keep the contract's rules.

use super::*;
use crate::backend::Id;

fn id<T>(n: u128) -> Id<T> {
    Id::from_u128(n)
}

#[test]
fn reading_moves_forward_and_clears_mentions_read_past() {
    let mut s = ReadState {
        channel: id(1),
        workspace: Some(id(2)),
        last_read_seq: 4,
        last_read_message: None,
        mention_count: 2,
        last_mention_seq: 7,
    };
    assert!(!s.read_to(4), "not forward");
    assert!(!s.read_to(3));
    assert!(s.read_to(6));
    assert_eq!(
        (s.last_read_seq, s.mention_count),
        (6, 2),
        "a newer mention"
    );
    assert!(s.read_to(7));
    assert_eq!(s.mention_count, 0);

    let marks = vec![
        ReadMark {
            channel: id(1),
            seq: 1
        };
        limits::MARKS_MAX + 1
    ];
    assert_eq!(check_marks(&marks), Err(limits::TOO_MANY_MARKS));
    assert_eq!(
        check_marks(marks.get(..limits::MARKS_MAX).unwrap_or_default()),
        Ok(())
    );
}

#[test]
fn a_target_names_some_notifications_not_too_many() {
    assert_eq!(
        NotificationTarget::Ids(Vec::new()).check(),
        Err(limits::ONE_TARGET)
    );
    let many =
        NotificationTarget::Ids((0..=limits::NOTIFICATION_IDS_MAX as u128).map(id).collect());
    assert_eq!(many.check(), Err(limits::TOO_MANY_NOTIFICATIONS));
    assert_eq!(NotificationTarget::Ids(vec![id(1)]).check(), Ok(()));
    assert_eq!(NotificationTarget::All.check(), Ok(()));
    assert_eq!(NotificationTarget::Channel(id(1)).check(), Ok(()));

    let n = Notification {
        id: id(9),
        kind: NotificationKind::Reply,
        workspace: None,
        channel: id(3),
        message: id(4),
        actor: id(5),
        emoji: String::new(),
        created_at_ms: 1,
        read: false,
        text: "hi".into(),
        unreadable: false,
    };
    let by_channel = NotificationsUpdated {
        channel: Some(id(3)),
        read: true,
        ..NotificationsUpdated::default()
    };
    assert_eq!(by_channel.marks(&n), Some(true));
    assert_eq!(NotificationsUpdated::default().marks(&n), None);

    let mut counts = InboxCounts::default();
    counts.count(NotificationKind::Reply, true);
    counts.count(NotificationKind::Mention, false);
    let tabs = [
        None,
        Some(NotificationKind::Reply),
        Some(NotificationKind::Mention),
    ];
    assert_eq!(tabs.map(|t| counts.of(t)), [0, 1, 0], "never below zero");
}

#[test]
fn preferences_are_checked_applied_and_read_by_scope() {
    let (general, team) = (id(1), id(2));
    let mute = |scope, until| NotificationPref {
        scope,
        muted: true,
        muted_until_ms: until,
    };
    let schedule = DndSchedule {
        enabled: true,
        from_minute: limits::DAY_MINUTES,
        to_minute: 0,
        days: limits::ALL_DAYS,
        urgent_bypass: false,
        timezone: "Asia/Tokyo".into(),
    };
    let bad = NotificationPrefs {
        schedule: Some(schedule.clone()),
        ..NotificationPrefs::default()
    };
    assert_eq!(bad.check(), Err(limits::BAD_SCHEDULE));
    let many = NotificationPrefs {
        mutes: vec![mute(PrefScope::Global, 0); limits::PREFS_MAX + 1],
        ..NotificationPrefs::default()
    };
    assert_eq!(many.check(), Err(limits::TOO_MANY_PREFS));

    let mut prefs = NotificationPrefs::default();
    assert_eq!(prefs.level_in(general, Some(team)), Level::Mentions);
    let set = NotificationPrefs {
        mutes: vec![mute(PrefScope::Channel(general), 100)],
        levels: vec![LevelPref {
            scope: PrefScope::Workspace(team),
            level: Level::Nothing,
        }],
        schedule: Some(DndSchedule {
            from_minute: 60,
            ..schedule
        }),
        digest: Some(EmailDigest::Daily),
    };
    assert_eq!(set.check(), Ok(()));
    assert!(prefs.apply(&set));
    assert!(!prefs.apply(&set), "the same again");
    assert!(prefs.muted_at(general, Some(team), 99));
    assert!(!prefs.muted_at(general, Some(team), 100), "ended");
    assert!(!prefs.muted_at(id(7), Some(team), 99), "another channel");
    assert_eq!(prefs.level_in(general, Some(team)), Level::Nothing);
    assert_eq!(prefs.level_in(general, None), Level::Mentions);

    // Unmuted and back to the default: gone.
    let undo = NotificationPrefs {
        mutes: vec![NotificationPref {
            muted: false,
            ..mute(PrefScope::Channel(general), 0)
        }],
        levels: vec![LevelPref {
            scope: PrefScope::Workspace(team),
            level: Level::Default,
        }],
        ..NotificationPrefs::default()
    };
    assert!(prefs.apply(&undo));
    assert!(prefs.mutes.is_empty() && prefs.levels.is_empty());
    assert_eq!(prefs.digest, Some(EmailDigest::Daily), "kept");
    prefs.mutes.push(mute(PrefScope::Global, 0));
    assert!(
        prefs.muted_at(id(7), None, i64::MAX),
        "everywhere, until unmuted"
    );
}

#[test]
fn a_schedule_holds_alerts_as_the_server_reads_it() {
    let at = |weekday, minute| LocalTime { weekday, minute };
    // Weekdays, 22:00 to 07:00: Friday night runs into Saturday morning.
    let night = DndSchedule {
        enabled: true,
        from_minute: 22 * 60,
        to_minute: 7 * 60,
        days: 0b001_1111,
        urgent_bypass: true,
        timezone: "Asia/Tokyo".into(),
    };
    assert!(night.covers(at(4, 23 * 60)), "Friday night");
    assert!(night.covers(at(5, 6 * 60)), "Saturday morning, Friday's");
    assert!(!night.covers(at(5, 23 * 60)), "Saturday night isn't on");
    assert!(!night.covers(at(0, 6 * 60)), "Monday morning is Sunday's");
    assert!(!night.covers(at(2, 12 * 60)));

    let lunch = DndSchedule {
        from_minute: 12 * 60,
        to_minute: 13 * 60,
        days: limits::ALL_DAYS,
        ..night.clone()
    };
    assert!(lunch.covers(at(6, 12 * 60)) && !lunch.covers(at(6, 13 * 60)));
    let all_day = DndSchedule {
        to_minute: 12 * 60,
        ..lunch.clone()
    };
    assert!(all_day.covers(at(3, 0)), "from = to is the whole day");
    let off = DndSchedule {
        enabled: false,
        ..all_day
    };
    assert!(!off.covers(at(3, 0)));
}
