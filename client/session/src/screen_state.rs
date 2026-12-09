//! The seven states every screen shows (software design §6.3), and which
//! one the connection allows.
//!
//! A plain value: views read it from the [`Session`](crate::Session) they
//! observe ([`Session::screen_state`](crate::Session::screen_state)), so a
//! connection change wakes only the views that read the session, never
//! every window.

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
/// reconnecting; connecting at start shows what was saved).
#[must_use]
pub fn screen_state(status: Status, was_down: bool) -> ScreenState {
    match status {
        Status::Offline => ScreenState::Offline,
        Status::Reconnecting { .. } => ScreenState::Reconnecting,
        Status::Connecting if was_down => ScreenState::Reconnecting,
        Status::Connecting | Status::Connected { .. } => ScreenState::Populated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_ids_are_distinct() {
        let n = ScreenState::ALL.len();
        // Distinct ids also mean `ALL` lists each state once (`id` matches
        // every one).
        let mut ids: Vec<_> = ScreenState::ALL.iter().map(|s| s.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "ids are distinct");
        let mut labels: Vec<_> = ScreenState::ALL.iter().map(|s| s.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), n, "labels are distinct");
        for s in ScreenState::ALL {
            assert_eq!(
                s.id(),
                s.label().to_lowercase().replace(' ', "-"),
                "{s:?}: the id follows the label"
            );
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
