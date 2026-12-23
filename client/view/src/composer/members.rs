//! Finding a workspace's members for the `@` picker, on the server: a
//! workspace may have 50,000, so the app never holds them all.
//!
//! - **One request a pause, one at a time.** The composer asks once the
//!   typing pauses (the kit's `delay-search`); while a request is on its
//!   way nothing is asked, and as it is answered only what is typed then.
//! - **None when the answer is here already.** An answer that held every
//!   match (`total`) also answers what is typed further, once it is
//!   [`INSIDE_FROM`] letters long: up to there the server matches how
//!   words start, and from there anywhere in them too, so "ann" finds
//!   people "an" didn't. The answer for everyone answers anything: a
//!   workspace of up to [`PAGE`] people is asked for once.
//! - **Bounded:** the last [`ANSWERS`] answers, each for [`FRESH`];
//!   another workspace, or a new connection, forgets what is on its way
//!   (its answer may never come).
//! - **After a failure** nothing is asked for [`REST`], and the same words
//!   not again until something else is typed.
//! - **Enter waits** for the answer to what is typed
//!   ([`MemberSearch::searching`]) only while a search is about to go or on
//!   its way, and then for [`HELD_MOST`] at most.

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

/// The fewest letters (spaces aside) the server matches anywhere in a name,
/// and by its letters in order (`modules/identity`'s `find.rs`).
pub const INSIDE_FROM: usize = 3;
/// How long after a search failed the next one goes.
pub const REST: Duration = Duration::from_secs(5);
/// The longest Enter waits for an answer: a server that is slow never
/// keeps a message from going.
pub const HELD_MOST: Duration = Duration::from_secs(5);

/// How many letters `query` has, spaces aside.
pub(super) fn letters(query: &str) -> usize {
    query.chars().filter(|c| !c.is_whitespace()).count()
}

/// A person as the picker shows them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Known {
    pub id: PersonId,
    pub name: String,
    /// Their own name where they go by a nickname here (empty: `name` is
    /// it): it finds them too.
    pub own_name: String,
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
    /// The search on its way: its command, its words, and when it went.
    on_its_way: Option<(CommandId, String, Moment)>,
    /// The words last searched for that failed, and when.
    failed: Option<(String, Moment)>,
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
        let failed = self.failed(&query, now);
        if !failed {
            self.failed = None;
        }
        let known = self.found(&query).1 || self.answered_for(&query) || failed;
        if known || self.on_its_way.is_some() {
            return None;
        }
        Some(MemberQuery {
            query,
            limit: PAGE,
            ..MemberQuery::everyone(workspace)
        })
    }

    /// The search [`Self::typed`] gave for `query` went as command `id` at
    /// `now`.
    pub fn sent(&mut self, id: CommandId, query: &str, now: Moment) {
        self.on_its_way = Some((id, asked(query), now));
    }

    /// The server answered command `id` at `now`; false if it wasn't the
    /// search on its way. What was typed meanwhile is asked then
    /// ([`Self::typed`]).
    pub fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) -> bool {
        let Some((_, query, _)) = self.on_its_way.take_if(|(going, ..)| *going == id) else {
            return false;
        };
        let Ok(Reply::Directory(DirectoryReply::Members(page))) = result else {
            self.failed = Some((query, now));
            return true;
        };
        let members: Vec<Known> = page
            .members
            .iter()
            .map(|m| {
                let mut names = [&m.nickname, &m.display_name, &m.username]
                    .into_iter()
                    .filter(|n| !n.trim().is_empty());
                let nicknamed = !m.nickname.trim().is_empty();
                Known {
                    id: m.person,
                    name: names.next().cloned().unwrap_or_default(),
                    own_name: if nicknamed {
                        m.display_name.clone()
                    } else {
                        String::new()
                    },
                    username: m.username.clone(),
                }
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

    /// A new connection: what was on its way may never be answered.
    pub fn reconnected(&mut self) {
        self.on_its_way = None;
        self.failed = None;
    }

    /// Whether the answer to `query` itself is here.
    #[must_use]
    pub fn answered_for(&self, query: &str) -> bool {
        let query = asked(query);
        self.answers.iter().any(|a| a.query == query)
    }

    /// Whether searching for `query` failed, or can't be asked yet at `now`
    /// because the last search did ([`REST`]).
    #[must_use]
    pub fn failed(&self, query: &str, now: Moment) -> bool {
        self.failed.as_ref().is_some_and(|(failed, at)| {
            *failed == asked(query) || now.saturating_duration_since(*at) < REST
        })
    }

    /// Whether the answer to `query` is still to come at `now`: a search is
    /// on its way (what is typed is asked as it is answered), or goes as the
    /// typing pauses (`pausing`: that pause is running). Not once one has
    /// been on its way for [`HELD_MOST`].
    #[must_use]
    pub fn searching(&self, query: &str, pausing: bool, now: Moment) -> bool {
        let slow = |at: Moment| now.saturating_duration_since(at) >= HELD_MOST;
        let coming = (self.on_its_way.as_ref()).map_or(pausing, |(_, _, at)| !slow(*at));
        coming && !(self.found(query).1 || self.answered_for(query) || self.failed(query, now))
    }

    /// The members found that may match `query`, and whether they are all
    /// there are (an answer that held every match of `query`, or of less).
    #[must_use]
    pub fn found(&self, query: &str) -> (Vec<&Known>, bool) {
        let query = asked(query);
        let whole = self.answers.iter().rev().find(|a| {
            let further = letters(&a.query) >= INSIDE_FROM || a.query.is_empty();
            a.whole && (a.query == query || (further && query.starts_with(&a.query)))
        });
        if let Some(whole) = whole {
            return (whole.members.iter().collect(), true);
        }
        let mut seen = std::collections::BTreeSet::new();
        let all = self.answers.iter().rev().flat_map(|a| &a.members);
        (all.filter(|m| seen.insert(m.id)).collect(), false)
    }
}
