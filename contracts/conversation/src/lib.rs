//! Contract for channels and categories (slice 5.1; docs/03 §5.4,
//! docs/design/workspace-kinds.md): the protobuf payloads of the
//! conversation commands and events on the WebSocket gateway, from
//! `proto/kizuna/conversation/v1/channels.proto` (the op table is there),
//! and the name rules both the apps and the server check.
//!
//! A workspace starts from its kind's template: a team with #general and
//! #random and no categories; a community with the categories
//! "Information" (#rules, #announcements) and "Text channels" (#general)
//! ([`TEAM_CHANNELS`], [`COMMUNITY_CATEGORIES`]).

/// Generated from `proto/kizuna/conversation/v1/channels.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.conversation.v1.rs"));
}

pub use generated::{
    Category, CategoryCreated, Channel, ChannelCreated, ChannelKind, ChannelList, Channels,
    CommonChannels, CreateCategory, CreateChannel, Dm, Dms, FetchChannels, FetchCommonChannels,
    FetchDms, LastMessage, OpenDm,
};
pub use prost::Message;

pub mod details;
pub mod forums;
pub mod group_dms;
pub mod joining;
pub mod search;
pub mod settings;
pub mod threads;

/// `Command.type`: [`OpenDm`] → [`Dm`] (slice 9.1; the other person
/// shares a workspace with the caller).
pub const OPEN_DM: &str = "conversation.open_dm";
/// `Command.type`: [`FetchDms`] → [`Dms`].
pub const FETCH_DMS: &str = "conversation.fetch_dms";
/// [`Dm`] as the reply's `Any`.
pub const DM_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.Dm";
/// [`Dms`] as the reply's `Any`.
pub const DMS_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.Dms";
/// The most DMs a page gives.
pub const DMS_PAGE_MAX: u32 = 100;
/// A page when none is asked for.
pub const DMS_PAGE_DEFAULT: u32 = 50;
/// The longest [`FetchDms`] query.
pub const DM_QUERY_MAX: usize = 64;
/// Opening a DM with nobody or only yourself.
pub const ONE_PERSON: &str = "Choose someone to message.";
/// Opening a DM with someone who shares no workspace with the caller (or
/// doesn't exist: the same answer, so ids can't be probed).
pub const CANT_DM: &str = "You can only message people you share a workspace with.";
/// A [`FetchDms`] query past [`DM_QUERY_MAX`].
pub const DM_QUERY_TOO_LONG: &str = "Keep the search to 64 characters or fewer.";

/// `Command.type`: [`FetchChannels`] → [`Channels`] (a member).
pub const FETCH_CHANNELS: &str = "conversation.fetch_channels";
/// `Command.type`: [`FetchCommonChannels`] → [`CommonChannels`] (3.4).
pub const FETCH_COMMON_CHANNELS: &str = "conversation.fetch_common_channels";
/// The `Any` type of a [`CommonChannels`] reply.
pub const COMMON_CHANNELS_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.CommonChannels";
/// `Command.type`: [`CreateChannel`] → [`Channel`] (needs create_channels).
pub const CREATE_CHANNEL: &str = "conversation.create_channel";
/// `Command.type`: [`CreateCategory`] → [`Category`] (needs manage_channels).
pub const CREATE_CATEGORY: &str = "conversation.create_category";
/// `Event.type`: [`ChannelCreated`], to every member who can see it.
pub const CHANNEL_CREATED: &str = "conversation.channel_created";
/// `Event.type`: [`CategoryCreated`], to every member.
pub const CATEGORY_CREATED: &str = "conversation.category_created";
/// The `Any` type of a [`Channels`] reply.
pub const CHANNELS_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.Channels";
/// The `Any` type of a [`Channel`] reply.
pub const CHANNEL_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.Channel";
/// The `Any` type of a [`Category`] reply.
pub const CATEGORY_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.Category";

/// The longest channel name, in characters.
pub const CHANNEL_NAME_MAX: usize = 80;
/// The longest category name, in characters.
pub const CATEGORY_NAME_MAX: usize = 50;
/// The longest topic, in characters.
pub const TOPIC_MAX: usize = 1024;

