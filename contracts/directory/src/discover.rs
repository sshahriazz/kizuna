//! Discover and open join (slice 4.8): the payloads of
//! `proto/kizuna/directory/v1/discover.proto` (the op table is there), its
//! limits and the words for its refusals.

pub use super::generated::{
    DiscoverHidden, DiscoverWorkspaces, Discovered, DiscoveredWorkspaces, JoinWorkspace,
    PreviewWorkspace, SetDiscoverHidden, WorkspacePreview,
};

/// `Command.type`: [`DiscoverWorkspaces`] → [`DiscoveredWorkspaces`].
pub const DISCOVER_WORKSPACES: &str = "directory.discover_workspaces";
/// `Command.type`: [`PreviewWorkspace`] → [`WorkspacePreview`].
pub const PREVIEW_WORKSPACE: &str = "directory.preview_workspace";
/// `Command.type`: [`JoinWorkspace`] → `Workspace` (as accepting an
/// invite answers).
pub const JOIN_WORKSPACE: &str = "directory.join_workspace";
/// `Command.type`: [`SetDiscoverHidden`] → [`DiscoverHidden`] (a server
/// admin).
pub const SET_DISCOVER_HIDDEN: &str = "directory.set_discover_hidden";

/// [`DiscoveredWorkspaces`] as the reply's `Any`.
pub const DISCOVERED_WORKSPACES_TYPE: &str =
    "type.googleapis.com/kizuna.directory.v1.DiscoveredWorkspaces";
/// [`WorkspacePreview`] as the reply's `Any`.
pub const WORKSPACE_PREVIEW_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.WorkspacePreview";
/// [`DiscoverHidden`] as the reply's `Any`.
pub const DISCOVER_HIDDEN_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.DiscoverHidden";

/// The longest search, in characters.
pub const DISCOVER_QUERY_MAX: usize = 64;
/// The most communities a page holds.
pub const DISCOVER_PAGE_MAX: u32 = 50;
/// A page's size when the app doesn't say.
pub const DISCOVER_PAGE_DEFAULT: u32 = 24;
/// The most channel names a preview lists.
pub const PREVIEW_CHANNELS_MAX: usize = 50;

/// A search past [`DISCOVER_QUERY_MAX`].
pub const QUERY_TOO_LONG: &str = "Search for at most 64 characters.";
/// Not listed (private, hidden, gone, or not open yet): the same answer
/// whichever, so a private community isn't revealed.
pub const NOT_LISTED: &str = "This community isn't open to join. Ask a member for an invite.";
/// Joining too often from one account or address.
pub const JOINING_TOO_FAST: &str = "You've joined a lot of communities just now. Try again later.";
/// Hiding without being a server admin.
pub const NOT_SERVER_ADMIN: &str = "Only server admins can hide communities from Discover.";
/// A team made public.
pub const TEAMS_ARE_PRIVATE: &str = "A team is always private.";
/// Someone other than the owner changing who may get in.
pub const VISIBILITY_OWNER_ONLY: &str = "Only the owner can make the community public or private.";

/// The asked page's size: 0 means [`DISCOVER_PAGE_DEFAULT`]; at most
/// [`DISCOVER_PAGE_MAX`].
#[must_use]
pub const fn page_size(asked: u32) -> u32 {
    match asked {
        0 => DISCOVER_PAGE_DEFAULT,
        n if n > DISCOVER_PAGE_MAX => DISCOVER_PAGE_MAX,
        n => n,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Message as _;

    #[test]
    fn pages_and_payloads() {
        assert_eq!(page_size(0), DISCOVER_PAGE_DEFAULT);
        assert_eq!(page_size(500), DISCOVER_PAGE_MAX);
        assert_eq!(page_size(3), 3);
        let d = Discovered {
            id: vec![1; 16],
            name: "Book club".into(),
            icon_colour: Some(2),
            member_count: 40,
            ..Discovered::default()
        };
        assert_eq!(Discovered::decode(d.encode_to_vec().as_slice()).unwrap(), d);
    }
}
