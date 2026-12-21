//! Preferences and layout (slice 3.6): the protobuf payloads of
//! `identity.fetch_preferences`, `identity.update_preferences`,
//! `identity.update_layout` and their events, from
//! `proto/kizuna/identity/v1/preferences.proto`, and how a patch applies
//! ([`apply_preferences`], [`apply_layout`]), the same in the apps and on
//! the server.
//!
//! Appearance is four choices (docs/04 §0, Preferences; C34): the
//! [`Identity`] (not set until the person picks one: [`DEFAULT_IDENTITY`]
//! is shown), the [`Mode`], the [`Contrast`] and the [`Density`]. Mode and
//! contrast together give the theme; `System` follows the OS.

use std::collections::HashSet;

pub use super::generated::{
    Contrast, Density, FetchPreferences, Identity, LayoutState, LayoutUpdated, Mode, Preferences,
    PreferencesUpdated, SyncedPreferences, UpdateLayout, UpdatePreferences,
};
pub use prost::Message;

/// `Command.type`: [`FetchPreferences`] → [`SyncedPreferences`].
pub const FETCH_PREFERENCES: &str = "identity.fetch_preferences";
/// `Command.type`: [`UpdatePreferences`] → [`Preferences`].
pub const UPDATE_PREFERENCES: &str = "identity.update_preferences";
/// `Command.type`: [`UpdateLayout`] → [`LayoutState`].
pub const UPDATE_LAYOUT: &str = "identity.update_layout";
/// `Event.type`: [`PreferencesUpdated`].
pub const PREFERENCES_UPDATED: &str = "identity.preferences_updated";
/// `Event.type`: [`LayoutUpdated`].
pub const LAYOUT_UPDATED: &str = "identity.layout_updated";
/// The `Any` type of a [`SyncedPreferences`] reply.
pub const SYNCED_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.SyncedPreferences";
/// The `Any` type of a [`Preferences`] reply.
pub const PREFERENCES_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.Preferences";
/// The `Any` type of a [`LayoutState`] reply.
pub const LAYOUT_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.LayoutState";

/// The identity shown while the person hasn't picked one (docs/04 §0:
/// Matsuri, the default identity; `design-tokens.json`'s
/// `default_identity`).
pub const DEFAULT_IDENTITY: Identity = Identity::Matsuri;

/// Text size, in percent.
pub const TEXT_SIZE_MIN: u32 = 90;
pub const TEXT_SIZE_MAX: u32 = 130;
/// The sidebar's width, in points.
pub const SIDEBAR_MIN: u32 = 220;
pub const SIDEBAR_MAX: u32 = 360;
/// The right panel's width, in points.
pub const PANEL_MIN: u32 = 320;
pub const PANEL_MAX: u32 = 520;
/// The most rebound shortcuts kept.
pub const KEYBINDINGS_MAX: usize = 300;
/// The longest shortcut id and keys, in bytes.
pub const SHORTCUT_ID_MAX: usize = 64;
pub const KEYS_MAX: usize = 64;
/// The most collapsed categories kept; past it the oldest are forgotten.
pub const COLLAPSED_MAX: usize = 500;
/// The most categories one patch collapses or expands.
pub const CATEGORIES_PER_PATCH: usize = 100;

pub const BAD_MODE: &str = "Choose a mode from the list.";
pub const BAD_CONTRAST: &str = "Choose a contrast from the list.";
pub const BAD_IDENTITY: &str = "Choose an identity from the list.";
pub const BAD_DENSITY: &str = "Choose a density from the list.";
pub const BAD_TEXT_SIZE: &str = "Text size goes from 90 to 130 percent.";
pub const BAD_SHORTCUT: &str = "That shortcut can't be saved.";
pub const TOO_MANY_SHORTCUTS: &str = "Too many changed shortcuts.";
pub const BAD_WIDTH: &str = "That width is out of range.";
pub const BAD_CATEGORY: &str = "That category can't be saved.";

impl Preferences {
    /// The identity shown: the one picked, or [`DEFAULT_IDENTITY`].
    #[must_use]
    pub fn shown_identity(&self) -> Identity {
        self.identity
            .and_then(|i| Identity::try_from(i).ok())
            .filter(|i| *i != Identity::Unspecified)
            .unwrap_or(DEFAULT_IDENTITY)
    }
}

/// `value`, when set, is one of the list (never `UNSPECIFIED`, `0`).
fn listed<E: TryFrom<i32> + PartialEq>(value: Option<i32>, unspecified: &E) -> bool {
    value.is_none_or(|v| E::try_from(v).is_ok_and(|e| e != *unspecified))
}

