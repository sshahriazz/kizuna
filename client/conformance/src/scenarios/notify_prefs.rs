//! Read state's notification preferences (C23): mutes, levels, the do not
//! disturb schedule and the email digest, set and read back.

use kizuna_client_core::backend::readstate::limits;
use kizuna_client_core::backend::{
    ChannelId, DndSchedule, EmailDigest, ErrorCode, Level, LevelPref, NotificationPref,
    NotificationPrefs, PrefScope, Push, ReadStateCommand, ReadStatePush, ReadStateReply,
    WorkspaceId, WorkspaceKind,
};
use kizuna_contract_readstate as readstate;

use super::readstate::ask;
use super::{channel_named, channels, create, numbered, unknown};
use crate::world::World;
use crate::{Failure, Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "fetch_notification_prefs",
        covers: &[readstate::FETCH_NOTIFICATION_PREFS],
        run: fetch_notification_prefs,
    },
    Scenario {
        name: "set_notification_prefs",
        covers: &[readstate::SET_NOTIFICATION_PREFS],
        run: set_notification_prefs,
    },
];

/// A new team of the person's and its #general.
fn general(w: &mut dyn World) -> Result<(WorkspaceId, ChannelId), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let general = channel_named(&channels(w, team.id)?, "general")?;
    Ok((team.id, general))
}

fn mute(scope: PrefScope, muted: bool) -> NotificationPref {
    NotificationPref {
        scope,
        muted,
        muted_until_ms: 0,
    }
}

fn level(scope: PrefScope, level: Level) -> LevelPref {
    LevelPref { scope, level }
}

/// Weeknights 22:00 to 07:00 in Tokyo, urgent mentions passing; off, so
/// the person's presence stays as it is.
fn weeknights() -> DndSchedule {
    DndSchedule {
        enabled: false,
        from_minute: 22 * 60,
        to_minute: 7 * 60,
        days: 0b001_1111,
        urgent_bypass: true,
        timezone: "Asia/Tokyo".into(),
    }
}

fn fetched(w: &mut dyn World) -> Result<NotificationPrefs, Failure> {
    let prefs = ask(w, ReadStateCommand::FetchNotificationPrefs)?;
    Ok(want!(prefs, ReadStateReply::NotificationPrefs(p) => p))
}

/// What `prefs` set, as the answer says.
fn set(w: &mut dyn World, prefs: NotificationPrefs) -> Result<NotificationPrefs, Failure> {
    let set = ask(w, ReadStateCommand::SetNotificationPrefs(prefs))?;
    Ok(want!(set, ReadStateReply::NotificationPrefsSet(p) => p))
}

fn fetch_notification_prefs(w: &mut dyn World) -> Result<(), Failure> {
    let (team, general) = general(w)?;
    same!(
        fetched(w)?,
        NotificationPrefs {
            digest: Some(EmailDigest::Never),
            ..NotificationPrefs::default()
        },
        "nothing chosen"
    );
    set(
        w,
        NotificationPrefs {
            mutes: vec![mute(PrefScope::Channel(general), true)],
            ..NotificationPrefs::default()
        },
    )?;
    set(
        w,
        NotificationPrefs {
            levels: vec![level(PrefScope::Workspace(team), Level::All)],
            schedule: Some(weeknights()),
            digest: Some(EmailDigest::Weekly),
            ..NotificationPrefs::default()
        },
    )?;
    same!(
        fetched(w)?,
        NotificationPrefs {
            mutes: vec![mute(PrefScope::Channel(general), true)],
            levels: vec![level(PrefScope::Workspace(team), Level::All)],
            schedule: Some(weeknights()),
            digest: Some(EmailDigest::Weekly),
        },
        "what was set"
    );
    Ok(())
}

fn set_notification_prefs(w: &mut dyn World) -> Result<(), Failure> {
    let (team, general) = general(w)?;
    let too_many = NotificationPrefs {
        mutes: (0..=limits::PREFS_MAX)
            .map(|n| mute(PrefScope::Channel(numbered(n)), true))
            .collect(),
        ..NotificationPrefs::default()
    };
    w.me().refused(
        ReadStateCommand::SetNotificationPrefs(too_many),
        ErrorCode::Invalid,
        limits::TOO_MANY_PREFS,
    )?;
    for scope in [
        PrefScope::Channel(unknown()),
        PrefScope::Workspace(unknown()),
    ] {
        let theirs = NotificationPrefs {
            mutes: vec![mute(scope, true)],
            ..NotificationPrefs::default()
        };
        w.me().refused(
            ReadStateCommand::SetNotificationPrefs(theirs),
            ErrorCode::Forbidden,
            limits::CANT_MUTE,
        )?;
    }
    let late = NotificationPrefs {
        schedule: Some(DndSchedule {
            from_minute: limits::DAY_MINUTES,
            ..weeknights()
        }),
        ..NotificationPrefs::default()
    };
    w.me().refused(
        ReadStateCommand::SetNotificationPrefs(late),
        ErrorCode::Invalid,
        limits::BAD_SCHEDULE,
    )?;

    // What was set comes back: the schedule and digest only if asked.
    let quiet = NotificationPrefs {
        mutes: vec![mute(PrefScope::Channel(general), true)],
        levels: vec![level(PrefScope::Workspace(team), Level::Nothing)],
        ..NotificationPrefs::default()
    };
    same!(set(w, quiet.clone())?, quiet, "muted");
    let schedule = NotificationPrefs {
        schedule: Some(weeknights()),
        digest: Some(EmailDigest::Daily),
        ..NotificationPrefs::default()
    };
    same!(set(w, schedule.clone())?, schedule, "the schedule");
    // Undone: unmuted and back to the default level, as asked.
    let undone = NotificationPrefs {
        mutes: vec![mute(PrefScope::Channel(general), false)],
        levels: vec![level(PrefScope::Workspace(team), Level::Default)],
        ..NotificationPrefs::default()
    };
    same!(set(w, undone.clone())?, undone, "undone");
    same!(
        fetched(w)?,
        NotificationPrefs {
            schedule: Some(weeknights()),
            digest: Some(EmailDigest::Daily),
            ..NotificationPrefs::default()
        },
        "in force now"
    );
    // The other sessions hear; the one that asked has the answer.
    w.me().expect_quiet("its own change", |p| {
        matches!(p, Push::ReadState(ReadStatePush::Prefs(_)))
    })
}
