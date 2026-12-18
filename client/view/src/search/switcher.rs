//! The quick switcher's results (docs/04 §9.9 "Quick switcher", catalog
//! 12.1, docs/02 §9.46): what the field's words find, in groups.
//!
//! - **First from what is loaded:** every workspace's channels this device
//!   has, the DMs and groups, and the people known, ranked by the
//!   contract's `search::rank` (the server's own: the name starts with it,
//!   then a word of the name, then a word of the topic or username, then
//!   anywhere in the name, then its letters in order), so the first
//!   results come with no round trip.
//! - **Then what the server found** ([`Found`]: `search_channels`, the DMs
//!   and members searches), merged in by id and ranked the same way
//!   against the field as it is now, so a result for a shorter query that
//!   still matches stays while the next answer is on its way.
//! - **With nothing typed:** the recently opened conversations ("Recent"),
//!   the open one left out.
//!
//! Groups: "Recent", "Channels", "People" (DMs and groups first, then
//! people with no DM, whom opening writes to). Each row says where it goes
//! ([`Destination`]), what leads it, its workspace, and its unread marks.

use kizuna_client_core::backend::conversation::{search_query, search_rank};
use kizuna_client_core::backend::{
    Channel, ChannelId, ChannelKind, Dm, Member, PersonId, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};

use super::words;
use crate::ViewModel;

/// The most rows a group shows.
pub const GROUP_MAX: usize = 10;

/// Where a row goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Destination {
    /// A channel of `workspace`; not `joined` (a team's, found by the
    /// server): opening joins it.
    Channel {
        workspace: WorkspaceId,
        channel: ChannelId,
        joined: bool,
    },
    /// A DM or a group.
    Dm { channel: ChannelId },
    /// Someone with no DM listed: opening finds or starts one.
    Person { person: PersonId },
}

/// What leads a row.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Lead {
    /// A channel's kind glyph (docs/04 §9.5): `hash`, `lock`, `forum`.
    Channel { forum: bool, private: bool },
    /// A person's face (a DM's, or someone found).
    Face { person: PersonId, name: String },
    /// A group's faces' place: its first person.
    Group {
        person: Option<PersonId>,
        name: String,
    },
}

/// A row.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SwitcherRow {
    pub open: Destination,
    /// "design", "Mei Chen".
    pub label: String,
    /// The workspace's name, "Not joined", "@mei" (may be empty).
    pub detail: String,
    pub lead: Lead,
    pub unread: bool,
    pub mentions: u32,
    /// "design, private, Design Club, unread, 2 mentions".
    pub a11y_label: String,
}

/// A group of rows under its heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitcherGroup {
    pub heading: &'static str,
    pub rows: Vec<SwitcherRow>,
}

/// What the server found for the field (the feature keeps the latest
/// answers; each kind comes on its own).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub channels: Vec<Channel>,
    pub dms: Vec<Dm>,
    pub people: Vec<Member>,
}

/// What the switcher is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SwitcherArgs {
    /// The field's words, as typed.
    pub query: String,
    /// The open workspace: its channels come first among equals, and its
    /// members are who the server is asked about.
    pub workspace: Option<WorkspaceId>,
    pub found: Found,
    /// Some answer is still on its way (the empty line waits for it).
    pub waiting: bool,
}

/// The switcher's results.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SwitcherModel {
    pub groups: Vec<SwitcherGroup>,
    /// Said in place of the rows: nothing matched, nothing is on its way.
    pub empty: Option<String>,
}

impl SwitcherModel {
    /// Every row, in order (the keyboard's place counts through them).
    pub fn rows(&self) -> impl Iterator<Item = &SwitcherRow> {
        self.groups.iter().flat_map(|g| g.rows.iter())
    }

    /// How many rows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.groups.iter().map(|g| g.rows.len()).sum()
    }

    /// No rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Row `index` in [`SwitcherModel::rows`]'s order.
    #[must_use]
    pub fn row(&self, index: usize) -> Option<&SwitcherRow> {
        self.rows().nth(index)
    }
}

impl ViewModel for SwitcherModel {
    type Args = SwitcherArgs;

    fn topics(engine: &Engine, args: &SwitcherArgs) -> Vec<Topic> {
        // The rows' names and unread marks: each workspace's channels, the
        // DMs, who people are, where each is read to, the recently opened;
        // and each channel row's head.
        let mut topics = vec![
            Topic::Workspaces,
            Topic::Subscriptions,
            Topic::Dms,
            Topic::People,
            Topic::ReadStates,
        ];
        topics.extend(
            engine
                .workspaces()
                .list()
                .iter()
                .map(|w| Topic::Channels(w.id)),
        );
        let model = Self::build(engine, args);
        topics.extend(model.rows().filter_map(|r| match r.open {
            Destination::Channel { channel, .. } => Some(Topic::Head(channel)),
            _ => None,
        }));
        topics
    }

