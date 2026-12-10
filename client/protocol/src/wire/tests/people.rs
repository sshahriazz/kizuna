//! Profile changes and statuses (slices 3.4, 8.4), the layout (3.6),
//! presence (8.1) and finding people (4.7) in and out of the wire.

use kizuna_client_core::backend::{
    CustomStatus, IdentityCommand, IdentityReply, LayoutPatch, LayoutState, PersonFound, Presence,
    PresenceChange, PresenceState, Profile, ProfilePatch,
};
use kizuna_contract_envelope::Message as _;
use kizuna_contract_identity::{people, preferences, presence, profiles, status};

use super::*;

const ADA: [u8; 16] = [9; 16];
const MEI: [u8; 16] = [8; 16];

/// Ada's profile as the server sends it, with a status in it.
fn ada_on_the_wire(status: Option<status::CustomStatus>) -> profiles::Profile {
    profiles::Profile {
        principal_id: ADA.to_vec(),
        username: "ada".into(),
        display_name: "Ada Okafor".into(),
        pronouns: "she/her".into(),
        title: "Engineer".into(),
        timezone: "Africa/Lagos".into(),
        picture_colour: Some(3),
        status,
        ..profiles::Profile::default()
    }
}

#[test]
fn profile_changes_and_statuses_round_trip() {
    let patch = ProfilePatch(profiles::UpdateProfile {
        display_name: Some("Ada O.".into()),
        clear_picture_colour: true,
        ..profiles::UpdateProfile::default()
    });
    let update = Command::Identity(IdentityCommand::UpdateProfile(patch.clone()));
    let asked: profiles::UpdateProfile = sent(&update, profiles::UPDATE_PROFILE);
    assert_eq!(asked, patch.0);

    let lunch = CustomStatus {
        emoji: "🍜".into(),
        text: "Lunch".into(),
        expires_at_ms: Some(90),
    };
    let set = Command::Identity(IdentityCommand::SetStatus(lunch.clone()));
    let asked: status::SetStatus = sent(&set, status::SET_STATUS);
    assert_eq!(asked, lunch.to_wire());

    // Both answer with the profile now; the status as the app keeps it.
    let with_status = ada_on_the_wire(Some(status::CustomStatus {
        emoji: "🍜".into(),
        text: "Lunch".into(),
        expires_at_ms: 90,
    }));
    let mut want = Profile::new(id(&ADA), "ada", "Ada Okafor");
    want.pronouns = "she/her".into();
    want.title = "Engineer".into();
    want.timezone = "Africa/Lagos".into();
    want.picture_colour = Some(3);
    want.status = Some(lunch);
    for command in [&update, &set] {
        assert_eq!(
            result(command, yes(profiles::PROFILE_TYPE, &with_status)),
            Ok(Reply::Identity(IdentityReply::Profile(want.clone())))
        );
    }
    // An empty status is none; 0 is "never runs out".
    let cleared = ada_on_the_wire(Some(status::CustomStatus::default()));
    let Ok(Reply::Identity(IdentityReply::Profile(p))) =
        result(&set, yes(profiles::PROFILE_TYPE, &cleared))
    else {
        panic!("a profile")
    };
    assert_eq!(p.status, None);
    let forever = ada_on_the_wire(Some(status::CustomStatus {
        text: "Away".into(),
        ..status::CustomStatus::default()
    }));
    let Ok(Reply::Identity(IdentityReply::Profile(p))) =
        result(&set, yes(profiles::PROFILE_TYPE, &forever))
    else {
        panic!("a profile")
    };
    assert_eq!(p.status.map(|s| s.expires_at_ms), Some(None));
    // Another answer's type isn't understood.
    assert_eq!(
        result(
            &update,
            yes(profiles::PROFILES_TYPE, &profiles::Profiles::default())
        ),
        Err(BackendError::NotUnderstood)
    );

    // Pushed to the person's other sessions, and to people who see them.
    let now = profiles::ProfileUpdated {
        profile: Some(with_status),
    };
    assert_eq!(
        pushed(profiles::PROFILE_UPDATED, &now.encode_to_vec()),
        Some(Push::ProfileUpdated(want))
    );
    assert_eq!(
        pushed(
            profiles::PROFILE_UPDATED,
            &profiles::ProfileUpdated::default().encode_to_vec()
        ),
        None,
        "nothing in it"
    );
}

#[test]
fn the_layout_round_trips() {
    let patch = LayoutPatch(preferences::UpdateLayout {
        set: Some(preferences::LayoutState {
            sidebar_width: Some(300),
            ..preferences::LayoutState::default()
        }),
        collapse_categories: vec![MEI.to_vec()],
        ..preferences::UpdateLayout::default()
    });
    let update = Command::Identity(IdentityCommand::UpdateLayout(patch.clone()));
    let asked: preferences::UpdateLayout = sent(&update, preferences::UPDATE_LAYOUT);
    assert_eq!(asked, patch.0);

    let now = preferences::LayoutState {
        sidebar_width: Some(300),
        collapsed_category_ids: vec![MEI.to_vec()],
        version: 5,
        ..preferences::LayoutState::default()
    };
    assert_eq!(
        result(&update, yes(preferences::LAYOUT_TYPE, &now)),
        Ok(Reply::Identity(IdentityReply::Layout(LayoutState(
            now.clone()
        ))))
    );
    assert_eq!(
        result(&update, yes(preferences::PREFERENCES_TYPE, &now)),
        Err(BackendError::NotUnderstood)
    );
    let pushed_now = preferences::LayoutUpdated {
        layout: Some(now.clone()),
    };
    assert_eq!(
        pushed(preferences::LAYOUT_UPDATED, &pushed_now.encode_to_vec()),
        Some(Push::LayoutUpdated(LayoutState(now)))
    );
    assert_eq!(
        pushed(
            preferences::LAYOUT_UPDATED,
            &preferences::LayoutUpdated::default().encode_to_vec()
        ),
        None
    );
}

