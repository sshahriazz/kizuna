//! What the person changed on Overview and hasn't saved (the sample's `Overview::draft`): the
//! name and description as typed, the default channel, icon colour and listing as chosen. Save
//! sends what differs from the workspace as it is ([`OverviewDraft::change`]), all together;
//! nothing differing, there is nothing to save ([`OverviewDraft::dirty`]). What is wrong is
//! said under the field before anything is sent ([`OverviewDraft::problem`]): an empty name in
//! the sample's words, the rest in the contract's.

use kizuna_client_core::backend::{WorkspaceCategory, WorkspaceChange, WorkspaceVisibility};

use super::overview::OverviewModel;
use super::words as w;

/// The settings as the page shows them now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewDraft {
    /// As typed (trimmed when sent).
    pub name: String,
    pub description: String,
    /// The default channel's place in [`OverviewModel::channels`].
    pub default_channel: Option<usize>,
    pub icon_colour: Option<u32>,
    /// A community's: public (listed) or private.
    pub public: bool,
    pub category: WorkspaceCategory,
    pub language: String,
}

/// Which field a problem is under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Description,
}

impl OverviewDraft {
    /// The workspace as it is: nothing changed.
    #[must_use]
    pub fn of(model: &OverviewModel) -> Self {
        let listing = model.listing.as_ref();
        Self {
            name: model.name.clone(),
            description: model.description.clone(),
            default_channel: model.default_channel,
            icon_colour: model.icon_colour,
            public: listing.is_some_and(|l| l.public),
            category: listing.map_or(WorkspaceCategory::Unspecified, |l| l.category),
            language: listing.map(|l| l.language.clone()).unwrap_or_default(),
        }
    }

    /// The change Save sends: what differs from `model`, the rest left out.
    #[must_use]
    pub fn change(&self, model: &OverviewModel) -> WorkspaceChange {
        let was = Self::of(model);
        let mut change = WorkspaceChange::of(model.workspace);
        let name = self.name.trim();
        if name != was.name {
            change.name = Some(name.to_owned());
        }
        let description = self.description.trim();
        if description != was.description {
            change.description = Some(description.to_owned());
        }
        if self.default_channel != was.default_channel {
            change.default_channel = self
                .default_channel
                .and_then(|i| model.channels.get(i))
                .map(|c| c.id);
        }
        if self.icon_colour != was.icon_colour {
            change.icon_colour = Some(self.icon_colour);
        }
        if model.listing.is_some() {
            if self.public != was.public {
                change.visibility = Some(if self.public {
                    WorkspaceVisibility::Public
                } else {
                    WorkspaceVisibility::Private
                });
            }
            if self.category != was.category {
                change.category = Some(self.category);
            }
            if self.language != was.language {
                change.language = Some(self.language.clone());
            }
        }
        change
    }

    /// Whether there is something to save.
    #[must_use]
    pub fn dirty(&self, model: &OverviewModel) -> bool {
        self.change(model) != WorkspaceChange::of(model.workspace)
    }

    /// What is wrong, under which field, before anything is sent.
    #[must_use]
    pub fn problem(&self, model: &OverviewModel) -> Option<(Field, &'static str)> {
        if self.name.trim().is_empty() {
            return Some((Field::Name, w::NAME_EMPTY));
        }
        let change = self.change(model);
        let mut name = WorkspaceChange::of(model.workspace);
        name.name = change.name.clone();
        if let Err(why) = name.check() {
            return Some((Field::Name, why));
        }
        let mut description = WorkspaceChange::of(model.workspace);
        description.description = change.description;
        if let Err(why) = description.check() {
            return Some((Field::Description, why));
        }
        None
    }
}
