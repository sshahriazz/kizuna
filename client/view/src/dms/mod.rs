//! DMs and group DMs (S8; docs/04 §9.5 the rail's DM tile and the
//! sidebar's "Direct messages", §9.11 the DM list and the new-DM picker):
//! what each shows, as plain data.
//!
//! - [`DmListModel`] (`list`): the person's DMs and groups as rows, for the
//!   sidebar's section and the DM list screen (that one may show a
//!   search's results instead).
//! - [`DmBadgeModel`] (`badge`): the rail tile's count of unread DMs.
//! - [`DmHeaderModel`] (`header`): the open DM's header.
//! - [`Picker`] (`picker`): the new-DM picker's state (who is chosen, the
//!   people found, the keyboard's place), plain Rust the dialog drives.
//!
//! A DM is named after the person in it; a group by its name, else after
//! the people in it ([`group_title`]). Presence shows for the person in a
//! 1:1 DM only (a group shows two faces, §9.5): as the server last said,
//! so no clock is read (the server moves an ended do not disturb).
//!
//! **Words.** Each is a constant here, one place each. Those marked "Not
//! in docs/04 yet" were written for S8 and wait for the design pages.

mod badge;
mod header;
mod list;
mod picker;

#[cfg(test)]
mod tests;

use kizuna_client_core::backend::{Dm, PersonId, PresenceState};
use kizuna_client_engine::Engine;

pub use badge::DmBadgeModel;
pub use header::{DmHeaderArgs, DmHeaderModel, HEADER_FACES, HeaderDm};
pub use list::{DmListArgs, DmListModel, DmListState, DmRow, GROUP_FACES};
pub use picker::{
    ADD, ADD_PEOPLE, FIND_PEOPLE, GO, NOBODY_FOUND, PEOPLE, Picked, Picker, PickerMode, SEARCHING,
    TO,
};

/// The sidebar's section and the DM list's region (docs/04 §9.5).
pub const REGION: &str = "Direct messages";
/// The DM list screen's title and the rail tile's name.
pub const TITLE: &str = "Direct messages";
/// Opens the new-DM picker (docs/design/screen-inventory.md).
pub const NEW_MESSAGE: &str = "New message";
/// The first fetch is on its way. Not in docs/04 yet.
pub const LOADING: &str = "Loading direct messages…";
/// The first fetch failed: nothing to show. Not in docs/04 yet.
pub const LOAD_FAILED: &str = "Couldn't load direct messages";
/// A later fetch failed: the list shown is the one from before. Not in
/// docs/04 yet.
pub const REFRESH_FAILED: &str = "Couldn't refresh direct messages";
/// Loaded, and there is none. Not in docs/04 yet.
pub const EMPTY: &str = "No direct messages yet";
/// A search found none. Not in docs/04 yet.
pub const NONE_FOUND: &str = "No direct messages found";
/// The search field's label (docs/04 §9.11: the DM list's filter). Not
/// in docs/04 yet.
pub const SEARCH: &str = "Find a direct message";
/// Before a preview of your own message. Not in docs/04 yet.
pub const YOU: &str = "You";
/// A preview that can't be read (the channel's words for it).
pub const UNREADABLE: &str = crate::channel::words::UNREADABLE;

/// A face in a row, a stack or a header: whom, and their name (the kit
/// works out the initials and hue once from these).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DmFace {
    pub id: PersonId,
    pub name: String,
}

/// Someone's presence, as a DM shows it (the kit's presence, one to one).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DmPresence {
    Online,
    /// Away.
    Idle,
    DoNotDisturb,
    #[default]
    Offline,
}

impl DmPresence {
    /// As the server last said; not known: offline.
    fn of(engine: &Engine, person: PersonId) -> Self {
        match engine.presences().get(person).map(|p| p.state) {
            Some(PresenceState::Online) => Self::Online,
            Some(PresenceState::Idle) => Self::Idle,
            Some(PresenceState::Dnd) => Self::DoNotDisturb,
            _ => Self::Offline,
        }
    }

    /// The word for it on its own ("Away"), as the kit's presence says it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Online => "Online",
            Self::Idle => "Away",
            Self::DoNotDisturb => "Do not disturb",
            Self::Offline => "Offline",
        }
    }

    /// The word after a name ("Mei Chen, online", docs/04 §11.3).
    #[must_use]
    pub const fn spoken(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Idle => "away",
            Self::DoNotDisturb => "do not disturb",
            Self::Offline => "offline",
        }
    }
}

/// `person`'s face, named as the people store has them.
fn face(engine: &Engine, person: PersonId) -> DmFace {
    DmFace {
        id: person,
        name: engine.people().name(person),
    }
}

/// What a DM is called: the person in it; a group by its name, else
/// after the people in it ([`group_title`]).
#[must_use]
pub fn title(engine: &Engine, dm: &Dm) -> String {
    if dm.group {
        let names: Vec<String> = dm
            .participants
            .iter()
            .map(|p| engine.people().name(*p))
            .collect();
        group_title(&dm.name, &names)
    } else {
        // Nobody but you (none is made so): named as a group left alone.
        dm.participants
            .first()
            .map_or_else(|| YOU.to_owned(), |p| engine.people().name(*p))
    }
}

/// A group's title: its name, else the people in it, by name ("Mei Chen,
/// Priya Nair"; docs/02 §9.29: "the apps then name it after the others").
/// Nobody left in it but you: [`YOU`]. Not in docs/04 yet.
#[must_use]
pub fn group_title(name: &str, people: &[String]) -> String {
    let name = name.trim();
    if !name.is_empty() {
        return name.to_owned();
    }
    if people.is_empty() {
        return YOU.to_owned();
    }
    people.join(", ")
}

/// "1 mention", "3 mentions" (the kit's row words, so a DM row and a
/// channel row are heard alike).
fn mentions(n: u32) -> String {
    if n == 1 {
        "1 mention".to_owned()
    } else {
        format!("{n} mentions")
    }
}

/// "3 people" (you among them). Not in docs/04 yet.
#[must_use]
pub fn people_count(n: usize) -> String {
    if n == 1 {
        "1 person".to_owned()
    } else {
        format!("{n} people")
    }
}
