//! The mock person's profile, status, layout and presence, others'
//! presence, and finding people (C19).

use kizuna_contract_identity::{people, preferences, presence, profiles};

use super::*;
use crate::backend::{
    CustomStatus, IdentityCommand, IdentityReply, LayoutPatch, PresenceChange, PresenceState,
    ProfilePatch,
};
use crate::mock::{ME_ID, person_id};

fn identity(result: Result<Reply, BackendError>) -> IdentityReply {
    match result {
        Ok(Reply::Identity(reply)) => reply,
        other => panic!("an identity answer, got {other:?}"),
    }
}

#[test]
fn the_profile_and_status_change_like_the_server_s() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected().with_wall_clock(1_000);
    let rename = ProfilePatch(profiles::UpdateProfile {
        display_name: Some("Ada O.".into()),
        pronouns: Some("she/they".into()),
        ..profiles::UpdateProfile::default()
    });
    let IdentityReply::Profile(me) =
        identity(ask(&mut b, IdentityCommand::UpdateProfile(rename), t))
    else {
        panic!("the profile")
    };
    assert_eq!(
        (me.id, me.display_name.as_str(), me.pronouns.as_str()),
        (ME_ID, "Ada O.", "she/they")
    );
    // Fetched, it is the profile now.
    assert_eq!(
        identity(ask(
            &mut b,
            IdentityCommand::FetchProfiles { ids: vec![ME_ID] },
            t
        )),
        IdentityReply::Profiles(vec![me])
    );
    // The contract's rules: an empty name is refused, nothing kept.
    let blank = ProfilePatch(profiles::UpdateProfile {
        display_name: Some("   ".into()),
        ..profiles::UpdateProfile::default()
    });
    assert!(matches!(
        ask(&mut b, IdentityCommand::UpdateProfile(blank), t),
        Err(BackendError::Api(e)) if e.code == ErrorCode::Invalid
    ));

    let lunch = CustomStatus {
        emoji: "🍜".into(),
        text: "Lunch".into(),
        expires_at_ms: Some(5_000),
    };
    let IdentityReply::Profile(me) =
        identity(ask(&mut b, IdentityCommand::SetStatus(lunch.clone()), t))
    else {
        panic!("the profile")
    };
    assert_eq!(me.status, Some(lunch));
    // Already over: refused.
    let over = CustomStatus {
        emoji: String::new(),
        text: "Gone".into(),
        expires_at_ms: Some(10),
    };
    assert!(ask(&mut b, IdentityCommand::SetStatus(over), t).is_err());
    // Nothing in it clears it.
    let IdentityReply::Profile(me) = identity(ask(
        &mut b,
        IdentityCommand::SetStatus(CustomStatus::default()),
        t,
    )) else {
        panic!("the profile")
    };
    assert_eq!(me.status, None);
}

#[test]
fn the_layout_is_kept_like_the_server_s() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let IdentityReply::Synced { layout, .. } =
        identity(ask(&mut b, IdentityCommand::FetchPreferences, t))
    else {
        panic!("synced")
    };
    assert_eq!(layout.version, 0, "never changed");
    let wider = LayoutPatch(preferences::UpdateLayout {
        set: Some(preferences::LayoutState {
            sidebar_width: Some(300),
            ..preferences::LayoutState::default()
        }),
        ..preferences::UpdateLayout::default()
    });
    let IdentityReply::Layout(now) =
        identity(ask(&mut b, IdentityCommand::UpdateLayout(wider.clone()), t))
    else {
        panic!("the layout")
    };
    assert_eq!((now.sidebar_width, now.version), (Some(300), 1));
    // The same again changes nothing, so nothing is written.
    let IdentityReply::Layout(same) =
        identity(ask(&mut b, IdentityCommand::UpdateLayout(wider), t))
    else {
        panic!("the layout")
    };
    assert_eq!(same.version, 1);
    let narrow = LayoutPatch(preferences::UpdateLayout {
        set: Some(preferences::LayoutState {
            sidebar_width: Some(10),
            ..preferences::LayoutState::default()
        }),
        ..preferences::UpdateLayout::default()
    });
    assert!(matches!(
        ask(&mut b, IdentityCommand::UpdateLayout(narrow), t),
        Err(BackendError::Api(e)) if e.code == ErrorCode::Invalid
    ));
    let IdentityReply::Synced { layout, .. } =
        identity(ask(&mut b, IdentityCommand::FetchPreferences, t))
    else {
        panic!("synced")
    };
    assert_eq!(layout, now);
}

#[test]
fn presence_is_set_and_watched_like_the_server_s() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let IdentityReply::Presence(mine) = identity(ask(
        &mut b,
        IdentityCommand::SetPresence(PresenceChange {
            state: Some(PresenceState::Dnd),
            ..PresenceChange::default()
        }),
        t,
    )) else {
        panic!("a presence")
    };
    assert_eq!((mine.person, mine.state), (ME_ID, PresenceState::Dnd));

    // Watching: each one known, once; an unknown id is left out.
    let mei = person_id("mei");
    let IdentityReply::Presences(now) = identity(ask(
        &mut b,
        IdentityCommand::SubscribePresence {
            people: vec![mei, mei, foreign_id(9), ME_ID],
        },
        t,
    )) else {
        panic!("presences")
    };
    // By id, as the server lists them.
    let mut want = vec![(mei, PresenceState::Online), (ME_ID, PresenceState::Dnd)];
    want.sort_by_key(|(id, _)| *id);
    assert_eq!(
        now.iter().map(|p| (p.person, p.state)).collect::<Vec<_>>(),
        want
    );
    let crowd = (0..=presence::WATCH_MAX)
        .map(|n| foreign_id(u32::try_from(n).unwrap_or(0) + 10))
        .collect();
    assert_eq!(
        ask(
            &mut b,
            IdentityCommand::SubscribePresence { people: crowd },
            t
        ),
        refused(ErrorCode::Invalid, presence::TOO_MANY_PEOPLE)
    );
}

#[test]
fn people_are_found_like_the_server_finds_them() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let search = |query: &str, workspace| IdentityCommand::SearchPeople {
        query: query.into(),
        workspace,
        limit: 0,
    };
    let IdentityReply::People(found) = identity(ask(&mut b, search("me", None), t)) else {
        panic!("people")
    };
    let first = found.first().map(|f| f.profile.username.as_str());
    assert_eq!(first, Some("mei.chen"));
    assert!(
        found.iter().all(|f| f.profile.id != ME_ID),
        "never the asker"
    );
    assert_eq!(
        ask(&mut b, search(" ", None), t),
        refused(ErrorCode::Invalid, people::BAD_QUERY)
    );
    // Asked about a workspace the person isn't in: refused.
    assert_eq!(
        ask(&mut b, search("me", Some(foreign_id(3))), t),
        refused(
            ErrorCode::Forbidden,
            kizuna_contract_directory::NOT_A_MEMBER
        )
    );
}
