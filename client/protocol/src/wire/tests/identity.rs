//! Profiles and preferences in and out of the wire (sessions: the live backend's
//! signed-in tests, over a socket; profile changes, the layout, presence
//! and search: `people.rs`).

use kizuna_client_core::backend::{IdentityCommand, IdentityReply, Profile};
use kizuna_contract_envelope::{Any, Body, Message as _};

use super::*;

#[test]
fn profiles_are_read_from_the_wire() {
    use kizuna_contract_identity::profiles;

    let (ada, mei) = ([9u8; 16], [8u8; 16]);
    let fetch = Command::Identity(IdentityCommand::FetchProfiles {
        ids: vec![id(&ada), id(&mei)],
    });
    let Some(Body::Command(cmd)) = wire(3, None, &fetch).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, profiles::FETCH_PROFILES);
    assert_eq!(
        profiles::FetchProfiles::decode(cmd.payload.as_slice())
            .unwrap()
            .principal_ids,
        [ada.to_vec(), mei.to_vec()]
    );
    let answer = profiles::Profiles {
        profiles: vec![
            profiles::Profile {
                principal_id: ada.to_vec(),
                username: "ada".into(),
                display_name: "Ada Okafor".into(),
                ..profiles::Profile::default()
            },
            // Not visible (or gone): left out by the server.
        ],
    };
    assert_eq!(
        result(
            &fetch,
            Some(reply::Result::Ok(Any {
                type_url: profiles::PROFILES_TYPE.into(),
                value: answer.encode_to_vec(),
            }))
        ),
        Ok(Reply::Identity(IdentityReply::Profiles(vec![
            Profile::new(id(&ada), "ada", "Ada Okafor")
        ])))
    );
}

#[test]
fn preferences_go_out_and_come_back_whole() {
    use kizuna_client_core::backend::preferences::Density;
    use kizuna_client_core::backend::{LayoutState, Preferences, PreferencesPatch};
    use kizuna_contract_identity::preferences as wire_prefs;

    // Fetching: the synced set, the preferences and the layout.
    let fetch = Command::Identity(IdentityCommand::FetchPreferences);
    let Some(Body::Command(cmd)) = wire(1, None, &fetch).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, wire_prefs::FETCH_PREFERENCES);
    let compact = wire_prefs::Preferences {
        density: Some(Density::Compact.into()),
        version: 4,
        ..wire_prefs::Preferences::default()
    };
    let narrow = wire_prefs::LayoutState {
        sidebar_width: Some(240),
        version: 2,
        ..wire_prefs::LayoutState::default()
    };
    let synced = wire_prefs::SyncedPreferences {
        preferences: Some(compact.clone()),
        layout: Some(narrow.clone()),
    };
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    assert_eq!(
        result(&fetch, ok(wire_prefs::SYNCED_TYPE, synced.encode_to_vec())),
        Ok(Reply::Identity(IdentityReply::Synced {
            preferences: Preferences(compact.clone()),
            layout: LayoutState(narrow),
        }))
    );
    // Never changed: the defaults.
    assert_eq!(
        result(
            &fetch,
            ok(
                wire_prefs::SYNCED_TYPE,
                wire_prefs::SyncedPreferences::default().encode_to_vec()
            )
        ),
        Ok(Reply::Identity(IdentityReply::Synced {
            preferences: Preferences::default(),
            layout: LayoutState::default(),
        }))
    );

    // Changing: the patch as the contract has it; all of them back.
    let mut patch = PreferencesPatch::default();
    patch.set.0.text_size_percent = Some(110);
    patch.reset_keybindings = vec!["search.open".into()];
    let update = Command::Identity(IdentityCommand::UpdatePreferences(patch.clone()));
    let Some(Body::Command(cmd)) = wire(2, None, &update).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, wire_prefs::UPDATE_PREFERENCES);
    assert_eq!(
        wire_prefs::UpdatePreferences::decode(cmd.payload.as_slice()).unwrap(),
        patch.to_wire()
    );
    assert_eq!(
        result(
            &update,
            ok(wire_prefs::PREFERENCES_TYPE, compact.encode_to_vec())
        ),
        Ok(Reply::Identity(IdentityReply::Preferences(Preferences(
            compact.clone()
        ))))
    );
    // Another answer's type: not understood.
    assert_eq!(
        result(&update, ok(wire_prefs::SYNCED_TYPE, Vec::new())),
        Err(BackendError::NotUnderstood)
    );

    // Pushed from another device: all of them, now.
    let now = wire_prefs::PreferencesUpdated {
        preferences: Some(compact.clone()),
    };
    assert_eq!(
        pushed(wire_prefs::PREFERENCES_UPDATED, &now.encode_to_vec()),
        Some(Push::PreferencesUpdated(Preferences(compact)))
    );
    assert_eq!(
        pushed(
            wire_prefs::PREFERENCES_UPDATED,
            &wire_prefs::PreferencesUpdated::default().encode_to_vec()
        ),
        None,
        "nothing in it"
    );
}
