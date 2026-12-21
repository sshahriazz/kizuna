//! The invite dialog's people search (docs/04 §9.9 "Dialogs in v2: invite
//! people (… a people search …)"; catalog slice 4.7): find people on the
//! server by name or @username, choose some (each shows as a removable
//! chip), and send each a personal invite. Like the link, this is the
//! dialog's own state, driven by the host with intents and replies.
//!
//! - A search goes once the query has 2 to 64 characters; only the latest
//!   search's answer shows. People in the workspace already, or invited
//!   already, are listed but can't be chosen.
//! - "Send invites" with nobody chosen says what to do instead of sending;
//!   the answer is summed up in words ("Invite sent", §12.1).

use kizuna_client_core::backend::people::{BAD_QUERY, PEOPLE_QUERY_MIN};
use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, IdentityReply, InvitesSent, PersonId, Reply,
    WorkspaceId, people_query,
};
use kizuna_client_engine::{DirectoryIntent, IdentityIntent, Intent, Outcome};

use super::failure::{Failure, sent};

/// The search field (v1's invite modal). Not in docs/04 yet.
pub const SEARCH: &str = "Invite by username";
/// Its placeholder. Not in docs/04 yet.
pub const PLACEHOLDER: &str = "Type a name or @username";
/// The results' list. Not in docs/04 yet (v1's).
pub const RESULTS: &str = "People on this server";
/// The chosen people's group. Not in docs/04 yet.
pub const CHOSEN: &str = "People to invite";
/// The dialog's primary action (v1's).
pub const SEND: &str = "Send invites";
/// A result that can't be chosen, and why. Not in docs/04 yet.
pub const MEMBER: &str = "Already a member";
pub const INVITED: &str = "Invited already";
/// Nobody matched. Not in docs/04 yet.
pub const NOBODY: &str = "Nobody on this server matches.";
/// Under the field while a search is on its way (G131).
pub const SEARCHING: &str = "Searching…";
/// The same once it has waited `delay-pending`, and said then (G131; owner answer D14).
pub const STILL_LOOKING: &str = "Still looking…";
/// "Send invites" with nobody chosen. Not in docs/04 yet.
pub const CHOOSE_FIRST: &str = "Choose someone to invite first, or share the link.";
/// Success (§12.1 "Invite sent").
pub const SENT_ONE: &str = "Invite sent";
/// Not in docs/04 yet.
pub const SENT_MANY: &str = "Invites sent";

/// How many people one search lists.
pub const LIMIT: u32 = 8;

/// A person the search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: PersonId,
    /// Their name ([`kizuna_client_core::backend::Profile::name`]).
    pub name: String,
    /// "@ada", or "@ada · Already a member".
    pub detail: String,
    /// In the workspace or invited already: listed, not choosable.
    pub disabled: bool,
}

/// What an answer changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answered {
    /// New results (or the search failed).
    Results,
    /// The invites went: the summary to announce.
    Sent(String),
    /// Sending failed: the words stay in the dialog.
    NotSent,
}

/// The search, the chosen people and what is on its way.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InvitePeople {
    workspace: Option<WorkspaceId>,
    searching: Option<CommandId>,
    /// The search on its way has waited `delay-pending`.
    slow: bool,
    results: Vec<Found>,
    /// The last search found nobody.
    nobody: bool,
    chosen: Vec<(PersonId, String)>,
    sending: Option<CommandId>,
    /// Under the search field: a query too long, a search failed, nobody
    /// chosen, or sending failed.
    pub error: Option<Failure>,
}

impl InvitePeople {
    #[must_use]
    pub fn new(workspace: WorkspaceId) -> Self {
        Self {
            workspace: Some(workspace),
            ..Self::default()
        }
    }

    /// The query is `raw` now: the search to send, if it is long enough
    /// (shorter clears the results; longer says so).
    pub fn search(&mut self, raw: &str) -> Option<Intent> {
        self.error = None;
        self.nobody = false;
        let short = raw.trim().trim_start_matches('@').chars().count() < PEOPLE_QUERY_MIN;
        match people_query(raw) {
            Ok(query) => Some(Intent::Identity(IdentityIntent::SearchPeople {
                query: query.to_owned(),
                workspace: self.workspace,
                limit: LIMIT,
            })),
            Err(why) => {
                self.searching = None;
                self.slow = false;
                self.results.clear();
                if !short {
                    self.error = Some(Failure::invalid(why));
                }
                None
            }
        }
    }

    /// The search went (or was refused).
    pub fn sent_search(&mut self, outcome: &Outcome) {
        self.slow = false;
        match sent(outcome) {
            Ok(id) => self.searching = id,
            Err(failure) => self.error = Some(failure),
        }
    }

    /// Result `index` chosen (pressed, or Enter in the list): added, unless
    /// it can't be or is already.
    pub fn choose(&mut self, index: usize) -> bool {
        let Some(found) = self.results.get(index).filter(|f| !f.disabled) else {
            return false;
        };
        if self.chosen.iter().any(|(id, _)| *id == found.id) {
            return false;
        }
        self.chosen.push((found.id, found.name.clone()));
        self.error = None;
        true
    }

