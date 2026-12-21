//! Preferences and layout (slice 3.6) against a real PostgreSQL, the old
//! appearance moved by migration 0007 (C34), and a sign-in's device being
//! new or known (slice 3.5).

mod common;

use common::{TestDb, device};
use kizuna_contract_identity::preferences::{
    self as contract, Contrast, Density, Identity, LayoutState, Mode, Preferences, UpdateLayout,
    UpdatePreferences,
};
use kizuna_contract_identity::sections::{Change, PlaceChannel, SectionChange, SidebarSection};
use kizuna_module_identity::Error;

fn set(p: Preferences) -> UpdatePreferences {
    UpdatePreferences {
        set: Some(p),
        reset_keybindings: Vec::new(),
        reset_text_size: false,
    }
}

/// Never changed: the defaults at version 0. Each change is kept field by
/// field and bumps the version; a patch that changes nothing doesn't; a
/// bad one changes nothing. Two devices changing different fields at
/// once both count. Another person's are their own.
#[tokio::test]
async fn preferences_merge_field_by_field() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let store = id.store();
    let (ada, bo) = (db.person(&id, "ada").await, db.person(&id, "bo").await);
    let (p, l) = store.preferences(ada).await.unwrap();
    assert_eq!((p, l), (Preferences::default(), LayoutState::default()));

    let (now, changed) = store
        .update_preferences(
            ada,
            &set(Preferences {
                mode: Some(Mode::Dark.into()),
                keybindings: [("app.search".to_owned(), "secondary-j".to_owned())].into(),
                ..Preferences::default()
            }),
        )
        .await
        .unwrap();
    assert!(changed);
    assert_eq!((now.mode(), now.version), (Mode::Dark, 1));
    let (same, changed) = store
        .update_preferences(
            ada,
            &set(Preferences {
                mode: Some(Mode::Dark.into()),
                ..Preferences::default()
            }),
        )
        .await
        .unwrap();
    assert!(!changed);
    assert_eq!(same.version, 1, "nothing changed, nothing written");

    // Two devices at once, different fields: both kept.
    let mut both = Vec::new();
    for i in 0..10u32 {
        let store = store.clone();
        both.push(tokio::spawn(async move {
            let p = if i % 2 == 0 {
                Preferences {
                    density: Some(Density::Compact.into()),
                    text_size_percent: Some(100 + i),
                    ..Preferences::default()
                }
            } else {
                Preferences {
                    reduce_motion: Some(true),
                    keybindings: [(format!("s.{i}"), "f2".to_owned())].into(),
                    ..Preferences::default()
                }
            };
            store.update_preferences(ada, &set(p)).await.unwrap()
        }));
    }
    for b in both {
        b.await.unwrap();
    }
    let (after, _) = store.preferences(ada).await.unwrap();
    assert_eq!(
        (after.mode(), after.density(), after.reduce_motion),
        (Mode::Dark, Density::Compact, Some(true))
    );
    assert_eq!(after.keybindings.len(), 6, "app.search and s.1, 3, 5, 7, 9");
    assert_eq!(after.version, 11);

    // Back to a default; a bad patch is refused and changes nothing.
    let (reset, _) = store
        .update_preferences(
            ada,
            &UpdatePreferences {
                set: None,
                reset_keybindings: vec!["app.search".into()],
                reset_text_size: false,
            },
        )
        .await
        .unwrap();
    assert!(!reset.keybindings.contains_key("app.search"));
    // The expanded composer is remembered (6.5).
    store
        .update_preferences(
            ada,
            &set(Preferences {
                composer_expanded: Some(true),
                ..Preferences::default()
            }),
        )
        .await
        .unwrap();
    assert_eq!(
        store.preferences(ada).await.unwrap().0.composer_expanded,
        Some(true)
    );
    // ⌘0 on any device: the text size back to the default, kept unset.
    store
        .update_preferences(
            ada,
            &set(Preferences {
                text_size_percent: Some(120),
                ..Preferences::default()
            }),
        )
        .await
        .unwrap();
    let (back, changed) = store
        .update_preferences(
            ada,
            &UpdatePreferences {
                set: None,
                reset_keybindings: Vec::new(),
                reset_text_size: true,
            },
        )
        .await
        .unwrap();
    assert!(changed);
    assert_eq!(back.text_size_percent, None);
    assert_eq!(
        store.preferences(ada).await.unwrap().0.text_size_percent,
        None
    );
    let reset = back;
    let refused = store
        .update_preferences(
            ada,
            &set(Preferences {
                text_size_percent: Some(200),
                ..Preferences::default()
            }),
        )
        .await;
    assert_eq!(
        refused.unwrap_err().to_string(),
        Error::Invalid(contract::BAD_TEXT_SIZE.into()).to_string()
    );
    assert_eq!(store.preferences(ada).await.unwrap().0, reset);
    assert_eq!(
        store.preferences(bo).await.unwrap().0,
        Preferences::default()
    );
    db.drop().await;
}

