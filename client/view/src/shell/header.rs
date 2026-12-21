//! The channel header (docs/04 §9.5 "Pane header (and the channel header)"):
//! the open channel's kind, name and topic, and how many members see it.
//!
//! - **Topics:** [`Topic::Channels`] of the channel's workspace (the
//!   channel as the list has it), [`Topic::Workspaces`] (its kind) and
//!   [`Topic::Head`] of the channel (how many messages are pinned: the Pins
//!   button's count, S14). Nothing else is read.
//! - **Faces:** the members button's three faces come from a members page
//!   of three ([`faces_query`], [`faces_of`]), which the view asks for, and
//!   only where the workspace's first members are the channel's: a
//!   Community's public channel ([`HeaderChannel::faces`]). A private
//!   channel's or a Team channel's own members wait on a per-channel member
//!   list (G160): their button shows `users` and the count.

use kizuna_client_core::backend::{
    BackendError, ChannelId, ChannelKind, DirectoryReply, MemberQuery, PersonId, Reply,
    WorkspaceId, WorkspaceKind,
};
use kizuna_client_engine::{Engine, Topic};

use crate::{Glyph, ViewModel};

/// Which channel, in which workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelHeaderArgs {
    pub workspace: WorkspaceId,
    pub channel: ChannelId,
}

/// The channel the header names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HeaderChannel {
    /// Its name ("general"); the glyph stands in for the "#".
    pub name: String,
    pub glyph: Glyph,
    pub private: bool,
    /// Empty: none.
    pub topic: String,
    /// How many members can see it (the server's count).
    pub members: u32,
    /// "Members, 12".
    pub members_label: String,
    /// The workspace's first members stand for who sees it (a Community's
    /// public channel): the members button shows their faces.
    pub faces: bool,
    /// How many messages are pinned (its head's).
    pub pins: u32,
    /// "Pinned messages, 4" ("Pinned messages" with none).
    pub pins_label: String,
}

/// The channel header: the channel, once its workspace's list has it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChannelHeaderModel {
    pub channel: Option<HeaderChannel>,
}

/// "Members, 12" (the members button's name, the count heard with it).
#[must_use]
pub fn members_label(members: u32) -> String {
    format!("Members, {members}")
}

impl ViewModel for ChannelHeaderModel {
    type Args = ChannelHeaderArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Channels(args.workspace),
            Topic::Workspaces,
            Topic::Head(args.channel),
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let pins = engine.messages().pin_count(args.channel);
        let community = engine
            .workspaces()
            .get(args.workspace)
            .is_some_and(|w| w.kind == WorkspaceKind::Community);
        let channel = engine
            .channels()
            .get(args.workspace)
            .and_then(|list| list.channels.iter().find(|c| c.id == args.channel))
            .map(|c| HeaderChannel {
                name: c.name.clone(),
                glyph: match c.kind {
                    ChannelKind::Text if c.is_private => Glyph::PrivateChannel,
                    ChannelKind::Text => Glyph::TextChannel,
                    ChannelKind::Announcement => Glyph::AnnouncementChannel,
                    ChannelKind::Forum => Glyph::ForumChannel,
                },
                private: c.is_private,
                topic: c.topic.clone(),
                members: c.member_count,
                members_label: members_label(c.member_count),
                faces: community && !c.is_private,
                pins,
                pins_label: crate::channels::words::pins_label(pins),
            });
        Self { channel }
    }
}

/// How many faces the members button shows (§9.7 "Avatar stack").
pub const FACES: u32 = 3;

/// The members button's faces (§9.5: three faces and the count): the first
/// members of the workspace in the member list's order, asked for once per
/// workspace (the server answers only the asker, so the header keeps them).
#[must_use]
pub fn faces_query(workspace: WorkspaceId) -> MemberQuery {
    MemberQuery {
        limit: FACES,
        by_group: true,
        ..MemberQuery::everyone(workspace)
    }
}

/// The faces in an answer to [`faces_query`]: who, and what they are
/// called here.
#[must_use]
pub fn faces_of(result: &Result<Reply, BackendError>) -> Option<Vec<(PersonId, String)>> {
    match result {
        Ok(Reply::Directory(DirectoryReply::Members(page))) => Some(
            page.members
                .iter()
                .take(FACES as usize)
                .map(|m| (m.person, crate::people::members::member_name(m)))
                .collect(),
        ),
        _ => None,
    }
}