    /// `person`'s chip pressed: not invited after all.
    pub fn remove(&mut self, person: PersonId) {
        self.chosen.retain(|(id, _)| *id != person);
    }

    /// "Send invites": the intent, or why not.
    pub fn send(&mut self) -> Option<Intent> {
        let (Some(workspace), false) = (self.workspace, self.chosen.is_empty()) else {
            self.error = Some(Failure::invalid(CHOOSE_FIRST));
            return None;
        };
        Some(Intent::Directory(DirectoryIntent::InviteMembers {
            workspace,
            people: self.chosen.iter().map(|(id, _)| *id).collect(),
        }))
    }

    /// The invites went (or were refused).
    pub fn sent_invites(&mut self, outcome: &Outcome) {
        match sent(outcome) {
            Ok(id) => self.sending = id,
            Err(failure) => self.error = Some(failure),
        }
    }

    /// Whether command `id` is one this waits for.
    #[must_use]
    pub fn waits_for(&self, id: CommandId) -> bool {
        self.searching == Some(id) || self.sending == Some(id)
    }

    /// Command `id` was answered `result`.
    pub fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<Answered> {
        if self.searching == Some(id) {
            self.searching = None;
            self.slow = false;
            match result {
                Ok(Reply::Identity(IdentityReply::People(people))) => {
                    self.results = people
                        .iter()
                        .map(|p| {
                            let handle = format!("@{}", p.profile.username);
                            let why = (p.member, p.invited);
                            let detail = match why {
                                (true, _) => format!("{handle} · {MEMBER}"),
                                (false, true) => format!("{handle} · {INVITED}"),
                                (false, false) => handle,
                            };
                            Found {
                                id: p.profile.id,
                                name: p.profile.name(),
                                detail,
                                disabled: p.member || p.invited,
                            }
                        })
                        .collect();
                    self.nobody = self.results.is_empty();
                }
                Ok(_) => {}
                Err(error) => self.error = Some(Failure::of(error)),
            }
            return Some(Answered::Results);
        }
        if self.sending != Some(id) {
            return None;
        }
        self.sending = None;
        match result {
            Ok(Reply::Directory(DirectoryReply::InvitesSent(answer))) => {
                let summary = summary(answer, |id| self.name(id));
                self.chosen.clear();
                Some(Answered::Sent(summary))
            }
            Ok(_) => Some(Answered::Sent(SENT_MANY.to_owned())),
            Err(error) => {
                self.error = Some(Failure::of(error));
                Some(Answered::NotSent)
            }
        }
    }

    fn name(&self, person: PersonId) -> String {
        self.chosen
            .iter()
            .find(|(id, _)| *id == person)
            .map_or_else(
                || kizuna_client_core::backend::SOMEONE.to_owned(),
                |(_, n)| n.clone(),
            )
    }

    /// The results of the latest search.
    #[must_use]
    pub fn results(&self) -> &[Found] {
        &self.results
    }

    /// The latest search found nobody: [`NOBODY`].
    #[must_use]
    pub const fn found_nobody(&self) -> bool {
        self.nobody
    }

    /// The people chosen, in the order they were.
    #[must_use]
    pub fn chosen(&self) -> &[(PersonId, String)] {
        &self.chosen
    }

    /// A search is on its way.
    #[must_use]
    pub const fn is_searching(&self) -> bool {
        self.searching.is_some()
    }

    /// The search on its way has waited `delay-pending`: [`STILL_LOOKING`] is said.
    pub fn went_slow(&mut self) {
        self.slow = self.searching.is_some();
    }

    /// The line under the field while a search is on its way: [`SEARCHING`], then
    /// [`STILL_LOOKING`] once it is slow.
    #[must_use]
    pub const fn search_status(&self) -> Option<&'static str> {
        match (self.searching.is_some(), self.slow) {
            (false, _) => None,
            (true, false) => Some(SEARCHING),
            (true, true) => Some(STILL_LOOKING),
        }
    }

    /// The invites are on their way.
    #[must_use]
    pub const fn is_sending(&self) -> bool {
        self.sending.is_some()
    }
}

/// The server's answer in words: "Invite sent", or who wasn't invited and
/// why ("Ada is already a member."). Not in docs/04 yet, beyond "Invite
/// sent".
#[must_use]
pub fn summary(answer: &InvitesSent, name: impl Fn(PersonId) -> String) -> String {
    let names = |ids: &[PersonId]| {
        ids.iter()
            .map(|id| name(*id))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut parts = Vec::new();
    match answer.invited.len() {
        0 => {}
        1 => parts.push(format!("{SENT_ONE}.")),
        _ => parts.push(format!("{SENT_MANY}.")),
    }
    let groups = [
        (&answer.members, "Already a member:"),
        (&answer.invited_before, "Invited already:"),
        (&answer.not_invited, "Couldn't invite:"),
    ];
    for (ids, words) in groups {
        if !ids.is_empty() {
            parts.push(format!("{words} {}.", names(ids)));
        }
    }
    if parts.is_empty() {
        return format!("{SENT_MANY}.");
    }
    parts.join(" ")
}

/// [`BAD_QUERY`], for the host's hint.
pub const QUERY_RULE: &str = BAD_QUERY;