/// Old appearance rows (3.6's `theme` and `increase_contrast`) read back as
/// mode and contrast once migration 0007 has run, each path with a new
/// version; new keys win over old ones; rows without old keys, and a second
/// run, change nothing.
#[tokio::test]
async fn old_appearance_reads_back_migrated() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let store = id.store();
    // (stored before C34, at version 3) → (mode, contrast, version after).
    let cases: [(&str, Option<Mode>, Option<Contrast>, i64); 8] = [
        (r#"{"theme": "system"}"#, Some(Mode::System), None, 4),
        (r#"{"theme": "light"}"#, Some(Mode::Light), None, 4),
        (
            r#"{"theme": "dark", "increase_contrast": false}"#,
            Some(Mode::Dark),
            Some(Contrast::System),
            4,
        ),
        (
            r#"{"theme": "high_contrast"}"#,
            None,
            Some(Contrast::High),
            4,
        ),
        (
            r#"{"theme": "high_contrast", "increase_contrast": true}"#,
            None,
            Some(Contrast::High),
            4,
        ),
        (
            r#"{"increase_contrast": true}"#,
            None,
            Some(Contrast::System),
            4,
        ),
        (
            r#"{"theme": "light", "mode": "dark", "contrast": "standard"}"#,
            Some(Mode::Dark),
            Some(Contrast::Standard),
            4,
        ),
        (r#"{"mode": "dark"}"#, Some(Mode::Dark), None, 3),
    ];
    let mut people = Vec::new();
    for (i, (old, ..)) in cases.iter().enumerate() {
        let who = db.person(&id, &format!("p{i}")).await;
        // With other settings beside the old keys: they stay.
        let value = old.replacen('{', r#"{"density": "compact", "focus_rings": true, "#, 1);
        sqlx::query(
            "INSERT INTO identity.user_preferences (principal_id, kind, value, version)
             VALUES ($1, 'appearance', $2::text::jsonb, 3)",
        )
        .bind(who)
        .bind(value)
        .execute(&db.pool)
        .await
        .unwrap();
        people.push(who);
    }
    rerun_0007(&db).await;
    for (who, (old, mode, contrast, version)) in people.iter().zip(cases) {
        let (p, _) = store.preferences(*who).await.unwrap();
        let want = Preferences {
            mode: mode.map(Into::into),
            contrast: contrast.map(Into::into),
            density: Some(Density::Compact.into()),
            focus_rings: Some(true),
            version,
            ..Preferences::default()
        };
        assert_eq!(p, want, "{old}");
        assert_eq!(p.shown_identity(), Identity::Matsuri, "never picked");
    }
    // A second run finds no old keys: nothing changes, not even a version.
    let before = read_all(store, &people).await;
    rerun_0007(&db).await;
    assert_eq!(read_all(store, &people).await, before);
    db.drop().await;
}

/// Runs migration 0007 again, as on a database that had old rows.
async fn rerun_0007(db: &TestDb) {
    sqlx::query("DELETE FROM identity._sqlx_migrations WHERE version = 7")
        .execute(&db.pool)
        .await
        .expect("forget 0007");
    kizuna_module_identity::migrate(&db.pool)
        .await
        .expect("0007 again");
}

async fn read_all(
    store: &kizuna_module_identity::Store,
    people: &[uuid::Uuid],
) -> Vec<Preferences> {
    let mut all = Vec::new();
    for who in people {
        all.push(store.preferences(*who).await.expect("read").0);
    }
    all
}

/// The layout: widths and switches set, categories collapsed and
/// expanded as a set across devices, kept between reads.
#[tokio::test]
async fn the_layout_follows_the_person() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let store = id.store();
    let ada = db.person(&id, "ada").await;
    let cat = |n: u128| uuid::Uuid::from_u128(n).as_bytes().to_vec();
    let (now, changed) = store
        .update_layout(
            ada,
            &UpdateLayout {
                set: Some(LayoutState {
                    sidebar_width: Some(280),
                    dms_collapsed: Some(true),
                    ..LayoutState::default()
                }),
                collapse_categories: vec![cat(1), cat(2)],
                expand_categories: Vec::new(),
                sections: Vec::new(),
            },
        )
        .await
        .unwrap();
    assert!(changed && now.version == 1);
    let (now, _) = store
        .update_layout(
            ada,
            &UpdateLayout {
                set: None,
                collapse_categories: vec![cat(3)],
                expand_categories: vec![cat(1)],
                // A personal section (5.5) with a channel, and a star.
                sections: vec![
                    SectionChange {
                        change: Some(Change::Add(SidebarSection {
                            id: cat(10),
                            workspace_id: cat(20),
                            name: "Clients".into(),
                            ..SidebarSection::default()
                        })),
                    },
                    SectionChange {
                        change: Some(Change::Place(PlaceChannel {
                            workspace_id: cat(20),
                            channel_id: cat(30),
                            section_id: cat(10),
                            ..PlaceChannel::default()
                        })),
                    },
                    SectionChange {
                        change: Some(Change::Place(PlaceChannel {
                            workspace_id: cat(20),
                            channel_id: cat(31),
                            starred: true,
                            ..PlaceChannel::default()
                        })),
                    },
                ],
            },
        )
        .await
        .unwrap();
    let (_, read) = store.preferences(ada).await.unwrap();
    assert_eq!(read, now);
    assert_eq!(
        (
            read.sidebar_width,
            read.dms_collapsed,
            read.collapsed_category_ids,
            read.version
        ),
        (Some(280), Some(true), vec![cat(2), cat(3)], 2)
    );
    let sections: Vec<(String, bool, Vec<Vec<u8>>)> = read
        .sections
        .into_iter()
        .map(|s| (s.name, s.starred, s.channel_ids))
        .collect();
    assert_eq!(
        sections,
        [
            (String::new(), true, vec![cat(31)]),
            ("Clients".to_owned(), false, vec![cat(30)])
        ]
    );
    assert!(matches!(
        store
            .update_layout(
                ada,
                &UpdateLayout {
                    set: Some(LayoutState {
                        right_panel_width: Some(10),
                        ..LayoutState::default()
                    }),
                    ..UpdateLayout::default()
                },
            )
            .await,
        Err(Error::Invalid(_))
    ));
    db.drop().await;
}

/// A device is new the first time, and known when the app names it again;
/// an id that isn't the person's is a new device.
#[tokio::test]
async fn a_device_is_new_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let first = id
        .exchange("fake:ada:ada@example.com", &device(None))
        .await
        .unwrap();
    assert!(first.new_device);
    let again = id
        .exchange(
            "fake:ada:ada@example.com",
            &device(Some(first.device_id.to_string())),
        )
        .await
        .unwrap();
    assert!(!again.new_device && again.device_id == first.device_id);
    let bo = id
        .exchange(
            "fake:bo:bo@example.com",
            &device(Some(first.device_id.to_string())),
        )
        .await
        .unwrap();
    assert!(bo.new_device && bo.device_id != first.device_id, "not Bo's");
    db.drop().await;
}