    fn build(engine: &Engine, args: &SwitcherArgs) -> Self {
        let query = search_query(&args.query).unwrap_or_default();
        if query.is_empty() {
            let rows = recent(engine);
            let groups = if rows.is_empty() {
                Vec::new()
            } else {
                vec![SwitcherGroup {
                    heading: words::RECENT,
                    rows,
                }]
            };
            return Self {
                groups,
                empty: None,
            };
        }
        let mut groups = Vec::new();
        let channels = channels(engine, args, &query);
        if !channels.is_empty() {
            groups.push(SwitcherGroup {
                heading: words::CHANNELS,
                rows: channels,
            });
        }
        let people = people(engine, args, &query);
        if !people.is_empty() {
            groups.push(SwitcherGroup {
                heading: words::PEOPLE,
                rows: people,
            });
        }
        let empty = (groups.is_empty() && !args.waiting).then(|| words::NOTHING_MATCHES.to_owned());
        Self { groups, empty }
    }
}

/// Channel `id` as the loaded lists have it, with its workspace's name.
fn listed(engine: &Engine, id: ChannelId) -> Option<(&Channel, String)> {
    engine.workspaces().list().iter().find_map(|w| {
        let channel = engine.channels().get(w.id)?.channel(id)?;
        Some((channel, w.name.clone()))
    })
}

/// The workspace `id`'s name, if listed.
fn workspace_name(engine: &Engine, id: WorkspaceId) -> String {
    engine
        .workspaces()
        .get(id)
        .map(|w| w.name.clone())
        .unwrap_or_default()
}

/// The recently opened conversations, the open one left out.
fn recent(engine: &Engine) -> Vec<SwitcherRow> {
    let messages = engine.messages();
    let open = messages.open();
    messages
        .wanted()
        .into_iter()
        .filter(|c| Some(*c) != open)
        .filter_map(|c| {
            if let Some((channel, place)) = listed(engine, c) {
                Some(channel_row(engine, channel, place))
            } else {
                engine.dms().get(c).map(|dm| dm_row(engine, dm))
            }
        })
        .take(GROUP_MAX)
        .collect()
}

/// Channels matching `query`: loaded ones, then the server's not loaded,
/// best first (the open workspace's first among equals).
fn channels(engine: &Engine, args: &SwitcherArgs, query: &str) -> Vec<SwitcherRow> {
    let mut found: Vec<((u8, bool, usize), SwitcherRow, String)> = Vec::new();
    let mut seen: Vec<ChannelId> = Vec::new();
    for w in engine.workspaces().list() {
        let Some(list) = engine.channels().get(w.id) else {
            continue;
        };
        for c in &list.channels {
            if let Some(rank) = search_rank(&c.name, &c.topic, query) {
                seen.push(c.id);
                let key = (rank, args.workspace != Some(w.id), c.name.len());
                found.push((key, channel_row(engine, c, w.name.clone()), c.name.clone()));
            }
        }
    }
    for c in &args.found.channels {
        if seen.contains(&c.id) {
            continue;
        }
        if let Some(rank) = search_rank(&c.name, &c.topic, query) {
            seen.push(c.id);
            let key = (rank, args.workspace != Some(c.workspace_id), c.name.len());
            let place = workspace_name(engine, c.workspace_id);
            found.push((key, channel_row(engine, c, place), c.name.clone()));
        }
    }
    found.sort_by(|a, b| (a.0, &a.2).cmp(&(b.0, &b.2)));
    found
        .into_iter()
        .take(GROUP_MAX)
        .map(|(_, row, _)| row)
        .collect()
}

