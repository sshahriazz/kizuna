//! The new-DM picker's state (docs/04 §9.11 "new DM or group DM picker":
//! a dialog, removable chips, a list box): who is chosen, what the field
//! asks, the people found, and the keyboard's place among them. Plain
//! Rust the dialog drives; it sends nothing itself.
//!
//! - Typing asks the server for people ([`Picker::set_query`] says what
//!   to search); only the latest query's answer shows.
//! - ↑ ↓ move the keyboard's place in the list box; Enter chooses (or
//!   drops) the person there ([`Picker::toggle_current`]); Backspace in the
//!   empty field drops the last chosen ([`Picker::remove_last`]).
//! - At most a group's people with you ([`GROUP_DM_PEOPLE_MAX`]), the
//!   group's own counted when adding to one.
//! - You, and those already in the group, are never offered.

use kizuna_client_core::backend::conversation::limits::{GROUP_DM_PEOPLE_MAX, TOO_MANY_PEOPLE};
use kizuna_client_core::backend::people::people_query;
use kizuna_client_core::backend::{ChannelId, PersonId};

use super::NEW_MESSAGE;

/// Adding to a group's title and its button. Not in docs/04 yet.
pub const ADD_PEOPLE: &str = "Add people";
/// The new message picker's button. Not in docs/04 yet.
pub const GO: &str = "Go";
/// Adding's button. Not in docs/04 yet.
pub const ADD: &str = "Add";
/// The field's label. Not in docs/04 yet.
pub const TO: &str = "To";
/// The field's placeholder. Not in docs/04 yet.
pub const FIND_PEOPLE: &str = "Find people by name";
/// The list box's label. Not in docs/04 yet.
pub const PEOPLE: &str = "People";
/// A search waited on the server (docs/04 §9.11 "Search field").
pub const SEARCHING: &str = "Searching…";
/// A search found nobody. Not in docs/04 yet.
pub const NOBODY_FOUND: &str = "No one found";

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
    /// The latest query is on its way.
    searching: bool,
    /// What to say under the field (the server's words, or the query's
    /// rule), if anything.
    problem: Option<String>,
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
            searching: false,
            problem: None,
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
            PickerMode::AddTo { .. } => ADD_PEOPLE,
        }
    }

    /// The primary button's label.
    #[must_use]
    pub const fn submit_label(&self) -> &'static str {
        match self.mode {
            PickerMode::New => GO,
            PickerMode::AddTo { .. } => ADD,
        }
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
        let already = match &self.mode {
            PickerMode::New => 0,
            PickerMode::AddTo { already, .. } => already.len(),
        };
        // You count too.
        GROUP_DM_PEOPLE_MAX
            .saturating_sub(1)
            .saturating_sub(already)
            .saturating_sub(self.chosen.len())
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
            return Some(SEARCHING.to_owned());
        }
        (!self.query.is_empty() && self.found.is_empty()).then(|| NOBODY_FOUND.to_owned())
    }

    /// The field now says `text`: the query to search for, if it is one
    /// (else the results go, and the rule shows once something is typed).
    pub fn set_query(&mut self, text: &str) -> Option<String> {
        let trimmed = text.trim();
        if trimmed == self.query {
            return None;
        }
        self.query = trimmed.to_owned();
        self.found.clear();
        self.current = None;
        self.searching = false;
        self.problem = None;
        if trimmed.is_empty() {
            return None;
        }
        match people_query(trimmed) {
            Ok(query) => {
                self.searching = true;
                Some(query.to_owned())
            }
            Err(rule) => {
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

    /// The search for `query` failed with `why`; true if shown.
    pub fn search_failed(&mut self, query: &str, why: &str) -> bool {
        if !self.searching || people_query(&self.query).ok() != Some(query) {
            return false;
        }
        self.searching = false;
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
    /// No room for another ([`TOO_MANY_PEOPLE`]).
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
    /// No room for another ([`TOO_MANY_PEOPLE`]).
    pub fn toggle(&mut self, index: usize) -> Result<bool, &'static str> {
        let Some(person) = self.found.get(index).cloned() else {
            return Ok(false);
        };
        self.current = Some(index);
        if self.remove(person.id) {
            return Ok(true);
        }
        if self.room() == 0 {
            return Err(TOO_MANY_PEOPLE);
        }
        self.chosen.push(person);
        self.problem = None;
        Ok(true)
    }

    /// Drops `person` from those chosen; true if they were.
    pub fn remove(&mut self, person: PersonId) -> bool {
        let before = self.chosen.len();
        self.chosen.retain(|p| p.id != person);
        self.chosen.len() != before
    }

    /// Backspace in the empty field: drops the last chosen; true if one
    /// was.
    pub fn remove_last(&mut self) -> bool {
        self.chosen.pop().is_some()
    }

    /// `person` may be offered: not you, and not in the group already.
    fn offered(&self, person: PersonId) -> bool {
        if Some(person) == self.me {
            return false;
        }
        match &self.mode {
            PickerMode::New => true,
            PickerMode::AddTo { already, .. } => !already.contains(&person),
        }
    }
}
