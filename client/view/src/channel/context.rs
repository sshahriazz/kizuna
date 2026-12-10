//! What a channel's rows are made from besides their own messages: who is
//! who, what you may do here, the names mentions show and the calendar.
//! Read once per build, through the reads the model's topics name.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use kizuna_client_core::backend::{
    ChatMessage, MessageId, PersonId, Profile, RoleId, Roles, WorkspaceChannels,
};
use kizuna_client_engine::Engine;
use kizuna_client_store::{Messages, People};

use super::dates::Calendar;
use super::{ChannelArgs, Face, MentionName, words};
use crate::body::Mention;

/// The channel permission reacting takes (`CHANNEL_PERMISSIONS`).
const REACT: &str = "react";

/// The state a build reads, borrowed from the engine.
pub(super) struct Context<'e> {
    pub people: &'e People,
    pub messages: &'e Messages,
    /// You (`None`: nobody yet): your rows, your reactions, your pings.
    pub me: Option<PersonId>,
    /// You may react here: an add chip, and others' chips toggle.
    pub may_react: bool,
    /// The channel's name, if known here.
    pub channel_name: Option<&'e str>,
    roles: Option<&'e Roles>,
    /// The roles you hold here now (a mention of one pings you).
    held: Vec<RoleId>,
    channels: Option<&'e WorkspaceChannels>,
    pub calendar: &'e Calendar,
    /// The day it is, in the person's time zone.
    pub today: i64,
    /// The wall clock, to the minute (ms since the epoch).
    pub now_ms: i64,
    /// The loaded messages by id, for the replies quoting them (made only
    /// when one is a reply).
    loaded: HashMap<MessageId, &'e ChatMessage>,
    /// What every row shows from here (the calendar, you, reacting, the
    /// channel's name): part of each row's signature.
    pub base: u64,
}

impl<'e> Context<'e> {
    /// The context for `args` now.
    pub fn read(engine: &'e Engine, args: &'e ChannelArgs) -> Self {
        let messages = engine.messages();
        let me = engine.me();
        let now_ms = args.now.unix_ms();
        let channels = args.workspace.and_then(|ws| engine.channels().get(ws));
        let channel_name = channels
            .and_then(|list| list.channel(args.channel))
            .map(|c| c.name.as_str());
        let access = engine.access();
        let may_react = args.workspace.is_none_or(|ws| {
            // Until what you may do here is known (or in a channel it
            // doesn't list), the server decides: offered.
            let listed = access
                .permissions(ws)
                .is_some_and(|p| p.channels.iter().any(|c| c.channel == args.channel));
            !listed || access.may_in(ws, args.channel, REACT).is_yes()
        });
        let held = match (args.workspace, me) {
            (Some(ws), Some(me)) => access
                .held(ws, me)
                .iter()
                .filter(|h| h.until_ms.is_none_or(|until| until > now_ms))
                .map(|h| h.role)
                .collect(),
            _ => Vec::new(),
        };
        let loaded: HashMap<MessageId, &ChatMessage> = messages
            .window(args.channel)
            .map(|w| w.messages())
            .filter(|all| all.iter().any(|m| m.reply_to.is_some()))
            .map(|all| all.iter().map(|m| (m.id, m)).collect())
            .unwrap_or_default();
        let calendar = args.calendar.as_ref();
        let mut base = DefaultHasher::new();
        (calendar, me, may_react, channel_name).hash(&mut base);
        Self {
            people: engine.people(),
            messages,
            me,
            may_react,
            channel_name,
            roles: args.workspace.and_then(|ws| access.roles(ws)),
            held,
            channels,
            calendar,
            today: calendar.day(now_ms),
            now_ms,
            loaded,
            base: base.finish(),
        }
    }

    /// Person `id`'s profile, if known.
    pub fn profile(&self, id: PersonId) -> Option<&'e Profile> {
        self.people.get(id)
    }

    /// Person `id` as a row shows them.
    pub fn face(&self, id: PersonId) -> Face {
        let profile = self.profile(id);
        Face {
            id,
            name: self.people.name(id),
            picture: profile.and_then(|p| p.avatar),
            colour: profile.and_then(|p| p.picture_colour),
            you: self.me == Some(id),
        }
    }

    /// The message `id` a reply quotes: loaded here, or brought with its
    /// page.
    pub fn original(&self, id: MessageId) -> Option<&'e ChatMessage> {
        self.loaded
            .get(&id)
            .copied()
            .or_else(|| self.messages.quoted(id))
    }

    /// A mention's words, and whether it pings you.
    pub fn mention(&self, mention: Mention) -> MentionName {
        let words = match mention {
            Mention::Person(id) => format!("@{}", self.people.name(id)),
            Mention::Role(id) => self.roles.and_then(|r| r.get(id)).map_or_else(
                || words::UNKNOWN_ROLE.to_owned(),
                |r| format!("@{}", r.name),
            ),
            Mention::Channel(id) => self.channels.and_then(|list| list.channel(id)).map_or_else(
                || words::UNKNOWN_CHANNEL.to_owned(),
                |c| format!("#{}", c.name),
            ),
            Mention::Here => words::HERE.to_owned(),
            Mention::Everyone => words::EVERYONE.to_owned(),
        };
        MentionName {
            mention,
            words,
            you: self.pings(mention),
        }
    }

    /// Whether `mention` pings you.
    fn pings(&self, mention: Mention) -> bool {
        match mention {
            Mention::Person(id) => self.me == Some(id),
            Mention::Role(id) => self.held.contains(&id),
            Mention::Channel(_) => false,
            Mention::Here | Mention::Everyone => true,
        }
    }

    /// Whether `m` pings you (§9.6's mention highlight): it names you, a
    /// role of yours, @here or @channel (as the server kept its mentions),
    /// or replies to you. Never your own.
    pub fn mentions_you(&self, m: &ChatMessage) -> bool {
        let Some(me) = self.me else {
            return false;
        };
        if m.author_id == me {
            return false;
        }
        let named = &m.mentions;
        named.everyone
            || named.here
            || named.people.contains(&me)
            || named.roles.iter().any(|r| self.held.contains(r))
            || m.reply_to
                .and_then(|id| self.original(id))
                .is_some_and(|o| o.author_id == me)
    }
}
