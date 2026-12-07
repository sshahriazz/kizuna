//! Effective permissions (slice 10.3): the payloads of
//! `proto/kizuna/access/v1/permissions.proto` (the op table is there) and
//! the words the apps show for why something isn't allowed.

pub use super::generated::{
    Because, ChannelPermissions, Denied, EffectivePermissions, FetchEffectivePermissions,
    PermissionsChanged,
};

/// `Command.type`: [`FetchEffectivePermissions`] → [`EffectivePermissions`].
pub const FETCH_EFFECTIVE_PERMISSIONS: &str = "access.fetch_effective_permissions";
/// `Event.type`: [`PermissionsChanged`].
pub const PERMISSIONS_CHANGED: &str = "access.permissions_changed";

/// [`EffectivePermissions`] as the reply's `Any`.
pub const EFFECTIVE_PERMISSIONS_TYPE: &str =
    "type.googleapis.com/kizuna.access.v1.EffectivePermissions";

/// The tooltip for a control `because` disables (the apps add the end of
/// a timeout or a mute in the reader's own time).
#[must_use]
pub const fn explain(because: Because) -> &'static str {
    match because {
        Because::TimedOut => "You're timed out in this workspace.",
        Because::Muted => "You're muted in this channel.",
        Because::RulesNotAgreed => "Agree to the rules first.",
        Because::NotGranted | Because::Unspecified => "Your roles don't allow this here.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_says_why() {
        for b in [
            Because::Unspecified,
            Because::NotGranted,
            Because::TimedOut,
            Because::Muted,
            Because::RulesNotAgreed,
        ] {
            assert!(explain(b).ends_with('.'));
        }
        assert_ne!(explain(Because::Muted), explain(Because::TimedOut));
    }
}
