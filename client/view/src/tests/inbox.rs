//! The inbox's models (S10): the rows of the chosen filter with their
//! words, the counts and states, the topics that rebuild them; an OS
//! notification's words; the level menus; the schedule's words.

use std::sync::Arc;

use kizuna_client_core::backend::{
    Alert, AlertKind, AlertSummary, ApiError, DndSchedule, ErrorCode, InboxCounts, Level,
    LevelPref, Notification, NotificationKind, NotificationPrefs, NotificationsPage, PrefScope,
    Profile, Push, ReadStateReply, Reply,
};
use kizuna_client_engine::retry::HOLD_MAX;
use kizuna_client_engine::{ReadStateIntent, Topic};

use super::*;
use crate::channel::{Calendar, DateWords, Minute, Zone};
use crate::inbox::levels::{self, LevelArgs, LevelsModel};
use crate::inbox::notice::{held, notice};
use crate::inbox::schedule::{ScheduleForm, WEEKDAYS, local_time, zone_line, zone_of, zone_said};
use crate::inbox::{InboxArgs, InboxModel, InboxState, Target, words};
use crate::{Memo, Refresh, ViewModel as _, Window};

/// When the notifications happened: 2026-12-08 11:56 UTC.
const AT_MS: i64 = 1_796_730_960_000;

fn args() -> InboxArgs {
    InboxArgs {
        window: Window::top(50),
        // Four minutes later.
        now: Minute::of_unix_ms(AT_MS + 4 * 60_000),
        calendar: Arc::new(Calendar::default()),
    }
}

fn note(name: &str, kind: NotificationKind, read: bool) -> Notification {
    Notification {
        id: id(name),
        kind,
        workspace: Some(ws()),
        channel: id("general"),
        message: id(name),
        actor: id("mei"),
        emoji: if kind == NotificationKind::Reaction {
            "🎉".into()
        } else {
            String::new()
        },
        created_at_ms: AT_MS,
        read,
        text: "Can you check the rail spacing?".into(),
        unreadable: false,
    }
}

fn counts(mentions: u32, replies: u32, reactions: u32) -> InboxCounts {
    InboxCounts {
        all: mentions + replies + reactions,
        mentions,
        replies,
        reactions,
    }
}

/// Asks for `kind`'s first page; its command's id.
fn fetch(engine: &mut Engine, kind: Option<NotificationKind>) -> u64 {
    let intent = Intent::ReadState(ReadStateIntent::FetchNotifications { kind });
    let Outcome::Sent(id) = engine.handle(intent, now()) else {
        panic!("a fetch is always sent")
    };
    engine.poll(now());
    id
}

/// The page `id` asked for: `rows`, counted `unread`.
fn answer(
    engine: &mut Engine,
    script: &Script,
    id: u64,
    rows: Vec<Notification>,
    unread: InboxCounts,
) {
    let page = NotificationsPage {
        notifications: rows,
        more: false,
        unread,
    };
    script.say(Event::Reply(
        id,
        Ok(Reply::ReadState(ReadStateReply::Notifications(page))),
    ));
    engine.poll(now());
}

fn named(engine: &mut Engine, script: &Script) {
    script.say(Event::Pushed(Push::ProfileUpdated(Profile::new(
        id("mei"),
        "mei",
        "Mei Chen",
    ))));
    engine.poll(now());
}

