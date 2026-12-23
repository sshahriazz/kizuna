//! The people picker's state (docs/04 §9.11 "new DM or group DM picker";
//! owner D8: one shared picker): who is chosen, what the field asks, the
//! people found, and the keyboard's place among them, for a new message, a
//! group DM's people, a private channel's, and a new private channel's
//! first ones ([`PickerMode`]). Plain Rust the drawing drives; it sends
//! nothing itself.
//!
//! - Typing asks the server for people ([`Picker::set_query`] says what
//!   to search, once the typing pauses); only the latest query's answer
//!   shows, and the people found before stay until it comes.
//! - ↑ ↓ move the keyboard's place in the list box; Enter chooses (or
//!   drops) the person there ([`Picker::toggle_current`]); Backspace in the
//!   empty field drops the last chosen ([`Picker::remove_last`]).
//! - At most as many as the mode takes ([`Picker::room`]).
//! - You, and those already in it, are never offered; for a channel, nobody
//!   but the workspace's members ([`Picker::search`]).
//! - Adding to a channel goes person by person: those it took are in it
//!   ([`Picker::added`]), those it refused stay chosen, each with why
//!   ([`Picker::refused`]).

use kizuna_client_core::backend::conversation::limits::{
    BAD_PRIVATE_MEMBERS, GROUP_DM_PEOPLE_MAX, PRIVATE_MEMBERS_MAX, TOO_MANY_PEOPLE,
};
use kizuna_client_core::backend::directory::limits::MEMBERS_PAGE_MAX;
use kizuna_client_core::backend::people::{PEOPLE_MAX, people_query};
use kizuna_client_core::backend::{ChannelId, Member, MemberQuery, PersonId, WorkspaceId};
use kizuna_client_engine::{DirectoryIntent, IdentityIntent, Intent};

use super::members::member_name;

/// The new message picker's title.
const NEW_MESSAGE: &str = crate::dms::NEW_MESSAGE;
/// Adding to a group's or a channel's title and its button. Not in docs/04
/// yet.
pub const ADD_PEOPLE: &str = "Add people";
/// The new message picker's button. Not in docs/04 yet.
pub const GO: &str = "Go";
/// Adding's button. Not in docs/04 yet.
pub const ADD: &str = "Add";
/// The field's label. Not in docs/04 yet.
pub const TO: &str = "To";
/// The field's placeholder. Not in docs/04 yet.
pub const FIND_PEOPLE: &str = "Find people by name";
/// The list box's label, and the field's for a channel's people. Not in
/// docs/04 yet.
pub const PEOPLE: &str = "People";
/// A search waited on the server (docs/04 §9.11 "Search field").
pub const SEARCHING: &str = "Searching…";
/// A search found nobody. Not in docs/04 yet.
pub const NOBODY_FOUND: &str = "No one found";
/// Everyone a search answered with is in it already, and more have the name.
/// Not in docs/04 yet.
pub const TYPE_MORE: &str = "Type more of the name to find them.";
/// After the first few refused: how many more there are. Not in docs/04 yet.
#[must_use]
pub fn more_refused(more: usize) -> String {
    format!("{more} more couldn't be added.")
}
/// What being added gives, above the field. Not in docs/04 yet.
pub const READ_THE_PAST: &str = "They can read everything already said here.";
/// The most people one "Add people" adds to a channel (they go one at a
/// time, and the server takes a burst of 20).
pub const ADD_AT_ONCE_MAX: usize = 20;
/// More than that chosen.
pub const TOO_MANY_AT_ONCE: &str = "Add up to 20 people at a time.";

/// What the picker makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerMode {
    /// A DM, or a group with everyone chosen (opened if it exists).
    New,
    /// More people in group `channel`, which has `already` besides you.
    AddTo {
        channel: ChannelId,
        already: Vec<PersonId>,
    },
    /// More people in private channel `channel` of `workspace`, among its
    /// members; `already` are in it.
    ToChannel {
        workspace: WorkspaceId,
        channel: ChannelId,
        already: Vec<PersonId>,
    },
    /// The first people of a private channel being made in `workspace`.
    FirstIn { workspace: WorkspaceId },
}

