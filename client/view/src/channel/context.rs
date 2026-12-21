//! What a channel's rows are made from besides their own messages: who is
//! who, what you may do here, the names mentions show and the calendar.
//! Read once per build, through the reads the model's topics name.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use kizuna_client_core::backend::{
    ChatMessage, MessageId, PersonId, Profile, RoleId, Roles, WorkspaceChannels,
};
use kizuna_client_engine::Engine;
use kizuna_client_store::{Messages, People, Saved};

use super::attachments::Stores;
use super::dates::Calendar;
use super::{ChannelArgs, Face, MentionName, words};
use crate::body::Mention;

/// The channel permission reacting takes (`CHANNEL_PERMISSIONS`).
const REACT: &str = "react";

/// The state a build reads, borrowed from the engine.
pub(super) struct Context<'e> {
    pub people: &'e People,
    pub messages: &'e Messages,
    /// Your saved messages, as this device knows them (the saved mark).
    saved: &'e Saved,
    /// What a message's files are drawn from: the files sent from here,
    /// the download links, and the downloads to this device.
    pub files: Stores<'e>,
    /// You (`None`: nobody yet): your rows, your reactions, your pings.
    pub me: Option<PersonId>,
    /// You may react here: an add chip, and others' chips toggle.
    pub may_react: bool,
    /// You may post here: the hover toolbar's Reply, Reply in thread and Edit.
    pub may_post: bool,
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
        // A newcomer who hasn't agreed to the rules yet can't react anywhere
        // in the workspace (G26: the server answers CANNOT_REACT), so
        // nothing offers it.
        let screened = args.workspace.is_some_and(|ws| {
            access
                .screening(ws)
                .is_some_and(|s| s.enabled && s.awaiting)
        });
        // Until what you may do here is known (or in a channel it doesn't
        // list), the server decides: offered.
        let may_react = !screened && super::actions::allowed(engine, args, REACT);
        let may_post = super::actions::may_post(engine, args);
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
        (calendar, me, may_react, may_post, channel_name).hash(&mut base);
        Self {
            people: engine.people(),
            messages,
            saved: engine.saved(),
            files: Stores {
                uploads: engine.uploads(),
                downloads: engine.downloads(),
                saves: engine.file_saves(),
            },
            me,
            may_react,
            may_post,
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

    /// Message `id` is saved by you, as far as this device knows.
    pub fn saved(&self, id: MessageId) -> bool {
        self.saved.is_saved(id)
    }

    /// Person `id`'s profile, if known.
    pub fn profile(&self, id: PersonId) -> Option<&'e Profile> {
        self.people.get(id)
    }

    /// Person `id` as a row shows them.
    pub fn face(&self, id: PersonId) -> Face {
        Face::of(self.people, self.me, id)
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
