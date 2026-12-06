//! Preferences and layout (slice 3.6) against a real PostgreSQL, and a
//! sign-in's device being new or known (slice 3.5).

mod common;

use common::{TestDb, device};
use kizuna_contract_identity::preferences::{
    self as contract, Density, LayoutState, Preferences, Theme, UpdateLayout, UpdatePreferences,
};
use kizuna_contract_identity::sections::{Change, PlaceChannel, SectionChange, SidebarSection};
use kizuna_module_identity::Error;

fn set(p: Preferences) -> UpdatePreferences {
    UpdatePreferences {
        set: Some(p),
        reset_keybindings: Vec::new(),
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
                theme: Some(Theme::Dark.into()),
                keybindings: [("app.search".to_owned(), "secondary-j".to_owned())].into(),
                ..Preferences::default()
            }),
        )
        .await
        .unwrap();
    assert!(changed);
    assert_eq!((now.theme(), now.version), (Theme::Dark, 1));
    let (same, changed) = store
        .update_preferences(
            ada,
            &set(Preferences {
                theme: Some(Theme::Dark.into()),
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
        (after.theme(), after.density(), after.reduce_motion),
        (Theme::Dark, Density::Compact, Some(true))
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
            },
        )
        .await
        .unwrap();
    assert!(!reset.keybindings.contains_key("app.search"));
    // The expanded composer is remembered (6.5).
    let (reset, _) = store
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