/// DMs and groups, then people with no DM, matching `query`, best first.
fn people(engine: &Engine, args: &SwitcherArgs, query: &str) -> Vec<SwitcherRow> {
    let me = engine.me();
    let mut found: Vec<((u8, bool), SwitcherRow)> = Vec::new();
    let mut dms: Vec<ChannelId> = Vec::new();
    // Those a 1:1 DM is with: found as the DM.
    let mut with: Vec<PersonId> = Vec::new();
    for dm in engine.dms().list().iter().chain(&args.found.dms) {
        if dms.contains(&dm.channel) {
            continue;
        }
        dms.push(dm.channel);
        if !dm.group {
            with.extend(dm.participants.first());
        }
        let title = crate::dms::title(engine, dm);
        let username = dm_username(engine, dm);
        if let Some(rank) = search_rank(&title, &username, query) {
            found.push(((rank, false), dm_row(engine, dm)));
        }
    }
    let known = engine
        .people()
        .known()
        .map(|p| (p.id, p.name(), p.username.clone()));
    let members = args
        .found
        .people
        .iter()
        .map(|m| (m.person, member_name(m), m.username.clone()));
    let mut people: Vec<PersonId> = Vec::new();
    for (person, name, username) in known.chain(members) {
        if Some(person) == me || with.contains(&person) || people.contains(&person) {
            continue;
        }
        if let Some(rank) = search_rank(&name, &username, query) {
            people.push(person);
            found.push(((rank, true), person_row(person, name, &username)));
        }
    }
    found.sort_by(|a, b| (a.0, &a.1.label).cmp(&(b.0, &b.1.label)));
    found
        .into_iter()
        .take(GROUP_MAX)
        .map(|(_, row)| row)
        .collect()
}

/// A 1:1 DM's person's username, matched as a channel's topic is.
fn dm_username(engine: &Engine, dm: &Dm) -> String {
    if dm.group {
        return String::new();
    }
    dm.participants
        .first()
        .and_then(|p| engine.people().get(*p))
        .map(|p| p.username.clone())
        .unwrap_or_default()
}

/// A member's name as people see it: their display name, else @username.
fn member_name(m: &Member) -> String {
    if !m.display_name.trim().is_empty() {
        m.display_name.clone()
    } else if !m.username.is_empty() {
        format!("@{}", m.username)
    } else {
        kizuna_client_core::backend::SOMEONE.to_owned()
    }
}

fn channel_row(engine: &Engine, c: &Channel, place: String) -> SwitcherRow {
    let reads = engine.read_states();
    let unread = c.joined && reads.channel_unread(c.id, engine.messages().head(c.id));
    let mentions = if c.joined {
        reads.channel_mention_count(c.id)
    } else {
        0
    };
    let detail = if c.joined {
        place
    } else {
        format!("{place} · {}", words::NOT_JOINED)
    };
    let private = c.is_private;
    let forum = c.kind == ChannelKind::Forum;
    let mut said = vec![c.name.clone()];
    if private {
        said.push("private".to_owned());
    }
    said.push(detail.clone());
    marks(&mut said, unread, mentions);
    SwitcherRow {
        open: Destination::Channel {
            workspace: c.workspace_id,
            channel: c.id,
            joined: c.joined,
        },
        label: c.name.clone(),
        detail,
        lead: Lead::Channel { forum, private },
        unread,
        mentions,
        a11y_label: said.join(", "),
    }
}

fn dm_row(engine: &Engine, dm: &Dm) -> SwitcherRow {
    let reads = engine.read_states();
    let unread = reads.read_seq(dm.channel).is_some_and(|r| dm.last_seq > r);
    let mentions = reads.channel_mention_count(dm.channel);
    let label = crate::dms::title(engine, dm);
    let first = dm.participants.first().copied();
    let lead = match (dm.group, first) {
        (false, Some(person)) => Lead::Face {
            person,
            name: label.clone(),
        },
        _ => Lead::Group {
            person: first,
            name: label.clone(),
        },
    };
    let detail = if dm.group {
        crate::dms::people_count(dm.participants.len().saturating_add(1))
    } else {
        String::new()
    };
    let mut said = vec![label.clone()];
    if !detail.is_empty() {
        said.push(detail.clone());
    }
    marks(&mut said, unread, mentions);
    SwitcherRow {
        open: Destination::Dm {
            channel: dm.channel,
        },
        label,
        detail,
        lead,
        unread,
        mentions,
        a11y_label: said.join(", "),
    }
}

fn person_row(person: PersonId, name: String, username: &str) -> SwitcherRow {
    let detail = if username.is_empty() {
        words::NEW_MESSAGE.to_owned()
    } else {
        format!("@{username}")
    };
    SwitcherRow {
        open: Destination::Person { person },
        a11y_label: format!("{name}, {detail}"),
        lead: Lead::Face {
            person,
            name: name.clone(),
        },
        label: name,
        detail,
        unread: false,
        mentions: 0,
    }
}

/// The unread marks, as words after the name.
fn marks(said: &mut Vec<String>, unread: bool, mentions: u32) {
    if mentions > 0 {
        said.push(words::mentions(mentions));
    } else if unread {
        said.push("unread".to_owned());
    }
}
