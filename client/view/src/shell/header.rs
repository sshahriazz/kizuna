//! The channel header (docs/04 §9.5 "Pane header (and the channel header)"):
//! the open channel's kind, name and topic, and how many members see it.
//!
//! - **Topics:** [`Topic::Channels`] of the channel's workspace (the
//!   channel as the list has it) and [`Topic::Head`] of the channel (how
//!   many messages are pinned: the Pins button's count, S14). Nothing else
//!   is read.
//!
//! Not yet: the members button's three faces (the member list, S11).

use kizuna_client_core::backend::{ChannelId, ChannelKind, WorkspaceId};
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
        vec![Topic::Channels(args.workspace), Topic::Head(args.channel)]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let pins = engine.messages().pin_count(args.channel);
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
                pins,
                pins_label: crate::channels::words::pins_label(pins),
            });
        Self { channel }
    }
}