/// The answer without create_channels.
pub const NO_CHANNELS: &str = "You can't create channels in this workspace.";
/// The answer without manage_channels (categories).
pub const NO_CATEGORIES: &str = "Only admins can create categories in this workspace.";
/// What the apps show for private channels until their screens use the
/// server's (5.2 built them on the server).
pub const NO_PRIVATE_YET: &str = "Private channels are coming soon.";
/// The most people a private channel starts with (besides its creator).
pub const PRIVATE_MEMBERS_MAX: usize = 50;
/// A private channel's first people who aren't all members of the
/// workspace, or too many.
pub const BAD_PRIVATE_MEMBERS: &str = "Add up to 50 members of the workspace.";
/// Asked for a kind the server doesn't make.
pub const KIND_NOT_YET: &str = "This kind of channel can't be created yet.";
/// The answer to someone who isn't a member.
pub const NOT_A_MEMBER: &str = "You're not a member of this workspace.";
/// A category that isn't (or is no longer) in the workspace.
pub const NO_SUCH_CATEGORY: &str = "That category doesn't exist any more.";
/// A topic over [`TOPIC_MAX`] characters.
pub const TOPIC_TOO_LONG: &str = "Keep the topic to 1024 characters or fewer.";

/// The kinds the apps offer when creating a channel. The apps show the
/// rest as "Coming soon". A server from before announcement channels
/// refuses one in its own words.
pub const OFFERED_KINDS: [ChannelKind; 3] = [
    ChannelKind::Text,
    ChannelKind::Announcement,
    ChannelKind::Forum,
];

/// The kinds the server creates: text, forum (9.5) and announcement
/// (G152); the apps offer the same ([`OFFERED_KINDS`]).
pub const CREATABLE_KINDS: [ChannelKind; 3] = OFFERED_KINDS;

/// Who may post in a template channel, besides managers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posters {
    /// Every member (the base role).
    Everyone,
    /// Moderators and Admins.
    Moderators,
    /// Admins only.
    Admins,
    /// Only Moderators and Admins see it and post in it: a private channel
    /// (5.2: a community's #moderators).
    ModeratorsOnly,
}

/// A channel a template makes: name, who posts.
pub type TemplateChannel = (&'static str, Posters);

/// A team's channels, no categories (Slack-shaped).
pub const TEAM_CHANNELS: [TemplateChannel; 2] = [
    ("general", Posters::Everyone),
    ("random", Posters::Everyone),
];

/// A community's categories and their channels, in order (Discord-shaped).
pub const COMMUNITY_CATEGORIES: [(&str, &[TemplateChannel]); 2] = [
    (
        "Information",
        &[
            ("rules", Posters::Admins),
            ("announcements", Posters::Moderators),
        ],
    ),
    ("Text channels", &[("general", Posters::Everyone)]),
];

/// A community's private channel for its moderators (5.2), at the end of
/// the category named, for new communities. Kept apart from
/// [`COMMUNITY_CATEGORIES`], which the apps' sample also draws.
pub const COMMUNITY_PRIVATE: (&str, TemplateChannel) =
    ("Text channels", ("moderators", Posters::ModeratorsOnly));

/// The channel new members land in: #general in both templates.
pub const GENERAL: &str = "general";

/// A channel name as it is kept: trimmed, then lowercase letters, digits
/// and hyphens, 1 to [`CHANNEL_NAME_MAX`]. `Err` is safe to show. Whether it
/// is taken is the server's (and the form's) to check.
///
/// # Errors
/// Empty, too long, or with other characters.
pub fn channel_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Give the channel a name.");
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err("Use lowercase letters, digits and hyphens only (no spaces).");
    }
    if name.chars().count() > CHANNEL_NAME_MAX {
        return Err("Keep the name to 80 characters or fewer.");
    }
    Ok(name.to_owned())
}

