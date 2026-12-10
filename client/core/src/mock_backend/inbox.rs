//! The inbox (slice 13.1) and the notification preferences (8.3, 13.3,
//! 13.4), as the server answers them (C23): pages newest first, of the
//! conversations the mock person can see now; read and unread by ids, all
//! or a conversation; mutes, levels, the schedule and the digest checked
//! in the server's order and worded as it words them.

use super::MockBackend;
use super::directory::{forbidden, invalid};
use crate::backend::readstate::limits;
use crate::backend::{
    ApiError, DndSchedule, EmailDigest, InboxCounts, NotificationPref, NotificationPrefs,
    NotificationTarget, NotificationsPage, NotificationsQuery, NotificationsUpdated, PrefScope,
    ReadStateReply,
};

/// The time zone a schedule without one keeps (the mock person has no
/// profile time zone).
const UTC: &str = "UTC";

impl MockBackend {
    /// `readstate.fetch_notifications`: a page of the inbox, newest first,
    /// of one kind or all, older than a notification; with the unread
    /// counts.
    pub(super) fn fetch_notifications(&self, query: &NotificationsQuery) -> ReadStateReply {
        let limit = match query.limit {
            0 => limits::NOTIFICATIONS_PAGE_DEFAULT,
            n => n.min(limits::NOTIFICATIONS_PAGE_MAX),
        };
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let mut rows: Vec<_> = self
            .reads
            .inbox
            .iter()
            .rev()
            .filter(|n| query.kind.is_none_or(|k| n.kind == k))
            .filter(|n| self.readable(n.channel).is_some())
            .cloned()
            .collect();
        if let Some(before) = query.before {
            // Older than it; one this inbox hasn't got has none older.
            let after = rows
                .iter()
                .position(|n| n.id == before)
                .map_or(rows.len(), |at| at + 1);
            rows.drain(..after);
        }
        let more = rows.len() > limit;
        rows.truncate(limit);
        ReadStateReply::Notifications(NotificationsPage {
            notifications: rows,
            more,
            unread: self.inbox_counts(),
        })
    }

    /// The unread notifications per tab, of conversations the mock person
    /// can see now.
    fn inbox_counts(&self) -> InboxCounts {
        let mut counts = InboxCounts::default();
        for n in &self.reads.inbox {
            if !n.read && self.readable(n.channel).is_some() {
                counts.count(n.kind, true);
            }
        }
        counts
    }

    /// `readstate.set_notifications_read`: exactly one target, not too
    /// many ids; what changed, with the counts now.
    pub(super) fn set_notifications_read(
        &mut self,
        target: &NotificationTarget,
        read: bool,
    ) -> Result<ReadStateReply, ApiError> {
        target.check().map_err(invalid)?;
        let mut changed = NotificationsUpdated {
            read,
            ..NotificationsUpdated::default()
        };
        match target {
            NotificationTarget::Ids(ids) => changed.ids.clone_from(ids),
            NotificationTarget::All => changed.all = true,
            NotificationTarget::Channel(c) => changed.channel = Some(*c),
        }
        for n in &mut self.reads.inbox {
            if let Some(read) = changed.marks(n) {
                n.read = read;
            }
        }
        changed.unread = Some(self.inbox_counts());
        Ok(ReadStateReply::NotificationsUpdated(changed))
    }

    /// The preferences in force now: mutes not ended, the levels set, the
    /// schedule if saved, the digest (never, until chosen).
    pub(super) fn prefs_in_force(&self) -> NotificationPrefs {
        let p = &self.reads.prefs;
        NotificationPrefs {
            mutes: p
                .mutes
                .iter()
                .filter(|m| m.in_force(self.now_ms))
                .copied()
                .collect(),
            levels: p.levels.clone(),
            schedule: p.schedule.clone(),
            digest: Some(p.digest.unwrap_or(EmailDigest::Never)),
        }
    }

    /// Whether the mock person may set a preference for `scope`: a
    /// workspace they're in, a conversation they can see (refused alike).
    fn may_set(&self, scope: PrefScope) -> Result<(), ApiError> {
        let may = match scope {
            PrefScope::Global => true,
            PrefScope::Workspace(w) => self.workspaces.iter().any(|x| x.id == w),
            PrefScope::Channel(c) => self.readable(c).is_some(),
        };
        if may {
            Ok(())
        } else {
            Err(forbidden(limits::CANT_MUTE))
        }
    }

    /// `readstate.set_notification_prefs`, checked in the server's order
    /// (how many, each mute's scope, each level's, the schedule) before
    /// anything is kept; what was set.
    pub(super) fn set_notification_prefs(
        &mut self,
        asked: &NotificationPrefs,
    ) -> Result<ReadStateReply, ApiError> {
        if asked.mutes.len() > limits::PREFS_MAX || asked.levels.len() > limits::PREFS_MAX {
            return Err(invalid(limits::TOO_MANY_PREFS));
        }
        let scopes = asked.mutes.iter().map(|m| m.scope);
        for scope in scopes.chain(asked.levels.iter().map(|l| l.scope)) {
            self.may_set(scope)?;
        }
        let schedule = match &asked.schedule {
            Some(s) => {
                s.check().map_err(invalid)?;
                Some(DndSchedule {
                    timezone: if s.timezone.is_empty() {
                        UTC.into()
                    } else {
                        s.timezone.clone()
                    },
                    ..s.clone()
                })
            }
            None => None,
        };
        let set = NotificationPrefs {
            // Unmuted reads back without an end.
            mutes: asked
                .mutes
                .iter()
                .map(|m| NotificationPref {
                    muted_until_ms: if m.muted { m.muted_until_ms } else { 0 },
                    ..*m
                })
                .collect(),
            levels: asked.levels.clone(),
            schedule,
            digest: asked.digest,
        };
        self.reads.prefs.apply(&set);
        Ok(ReadStateReply::NotificationPrefsSet(set))
    }
}
