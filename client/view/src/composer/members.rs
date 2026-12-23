//! Finding a workspace's members for the `@` picker, on the server: a
//! workspace may have 50,000, so the app never holds them all.
//!
//! - **One request at a time.** While one is on its way, only the newest
//!   words typed are asked for next: typing "@meichen" quickly asks for
//!   everyone, then for whatever is typed when that is answered.
//! - **None when the answer is here already.** An answer that held every
//!   match (`total`) also answers anything typed further: the server finds
//!   by how words start, so a longer query matches no one new. A workspace
//!   of up to [`PAGE`] people is asked for once.
//! - **Bounded:** the last [`ANSWERS`] answers, each for [`FRESH`];
//!   another workspace, or a new connection, forgets what is on its way
//!   (its answer may never come).
//! - A search that failed isn't asked again until something else is typed.

use std::collections::VecDeque;
use std::time::Duration;

use kizuna_client_core::backend::directory::limits::MEMBER_QUERY_MAX;
use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, MemberQuery, Moment, PersonId, Reply, WorkspaceId,
};

/// How many members one request asks for.
pub const PAGE: u32 = 30;
/// How many answers are kept.
pub const ANSWERS: usize = 8;
/// How long an answer is good for: someone may join or change their name.
pub const FRESH: Duration = Duration::from_secs(60);

/// A person as the picker shows them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Known {
    pub id: PersonId,
    pub name: String,
    /// Without its "@" (empty: none).
    pub username: String,
}

#[derive(Debug)]
struct Answer {
    query: String,
    members: Vec<Known>,
    /// It held every match.
    whole: bool,
    at: Moment,
}

/// The members found so far, and what is on its way.
#[derive(Debug, Default)]
pub struct MemberSearch {
    workspace: Option<WorkspaceId>,
    /// The newest last.
    answers: VecDeque<Answer>,
    on_its_way: Option<(CommandId, String)>,
    /// Typed while one was on its way: asked once it is answered.
    next: Option<String>,
    failed: Option<String>,
}

/// As it is compared and asked: trimmed, lower case, no longer than the
/// server takes.
fn asked(query: &str) -> String {
    let query = query.trim().to_lowercase();
    query.chars().take(MEMBER_QUERY_MAX).collect()
}

impl MemberSearch {
    /// `query` was typed after `@` in `workspace` at `now`: what to ask the
    /// server for, if anything (then say it went, [`Self::sent`]).
    pub fn typed(
        &mut self,
        workspace: WorkspaceId,
        query: &str,
        now: Moment,
    ) -> Option<MemberQuery> {
        if self.workspace != Some(workspace) {
            *self = Self {
                workspace: Some(workspace),
                ..Self::default()
            };
        }
        self.answers
            .retain(|a| now.saturating_duration_since(a.at) < FRESH);
        let query = asked(query);
        if self.failed.as_ref() != Some(&query) {
            self.failed = None;
        }
        let known = self.found(&query).1 || self.answered_for(&query) || self.failed.is_some();
        self.next = None;
        if known {
            return None;
        }
        if let Some((_, going)) = &self.on_its_way {
            self.next = (*going != query).then_some(query);
            return None;
        }
        Some(MemberQuery {
            query,
            limit: PAGE,
            ..MemberQuery::everyone(workspace)
        })
    }

    /// The search [`Self::typed`] gave for `query` went as command `id`.
    pub fn sent(&mut self, id: CommandId, query: &str) {
        self.on_its_way = Some((id, asked(query)));
    }

    /// The server answered command `id` at `now`; false if it wasn't the
    /// search on its way. What was typed meanwhile is asked next
    /// ([`Self::take_next`]).
    pub fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) -> bool {
        let Some((_, query)) = self.on_its_way.take_if(|(going, _)| *going == id) else {
            return false;
        };
        let Ok(Reply::Directory(DirectoryReply::Members(page))) = result else {
            self.failed = Some(query);
            return true;
        };
        let members: Vec<Known> = page
            .members
            .iter()
            .map(|m| Known {
                id: m.person,
                name: [&m.nickname, &m.display_name, &m.username]
                    .into_iter()
                    .find(|n| !n.trim().is_empty())
                    .cloned()
                    .unwrap_or_default(),
                username: m.username.clone(),
            })
            .collect();
        self.answers.retain(|a| a.query != query);
        self.answers.push_back(Answer {
            whole: u32::try_from(members.len()).unwrap_or(u32::MAX) >= page.total,
            query,
            members,
            at: now,
        });
        while self.answers.len() > ANSWERS {
            self.answers.pop_front();
        }
        true
    }

    /// What was typed while the last search was on its way.
    pub fn take_next(&mut self) -> Option<String> {
        self.next.take()
    }

    /// A new connection: what was on its way may never be answered.
    pub fn reconnected(&mut self) {
        self.on_its_way = None;
        self.next = None;
        self.failed = None;
    }

    /// Whether the answer to `query` itself is here.
    #[must_use]
    pub fn answered_for(&self, query: &str) -> bool {
        let query = asked(query);
        self.answers.iter().any(|a| a.query == query)
    }

    /// Whether searching for `query` failed.
    #[must_use]
    pub fn failed(&self, query: &str) -> bool {
        self.failed.as_ref() == Some(&asked(query))
    }

    /// The members found that may match `query`, and whether they are all
    /// there are (an answer that held every match of `query`, or of less).
    #[must_use]
    pub fn found(&self, query: &str) -> (Vec<&Known>, bool) {
        let query = asked(query);
        let whole = self
            .answers
            .iter()
            .rev()
            .find(|a| a.whole && query.starts_with(&a.query));
        if let Some(whole) = whole {
            return (whole.members.iter().collect(), true);
        }
        let mut seen = std::collections::BTreeSet::new();
        let all = self.answers.iter().rev().flat_map(|a| &a.members);
        (all.filter(|m| seen.insert(m.id)).collect(), false)
    }
}
