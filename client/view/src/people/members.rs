//! The member list (docs/04 §9.5 Right panel, §9.4 List item; the sample's member list): a
//! workspace's members grouped by their most senior hoisted role, online first within each
//! group, a page at a time as the list nears its end, found by name.
//!
//! The server answers a page only to the asker (`directory.fetch_members`), so the host keeps
//! the pages in [`MemberPages`] and hands them in; the model groups them with the presence the
//! engine knows.
//!
//! - **Topics:** [`Topic::Connection`] and [`Topic::Presence`] (each one's presence and the
//!   order it gives), [`Topic::Account`] and [`Topic::People`] (who you are, their statuses),
//!   [`Topic::Access`] (the groups' role names), [`Topic::Workspaces`] (the owner).

use std::sync::Arc;

use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, Member, MemberPage, MemberQuery, PersonId,
    PresenceState, Reply, RoleId, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::member_list_groups;

use super::account::presence_word;
use super::words;
use crate::{Rows, ViewModel, Window};

/// How many members a page asks for (the contract's most).
pub const PAGE: u32 = 100;

/// The pages of one workspace's members found so far, for one query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberPages {
    pub workspace: WorkspaceId,
    /// What was typed (trimmed); empty: everyone.
    pub query: String,
    /// Only those who hold this workspace capability ([`MemberPages::holding`]:
    /// Transfer ownership's finder asks for `manage_workspace`); empty:
    /// everyone.
    pub capability: String,
    /// The members so far (each once), with the groups and the total of the latest page.
    page: MemberPage,
    /// The page on its way, if any.
    asking: Option<CommandId>,
    /// A page answered at least once.
    loaded: bool,
    /// The latest page failed.
    failed: bool,
}

impl MemberPages {
    /// Nothing yet for `query` in `workspace`.
    #[must_use]
    pub fn new(workspace: WorkspaceId, query: &str) -> Self {
        Self {
            workspace,
            query: query.trim().to_owned(),
            capability: String::new(),
            page: MemberPage::default(),
            asking: None,
            loaded: false,
            failed: false,
        }
    }

    /// The same, only those who hold `capability` (one of the contract's
    /// capabilities; the server answers with them alone, paged and
    /// searched as ever).
    #[must_use]
    pub fn holding(self, capability: &str) -> Self {
        Self {
            capability: capability.to_owned(),
            ..self
        }
    }

    /// The members so far.
    #[must_use]
    pub fn page(&self) -> &MemberPage {
        &self.page
    }

    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    #[must_use]
    pub fn failed(&self) -> bool {
        self.failed
    }

    #[must_use]
    pub fn asking(&self) -> Option<CommandId> {
        self.asking
    }

    /// More match than have come.
    #[must_use]
    pub fn has_more(&self) -> bool {
        !self.loaded || self.page.members.len() < usize::try_from(self.page.total).unwrap_or(0)
    }

    /// The next page to ask for, unless one is on its way or none is left.
    #[must_use]
    pub fn next(&self) -> Option<MemberQuery> {
        if self.asking.is_some() || !self.has_more() {
            return None;
        }
        Some(MemberQuery {
            workspace: self.workspace,
            query: self.query.clone(),
            offset: u32::try_from(self.page.members.len()).unwrap_or(u32::MAX),
            limit: PAGE,
            people: Vec::new(),
            by_group: true,
            capability: self.capability.clone(),
        })
    }

    /// The next page went as `id`.
    pub fn asked(&mut self, id: CommandId) {
        self.asking = Some(id);
        self.failed = false;
    }

    /// The server's answer to command `id`; true if the pages changed. Someone already here
    /// (presence moved them between pages) keeps their place.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        if self.asking != Some(id) {
            return false;
        }
        self.asking = None;
        match result {
            Ok(Reply::Directory(DirectoryReply::Members(page))) => {
                for m in &page.members {
                    if !self.page.members.iter().any(|h| h.person == m.person) {
                        self.page.members.push(m.clone());
                    }
                }
                self.page.total = page.total;
                if !page.groups.is_empty() || !self.loaded {
                    self.page.groups.clone_from(&page.groups);
                }
                self.loaded = true;
                true
            }
            _ => {
                self.failed = true;
                true
            }
        }
    }

    /// The next page was refused before it went (the query too long): failed.
    pub fn refused(&mut self) {
        self.asking = None;
        self.failed = true;
    }

    /// Someone left the workspace: off the list.
    pub fn left(&mut self, person: PersonId) -> bool {
        let before = self.page.members.len();
        self.page.members.retain(|m| m.person != person);
        let gone = self.page.members.len() != before;
        if gone {
            self.page.total = self.page.total.saturating_sub(1);
        }
        gone
    }
}

