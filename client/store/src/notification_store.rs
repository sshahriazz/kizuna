//! Notifications (slices 8.3, 13.1–13.4; C23): the inbox, a page at a
//! time with its unread counts, and the person's notification preferences
//! (the catalog's notification store), as the server last said them.
//!
//! - **The inbox** is fetched (`readstate.fetch_notifications`) when first
//!   asked for, one tab (kind) or every kind, a page at a time; its first
//!   page again on every signed-in connection not resumed. A new
//!   notification (`readstate.notification_created`) goes on top of the tab
//!   it belongs to and counts; read, unread or taken away
//!   (`readstate.set_notifications_read`'s answer,
//!   `readstate.notification_updated`) it changes in place, with the
//!   server's counts when it says them.
//! - **Pages** follow the last page's last notification ([`Notifications::
//!   next_page`]), not the last row held: rows arriving, or taken away,
//!   while a page is on its way leave no gap and repeat nothing. At most
//!   [`INBOX_MAX`] are held, the newest; past that no page is asked for
//!   ([`Notifications::full`]).
//! - **The preferences** are fetched (`readstate.fetch_notification_prefs`)
//!   when first asked for, and again on every signed-in connection not
//!   resumed; what was set (`readstate.set_notification_prefs`'s answer) is
//!   applied, and another device's change
//!   (`readstate.notification_prefs_updated`) replaces them whole.
//! - The derived values over them (`channel_muted`, `dnd_active`,
//!   `should_notify`) take the device's own say (focus, its desktop
//!   notifications, the clock) from their caller.
//! - Signing out or in forgets it all.

use std::collections::HashSet;

use kizuna_client_core::backend::{
    Alert, AlertKind, BackendError, ChannelId, CommandId, InboxCounts, LocalTime, Notification,
    NotificationId, NotificationKind, NotificationPrefs, NotificationsQuery, NotificationsUpdated,
    Presence, PresenceState, Push, ReadStatePush, ReadStateReply, Reply, WorkspaceId,
};

/// At most this many notifications are held, the newest: 100 pages of the
/// server's 50.
pub const INBOX_MAX: usize = 5_000;

/// The notification store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notifications {
    /// The tab's notifications, newest first.
    rows: Vec<Notification>,
    /// Which tab: one kind's, or (`None`) every kind's.
    tab: Option<NotificationKind>,
    loaded: bool,
    more: bool,
    /// The last notification of the last page answered: where the next page
    /// starts.
    cursor: Option<NotificationId>,
    /// Moved on with every change of `rows` (so a change is known without
    /// comparing them all).
    revision: u64,
    /// How many notifications arrived (pushed as they happened) since the person signed in,
    /// and the last of them: what tells one arriving from a page loading.
    arrivals: u64,
    arrived: Option<Notification>,
    /// The unread counts, overall and per kind (the server's).
    unread: InboxCounts,
    /// The fetch on its way, if any, and whether it asks for the next page.
    fetching: Option<(CommandId, bool)>,
    error: Option<String>,
    /// Asked for: fetched again on every signed-in connection not resumed.
    wanted: bool,
    prefs: NotificationPrefs,
    prefs_loaded: bool,
    prefs_fetching: Option<CommandId>,
    prefs_error: Option<String>,
    prefs_wanted: bool,
}

/// What an answer or a push changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Changed {
    pub inbox: bool,
    pub prefs: bool,
}

/// What this device says about posting an OS notification: the
/// catalog's locals `FocusedConversation` and `DeviceNotificationPrefs`,
/// the person's presence and the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertContext<'a> {
    /// The conversations open and focused now: the main pane's, and a
    /// thread's open beside it (none while the window isn't active).
    pub focused: &'a [ChannelId],
    /// Desktop notifications on, on this device.
    pub desktop: bool,
    /// The person's own presence, if known.
    pub presence: Option<&'a Presence>,
    /// Now (Unix ms).
    pub now_ms: i64,
    /// Now in the schedule's time zone, when the host can read it.
    pub local: Option<LocalTime>,
}

