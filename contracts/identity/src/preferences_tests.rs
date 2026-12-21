//! [`apply_preferences`] and [`apply_layout`]: field-by-field changes, the
//! lists and ranges refused, the identity not picked, collapsed categories.

use super::*;

fn prefs(set: Preferences, reset: &[&str]) -> UpdatePreferences {
    UpdatePreferences {
        set: Some(set),
        reset_keybindings: reset.iter().map(|s| (*s).to_owned()).collect(),
        reset_text_size: false,
    }
}

#[test]
fn preferences_change_field_by_field() {
    let mut now = Preferences::default();
    let a = prefs(
        Preferences {
            mode: Some(Mode::Dark.into()),
            identity: Some(Identity::Sumi.into()),
            text_size_percent: Some(110),
            keybindings: [("app.search".to_owned(), "secondary-j".to_owned())].into(),
            ..Preferences::default()
        },
        &[],
    );
    assert_eq!(apply_preferences(&mut now, &a), Ok(true));
    assert_eq!(apply_preferences(&mut now, &a), Ok(false), "already so");
    // Another device: density and contrast; the mode and identity stay.
    let b = prefs(
        Preferences {
            density: Some(Density::Compact.into()),
            contrast: Some(Contrast::High.into()),
            reduce_motion: Some(false),
            ..Preferences::default()
        },
        &["app.search"],
    );
    assert_eq!(apply_preferences(&mut now, &b), Ok(true));
    assert_eq!(
        (
            now.mode(),
            now.contrast(),
            now.shown_identity(),
            now.density(),
            now.text_size_percent,
            now.reduce_motion
        ),
        (
            Mode::Dark,
            Contrast::High,
            Identity::Sumi,
            Density::Compact,
            Some(110),
            Some(false)
        )
    );
    assert!(now.keybindings.is_empty(), "back to the default");
    assert_eq!(now.version, 0, "the caller's to bump");
}

#[test]
fn bad_preferences_change_nothing() {
    let mut now = Preferences {
        mode: Some(Mode::Light.into()),
        ..Preferences::default()
    };
    let before = now.clone();
    for (set, reset, why) in [
        (
            Preferences {
                mode: Some(0),
                ..Default::default()
            },
            vec![],
            BAD_MODE,
        ),
        (
            Preferences {
                mode: Some(4),
                ..Default::default()
            },
            vec![],
            BAD_MODE,
        ),
        (
            Preferences {
                contrast: Some(0),
                ..Default::default()
            },
            vec![],
            BAD_CONTRAST,
        ),
        (
            Preferences {
                contrast: Some(4),
                ..Default::default()
            },
            vec![],
            BAD_CONTRAST,
        ),
        (
            Preferences {
                identity: Some(0),
                ..Default::default()
            },
            vec![],
            BAD_IDENTITY,
        ),
        (
            Preferences {
                identity: Some(4),
                ..Default::default()
            },
            vec![],
            BAD_IDENTITY,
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
            reset_text_size: false,
        };
        assert_eq!(apply_preferences(&mut now, &patch), Err(why));
        assert_eq!(now, before);
    }
}

#[test]
fn an_identity_not_picked_shows_the_default() {
    assert_eq!(DEFAULT_IDENTITY, Identity::Matsuri);
    let mut p = Preferences::default();
    assert_eq!((p.identity, p.shown_identity()), (None, Identity::Matsuri));
    let pick = prefs(
        Preferences {
            identity: Some(Identity::Washi.into()),
            ..Preferences::default()
        },
        &[],
    );
    assert_eq!(apply_preferences(&mut p, &pick), Ok(true));
    assert_eq!(p.shown_identity(), Identity::Washi);
    // Another setting leaves the pick alone.
    let other = prefs(
        Preferences {
            mode: Some(Mode::System.into()),
            ..Preferences::default()
        },
        &[],
    );
    assert_eq!(apply_preferences(&mut p, &other), Ok(true));
    assert_eq!(p.shown_identity(), Identity::Washi);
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

#[test]
fn the_text_size_goes_back_to_the_default() {
    let mut now = prefs(
        Preferences {
            text_size_percent: Some(120),
            ..Preferences::default()
        },
        &[],
    );
    let mut p = Preferences::default();
    assert_eq!(apply_preferences(&mut p, &now), Ok(true));
    let reset = UpdatePreferences {
        set: None,
        reset_keybindings: Vec::new(),
        reset_text_size: true,
    };
    assert_eq!(apply_preferences(&mut p, &reset), Ok(true));
    assert_eq!(p.text_size_percent, None);
    assert_eq!(apply_preferences(&mut p, &reset), Ok(false), "already so");
    // Setting a size and resetting it at once is refused; nothing changes.
    now.reset_text_size = true;
    assert_eq!(apply_preferences(&mut p, &now), Err(BAD_TEXT_SIZE));
    assert_eq!(p.text_size_percent, None);
}
