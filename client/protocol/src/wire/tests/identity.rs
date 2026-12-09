//! Profiles in and out of the wire (sessions: the live backend's
//! signed-in tests, over a socket).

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
        Ok(Reply::Identity(IdentityReply::Profiles(vec![Profile {
            id: id(&ada),
            username: "ada".into(),
            display_name: "Ada Okafor".into(),
        }])))
    );
}

#[test]
fn people_are_called_by_their_display_name_then_username() {
    let p = |username: &str, display_name: &str| Profile {
        id: Id::from_bytes([9u8; 16]),
        username: username.into(),
        display_name: display_name.into(),
    };
    assert_eq!(p("ada", "Ada Okafor").name(), "Ada Okafor");
    assert_eq!(p("ada", "  ").name(), "@ada");
    assert_eq!(p("", "").name(), "Someone");
}