impl Notifications {
    /// The tab's notifications, newest first.
    #[must_use]
    pub fn rows(&self) -> &[Notification] {
        &self.rows
    }

    /// Moves on with every change of [`Self::rows`].
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Which tab shows: one kind's, or (`None`) every kind's.
    #[must_use]
    pub fn tab(&self) -> Option<NotificationKind> {
        self.tab
    }

    /// The server has answered a fetch of the inbox since signing in.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Older ones follow the last row.
    #[must_use]
    pub fn more(&self) -> bool {
        self.more
    }

    /// A page asked for, not yet answered.
    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    /// Why the last fetch of the inbox failed, if it did.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The inbox was asked for since signing in.
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// The unread counts, overall and per kind.
    #[must_use]
    pub fn unread(&self) -> InboxCounts {
        self.unread
    }

    /// The catalog's `inbox_unread_count`: the unread notifications of
    /// `kind`, or (`None`) of every kind; the sidebar's badge, the
    /// header's and each tab's.
    #[must_use]
    pub fn inbox_unread_count(&self, kind: Option<NotificationKind>) -> u32 {
        self.unread.of(kind)
    }

    /// The first page of `tab`.
    #[must_use]
    pub fn first_page(tab: Option<NotificationKind>) -> NotificationsQuery {
        NotificationsQuery {
            kind: tab,
            ..NotificationsQuery::default()
        }
    }

    /// The tab's next page, if there is one and none is on its way.
    #[must_use]
    pub fn next_page(&self) -> Option<NotificationsQuery> {
        let before = self.cursor?;
        let may = self.loaded && self.more && self.fetching.is_none() && !self.full();
        may.then_some(NotificationsQuery {
            kind: self.tab,
            before: Some(before),
            limit: 0,
        })
    }

    /// As many as are held at once ([`INBOX_MAX`]): older ones, if any,
    /// aren't asked for.
    #[must_use]
    pub fn full(&self) -> bool {
        self.rows.len() >= INBOX_MAX
    }

    /// Fetch `id` went for `query`; true if loading starts to show. Another
    /// tab's first page drops the rows shown (they are the old tab's): it
    /// loads from nothing, as the first did (S10).
    pub fn asked(&mut self, id: CommandId, query: &NotificationsQuery) -> bool {
        self.wanted = true;
        let next = query.before.is_some();
        if !next && self.tab != query.kind {
            self.tab = query.kind;
            self.rows.clear();
            self.revision += 1;
            self.cursor = None;
            self.loaded = false;
            self.more = false;
            self.error = None;
        }
        self.fetching.replace((id, next)).is_none()
    }

    /// The preferences' fetch `id` went; true if loading starts to show.
    pub fn asked_prefs(&mut self, id: CommandId) -> bool {
        self.prefs_wanted = true;
        self.prefs_fetching.replace(id).is_none()
    }

    /// The preferences, as the server last said them.
    #[must_use]
    pub fn prefs(&self) -> &NotificationPrefs {
        &self.prefs
    }

    /// The server has answered a fetch of the preferences since signing in.
    #[must_use]
    pub fn prefs_loaded(&self) -> bool {
        self.prefs_loaded
    }

    /// The preferences asked for, not yet answered.
    #[must_use]
    pub fn prefs_fetching(&self) -> bool {
        self.prefs_fetching.is_some()
    }

    /// Why the last fetch of the preferences failed, if it did.
    #[must_use]
    pub fn prefs_error(&self) -> Option<&str> {
        self.prefs_error.as_deref()
    }

    /// The preferences were asked for since signing in.
    #[must_use]
    pub fn prefs_wanted(&self) -> bool {
        self.prefs_wanted
    }

    /// How many notifications arrived since the person signed in, and the last
    /// of them (a page loading brings none).
    #[must_use]
    pub fn arrivals(&self) -> (u64, Option<&Notification>) {
        (self.arrivals, self.arrived.as_ref())
    }

