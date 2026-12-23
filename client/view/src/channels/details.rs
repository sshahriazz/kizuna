//! The details panel (slice 5.4; the right panel's default for a channel,
//! the sample's `shell-details`): the channel's name, kind and topic, who
//! is in it and who made it, buttons to its members, pinned messages and
//! files, and what the person may do with it (add people to a private one,
//! edit, archive, leave or hide).
//!
//! - **Topics:** [`Topic::Channels`] of the workspace (the channel as the
//!   list has it: its name and topic stay live), [`Topic::Workspaces`] (the
//!   default channel), [`Topic::Head`] of the channel (the pin count) and
//!   [`Topic::People`] (its maker's name).
//! - **Args:** the details' answer is reply-only (`Details`): the host
//!   keeps it ([`DetailsArgs::details`]) and asks again when the channel
//!   changes.

use std::sync::Arc;

use kizuna_client_core::backend::conversation::limits::{DEFAULT_CANT_ARCHIVE, NO_MANAGE};
use kizuna_client_core::backend::{Channel, ChannelDetails, ChannelId, ChannelKind, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};

use super::menu::{Choice, Membership, membership};
use super::words::{
    DETAILS_FAILED, DETAILS_LOADING, NO_TOPIC, PRIVATE_ANNOUNCEMENTS, PRIVATE_CHANNEL,
    PUBLIC_ANNOUNCEMENTS, PUBLIC_CHANNEL, members, pins_label,
};
use crate::channel::{Calendar, Date};
use crate::channel_list::glyph;
use crate::people::Answer;
use crate::{Glyph, ViewModel};

/// Which channel, and what the server said of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailsArgs {
    pub workspace: WorkspaceId,
    pub channel: ChannelId,
    pub details: Answer<ChannelDetails>,
    pub calendar: Arc<Calendar>,
}

/// The details panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailsModel {
    pub channel: ChannelId,
    /// `None`: the channel isn't in the list (archived, left).
    pub name: Option<String>,
    pub glyph: Glyph,
    pub kind: ChannelKind,
    pub private: bool,
    /// "Private channel", "Public channel", or an announcement channel's.
    pub kind_line: &'static str,
    /// Its topic, or "No topic yet.".
    pub topic: String,
    pub has_topic: bool,
    /// "14 members".
    pub members: String,
    /// "Created by Ada Okafor on 8 December 2026" once the details came.
    pub created: Option<String>,
    /// Loading or failed details, said under the facts.
    pub note: Option<&'static str>,
    pub failed: bool,
    /// "Pinned messages, 4".
    pub pins_label: String,
    /// Adding people (a private channel's: everyone may join a public
    /// one), for those who manage it.
    pub add_people: Option<Choice>,
    pub edit: Choice,
    pub archive: Choice,
    pub membership: Option<Membership>,
}

impl ViewModel for DetailsModel {
    type Args = DetailsArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Channels(args.workspace),
            Topic::Workspaces,
            Topic::Head(args.channel),
            Topic::People,
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let list = engine.channels().get(args.workspace);
        let got = match &args.details {
            Answer::Got(d) => Some(d),
            Answer::Waiting | Answer::Failed => None,
        };
        let kept = list.and_then(|l| l.channel(args.channel));
        let channel: Option<&Channel> = kept.or(got.map(|d| &d.channel));
        let default = engine
            .workspaces()
            .get(args.workspace)
            .and_then(|w| w.default_channel.as_ref())
            .map(|c| c.id);
        let manage = |extra: Option<&'static str>| match got {
            None => Choice {
                enabled: false,
                reason: None,
            },
            Some(d) if !d.can_manage => Choice {
                enabled: false,
                reason: Some(NO_MANAGE),
            },
            Some(_) => Choice {
                enabled: extra.is_none(),
                reason: extra,
            },
        };
        let is_default = default == Some(args.channel);
        let created = got.map(|d| created_line(engine, &args.calendar, d));
        let topic = channel
            .map(|c| c.topic.trim().to_owned())
            .unwrap_or_default();
        Self {
            channel: args.channel,
            name: channel.map(|c| c.name.clone()),
            glyph: channel.map_or(Glyph::TextChannel, glyph),
            kind: channel.map_or(ChannelKind::Text, |c| c.kind),
            private: channel.is_some_and(|c| c.is_private),
            kind_line: match channel {
                Some(c) if c.kind == ChannelKind::Announcement && c.is_private => {
                    PRIVATE_ANNOUNCEMENTS
                }
                Some(c) if c.kind == ChannelKind::Announcement => PUBLIC_ANNOUNCEMENTS,
                Some(c) if c.is_private => PRIVATE_CHANNEL,
                _ => PUBLIC_CHANNEL,
            },
            has_topic: !topic.is_empty(),
            topic: if topic.is_empty() {
                NO_TOPIC.to_owned()
            } else {
                topic
            },
            // Adding someone to a private channel is told to them alone: its count is the
            // details', asked for again after.
            members: members(
                got.filter(|d| d.channel.is_private)
                    .map(|d| &d.channel)
                    .or(channel)
                    .map_or(0, |c| c.member_count),
            ),
            created: created.flatten(),
            note: match args.details {
                Answer::Waiting => Some(DETAILS_LOADING),
                Answer::Failed => Some(DETAILS_FAILED),
                Answer::Got(_) => None,
            },
            failed: matches!(args.details, Answer::Failed),
            pins_label: pins_label(engine.messages().pin_count(args.channel)),
            add_people: channel.is_some_and(|c| c.is_private).then(|| manage(None)),
            edit: manage(None),
            archive: manage(is_default.then_some(DEFAULT_CANT_ARCHIVE)),
            membership: list.zip(kept).map(|(l, c)| membership(l, c, default)),
        }
    }
}

/// "Created by Ada Okafor on 8 December 2026", "Created on 8 December
/// 2026" (its maker's profile gone); `None` without a time.
fn created_line(engine: &Engine, calendar: &Calendar, d: &ChannelDetails) -> Option<String> {
    if d.channel.created_at_ms <= 0 {
        return None;
    }
    let date = Date::of_day(calendar.day(d.channel.created_at_ms));
    let on = calendar.words.day_month(date, true);
    let name = match d.channel.created_by {
        Some(person) if d.created_by_name.is_empty() => engine.people().name(person),
        _ => d.created_by_name.clone(),
    };
    Some(if name.is_empty() {
        format!("Created on {on}")
    } else {
        format!("Created by {name} on {on}")
    })
}