/// A category name as it is kept: trimmed, 1 to [`CATEGORY_NAME_MAX`]
/// characters, no control characters.
///
/// # Errors
/// Empty, too long, or with control characters.
pub fn category_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Give the category a name.");
    }
    if name.chars().count() > CATEGORY_NAME_MAX {
        return Err("Keep the name to 50 characters or fewer.");
    }
    if name.chars().any(char::is_control) {
        return Err("A category name can't contain control characters.");
    }
    Ok(name.to_owned())
}

/// "#plan-2027 already exists. Choose another name."
#[must_use]
pub fn channel_taken(name: &str) -> String {
    format!("#{name} already exists. Choose another name.")
}

/// "There is already a Projects category."
#[must_use]
pub fn category_taken(name: &str) -> String {
    format!("There is already a {name} category.")
}

impl ChannelKind {
    /// As stored (`conversation.channels.kind`); unspecified is text.
    #[must_use]
    pub fn as_db(self) -> &'static str {
        match self {
            Self::Announcement => "announcement",
            Self::Forum => "forum",
            Self::Text | Self::Unspecified => "text",
        }
    }

    /// From `conversation.channels.kind` (other kinds read as text).
    #[must_use]
    pub fn from_db(kind: &str) -> Self {
        match kind {
            "announcement" => Self::Announcement,
            "forum" => Self::Forum,
            _ => Self::Text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_names_follow_the_rules() {
        assert_eq!(channel_name(" plan-2027 "), Ok("plan-2027".to_owned()));
        assert!(channel_name("").is_err());
        assert!(channel_name("Plan").is_err());
        assert!(channel_name("plan 2027").is_err());
        assert!(channel_name("plan_2027").is_err());
        assert!(channel_name(&"a".repeat(81)).is_err());
        assert!(channel_name(&"a".repeat(80)).is_ok());
    }

    #[test]
    fn category_names_are_trimmed_and_bounded() {
        assert_eq!(category_name("  Projects "), Ok("Projects".to_owned()));
        assert!(category_name(" ").is_err());
        assert!(category_name(&"é".repeat(51)).is_err());
        assert!(category_name("a\tb").is_err());
        assert_eq!(
            category_taken("Projects"),
            "There is already a Projects category."
        );
        assert_eq!(
            channel_taken("design"),
            "#design already exists. Choose another name."
        );
    }

    #[test]
    fn the_templates_are_slack_and_discord_shaped() {
        let team: Vec<&str> = TEAM_CHANNELS.iter().map(|c| c.0).collect();
        assert_eq!(team, ["general", "random"]);
        let community: Vec<(&str, Vec<&str>)> = COMMUNITY_CATEGORIES
            .iter()
            .map(|(cat, chans)| (*cat, chans.iter().map(|c| c.0).collect()))
            .collect();
        assert_eq!(
            community,
            [
                ("Information", vec!["rules", "announcements"]),
                ("Text channels", vec!["general"]),
            ]
        );
        for (_, chans) in COMMUNITY_CATEGORIES {
            for (name, _) in chans {
                assert_eq!(channel_name(name).as_deref(), Ok(*name));
            }
        }
    }

    #[test]
    fn payloads_round_trip() {
        let list = Channels {
            workspace_id: vec![1; 16],
            categories: vec![Category {
                id: vec![2; 16],
                workspace_id: vec![1; 16],
                name: "Information".into(),
                position: 0,
            }],
            channels: vec![Channel {
                id: vec![3; 16],
                workspace_id: vec![1; 16],
                kind: ChannelKind::Text.into(),
                category_id: vec![2; 16],
                name: "rules".into(),
                member_count: 3,
                can_post: false,
                ..Channel::default()
            }],
            channel_list: ChannelList::All.into(),
            may_create_channels: false,
            may_create_categories: false,
        };
        let back = Channels::decode(list.encode_to_vec().as_slice()).unwrap();
        assert_eq!(back, list);
        assert_eq!(back.channel_list(), ChannelList::All);
        assert_eq!(
            ChannelKind::from_db(ChannelKind::Forum.as_db()),
            ChannelKind::Forum
        );
        assert_eq!(ChannelKind::Unspecified.as_db(), "text");
    }
}
