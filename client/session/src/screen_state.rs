//! The seven states every screen shows (software design §6.3), and which
//! one the connection allows.
//!
//! A plain value: views read it from the [`Session`](crate::Session)
//! ([`Session::screen_state`](crate::Session::screen_state)) and observe
//! [`Topic::Connection`](kizuna_client_engine::Topic::Connection)'s
//! [`Watch`](crate::Watch), so a connection change wakes only the views
//! that show it, never every window.

use kizuna_client_core::backend::Status;

/// The states every screen has (§6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScreenState {
    /// Skeletons where the content will be.
    Loading,
    /// Nothing here yet: why, and the one thing to do about it.
    Empty,
    /// The content.
    #[default]
    Populated,
    /// It couldn't load: what happened, and **Retry**.
    Error,
    /// What was saved, under a banner; changes are sent later.
    Offline,
    /// What was saved, under a banner, while the connection comes back.
    Reconnecting,
    /// Not allowed: who can give access.
    PermissionDenied,
}

impl ScreenState {
    pub const ALL: [Self; 7] = [
        Self::Loading,
        Self::Empty,
        Self::Populated,
        Self::Error,
        Self::Offline,
        Self::Reconnecting,
        Self::PermissionDenied,
    ];

    /// For menus and the checklist: `"Permission denied"`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Loading => "Loading",
            Self::Empty => "Empty",
            Self::Populated => "Populated",
            Self::Error => "Error",
            Self::Offline => "Offline",
            Self::Reconnecting => "Reconnecting",
            Self::PermissionDenied => "Permission denied",
        }
    }

    /// For selectors and file names: `"permission-denied"`.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Empty => "empty",
            Self::Populated => "populated",
            Self::Error => "error",
            Self::Offline => "offline",
            Self::Reconnecting => "reconnecting",
            Self::PermissionDenied => "permission-denied",
        }
    }

    /// Whether the content shows (offline and reconnecting show what was saved).
    #[must_use]
    pub fn shows_content(self) -> bool {
        matches!(self, Self::Populated | Self::Offline | Self::Reconnecting)
    }
}

/// What screens show for `status`: content, with a banner while offline or
/// reconnecting (connecting again after being down counts as
/// reconnecting; connecting at start shows what was saved; asleep is as
/// it was before, nobody sees it).
#[must_use]
pub fn screen_state(status: Status, was_down: bool) -> ScreenState {
    match status {
        // Failing again and again reads as offline: content, and the banner says why.
        Status::Offline | Status::Failed => ScreenState::Offline,
        Status::Reconnecting { .. } => ScreenState::Reconnecting,
        Status::Connecting | Status::Suspended if was_down => ScreenState::Reconnecting,
        Status::Connecting | Status::Suspended | Status::Connected { .. } => ScreenState::Populated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_ids_are_distinct() {
        let n = ScreenState::ALL.len();
        // No state is listed twice (`id` and `label` match every one).
        let mut ids: Vec<_> = ScreenState::ALL.iter().map(|s| s.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "ids are distinct");
        let mut labels: Vec<_> = ScreenState::ALL.iter().map(|s| s.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), n, "labels are distinct");
    }

    /// Each state's place in `ALL`. No wildcard arm: a new state stops this
    /// compiling until it has a place here, and then it must be in `ALL` at
    /// that place.
    fn place(s: ScreenState) -> usize {
        match s {
            ScreenState::Loading => 0,
            ScreenState::Empty => 1,
            ScreenState::Populated => 2,
            ScreenState::Error => 3,
            ScreenState::Offline => 4,
            ScreenState::Reconnecting => 5,
            ScreenState::PermissionDenied => 6,
        }
    }

    #[test]
    fn all_lists_every_state_in_its_place() {
        for (i, s) in ScreenState::ALL.iter().enumerate() {
            assert_eq!(place(*s), i, "{s:?} is at its place in ALL");
        }
    }

    /// The connection's banner: offline, reconnecting (connecting again
    /// after being down counts), else the content.
    #[test]
    fn the_connection_picks_the_banner() {
        use std::time::Duration;

        use kizuna_client_core::time::Moment;

        let connected = Status::Connected {
            rtt: Duration::from_millis(12),
        };
        let reconnecting = Status::Reconnecting {
            attempt: 2,
            retry_at: Moment::from_millis(5_000),
        };
        let cases = [
            (Status::Offline, true, ScreenState::Offline),
            (reconnecting, true, ScreenState::Reconnecting),
            (Status::Connecting, true, ScreenState::Reconnecting),
            (Status::Connecting, false, ScreenState::Populated),
            (Status::Suspended, true, ScreenState::Reconnecting),
            (Status::Suspended, false, ScreenState::Populated),
            (connected, false, ScreenState::Populated),
        ];
        for (status, was_down, shown) in cases {
            assert_eq!(screen_state(status, was_down), shown, "{status:?}");
        }
    }

    #[test]
    fn populated_by_default_and_three_show_content() {
        assert_eq!(ScreenState::default(), ScreenState::Populated);
        assert_eq!(
            ScreenState::ALL
                .iter()
                .filter(|s| s.shows_content())
                .count(),
            3
        );
    }
}