#[test]
fn the_inbox_loads_its_rows_with_their_words() {
    let (mut engine, script) = engine();
    let mut memo = Memo::<InboxModel>::new(&engine, args());
    assert_eq!(memo.model().state, InboxState::Loading, "not asked yet");
    let asked = fetch(&mut engine, None);
    assert_eq!(
        memo.refresh(&engine, &args()),
        Refresh::Same,
        "still loading"
    );

    load(
        &mut engine,
        &script,
        list(Vec::new(), vec![channel("general", None, 0)]),
    );
    named(&mut engine, &script);
    let rows = vec![
        note("a", NotificationKind::Mention, false),
        note("b", NotificationKind::Reaction, true),
    ];
    answer(&mut engine, &script, asked, rows, counts(1, 0, 0));
    assert_eq!(memo.refresh(&engine, &args()), Refresh::Changed);
    let model = memo.model();
    assert_eq!(model.state, InboxState::Ready);
    let filters: Vec<_> = model.filters.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(filters, ["All (1)", "Mentions (1)", "Replies", "Reactions"]);
    assert!(model.filters.first().is_some_and(|f| f.chosen));
    assert_eq!(model.unread_label, "1 unread");
    assert_eq!(model.a11y_label, "All, 1 unread");
    let [mention, reaction] = model.rows.as_slice() else {
        panic!("two rows")
    };
    assert_eq!(mention.label, "Mei Chen mentioned you in #general");
    assert_eq!(mention.detail, "Can you check the rail spacing?");
    assert_eq!(mention.time, "4 min ago");
    assert_eq!(
        mention.a11y_label,
        "Mei Chen mentioned you in #general: Can you check the rail spacing?, 4 minutes ago, unread"
    );
    assert_eq!(
        mention.target,
        Target::Channel {
            workspace: ws(),
            channel: id("general")
        }
    );
    assert_eq!(
        reaction.label,
        "Mei Chen reacted 🎉 to your message in #general"
    );
    assert_eq!(reaction.detail, "“Can you check the rail spacing?”");
    assert!(!reaction.unread && !reaction.a11y_label.ends_with("unread"));
    assert!(memo.stamp().covers(Topic::Channels(ws())));
    assert!(memo.stamp().covers(Topic::People));
}

#[test]
fn a_filter_loads_from_nothing_and_says_when_it_is_empty() {
    let (mut engine, script) = engine();
    let all = fetch(&mut engine, None);
    answer(
        &mut engine,
        &script,
        all,
        vec![note("a", NotificationKind::Mention, false)],
        counts(1, 0, 0),
    );
    let replies = fetch(&mut engine, Some(NotificationKind::Reply));
    let model = InboxModel::build(&engine, &args());
    assert_eq!(model.state, InboxState::Loading, "the old filter's rows go");
    assert_eq!(model.chosen, Some(NotificationKind::Reply));
    answer(&mut engine, &script, replies, Vec::new(), counts(1, 0, 0));
    let model = InboxModel::build(&engine, &args());
    assert_eq!(model.state, InboxState::Ready);
    assert!(model.rows.as_slice().is_empty());
    assert_eq!(model.empty, words::EMPTY_REPLIES);
    assert_eq!(model.unread_label, words::ALL_CAUGHT_UP);
    // Without a name or a channel known, the row still says what it can.
    let mentions = fetch(&mut engine, Some(NotificationKind::Mention));
    answer(
        &mut engine,
        &script,
        mentions,
        vec![note("a", NotificationKind::Mention, false)],
        counts(1, 0, 0),
    );
    let model = InboxModel::build(&engine, &args());
    let row = model.rows.as_slice().first().map(|r| r.label.clone());
    assert_eq!(row.as_deref(), Some("Someone mentioned you"));
}

#[test]
fn a_failed_first_page_says_why_and_a_window_cuts_the_rows() {
    let (mut engine, script) = engine();
    let asked = fetch(&mut engine, None);
    // Longer than the engine holds a command to go again: it fails now.
    let down = ApiError::new(ErrorCode::Unavailable, "The server is busy.")
        .with_retry_after(HOLD_MAX.saturating_mul(2));
    script.say(Event::Reply(asked, Err(down.into())));
    engine.poll(now());
    let model = InboxModel::build(&engine, &args());
    assert_eq!(model.state, InboxState::Failed);
    assert_eq!(model.error.as_deref(), Some("The server is busy."));

    let again = fetch(&mut engine, None);
    let rows = (0..5)
        .map(|i| note(&format!("n{i}"), NotificationKind::Reply, true))
        .collect();
    answer(&mut engine, &script, again, rows, counts(0, 0, 0));
    let mut two = args();
    two.window = Window::new(1, 2);
    let model = InboxModel::build(&engine, &two);
    assert_eq!((model.rows.start, model.rows.total), (1, 5));
    let ids: Vec<_> = model.rows.as_slice().iter().map(|r| r.id).collect();
    assert_eq!(ids, [id("n1"), id("n2")]);
}

