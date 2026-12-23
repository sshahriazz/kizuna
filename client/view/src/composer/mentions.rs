//! Who the composer's `@` picker offers (docs/04 §9.3 "Pickers in the
//! editor": the name, then the username), and in which conversation:
//!
//! - **A channel, its threads and a forum's posts:** the people writing
//!   there, then the workspace's members, which the server finds
//!   ([`super::members::MemberSearch`]: a workspace may have 50,000);
//!   its roles that you may mention; and @here and @channel where you may
//!   mention everyone. Until the server has answered (or offline) the
//!   other people known here stand in for the members.
//! - **A DM, a group DM and their threads:** the people in it, nobody
//!   else: the server drops any other mention.
//!
//! What you may not use isn't offered: the server would send it as plain
//! words and nobody would hear of it (`workspaces::mentions`).

use std::collections::BTreeMap;

use kizuna_client_core::backend::{ChannelId, Moment, PersonId, RoleId, WorkspaceId};
use kizuna_client_engine::Engine;

use super::members::{INSIDE_FROM, Known, MemberSearch, letters};
use super::words;

/// The most the picker lists.
pub const FOUND_MAX: usize = 8;

/// Who one row of the picker mentions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Who {
    Person(PersonId),
    Role(RoleId),
    /// Whoever of the channel is online.
    Here,
    /// Everyone in the channel.
    Everyone,
}

/// One row of the picker.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Found {
    pub who: Who,
    /// "Mei Chen" (the chip's words, without the "@"); empty for
    /// [`Who::Here`] and [`Who::Everyone`], whose words are the chip's own.
    pub name: String,
    /// "@mei", "12 members", "Everyone in #design" (empty: none).
    pub detail: String,
}

/// The conversation an `@` is typed in, as far as mentions go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Room {
    /// A DM or a group DM, or a thread in one: these people.
    People(Vec<PersonId>),
    /// A channel of a workspace: `rights` is the channel whose permissions
    /// count (a thread's is the channel it is in).
    Channel {
        workspace: WorkspaceId,
        rights: ChannelId,
    },
}

/// The conversation `channel` of `workspace` (`None`: a direct message's)
/// is.
#[must_use]
pub fn room(engine: &Engine, workspace: Option<WorkspaceId>, channel: ChannelId) -> Room {
    let thread = engine
        .thread(channel)
        .map(|t| t.channel)
        .or_else(|| engine.forums().post(channel).map(|p| p.thread.channel));
    let rights = thread.unwrap_or(channel);
    match workspace {
        Some(workspace) => Room::Channel { workspace, rights },
        None => Room::People(
            engine
                .dms()
                .get(rights)
                .map(|dm| dm.participants.clone())
                .unwrap_or_default(),
        ),
    }
}

/// How well `query` (lowercase) matches: 0 a name starting with it, 1 a
/// word of a name or the username starting with it, 2 anywhere in one of
/// them, 3 its letters in order in one (from [`INSIDE_FROM`] letters, as
/// the server finds); `None` no match.
fn rank(names: [&str; 2], username: &str, query: &str) -> Option<u8> {
    let names = names.map(str::to_lowercase);
    let username = username.to_lowercase();
    let mut all = names.iter().chain([&username]);
    if names.iter().any(|n| n.starts_with(query)) {
        Some(0)
    } else if username.starts_with(query)
        || (names.iter().flat_map(|n| n.split_whitespace())).any(|w| w.starts_with(query))
    {
        Some(1)
    } else if all.clone().any(|n| n.contains(query)) {
        Some(2)
    } else {
        (letters(query) >= INSIDE_FROM && all.any(|n| in_order(n, query))).then_some(3)
    }
}

impl Known {
    fn rank(&self, query: &str) -> Option<u8> {
        rank([&self.name, &self.own_name], &self.username, query)
    }
}

/// Whether `name` has `query`'s letters in their order.
fn in_order(name: &str, query: &str) -> bool {
    let mut name = name.chars();
    let mut letters = query.chars().filter(|c| !c.is_whitespace());
    letters.all(|letter| name.any(|c| c == letter))
}

fn handle(username: &str) -> String {
    if username.is_empty() {
        String::new()
    } else {
        format!("@{username}")
    }
}

/// The people who may be offered, by id, each with where they come from:
/// 0 in this conversation (the latest to write first), 1 the workspace's
/// members the server found, 2 known here from somewhere else.
type People = BTreeMap<PersonId, (u8, usize, Known)>;

fn person(engine: &Engine, id: PersonId) -> Option<Known> {
    engine.people().get(id).map(|p| Known {
        id,
        name: p.name(),
        own_name: String::new(),
        username: p.username.clone(),
    })
}

fn people(
    engine: &Engine,
    room: &Room,
    channel: ChannelId,
    query: &str,
    members: &MemberSearch,
) -> People {
    let mut all = People::new();
    if let Room::People(participants) = room {
        for (i, id) in participants.iter().enumerate() {
            if let Some(known) = person(engine, *id) {
                all.insert(*id, (0, i, known));
            }
        }
        return all;
    }
    let (found, whole) = members.found(query);
    for (i, member) in found.into_iter().enumerate() {
        all.insert(member.id, (1, i, member.clone()));
    }
    // The people writing here: first, unless the server's whole answer
    // says they aren't members any more.
    let window = engine.messages().get(channel);
    for (i, message) in window.iter().rev().enumerate() {
        let id = message.author_id;
        match all.get_mut(&id) {
            Some((from, at, _)) if *from > 0 => (*from, *at) = (0, i),
            Some(_) => {}
            None => {
                let gone = |known: &Known| whole && known.rank(query).is_some_and(|r| r < 2);
                if let Some(known) = person(engine, id).filter(|k| !gone(k)) {
                    all.insert(id, (0, i, known));
                }
            }
        }
    }
    if !whole && !members.answered_for(query) {
        for (i, p) in engine.people().known().enumerate() {
            all.entry(p.id).or_insert_with(|| {
                let known = Known {
                    id: p.id,
                    name: p.name(),
                    own_name: String::new(),
                    username: p.username.clone(),
                };
                (2, i, known)
            });
        }
    }
    all
}

