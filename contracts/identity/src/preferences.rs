//! Preferences and layout (slice 3.6): the protobuf payloads of
//! `identity.fetch_preferences`, `identity.update_preferences`,
//! `identity.update_layout` and their events, from
//! `proto/kizuna/identity/v1/preferences.proto`, and how a patch applies
//! ([`apply_preferences`], [`apply_layout`]), the same in the apps and on
//! the server.

use std::collections::HashSet;

pub use super::generated::{
    Density, FetchPreferences, LayoutState, LayoutUpdated, Preferences, PreferencesUpdated,
    SyncedPreferences, Theme, UpdateLayout, UpdatePreferences,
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

pub const BAD_THEME: &str = "Choose a theme from the list.";
pub const BAD_DENSITY: &str = "Choose a density from the list.";
pub const BAD_TEXT_SIZE: &str = "Text size goes from 90 to 130 percent.";
pub const BAD_SHORTCUT: &str = "That shortcut can't be saved.";
pub const TOO_MANY_SHORTCUTS: &str = "Too many changed shortcuts.";
pub const BAD_WIDTH: &str = "That width is out of range.";
pub const BAD_CATEGORY: &str = "That category can't be saved.";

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
    if let Some(t) = set.theme
        && matches!(Theme::try_from(t), Ok(Theme::Unspecified) | Err(_))
    {
        return Err(BAD_THEME);
    }
    if let Some(d) = set.density
        && matches!(Density::try_from(d), Ok(Density::Unspecified) | Err(_))
    {
        return Err(BAD_DENSITY);
    }
    if set
        .text_size_percent
        .is_some_and(|p| !(TEXT_SIZE_MIN..=TEXT_SIZE_MAX).contains(&p))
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
        theme,
        density,
        text_size_percent,
        reduce_motion,
        focus_rings,
        underline_links,
        increase_contrast,
        announce_new_messages,
        composer_expanded
    );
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
mod tests {
    use super::*;