/// A person offered or chosen, with their name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Picked {
    pub id: PersonId,
    pub name: String,
}

/// The picker's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    mode: PickerMode,
    me: Option<PersonId>,
    chosen: Vec<Picked>,
    /// The field's text, trimmed, as searched.
    query: String,
    /// The people the latest query found (you and the group's left out).
    found: Vec<Picked>,
    /// The keyboard's place in `found`.
    current: Option<usize>,
    /// More have the name than the latest answer held.
    more: bool,
    /// The latest query is on its way.
    searching: bool,
    /// What to say under the field (the server's words, or the query's
    /// rule), if anything.
    problem: Option<String>,
    /// Those chosen that couldn't be added, with why.
    refused: Vec<(PersonId, String)>,
}

impl Picker {
    /// A picker for `mode`; `me` is never offered.
    #[must_use]
    pub fn new(mode: PickerMode, me: Option<PersonId>) -> Self {
        Self {
            mode,
            me,
            chosen: Vec::new(),
            query: String::new(),
            found: Vec::new(),
            current: None,
            more: false,
            searching: false,
            problem: None,
            refused: Vec::new(),
        }
    }

    /// Starts with `people` chosen (a 1:1 DM's person, when making a group
    /// from it).
    #[must_use]
    pub fn with_chosen(mut self, people: Vec<Picked>) -> Self {
        for person in people {
            if self.offered(person.id) && !self.is_chosen(person.id) {
                self.chosen.push(person);
            }
        }
        self
    }

    #[must_use]
    pub const fn mode(&self) -> &PickerMode {
        &self.mode
    }