/// Whether you may mention everyone in `rights` (so @here, @channel and
/// any role ping).
fn may_mention_everyone(engine: &Engine, workspace: WorkspaceId, rights: ChannelId) -> bool {
    engine
        .channels()
        .get(workspace)
        .and_then(|list| list.channels.iter().find(|c| c.id == rights))
        .is_some_and(|c| c.can_mention_everyone)
}

/// What is typed for @here and @channel, beside their own names.
const HERE_WORDS: [&str; 2] = ["here", "online"];
const EVERYONE_WORDS: [&str; 3] = ["channel", "everyone", "all"];

/// Who matches `query` (what follows the `@`; empty: the first few) in
/// `channel`, best first; at most [`FOUND_MAX`]. You aren't offered.
#[must_use]
pub fn find(
    engine: &Engine,
    workspace: Option<WorkspaceId>,
    channel: ChannelId,
    query: &str,
    members: &MemberSearch,
) -> Vec<Found> {
    let query = query.trim().to_lowercase();
    let room = room(engine, workspace, channel);
    let me = engine.me();
    // (rank, where from, its place there, name, row)
    let mut rows: Vec<(u8, u8, usize, String, Found)> = Vec::new();
    for (id, (from, place, known)) in people(engine, &room, channel, &query, members) {
        let Some(rank) = known.rank(&query) else {
            continue;
        };
        if Some(id) == me {
            continue;
        }
        // Nothing typed: as they wrote here; else by name.
        let place = if query.is_empty() { place } else { 0 };
        let sort = known.name.to_lowercase();
        let found = Found {
            who: Who::Person(id),
            detail: handle(&known.username),
            name: known.name,
        };
        rows.push((rank, from, place, sort, found));
    }
    let mut broad = Vec::new();
    if let Room::Channel { workspace, rights } = room {
        let everyone = may_mention_everyone(engine, workspace, rights);
        if everyone {
            for (who, said, detail) in [
                (Who::Here, HERE_WORDS.as_slice(), words::HERE_DETAIL),
                (
                    Who::Everyone,
                    EVERYONE_WORDS.as_slice(),
                    words::EVERYONE_DETAIL,
                ),
            ] {
                if said.iter().any(|w| w.starts_with(&query)) {
                    broad.push(Found {
                        who,
                        name: String::new(),
                        detail: detail.to_owned(),
                    });
                }
            }
        }
        let roles = engine.access().roles(workspace);
        for role in roles.iter().flat_map(|r| &r.roles) {
            let offered = !role.is_base && (role.mentionable || everyone);
            if let Some(rank) = rank([&role.name, ""], "", &query).filter(|_| offered) {
                let found = Found {
                    who: Who::Role(role.id),
                    name: role.name.clone(),
                    detail: words::members(role.member_count),
                };
                rows.push((rank, 3, 0, role.name.to_lowercase(), found));
            }
        }
    }
    rows.sort_by(|a, b| (a.0, a.1, a.2, &a.3, a.4.who).cmp(&(b.0, b.1, b.2, &b.3, b.4.who)));
    rows.truncate(FOUND_MAX.saturating_sub(broad.len()));
    // @here and @channel come after the names starting with what is typed,
    // before those only containing it ("he" is "@here", then "Mei Chen");
    // typed whole, they come first.
    let named = ["here", "channel", "everyone", "all"].contains(&query.as_str());
    let at = if named {
        0
    } else {
        rows.iter().take_while(|r| r.0 < 2).count()
    };
    let mut found: Vec<Found> = rows.into_iter().map(|r| r.4).collect();
    found.splice(at..at, broad);
    found
}

/// What the picker says when nothing matches `query`: that the server is
/// still asked, can't be, or didn't answer at `now` (`None`: nobody matches).
#[must_use]
pub fn nothing(
    engine: &Engine,
    workspace: Option<WorkspaceId>,
    query: &str,
    members: &MemberSearch,
    now: Moment,
) -> Option<&'static str> {
    if workspace.is_none() || members.found(query).1 || members.answered_for(query) {
        None
    } else if !engine.status().is_connected() {
        Some(words::MEMBERS_OFFLINE)
    } else if members.failed(query, now) {
        Some(words::MEMBERS_FAILED)
    } else {
        Some(words::MEMBERS_SEARCHING)
    }
}

/// Whether Enter waits: the members `query` may name are being searched for
/// at `now`, or are as the typing pauses (`pausing`), so who it would pick
/// isn't known. Never in a DM, offline, or once the search failed.
#[must_use]
pub fn searching(
    engine: &Engine,
    workspace: Option<WorkspaceId>,
    query: &str,
    members: &MemberSearch,
    pausing: bool,
    now: Moment,
) -> bool {
    workspace.is_some() && engine.status().is_connected() && members.searching(query, pausing, now)
}
