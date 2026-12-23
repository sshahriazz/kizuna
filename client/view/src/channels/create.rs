//! The create dialog's checks and choices (slice 5.1; the sample's "Create
//! a channel": tabs Channel and Category, the name with its rules, the
//! type, the category, Private). Plain functions over the workspace's list,
//! called as the person types: the rules the server keeps, said before it
//! is asked (it still answers: a name another device just took).
//!
//! In a team (its list holds only the channels you joined) a name taken
//! by a channel you aren't in is the server's to say.

use kizuna_client_core::backend::channels::{
    CHANNEL_NAME_MAX, KIND_NOT_YET, NO_CATEGORIES, NO_CHANNELS, category_name, category_taken,
    channel_name, channel_taken,
};
use kizuna_client_core::backend::{CategoryId, ChannelKind, WorkspaceChannels};

use super::words::{
    ANNOUNCEMENT_ABOUT, ANNOUNCEMENT_PRIVATE, FORUM_ABOUT, RULE_CHARACTERS, RULE_FREE, RULE_LENGTH,
    TEXT_ABOUT,
};

/// The name typed so far, against the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameCheck {
    /// Each rule and whether the name keeps it (the sample's checklist).
    pub rules: [(&'static str, bool); 3],
    /// The name as it would be sent, if it keeps every rule.
    pub name: Option<String>,
    /// What to say under the field (after a Create, or once typed).
    pub error: Option<String>,
}

/// `raw` as a channel name in `list` (if loaded).
#[must_use]
pub fn check_channel(raw: &str, list: Option<&WorkspaceChannels>) -> NameCheck {
    let trimmed = raw.trim();
    let characters = !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    let length = trimmed.chars().count() <= CHANNEL_NAME_MAX;
    let taken = list.is_some_and(|l| l.channel_named(trimmed).is_some());
    let rules = [
        (RULE_CHARACTERS, characters),
        (RULE_LENGTH, length && !trimmed.is_empty()),
        (RULE_FREE, !taken && !trimmed.is_empty()),
    ];
    let (name, error) = match channel_name(raw) {
        Ok(_) if taken => (None, Some(channel_taken(trimmed))),
        Ok(name) => (Some(name), None),
        Err(why) => (None, Some(why.to_owned())),
    };
    NameCheck { rules, name, error }
}

/// `raw` as a category name in `list`: the name to send, or why not.
///
/// # Errors
/// The rule broken, or the category of that name already there.
pub fn check_category(raw: &str, list: Option<&WorkspaceChannels>) -> Result<String, String> {
    let name = category_name(raw).map_err(str::to_owned)?;
    let taken = list.is_some_and(|l| {
        l.categories
            .iter()
            .any(|c| c.name.to_lowercase() == name.to_lowercase())
    });
    if taken {
        return Err(category_taken(&name));
    }
    Ok(name)
}

/// A category to put the new channel in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryChoice {
    /// `None`: no category.
    pub id: Option<CategoryId>,
    pub label: String,
}

/// The category select's choices: none first, then the workspace's, in
/// order.
#[must_use]
pub fn category_choices(list: Option<&WorkspaceChannels>) -> Vec<CategoryChoice> {
    let none = CategoryChoice {
        id: None,
        label: super::words::NO_CATEGORY.to_owned(),
    };
    std::iter::once(none)
        .chain(list.into_iter().flat_map(|l| {
            l.categories.iter().map(|c| CategoryChoice {
                id: Some(c.id),
                label: c.name.clone(),
            })
        }))
        .collect()
}

/// A kind the Type choice offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindChoice {
    pub kind: ChannelKind,
    pub label: &'static str,
    /// What it is for ("One post per topic, shown as cards with tags.").
    pub about: &'static str,
    /// Why it can't be chosen yet; `None`: it can.
    pub soon: Option<&'static str>,
}

impl KindChoice {
    /// What it is for, with Private on or off: who posts in an announcement
    /// channel differs.
    #[must_use]
    pub const fn about(&self, private: bool) -> &'static str {
        match self.kind {
            ChannelKind::Announcement if private => ANNOUNCEMENT_PRIVATE,
            _ => self.about,
        }
    }
}

/// The Type choice's kinds, in the sample's order (Text, Forum,
/// Announcement); only the offered ones can be chosen.
#[must_use]
pub fn kinds() -> [KindChoice; 3] {
    [
        ChannelKind::Text,
        ChannelKind::Forum,
        ChannelKind::Announcement,
    ]
    .map(|kind| KindChoice {
        kind,
        label: kind.label(),
        about: match kind {
            ChannelKind::Forum => FORUM_ABOUT,
            ChannelKind::Announcement => ANNOUNCEMENT_ABOUT,
            _ => TEXT_ABOUT,
        },
        soon: (!kind.is_offered()).then_some(KIND_NOT_YET),
    })
}

/// What the person may make in `list`'s workspace: a channel, a category,
/// each with why not (not loaded yet: neither, without a reason).
#[must_use]
pub fn may_create(list: Option<&WorkspaceChannels>) -> [(bool, Option<&'static str>); 2] {
    match list {
        None => [(false, None), (false, None)],
        Some(l) => [
            (
                l.may_create_channels,
                (!l.may_create_channels).then_some(NO_CHANNELS),
            ),
            (
                l.may_create_categories,
                (!l.may_create_categories).then_some(NO_CATEGORIES),
            ),
        ],
    }
}