    /// The dialog's title.
    #[must_use]
    pub const fn title(&self) -> &'static str {
        match self.mode {
            PickerMode::New => NEW_MESSAGE,
            PickerMode::AddTo { .. }
            | PickerMode::ToChannel { .. }
            | PickerMode::FirstIn { .. } => ADD_PEOPLE,
        }
    }

    /// The primary button's label.
    #[must_use]
    pub const fn submit_label(&self) -> &'static str {
        match self.mode {
            PickerMode::New => GO,
            PickerMode::AddTo { .. }
            | PickerMode::ToChannel { .. }
            | PickerMode::FirstIn { .. } => ADD,
        }
    }

    /// The field's label.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self.mode {
            PickerMode::New | PickerMode::AddTo { .. } => TO,
            PickerMode::ToChannel { .. } | PickerMode::FirstIn { .. } => PEOPLE,
        }
    }

    /// What those added get, where they join what was said before: a group
    /// (a private channel's dialog has its own words). A new message
    /// starts with nothing said.
    #[must_use]
    pub const fn notice(&self) -> Option<&'static str> {
        match self.mode {
            PickerMode::AddTo { .. } => Some(READ_THE_PAST),
            PickerMode::New | PickerMode::ToChannel { .. } | PickerMode::FirstIn { .. } => None,
        }
    }

    /// What to ask the server for `query`: for a channel, the members of its
    /// workspace by name (the member list's own search: nobody else is
    /// found, and nobody else's name uses up the answer), with room in the
    /// answer for those in it already; else everyone on the server.
    #[must_use]
    pub fn search(&self, query: String) -> Intent {
        let (workspace, already) = match &self.mode {
            PickerMode::New | PickerMode::AddTo { .. } => {
                return Intent::Identity(IdentityIntent::SearchPeople {
                    query,
                    workspace: None,
                    limit: PEOPLE_MAX,
                });
            }
            PickerMode::ToChannel {
                workspace, already, ..
            } => (*workspace, already.len()),
            PickerMode::FirstIn { workspace } => (*workspace, 0),
        };
        // You may be among them too. The server takes at most its page.
        let left_out = u32::try_from(already).unwrap_or(u32::MAX).saturating_add(1);
        let limit = PEOPLE_MAX.saturating_add(left_out).min(MEMBERS_PAGE_MAX);
        Intent::Directory(DirectoryIntent::FetchMembers {
            query: MemberQuery {
                query,
                limit,
                ..MemberQuery::everyone(workspace)
            },
        })
    }

    /// Those chosen, in the order chosen.
    #[must_use]
    pub fn chosen(&self) -> &[Picked] {
        &self.chosen
    }

    /// Their ids, for the intent.
    #[must_use]
    pub fn chosen_ids(&self) -> Vec<PersonId> {
        self.chosen.iter().map(|p| p.id).collect()
    }

    #[must_use]
    pub fn is_chosen(&self, person: PersonId) -> bool {
        self.chosen.iter().any(|p| p.id == person)
    }

    /// Someone is chosen: the button may be pressed.
    #[must_use]
    pub fn ready(&self) -> bool {
        !self.chosen.is_empty()
    }

    /// How many more may be chosen.
    #[must_use]
    pub fn room(&self) -> usize {
        let most = match &self.mode {
            // You count too.
            PickerMode::New => GROUP_DM_PEOPLE_MAX.saturating_sub(1),
            PickerMode::AddTo { already, .. } => GROUP_DM_PEOPLE_MAX
                .saturating_sub(1)
                .saturating_sub(already.len()),
            PickerMode::ToChannel { .. } => ADD_AT_ONCE_MAX,
            PickerMode::FirstIn { .. } => PRIVATE_MEMBERS_MAX,
        };
        most.saturating_sub(self.chosen.len())
    }

    /// Why no more may be chosen.
    const fn full(&self) -> &'static str {
        match self.mode {
            PickerMode::New | PickerMode::AddTo { .. } => TOO_MANY_PEOPLE,
            PickerMode::ToChannel { .. } => TOO_MANY_AT_ONCE,
            PickerMode::FirstIn { .. } => BAD_PRIVATE_MEMBERS,
        }
    }

    /// The people found, in the server's order.
    #[must_use]
    pub fn found(&self) -> &[Picked] {
        &self.found
    }

    /// The keyboard's place in [`Picker::found`].
    #[must_use]
    pub const fn current(&self) -> Option<usize> {
        self.current
    }

    /// The field's text as searched.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Whether a search for the query waits on the server.
    #[must_use]
    pub const fn is_searching(&self) -> bool {
        self.searching
    }

    /// The line under the field: searching, nobody found, the query's
    /// rule, or why it failed.
    #[must_use]
    pub fn status(&self) -> Option<String> {
        if let Some(problem) = &self.problem {
            return Some(problem.clone());
        }
        if self.searching {
            // The people found before stay meanwhile: they say enough.
            return self.found.is_empty().then(|| SEARCHING.to_owned());
        }
        let nobody = if self.more { TYPE_MORE } else { NOBODY_FOUND };
        (!self.query.is_empty() && self.found.is_empty()).then(|| nobody.to_owned())
    }

    /// The field now says `text`: the query to search for, if it is one
    /// (else the results go, and the rule shows once something is typed).
    /// The people found before stay until its answer comes, with the
    /// keyboard's place off them: Enter never chooses from another search.
    pub fn set_query(&mut self, text: &str) -> Option<String> {
        let trimmed = text.trim();
        if trimmed == self.query {
            return None;
        }
        self.query = trimmed.to_owned();
        self.current = None;
        self.more = false;
        self.searching = false;
        self.problem = None;
        if trimmed.is_empty() {
            self.found.clear();
            return None;
        }
        match people_query(trimmed) {
            Ok(query) => {
                self.searching = true;
                Some(query.to_owned())
            }
            Err(rule) => {
                self.found.clear();
                self.problem = Some(rule.to_owned());
                None
            }
        }
    }

    /// The server found `people` for `query`; true if shown (it is the
    /// latest query's answer).
    pub fn searched(&mut self, query: &str, people: Vec<Picked>) -> bool {
        if !self.searching || people_query(&self.query).ok() != Some(query) {
            return false;
        }
        self.searching = false;
        self.found = people.into_iter().filter(|p| self.offered(p.id)).collect();
        self.current = (!self.found.is_empty()).then_some(0);
        true
    }

    /// [`Picker::searched`] by [`DirectoryIntent::FetchMembers`]: `members`
    /// of the `total` who match.
    pub fn members_found(&mut self, query: &str, members: &[Member], total: u32) -> bool {
        let found = members.iter().map(|m| Picked {
            id: m.person,
            name: member_name(m),
        });
        let shown = self.searched(query, found.collect());
        if shown {
            self.found.truncate(PEOPLE_MAX as usize);
            self.more = usize::try_from(total).is_ok_and(|total| total > members.len());
        }
        shown
    }

    /// The search for `query` failed with `why`; true if shown.
    pub fn search_failed(&mut self, query: &str, why: &str) -> bool {
        if !self.searching || people_query(&self.query).ok() != Some(query) {
            return false;
        }
        self.searching = false;
        self.found.clear();
        self.problem = Some(why.to_owned());
        true
    }

    /// Moves the keyboard's place by `delta` rows (↑ ↓), stopping at the
    /// ends; true if it moved.
    pub fn move_by(&mut self, delta: isize) -> bool {
        let Some(last) = self.found.len().checked_sub(1) else {
            return false;
        };
        let at = self.current.unwrap_or(0);
        let to = at.saturating_add_signed(delta).min(last);
        let moved = self.current != Some(to);
        self.current = Some(to);
        moved
    }

    /// Puts the keyboard's place on row `index` (the pointer's).
    pub fn set_current(&mut self, index: usize) {
        if index < self.found.len() {
            self.current = Some(index);
        }
    }

    /// Chooses the person at the keyboard's place, or drops them if
    /// chosen.
    ///
    /// # Errors
    /// No room for another (the mode's words).
    pub fn toggle_current(&mut self) -> Result<bool, &'static str> {
        match self.current {
            Some(index) => self.toggle(index),
            None => Ok(false),
        }
    }

    /// Chooses the person found at `index`, or drops them if chosen; true
    /// if anything changed.
    ///
    /// # Errors
    /// No room for another (the mode's words).
    pub fn toggle(&mut self, index: usize) -> Result<bool, &'static str> {
        let Some(person) = self.found.get(index).cloned() else {
            return Ok(false);
        };
        self.current = Some(index);
        if self.remove(person.id) {
            return Ok(true);
        }
        if self.room() == 0 {
            return Err(self.full());
        }
        self.chosen.push(person);
        self.problem = None;
        Ok(true)
    }

    /// Drops `person` from those chosen; true if they were.
    pub fn remove(&mut self, person: PersonId) -> bool {
        let before = self.chosen.len();
        self.chosen.retain(|p| p.id != person);
        self.refused.retain(|(p, _)| *p != person);
        self.chosen.len() != before
    }

    /// Backspace in the empty field: drops the last chosen; true if one
    /// was.
    pub fn remove_last(&mut self) -> bool {
        match self.chosen.last().map(|p| p.id) {
            Some(last) => self.remove(last),
            None => false,
        }
    }

    /// `person` was added: no longer chosen, and in it from now on.
    pub fn added(&mut self, person: PersonId) {
        self.remove(person);
        self.found.retain(|p| p.id != person);
        self.current = self.current.filter(|&at| at < self.found.len());
        if let PickerMode::AddTo { already, .. } | PickerMode::ToChannel { already, .. } =
            &mut self.mode
        {
            already.push(person);
        }
    }

    /// `person` couldn't be added, and why: they stay chosen, to drop or
    /// try again.
    pub fn refused(&mut self, person: PersonId, why: &str) {
        self.refused.retain(|(p, _)| *p != person);
        self.refused.push((person, why.to_owned()));
    }

    /// Adding goes again: what was refused before may not be now.
    pub fn try_again(&mut self) {
        self.refused.clear();
    }

    /// "Mei Chen: Only members of the workspace can be added.", for each
    /// of those chosen that was refused.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        self.chosen
            .iter()
            .filter_map(|p| {
                let (_, why) = self.refused.iter().find(|(id, _)| *id == p.id)?;
                Some(format!("{}: {why}", p.name))
            })
            .collect()
    }

    /// `person` may be offered: not you, and not in the group already.
    fn offered(&self, person: PersonId) -> bool {
        if Some(person) == self.me {
            return false;
        }
        match &self.mode {
            PickerMode::New | PickerMode::FirstIn { .. } => true,
            PickerMode::AddTo { already, .. } | PickerMode::ToChannel { already, .. } => {
                !already.contains(&person)
            }
        }
    }
}
