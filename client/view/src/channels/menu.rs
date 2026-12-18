//! What can be done with a channel from its sidebar row's menu and the
//! details panel (S14; slices 5.2 and 5.5): star it, move it between the
//! person's sections, leave or hide it, open its details. Read once when
//! the menu opens (a menu shows the state it opened with), so a plain
//! function, not a fed model.
//!
//! - **Leave** (slice 5.2): a team's channels, and any private one. The
//!   workspace's default channel can't be left ("Everyone stays in the
//!   workspace's default channel.").
//! - **Hide** (a community's public channels): off the sidebar until shown
//!   again from the browser. Not the default channel ("The default channel
//!   stays in everyone's sidebar.").
//! - **Joined:** the server marks `joined` only in a team's list; in a
//!   community, a private channel in the list is one you are in.
//! - **Sections** are the person's own, synced (the layout): Starred
//!   first, then theirs, in order.

use kizuna_client_core::backend::conversation::limits::DEFAULT_STAYS;
use kizuna_client_core::backend::{
    Channel, ChannelId, ChannelList, Id, SectionId, WorkspaceChannels, WorkspaceId,
};
use kizuna_client_engine::Engine;

use super::words::DEFAULT_SHOWN;

/// An action offered, maybe disabled with why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Choice {
    pub enabled: bool,
    pub reason: Option<&'static str>,
}

impl Choice {
    /// Offered and enabled.
    pub const YES: Self = Self {
        enabled: true,
        reason: None,
    };

    pub(crate) const fn no(reason: &'static str) -> Self {
        Self {
            enabled: false,
            reason: Some(reason),
        }
    }
}

/// How the person is in a channel: what leaving and hiding offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Membership {
    /// Leave: `None` where it isn't offered (a community's public channel).
    pub leave: Option<Choice>,
    /// Hide or Show (hidden now): a community's public channels.
    pub hidden: Option<bool>,
    /// Whether Hide or Show may be chosen (Hide isn't, on the default channel).
    pub hide: Choice,
    /// Joined it (in a team's list, every channel is).
    pub joined: bool,
}

/// `channel`'s membership in `list` (its workspace's), `default` the
/// workspace's default channel.
#[must_use]
pub fn membership(
    list: &WorkspaceChannels,
    channel: &Channel,
    default: Option<ChannelId>,
) -> Membership {
    let team = list.channel_list == ChannelList::Joined;
    let leaves = team || channel.is_private;
    let leave = leaves.then(|| {
        if default == Some(channel.id) {
            Choice::no(DEFAULT_STAYS)
        } else {
            Choice::YES
        }
    });
    // A team's list, and a community's private channels, hold exactly the
    // channels you are in (the server sets `joined` only in a team's list).
    let listed = (team || channel.is_private) && list.channel(channel.id).is_some();
    let joined = listed || channel.joined;
    let hide = if default == Some(channel.id) && !channel.hidden {
        Choice::no(DEFAULT_SHOWN)
    } else {
        Choice::YES
    };
    Membership {
        leave: leave.filter(|_| joined),
        hidden: (!team && !channel.is_private).then_some(channel.hidden),
        hide,
        joined,
    }
}

/// A personal section a channel can move to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SectionChoice {
    pub id: SectionId,
    pub name: String,
    /// The channel is in it now.
    pub current: bool,
}

/// A sidebar channel's menu, as it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelMenu {
    pub workspace: WorkspaceId,
    pub channel: ChannelId,
    pub name: String,
    pub starred: bool,
    /// The person's own sections in this workspace (not Starred), in order.
    pub sections: Vec<SectionChoice>,
    /// In one of them now.
    pub in_section: bool,
    pub membership: Membership,
}

/// The menu for `channel` of `workspace`, if the list has it.
#[must_use]
pub fn channel_menu(
    engine: &Engine,
    workspace: WorkspaceId,
    channel: ChannelId,
) -> Option<ChannelMenu> {
    let list = engine.channels().get(workspace)?;
    let found = list.channel(channel)?;
    let default = engine
        .workspaces()
        .get(workspace)
        .and_then(|w| w.default_channel.as_ref())
        .map(|c| c.id);
    let has = |ids: &[Vec<u8>]| ids.iter().any(|b| b.as_slice() == channel.as_bytes());
    let mut starred = false;
    let mut sections = Vec::new();
    for s in engine
        .layout()
        .layout()
        .sections
        .iter()
        .filter(|s| s.workspace_id.as_slice() == workspace.as_bytes())
    {
        if s.starred {
            starred = has(&s.channel_ids);
        } else if let Ok(id) = Id::from_wire(&s.id) {
            sections.push(SectionChoice {
                id,
                name: s.name.clone(),
                current: has(&s.channel_ids),
            });
        }
    }
    Some(ChannelMenu {
        workspace,
        channel,
        name: found.name.clone(),
        starred,
        in_section: sections.iter().any(|s| s.current),
        sections,
        membership: membership(list, found, default),
    })
}