fn alert(kind: AlertKind, workspace: bool) -> Alert {
    Alert {
        kind,
        workspace: workspace.then(ws),
        channel: Some(if workspace {
            id("general")
        } else {
            id("dm-mei")
        }),
        message: Some(id("m")),
        seq: 7,
        actor: Some(id("mei")),
        emoji: if kind == AlertKind::Reaction {
            "🎉".into()
        } else {
            String::new()
        },
        text: "Ship it".into(),
        unreadable: false,
        notification: Some(id("n")),
        created_at_ms: AT_MS,
        summary: None,
        urgent: false,
    }
}

#[test]
fn an_os_notification_names_who_and_where() {
    let (mut engine, script) = engine();
    load(
        &mut engine,
        &script,
        list(Vec::new(), vec![channel("general", None, 0)]),
    );
    named(&mut engine, &script);

    let mention = notice(&engine, &alert(AlertKind::Mention, true));
    assert_eq!(mention.title, "Mei Chen in #general");
    assert_eq!(mention.body, "Ship it");
    assert_eq!(mention.tag, format!("kizuna-{}", id::<()>("n")));
    assert_eq!(mention.read_to, Some((id("general"), 7)));
    assert!(mention.mark_read && mention.reply);

    let dm = notice(&engine, &alert(AlertKind::DirectMessage, false));
    assert_eq!(dm.title, "Mei Chen", "a DM: only who");
    assert_eq!(
        dm.target,
        Some(Target::Dm {
            channel: id("dm-mei")
        })
    );

    let reaction = notice(&engine, &alert(AlertKind::Reaction, true));
    assert_eq!(reaction.body, "Reacted 🎉 to “Ship it”");

    let mut away = alert(AlertKind::Summary, false);
    away.channel = None;
    away.summary = Some(AlertSummary {
        mentions: 3,
        reactions: 1,
        direct_messages: 2,
        from_ms: 1,
        to_ms: 2,
    });
    let summary = notice(&engine, &away);
    assert_eq!(summary.title, words::SUMMARY_TITLE);
    assert_eq!(summary.body, "3 mentions, 1 reaction and 2 direct messages");
    assert!(summary.target.is_none() && !summary.mark_read && !summary.reply);
    let one = AlertSummary {
        direct_messages: 1,
        ..AlertSummary::default()
    };
    assert_eq!(held(&one), "1 direct message");
}

fn prefs(engine: &mut Engine, script: &Script, prefs: NotificationPrefs) {
    let intent = Intent::ReadState(ReadStateIntent::FetchNotificationPrefs);
    let Outcome::Sent(asked) = engine.handle(intent, now()) else {
        panic!("sent")
    };
    script.say(Event::Reply(
        asked,
        Ok(Reply::ReadState(ReadStateReply::NotificationPrefs(prefs))),
    ));
    engine.poll(now());
}

#[test]
fn a_channel_follows_its_workspace_until_it_sets_its_own_level() {
    let (mut engine, script) = engine();
    let args = levels::channel(id("general"), Some(ws()), Minute::of_unix_ms(AT_MS));
    let mut memo = Memo::<LevelsModel>::new(&engine, args);
    let labels: Vec<_> = memo.model().options.iter().map(|o| o.label).collect();
    assert_eq!(
        labels,
        [
            words::USE_DEFAULT,
            words::LEVEL_ALL,
            words::LEVEL_MENTIONS,
            words::LEVEL_NOTHING
        ]
    );
    assert_eq!(memo.model().chosen, Some(0));
    assert_eq!(
        memo.model().options.first().and_then(|o| o.detail),
        Some(words::LEVEL_MENTIONS)
    );
    assert!(!memo.model().loaded && !memo.model().muted);

    let level = |scope, level| LevelPref { scope, level };
    let set = NotificationPrefs {
        levels: vec![
            level(PrefScope::Workspace(ws()), Level::All),
            level(PrefScope::Channel(id("general")), Level::Nothing),
        ],
        ..NotificationPrefs::default()
    };
    prefs(&mut engine, &script, set);
    assert_eq!(memo.refresh(&engine, &args), Refresh::Changed);
    let model = memo.model();
    assert_eq!(model.chosen, Some(3));
    assert_eq!(
        model.options.first().and_then(|o| o.detail),
        Some(words::LEVEL_ALL)
    );
    assert!(model.loaded && model.muted, "nothing: bell-off");
    assert_eq!(
        memo.stamp().topics().collect::<Vec<_>>(),
        [Topic::NotificationPrefs]
    );

    let global = LevelArgs {
        scope: PrefScope::Global,
        workspace: None,
        now: Minute::of_unix_ms(AT_MS),
    };
    let model = LevelsModel::build(&engine, &global);
    assert_eq!(model.options.len(), 3, "no default above everywhere");
    assert_eq!(model.chosen, Some(1), "mentions when unset");
    let change = levels::change(PrefScope::Global, Level::All);
    assert_eq!(change.levels, [level(PrefScope::Global, Level::All)]);
    assert!(change.schedule.is_none() && change.mutes.is_empty());
}

