//! The notification settings' models (S10): the level menus, what choosing
//! one changes, timed mutes; the schedule's words.

use kizuna_client_core::backend::{
    DndSchedule, Level, LevelPref, NotificationPref, NotificationPrefs, PrefScope, ReadStateReply,
    Reply,
};
use kizuna_client_engine::{ReadStateIntent, Topic};

use super::*;
use crate::channel::{DateWords, Minute, Zone};
use crate::inbox::levels::{self, LevelArgs, LevelsModel};
use crate::inbox::schedule::{ScheduleForm, WEEKDAYS, local_time, zone_line, zone_of, zone_said};
use crate::inbox::words;
use crate::{Memo, Refresh, ViewModel as _};

/// 2026-12-08 11:56 UTC.
const AT_MS: i64 = 1_796_730_960_000;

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
    let set = engine.notifications().prefs();
    let change = levels::change(set, PrefScope::Global, Level::All, AT_MS);
    assert_eq!(change.levels, [level(PrefScope::Global, Level::All)]);
    assert!(change.schedule.is_none() && change.mutes.is_empty());
}

/// G64: the model says when a timed mute ends, and choosing to be told
/// about the channel ends its mute with it.
#[test]
fn a_timed_mute_ends_on_time_or_with_a_level() {
    let (mut engine, script) = engine();
    let scope = PrefScope::Channel(id("general"));
    let mute = |scope, until| NotificationPref {
        scope,
        muted: true,
        muted_until_ms: until,
    };
    // Ends half way through a minute.
    let until = AT_MS + 90_000;
    let set = NotificationPrefs {
        mutes: vec![mute(scope, until)],
        ..NotificationPrefs::default()
    };
    prefs(&mut engine, &script, set.clone());
    let at = |ms| levels::channel(id("general"), Some(ws()), Minute::of_unix_ms(ms));
    let model = LevelsModel::build(&engine, &at(AT_MS));
    assert!(model.muted);
    let ends = model.mute_ends_ms.expect("a timed mute");
    assert!(ends >= until && ends < until + 60_000);
    let model = LevelsModel::build(&engine, &at(ends));
    assert!(!model.muted && model.mute_ends_ms.is_none());

    for level in [Level::Default, Level::All, Level::Mentions] {
        let change = levels::change(&set, scope, level, AT_MS);
        assert_eq!(change.levels, [LevelPref { scope, level }]);
        let [unmute] = &change.mutes[..] else {
            panic!("{level:?} ends the mute")
        };
        assert!(unmute.scope == scope && !unmute.muted);
    }
    let nothing = levels::change(&set, scope, Level::Nothing, AT_MS);
    assert!(nothing.mutes.is_empty(), "it was quiet, and stays so");
    let over = levels::change(&set, scope, Level::All, until);
    assert!(over.mutes.is_empty(), "it ended by itself");
    let elsewhere = NotificationPrefs {
        mutes: vec![mute(PrefScope::Workspace(ws()), 0)],
        ..NotificationPrefs::default()
    };
    let change = levels::change(&elsewhere, scope, Level::All, AT_MS);
    assert!(
        change.mutes.is_empty(),
        "the workspace's mute isn't its own"
    );
}

#[test]
fn the_schedule_says_when_it_pauses() {
    let dates = DateWords::english();
    let mut form = ScheduleForm::default();
    assert_eq!(form.summary(&dates), words::OFF);
    form.enabled = true;
    assert_eq!(form.summary(&dates), "Weekdays, 18:00 to 09:00");
    form.set_day(5, true);
    form.set_day(6, true);
    form.to_minute = form.from_minute;
    assert_eq!(form.summary(&dates), "Every day, all day");
    assert!(form.has_day(0) && !form.has_day(7));
    for day in [1, 3, 4, 5, 6] {
        form.set_day(day, false);
    }
    form.set_day(7, true);
    assert_eq!(form.days, 0b000_0101, "there is no eighth day");
    form.to_minute = 7 * 60;
    form.from_minute = 22 * 60;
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
