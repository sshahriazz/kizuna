//! Notification preferences: mutes (slice 8.3), levels and the do not
//! disturb schedule (13.3), and the email digest (13.4). Set and fetched
//! together (`readstate.set_notification_prefs`,
//! `readstate.fetch_notification_prefs`).

use super::limits;
use crate::backend::{ChannelId, WorkspaceId};

/// What a preference applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrefScope {
    /// Everywhere.
    Global,
    /// A workspace the person is in.
    Workspace(WorkspaceId),
    /// A conversation they can see.
    Channel(ChannelId),
}

/// A mute (the catalog's `NotificationPref`): for a channel, a workspace
/// or everywhere, until a time or until unmuted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationPref {
    pub scope: PrefScope,
    /// Muted (`false`: unmuted, as a change).
    pub muted: bool,
    /// Until then (Unix ms); 0: until unmuted.
    pub muted_until_ms: i64,
}

impl NotificationPref {
    /// Whether it mutes at `now_ms` (Unix ms).
    #[must_use]
    pub fn in_force(&self, now_ms: i64) -> bool {
        self.muted && (self.muted_until_ms == 0 || self.muted_until_ms > now_ms)
    }
}

/// Which alerts a scope takes (13.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Level {
    /// The next scope's (the channel's falls back to the workspace's, that
    /// to the person's, that to mentions). As a change: back to it.
    #[default]
    Default,
    /// Every new message.
    All,
    /// Mentions, replies, reactions and DMs (the default).
    Mentions,
    /// None.
    Nothing,
}

/// A level set for a scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelPref {
    pub scope: PrefScope,
    pub level: Level,
}

/// The do not disturb schedule (13.3): alerts are held inside it, in the
/// person's time zone; an overnight window belongs to the day it starts,
/// and from = to is all day.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DndSchedule {
    pub enabled: bool,
    /// Minutes past midnight (below [`limits::DAY_MINUTES`]).
    pub from_minute: u32,
    pub to_minute: u32,
    /// Bit 0 Monday … bit 6 Sunday ([`limits::ALL_DAYS`]: every day).
    pub days: u32,
    /// Urgent mentions pass it.
    pub urgent_bypass: bool,
    /// An IANA time zone; empty: the person's profile's (else UTC).
    pub timezone: String,
}

impl DndSchedule {
    /// The contract's message for it.
    #[must_use]
    pub fn to_wire(&self) -> kizuna_contract_readstate::DndSchedule {
        kizuna_contract_readstate::DndSchedule {
            enabled: self.enabled,
            from_minute: self.from_minute,
            to_minute: self.to_minute,
            days: self.days,
            urgent_bypass: self.urgent_bypass,
            timezone: self.timezone.clone(),
        }
    }

    /// Whether the server keeps it: times within the day, days within the
    /// week, a time zone shaped like an IANA name (the server also checks
    /// the name against its database).
    ///
    /// # Errors
    /// [`limits::BAD_SCHEDULE`].
    pub fn check(&self) -> Result<(), &'static str> {
        kizuna_contract_readstate::schedule_ok(&self.to_wire())
    }

    /// Whether it holds alerts at `local`, the time in its own time zone
    /// (the host reads its clock there; the server's `readstate.dnd_at`):
    /// an overnight window belongs to the day it starts; from = to is the
    /// whole day.
    #[must_use]
    pub fn covers(&self, local: LocalTime) -> bool {
        let on = |day: u32| (self.days >> (day % 7)) & 1 == 1;
        let (from, to, now) = (self.from_minute, self.to_minute, local.minute);
        self.enabled
            && match from.cmp(&to) {
                std::cmp::Ordering::Equal => on(local.weekday),
                std::cmp::Ordering::Less => on(local.weekday) && now >= from && now < to,
                std::cmp::Ordering::Greater => {
                    (on(local.weekday) && now >= from) || (on(local.weekday + 6) && now < to)
                }
            }
    }
}

/// A moment as a schedule's time zone reads it: the day of the week (0
/// Monday … 6 Sunday) and the minutes past midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalTime {
    pub weekday: u32,
    pub minute: u32,
}

/// How often the email digest comes (13.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailDigest {
    Never,
    Daily,
    Weekly,
}

/// The person's notification preferences. Fetched: the mutes in force,
/// the levels set, the schedule if saved, the digest. As a change (and
/// its answer, what was set): the mutes and levels to set, the schedule
/// and digest if asked (`None`: unchanged).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotificationPrefs {
    pub mutes: Vec<NotificationPref>,
    pub levels: Vec<LevelPref>,
    pub schedule: Option<DndSchedule>,
    pub digest: Option<EmailDigest>,
}

impl NotificationPrefs {
    /// Whether the server takes it as a change: at most
    /// [`limits::PREFS_MAX`] mutes and levels each, a schedule in shape.
    ///
    /// # Errors
    /// [`limits::TOO_MANY_PREFS`], [`limits::BAD_SCHEDULE`].
    pub fn check(&self) -> Result<(), &'static str> {
        if self.mutes.len() > limits::PREFS_MAX || self.levels.len() > limits::PREFS_MAX {
            return Err(limits::TOO_MANY_PREFS);
        }
        self.schedule.as_ref().map_or(Ok(()), DndSchedule::check)
    }

    /// `set` (a change's answer) applied: each scope's mute and level
    /// replaced (unmuted and default ones go), the schedule and digest if
    /// set. True if anything changed.
    pub fn apply(&mut self, set: &Self) -> bool {
        let before = self.clone();
        for m in &set.mutes {
            self.mutes.retain(|x| x.scope != m.scope);
            if m.muted {
                self.mutes.push(*m);
            }
        }
        for l in &set.levels {
            self.levels.retain(|x| x.scope != l.scope);
            if l.level != Level::Default {
                self.levels.push(*l);
            }
        }
        if let Some(schedule) = &set.schedule {
            self.schedule = Some(schedule.clone());
        }
        if let Some(digest) = set.digest {
            self.digest = Some(digest);
        }
        *self != before
    }

    /// The level set for `scope` exactly ([`Level::Default`]: none).
    #[must_use]
    pub fn level_of(&self, scope: PrefScope) -> Level {
        self.levels
            .iter()
            .find(|l| l.scope == scope)
            .map_or(Level::Default, |l| l.level)
    }

    /// The level in force in `channel` of `workspace`: the channel's, else
    /// the workspace's, else the person's, else mentions.
    #[must_use]
    pub fn level_in(&self, channel: ChannelId, workspace: Option<WorkspaceId>) -> Level {
        let scopes = [
            Some(PrefScope::Channel(channel)),
            workspace.map(PrefScope::Workspace),
            Some(PrefScope::Global),
        ];
        scopes
            .into_iter()
            .flatten()
            .map(|s| self.level_of(s))
            .find(|l| *l != Level::Default)
            .unwrap_or(Level::Mentions)
    }

    /// Whether a mute in force at `now_ms` covers `channel` of
    /// `workspace`: its own, its workspace's, or everywhere's (the
    /// server's rule).
    #[must_use]
    pub fn muted_at(
        &self,
        channel: ChannelId,
        workspace: Option<WorkspaceId>,
        now_ms: i64,
    ) -> bool {
        self.mutes.iter().filter(|m| m.in_force(now_ms)).any(|m| {
            m.scope == PrefScope::Global
                || m.scope == PrefScope::Channel(channel)
                || workspace.is_some_and(|w| m.scope == PrefScope::Workspace(w))
        })
    }
}