/// Which pages, which window of rows, and now (the host's minute, Unix ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberListArgs {
    pub pages: Arc<MemberPages>,
    pub window: Window,
    pub now_ms: i64,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberRow {
    /// A group's heading: "Admins, 3".
    Heading {
        role: Option<RoleId>,
        label: String,
    },
    Member(MemberItem),
    /// "Loading more members…" at the end while more come.
    More,
}

/// A member as their row shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberItem {
    pub person: PersonId,
    pub name: String,
    pub picture_colour: Option<u32>,
    pub presence: PresenceState,
    /// It's you: "(you)" after the name.
    pub you: bool,
    pub owner: bool,
    /// "🎧 Heads down" (empty: none).
    pub status: String,
    /// Offline: the name dims.
    pub dimmed: bool,
    /// "Ada Okafor, online, you, owner, 🎧 Heads down".
    pub a11y: String,
}

/// Whether the list can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListState {
    Loading,
    Failed,
    Ready,
}

/// The member list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberListModel {
    pub state: ListState,
    /// How many match: "Members, 14" is the heading and the list's name.
    pub total: u32,
    pub title: String,
    pub rows: Rows<MemberRow>,
    /// The next page failed: said under the list, with Try again.
    pub more_failed: bool,
    /// The members in the window, whose presence the list watches.
    pub people: Vec<PersonId>,
}

/// What a member is called here: their nickname, their name, else @username.
pub(crate) fn member_name(m: &Member) -> String {
    [&m.nickname, &m.display_name]
        .into_iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map_or_else(|| format!("@{}", m.username), str::to_owned)
}

impl ViewModel for MemberListModel {
    type Args = MemberListArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Connection,
            Topic::Account,
            Topic::People,
            Topic::Presence,
            Topic::Workspaces,
            Topic::Access(args.pages.workspace),
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let pages = &args.pages;
        let ws = pages.workspace;
        let connected = engine.status().is_connected();
        let shown = |p: PersonId| {
            if connected {
                engine.presences().shown(p, args.now_ms)
            } else {
                PresenceState::Offline
            }
        };
        let roles = engine
            .access()
            .roles(ws)
            .map_or(&[][..], |r| r.roles.as_slice());
        let groups = member_list_groups(pages.page(), roles, shown);
        let me = engine.me();
        let owner = engine.workspaces().get(ws).map(|w| w.owner_id);
        let more = pages.loaded() && pages.has_more() && !pages.failed();
        let count: usize = groups
            .iter()
            .filter(|g| !g.members.is_empty())
            .map(|g| g.members.len() + 1)
            .sum::<usize>()
            + usize::from(more);
        enum Source<'a> {
            Heading(&'a kizuna_client_store::MemberListGroup<'a>),
            Member(&'a Member),
            More,
        }
        let sources = groups
            .iter()
            .filter(|g| !g.members.is_empty())
            .flat_map(|g| {
                std::iter::once(Source::Heading(g))
                    .chain(g.members.iter().copied().map(Source::Member))
            })
            .chain(more.then_some(Source::More));
        let mut people = Vec::new();
        let rows = Rows::collect(args.window, count, sources, |_, source| match source {
            Source::Heading(g) => MemberRow::Heading {
                role: g.role_id,
                label: words::counted(g.label, g.total),
            },
            Source::More => MemberRow::More,
            Source::Member(m) => {
                people.push(m.person);
                let presence = shown(m.person);
                let you = me == Some(m.person);
                let is_owner = owner == Some(m.person);
                let profile = engine.people().get(m.person);
                let status = profile
                    .and_then(|p| p.status.as_ref())
                    .filter(|s| s.shows_at(args.now_ms))
                    .map(|s| words::status_line(&s.emoji, &s.text))
                    .unwrap_or_default();
                let name = member_name(m);
                let word = presence_word(presence).to_lowercase();
                let a11y = [
                    Some(name.clone()),
                    Some(word),
                    you.then(|| words::YOU.to_owned()),
                    is_owner.then(|| words::OWNER.to_lowercase()),
                    (!status.is_empty()).then(|| status.clone()),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", ");
                MemberRow::Member(MemberItem {
                    person: m.person,
                    name,
                    picture_colour: profile.and_then(|p| p.picture_colour),
                    presence,
                    you,
                    owner: is_owner,
                    status,
                    dimmed: presence == PresenceState::Offline,
                    a11y,
                })
            }
        });
        let state = match (pages.loaded(), pages.failed()) {
            (true, _) => ListState::Ready,
            (false, true) => ListState::Failed,
            (false, false) => ListState::Loading,
        };
        Self {
            state,
            total: pages.page().total,
            title: words::counted(words::MEMBERS, pages.page().total),
            rows,
            more_failed: pages.loaded() && pages.failed(),
            people,
        }
    }
}