    fn prefs(set: Preferences, reset: &[&str]) -> UpdatePreferences {
        UpdatePreferences {
            set: Some(set),
            reset_keybindings: reset.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn preferences_change_field_by_field() {
        let mut now = Preferences::default();
        let a = prefs(
            Preferences {
                theme: Some(Theme::Dark.into()),
                text_size_percent: Some(110),
                keybindings: [("app.search".to_owned(), "secondary-j".to_owned())].into(),
                ..Preferences::default()
            },
            &[],
        );
        assert_eq!(apply_preferences(&mut now, &a), Ok(true));
        assert_eq!(apply_preferences(&mut now, &a), Ok(false), "already so");
        // Another device: density only; the theme stays.
        let b = prefs(
            Preferences {
                density: Some(Density::Compact.into()),
                reduce_motion: Some(false),
                ..Preferences::default()
            },
            &["app.search"],
        );
        assert_eq!(apply_preferences(&mut now, &b), Ok(true));
        assert_eq!(
            (
                now.theme(),
                now.density(),
                now.text_size_percent,
                now.reduce_motion
            ),
            (Theme::Dark, Density::Compact, Some(110), Some(false))
        );
        assert!(now.keybindings.is_empty(), "back to the default");
        assert_eq!(now.version, 0, "the caller's to bump");
    }

    #[test]
    fn bad_preferences_change_nothing() {
        let mut now = Preferences {
            theme: Some(Theme::Light.into()),
            ..Preferences::default()
        };
        let before = now.clone();
        for (set, reset, why) in [
            (
                Preferences {
                    theme: Some(0),
                    ..Default::default()
                },
                vec![],
                BAD_THEME,
            ),
            (
                Preferences {
                    theme: Some(9),
                    ..Default::default()
                },
                vec![],
                BAD_THEME,
            ),
            (
                Preferences {
                    density: Some(7),
                    ..Default::default()
                },
                vec![],
                BAD_DENSITY,
            ),
            (
                Preferences {
                    text_size_percent: Some(89),
                    ..Default::default()
                },
                vec![],
                BAD_TEXT_SIZE,
            ),
            (
                Preferences {
                    text_size_percent: Some(131),
                    ..Default::default()
                },
                vec![],
                BAD_TEXT_SIZE,
            ),
            (
                Preferences {
                    keybindings: [("bad id".to_owned(), "k".to_owned())].into(),
                    ..Default::default()
                },
                vec![],
                BAD_SHORTCUT,
            ),
            (
                Preferences {
                    keybindings: [("a.b".to_owned(), "x".repeat(65))].into(),
                    ..Default::default()
                },
                vec![],
                BAD_SHORTCUT,
            ),
            (Preferences::default(), vec![String::new()], BAD_SHORTCUT),
            (
                Preferences {
                    keybindings: (0..=KEYBINDINGS_MAX)
                        .map(|i| (format!("s.{i}"), "f1".to_owned()))
                        .collect(),
                    ..Default::default()
                },
                vec![],
                TOO_MANY_SHORTCUTS,
            ),
        ] {
            let patch = UpdatePreferences {
                set: Some(set),
                reset_keybindings: reset,
            };
            assert_eq!(apply_preferences(&mut now, &patch), Err(why));
            assert_eq!(now, before);
        }
    }

    fn id(n: u8) -> Vec<u8> {
        vec![n; 16]
    }

    #[test]
    fn layout_changes_and_categories_are_a_set() {
        let mut now = LayoutState::default();
        let patch = UpdateLayout {
            set: Some(LayoutState {
                sidebar_width: Some(300),
                right_panel_open: Some(true),
                collapsed_category_ids: vec![id(9)],
                ..LayoutState::default()
            }),
            collapse_categories: vec![id(1), id(2), id(1)],
            expand_categories: vec![],
            sections: vec![],
        };
        assert_eq!(apply_layout(&mut now, &patch), Ok(true));
        assert_eq!(
            now.collapsed_category_ids,
            [id(1), id(2)],
            "not the set's list"
        );
        assert_eq!(apply_layout(&mut now, &patch), Ok(false));
        // Another device expands 1 and collapses 3: 2 stays.
        let other = UpdateLayout {
            set: None,
            collapse_categories: vec![id(3)],
            expand_categories: vec![id(1)],
            sections: vec![],
        };
        assert_eq!(apply_layout(&mut now, &other), Ok(true));
        assert_eq!(now.collapsed_category_ids, [id(2), id(3)]);
        assert_eq!(
            (now.sidebar_width, now.right_panel_open),
            (Some(300), Some(true))
        );

        // The oldest are forgotten past the cap.
        let mut full = LayoutState {
            collapsed_category_ids: (0..COLLAPSED_MAX)
                .map(|i| {
                    let mut v = vec![0; 16];
                    v[..8].copy_from_slice(&(i as u64).to_be_bytes());
                    v
                })
                .collect(),
            ..LayoutState::default()
        };
        let first = full.collapsed_category_ids[0].clone();
        apply_layout(
            &mut full,
            &UpdateLayout {
                collapse_categories: vec![id(0xff)],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(full.collapsed_category_ids.len(), COLLAPSED_MAX);
        assert!(!full.collapsed_category_ids.contains(&first));
    }

    #[test]
    fn bad_layout_changes_nothing() {
        let mut now = LayoutState::default();
        for patch in [
            UpdateLayout {
                set: Some(LayoutState {
                    sidebar_width: Some(219),
                    ..Default::default()
                }),
                ..Default::default()
            },
            UpdateLayout {
                set: Some(LayoutState {
                    right_panel_width: Some(521),
                    ..Default::default()
                }),
                ..Default::default()
            },
            UpdateLayout {
                collapse_categories: vec![vec![1, 2]],
                ..Default::default()
            },
            UpdateLayout {
                expand_categories: vec![id(1); CATEGORIES_PER_PATCH + 1],
                ..Default::default()
            },
        ] {
            assert!(apply_layout(&mut now, &patch).is_err());
            assert_eq!(now, LayoutState::default());
        }
    }
}