#[test]
fn presence_round_trips() {
    // Setting: what isn't chosen isn't sent.
    let dnd = Command::Identity(IdentityCommand::SetPresence(PresenceChange {
        state: Some(PresenceState::Dnd),
        dnd_until_ms: Some(500),
        invisible: None,
        away: Some(false),
    }));
    let asked: presence::SetPresence = sent(&dnd, presence::SET_PRESENCE);
    assert_eq!(
        asked,
        presence::SetPresence {
            state: PresenceState::Dnd.into(),
            dnd_until_ms: 500,
            invisible: None,
            away: Some(false),
        }
    );
    let invisible = Command::Identity(IdentityCommand::SetPresence(PresenceChange {
        invisible: Some(true),
        ..PresenceChange::default()
    }));
    let asked: presence::SetPresence = sent(&invisible, presence::SET_PRESENCE);
    assert_eq!(
        (asked.state(), asked.dnd_until_ms, asked.invisible),
        (PresenceState::Unspecified, 0, Some(true))
    );

    let ada = presence::Presence {
        principal_id: ADA.to_vec(),
        state: PresenceState::Dnd.into(),
        dnd_until_ms: 500,
        invisible: false,
    };
    let want = Presence {
        person: id(&ADA),
        state: PresenceState::Dnd,
        dnd_until_ms: Some(500),
        invisible: false,
    };
    assert_eq!(
        result(&dnd, yes(presence::PRESENCE_TYPE, &ada)),
        Ok(Reply::Identity(IdentityReply::Presence(want)))
    );

    // Watching: the people's ids out, each one's presence back (0: no end).
    let watch = Command::Identity(IdentityCommand::SubscribePresence {
        people: vec![id(&ADA), id(&MEI)],
    });
    let asked: presence::SubscribePresence = sent(&watch, presence::SUBSCRIBE_PRESENCE);
    assert_eq!(asked.principal_ids, [ADA.to_vec(), MEI.to_vec()]);
    let mei = presence::Presence {
        principal_id: MEI.to_vec(),
        state: PresenceState::Offline.into(),
        ..presence::Presence::default()
    };
    let both = presence::Presences {
        presences: vec![ada.clone(), mei.clone()],
    };
    let mei_now = Presence {
        person: id(&MEI),
        state: PresenceState::Offline,
        dnd_until_ms: None,
        invisible: false,
    };
    assert_eq!(
        result(&watch, yes(presence::PRESENCES_TYPE, &both)),
        Ok(Reply::Identity(IdentityReply::Presences(vec![
            want, mei_now
        ])))
    );
    let broken = presence::Presences {
        presences: vec![presence::Presence {
            principal_id: vec![1],
            ..mei
        }],
    };
    assert_eq!(
        result(&watch, yes(presence::PRESENCES_TYPE, &broken)),
        Err(BackendError::NotUnderstood),
        "a bad id"
    );

    // Pushed as each watched person changes.
    assert_eq!(
        pushed(presence::PRESENCE_CHANGED, &ada.encode_to_vec()),
        Some(Push::PresenceChanged(want))
    );
    assert_eq!(pushed(presence::PRESENCE_CHANGED, b"\xff"), None);
}

#[test]
fn finding_people_round_trips() {
    let space = [7u8; 16];
    let search = Command::Identity(IdentityCommand::SearchPeople {
        query: "ad".into(),
        workspace: Some(id(&space)),
        limit: 10,
    });
    let asked: people::SearchPeople = sent(&search, people::SEARCH_PEOPLE);
    assert_eq!(
        asked,
        people::SearchPeople {
            query: "ad".into(),
            workspace_id: space.to_vec(),
            limit: 10,
        }
    );
    let anywhere = Command::Identity(IdentityCommand::SearchPeople {
        query: "ad".into(),
        workspace: None,
        limit: 0,
    });
    let asked: people::SearchPeople = sent(&anywhere, people::SEARCH_PEOPLE);
    assert!(asked.workspace_id.is_empty(), "no workspace: empty bytes");

    let found = people::People {
        people: vec![people::PersonFound {
            profile: Some(ada_on_the_wire(None)),
            member: false,
            invited: true,
        }],
    };
    let Ok(Reply::Identity(IdentityReply::People(list))) =
        result(&search, yes(people::PEOPLE_TYPE, &found))
    else {
        panic!("people")
    };
    let Some(PersonFound {
        profile,
        member,
        invited,
    }) = list.first()
    else {
        panic!("one person")
    };
    assert_eq!(
        (profile.id, profile.timezone.as_str(), *member, *invited),
        (id(&ADA), "Africa/Lagos", false, true)
    );
    // Someone found without a profile has no id: not understood.
    let faceless = people::People {
        people: vec![people::PersonFound::default()],
    };
    assert_eq!(
        result(&search, yes(people::PEOPLE_TYPE, &faceless)),
        Err(BackendError::NotUnderstood)
    );
}