fn shortcut_ok(id: &str, keys: &str) -> bool {
    !id.is_empty()
        && id.len() <= SHORTCUT_ID_MAX
        && keys.len() <= KEYS_MAX
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && keys.chars().all(|c| c.is_ascii_graphic() || c == ' ')
}

/// Applies `patch` to `now`. `Ok(true)`: something changed (the caller
/// bumps the version); `Ok(false)`: it was already so.
///
/// # Errors
/// What is wrong with the patch; `now` is then unchanged.
pub fn apply_preferences(
    now: &mut Preferences,
    patch: &UpdatePreferences,
) -> Result<bool, &'static str> {
    let set = patch.set.clone().unwrap_or_default();
    if !listed(set.mode, &Mode::Unspecified) {
        return Err(BAD_MODE);
    }
    if !listed(set.contrast, &Contrast::Unspecified) {
        return Err(BAD_CONTRAST);
    }
    if !listed(set.identity, &Identity::Unspecified) {
        return Err(BAD_IDENTITY);
    }
    if !listed(set.density, &Density::Unspecified) {
        return Err(BAD_DENSITY);
    }
    if set
        .text_size_percent
        .is_some_and(|p| !(TEXT_SIZE_MIN..=TEXT_SIZE_MAX).contains(&p))
        || (patch.reset_text_size && set.text_size_percent.is_some())
    {
        return Err(BAD_TEXT_SIZE);
    }
    if !set
        .keybindings
        .iter()
        .all(|(id, keys)| shortcut_ok(id, keys))
        || !patch.reset_keybindings.iter().all(|id| shortcut_ok(id, ""))
    {
        return Err(BAD_SHORTCUT);
    }
    let mut next = now.clone();
    macro_rules! take {
        ($($f:ident),*) => {$(
            if set.$f.is_some() {
                next.$f = set.$f;
            }
        )*};
    }
    take!(
        mode,
        contrast,
        identity,
        density,
        text_size_percent,
        reduce_motion,
        focus_rings,
        underline_links,
        announce_new_messages,
        composer_expanded
    );
    if patch.reset_text_size {
        next.text_size_percent = None;
    }
    for id in &patch.reset_keybindings {
        next.keybindings.remove(id);
    }
    next.keybindings.extend(set.keybindings);
    if next.keybindings.len() > KEYBINDINGS_MAX {
        return Err(TOO_MANY_SHORTCUTS);
    }
    let changed = next != *now;
    *now = next;
    Ok(changed)
}

/// Applies `patch` to `now`, as [`apply_preferences`]. Collapsed
/// categories are a set kept oldest first; past [`COLLAPSED_MAX`] the
/// oldest are forgotten (likely deleted). Sidebar sections change by
/// [`super::sections::apply_sections`] (5.5).
///
/// # Errors
/// What is wrong with the patch; `now` is then unchanged.
pub fn apply_layout(now: &mut LayoutState, patch: &UpdateLayout) -> Result<bool, &'static str> {
    let set = patch.set.clone().unwrap_or_default();
    if set
        .sidebar_width
        .is_some_and(|w| !(SIDEBAR_MIN..=SIDEBAR_MAX).contains(&w))
        || set
            .right_panel_width
            .is_some_and(|w| !(PANEL_MIN..=PANEL_MAX).contains(&w))
    {
        return Err(BAD_WIDTH);
    }
    let ids = patch
        .collapse_categories
        .iter()
        .chain(&patch.expand_categories);
    if patch.collapse_categories.len() > CATEGORIES_PER_PATCH
        || patch.expand_categories.len() > CATEGORIES_PER_PATCH
        || ids.clone().any(|id| id.len() != 16)
    {
        return Err(BAD_CATEGORY);
    }
    let mut next = now.clone();
    macro_rules! take {
        ($($f:ident),*) => {$(
            if set.$f.is_some() {
                next.$f = set.$f;
            }
        )*};
    }
    take!(
        sidebar_width,
        right_panel_width,
        sidebar_collapsed,
        right_panel_open,
        dms_collapsed
    );
    let expand: HashSet<&Vec<u8>> = patch.expand_categories.iter().collect();
    next.collapsed_category_ids
        .retain(|id| !expand.contains(id));
    for id in &patch.collapse_categories {
        if !expand.contains(id) && !next.collapsed_category_ids.contains(id) {
            next.collapsed_category_ids.push(id.clone());
        }
    }
    let over = next
        .collapsed_category_ids
        .len()
        .saturating_sub(COLLAPSED_MAX);
    next.collapsed_category_ids.drain(..over);
    super::sections::apply_sections(&mut next.sections, &patch.sections)?;
    let changed = next != *now;
    *now = next;
    Ok(changed)
}

#[cfg(test)]
#[path = "preferences_tests.rs"]
mod tests;