    /// Forgets it all (signed out, or someone else signed in); what that
    /// changed.
    pub fn clear(&mut self) -> Changed {
        let before = self.outline();
        *self = Self {
            revision: self.revision + u64::from(!self.rows.is_empty()),
            ..Self::default()
        };
        self.changed_since(&before)
    }

    /// The server's answer to command `id`.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> Changed {
        let before = self.outline();
        let fetch = self.fetching.filter(|(f, _)| *f == id);
        if fetch.is_some() {
            self.fetching = None;
        }
        let prefs_fetch = self.prefs_fetching == Some(id);
        if prefs_fetch {
            self.prefs_fetching = None;
        }
        match (result, fetch) {
            (Ok(Reply::ReadState(ReadStateReply::Notifications(page))), Some((_, next))) => {
                if !next {
                    self.rows.clear();
                }
                let held: HashSet<NotificationId> = self.rows.iter().map(|r| r.id).collect();
                self.rows.extend(
                    page.notifications
                        .iter()
                        .filter(|n| !held.contains(&n.id))
                        .take(INBOX_MAX.saturating_sub(held.len()))
                        .cloned(),
                );
                self.revision += 1;
                if let Some(last) = page.notifications.last() {
                    self.cursor = Some(last.id);
                } else if !next {
                    self.cursor = None;
                }
                // A page with nothing in it has nothing after it, whatever it says: asked
                // for again it would be the same page.
                self.more = page.more && !page.notifications.is_empty();
                self.unread = page.unread;
                self.loaded = true;
                self.error = None;
            }
            (Err(e), Some(_)) => self.error = Some(e.message().to_owned()),
            (Ok(Reply::ReadState(ReadStateReply::NotificationsUpdated(u))), _) => self.apply(u),
            (Ok(Reply::ReadState(ReadStateReply::NotificationPrefs(p))), _) if prefs_fetch => {
                self.prefs = p.clone();
                self.prefs_loaded = true;
                self.prefs_error = None;
            }
            (Ok(Reply::ReadState(ReadStateReply::NotificationPrefsSet(set))), _) => {
                self.prefs.apply(set);
            }
            (Err(e), None) if prefs_fetch => self.prefs_error = Some(e.message().to_owned()),
            _ => {}
        }
        self.changed_since(&before)
    }

    /// Something the server pushed.
    pub fn pushed(&mut self, push: &Push) -> Changed {
        let Push::ReadState(push) = push else {
            return Changed::default();
        };
        let before = self.outline();
        match push {
            ReadStatePush::NotificationCreated(n) => self.created(n),
            ReadStatePush::NotificationsUpdated(u) => self.apply(u),
            ReadStatePush::Prefs(p) => {
                self.prefs = p.clone();
                self.prefs_loaded = true;
            }
            ReadStatePush::ReadStates(_) | ReadStatePush::Alert(_) => {}
        }
        self.changed_since(&before)
    }

    /// Everything but the rows, which their revision stands for.
    fn outline(&self) -> Self {
        Self {
            rows: Vec::new(),
            error: self.error.clone(),
            prefs: self.prefs.clone(),
            prefs_error: self.prefs_error.clone(),
            arrived: None,
            ..*self
        }
    }

    fn changed_since(&self, before: &Self) -> Changed {
        Changed {
            inbox: self.revision != before.revision
                || self.arrivals != before.arrivals
                || self.tab != before.tab
                || self.loaded != before.loaded
                || self.more != before.more
                || self.unread != before.unread
                || self.fetching != before.fetching
                || self.error != before.error,
            prefs: self.prefs != before.prefs
                || self.prefs_loaded != before.prefs_loaded
                || self.prefs_fetching != before.prefs_fetching
                || self.prefs_error != before.prefs_error,
        }
    }

    /// A new notification: on top of the tab it belongs to, and counted.
    fn created(&mut self, n: &Notification) {
        if self.rows.iter().any(|r| r.id == n.id) {
            return;
        }
        // The same one pushed again (a resumed connection) didn't arrive twice.
        if self.arrived.as_ref().is_none_or(|last| last.id != n.id) {
            self.arrivals += 1;
            self.arrived = Some(n.clone());
        }
        if !n.read {
            self.unread.count(n.kind, true);
        }
        if self.loaded && self.tab.is_none_or(|t| t == n.kind) {
            let at = self
                .rows
                .partition_point(|r| r.created_at_ms > n.created_at_ms);
            // Older than everything held, with older pages still to come:
            // its page brings it, in its place.
            if at == self.rows.len() && self.more {
                return;
            }
            self.rows.insert(at, n.clone());
            self.rows.truncate(INBOX_MAX);
            self.revision += 1;
        }
    }

    /// Notifications read, unread or taken away; the server's counts when
    /// it says them, else counted from the rows known.
    fn apply(&mut self, u: &NotificationsUpdated) {
        let mut counts = self.unread;
        let mut moved = false;
        for row in &mut self.rows {
            if u.removed.contains(&row.id) {
                if !row.read {
                    counts.count(row.kind, false);
                }
            } else if let Some(read) = u.marks(row).filter(|read| *read != row.read) {
                row.read = read;
                moved = true;
                counts.count(row.kind, !read);
            }
        }
        let held = self.rows.len();
        self.rows.retain(|r| !u.removed.contains(&r.id));
        if moved || self.rows.len() != held {
            self.revision += 1;
        }
        self.unread = u.unread.unwrap_or(counts);
    }

    /// The catalog's `channel_muted`: a mute in force at `now_ms` covers
    /// `channel` (its own, its workspace's or everywhere's), or the level
    /// in force there is nothing. Dimmed, and never unread on the rail or
    /// in the switcher.
    #[must_use]
    pub fn channel_muted(
        &self,
        channel: ChannelId,
        workspace: Option<WorkspaceId>,
        now_ms: i64,
    ) -> bool {
        use kizuna_client_core::backend::Level;
        self.prefs.muted_at(channel, workspace, now_ms)
            || self.prefs.level_in(channel, workspace) == Level::Nothing
    }

    /// The catalog's `dnd_active`: the person is do not disturb (until it
    /// ends), or `local` (now in the schedule's time zone) falls inside the
    /// schedule.
    #[must_use]
    pub fn dnd_active(
        &self,
        presence: Option<&Presence>,
        now_ms: i64,
        local: Option<LocalTime>,
    ) -> bool {
        let chosen = presence.is_some_and(|p| {
            p.state == PresenceState::Dnd && p.dnd_until_ms.is_none_or(|until| until > now_ms)
        });
        let scheduled = self
            .prefs
            .schedule
            .as_ref()
            .zip(local)
            .is_some_and(|(s, local)| s.covers(local));
        chosen || scheduled
    }

    /// The catalog's `should_notify`, this device's half: post an OS
    /// notification for `alert` (the server's half: it can see the
    /// conversation, and its mutes, level and schedule let it) unless
    /// desktop notifications are off here, its conversation is open and
    /// focused, it is muted here now, or do not disturb holds it (an
    /// urgent mention passes).
    #[must_use]
    pub fn should_notify(&self, alert: &Alert, here: &AlertContext<'_>) -> bool {
        if !here.desktop {
            return false;
        }
        if alert.kind == AlertKind::Summary {
            return true;
        }
        if alert.channel.is_some_and(|c| here.focused.contains(&c)) {
            return false;
        }
        let muted = alert
            .channel
            .is_some_and(|c| self.channel_muted(c, alert.workspace, here.now_ms));
        let held = self.dnd_active(here.presence, here.now_ms, here.local) && !alert.urgent;
        !muted && !held
    }
}

#[cfg(test)]
mod tests;