#[test]
fn the_schedule_says_when_it_pauses() {
    let dates = DateWords::english();
    let mut form = ScheduleForm::default();
    assert_eq!(form.summary(&dates), words::OFF);
    form.enabled = true;
    assert_eq!(form.summary(&dates), "Weekdays, 18:00 to 09:00");
    assert_eq!(form.preset(), Some(1));
    form.choose(0);
    form.to_minute = form.from_minute;
    assert_eq!(form.summary(&dates), "Every day, all day");
    form.days = 0b000_0101;
    form.to_minute = 7 * 60;
    form.from_minute = 22 * 60;
    assert_eq!(form.preset(), None);
    assert_eq!(form.summary(&dates), "Mon, Wed, 22:00 to 07:00");
    form.days = 0;
    assert!(form.summary(&dates).starts_with(words::NO_DAYS));

    let saved = ScheduleForm {
        days: WEEKDAYS,
        urgent: true,
        ..form
    }
    .schedule("Africa/Lagos");
    assert_eq!(saved.timezone, "Africa/Lagos");
    assert!(saved.check().is_ok());
    assert!(ScheduleForm::of(Some(&saved)).urgent);
    assert_eq!(ScheduleForm::of(None), ScheduleForm::default());
    let odd = DndSchedule {
        days: 0xFF,
        ..saved.clone()
    };
    assert_eq!(
        ScheduleForm::of(Some(&odd)).days,
        0b111_1111,
        "the week only"
    );

    // 2026-12-08 is a Tuesday; 11:56 in UTC, 12:56 in Lagos.
    let utc = local_time(&Zone::default(), AT_MS);
    assert_eq!((utc.weekday, utc.minute), (1, 11 * 60 + 56));
    let lagos = local_time(&Zone::fixed(3600), AT_MS);
    assert_eq!(lagos.minute, 12 * 60 + 56);
    assert_eq!(
        zone_line("Africa/Lagos", 3600),
        "Times are in your time zone, Lagos (UTC+1)."
    );
    assert_eq!(
        zone_line("America/St_Johns", -12_600),
        "Times are in your time zone, St Johns (UTC-3:30)."
    );
    assert_eq!(zone_line("", 0), words::ZONE_UNKNOWN);
    assert_eq!(words::utc(0), "UTC");

    // Saved on another device, in Tokyo: shown and kept in Tokyo, not this device's Lagos.
    let tokyo = DndSchedule {
        timezone: "Asia/Tokyo".into(),
        ..saved.clone()
    };
    let zone = zone_of(Some(&tokyo), "Africa/Lagos");
    assert_eq!(zone, "Asia/Tokyo");
    assert_eq!(
        zone_said(&zone, "Africa/Lagos", 3600, Some(9 * 3600)),
        "Times are in Tokyo (UTC+9), where this schedule was set."
    );
    assert_eq!(
        zone_said(&zone, "Africa/Lagos", 3600, None),
        "Times are in Tokyo, where this schedule was set."
    );
    assert_eq!(
        ScheduleForm::of(Some(&tokyo)).schedule(&zone).timezone,
        "Asia/Tokyo"
    );
    // This device's, or none saved: "your time zone".
    assert_eq!(zone_of(Some(&saved), "Asia/Tokyo"), "Africa/Lagos");
    assert_eq!(zone_of(None, "Africa/Lagos"), "Africa/Lagos");
    let unnamed = DndSchedule {
        timezone: String::new(),
        ..saved.clone()
    };
    assert_eq!(zone_of(Some(&unnamed), "Africa/Lagos"), "Africa/Lagos");
    assert_eq!(
        zone_said("Africa/Lagos", "Africa/Lagos", 3600, Some(3600)),
        "Times are in your time zone, Lagos (UTC+1)."
    );
}
