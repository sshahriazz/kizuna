//! Each context's commands out as the gateway expects them, and its
//! replies and pushes back as the app keeps them (moved from the live
//! backend's tests, C12): a wrong type or a bad id is not understood.

use kizuna_client_core::backend::{ApiError, BackendError, Command, ErrorCode, Id, Push, Reply};
use kizuna_contract_envelope::Frame;
use kizuna_contract_envelope::v1::reply;

mod access;
mod attachments;
mod audit;
mod channel_settings;
mod compliance;
mod conversation;
mod directory;
mod discover;
mod editor_round_trip;
mod formatted_sends;
mod forums;
mod identity;
mod ids;
mod keeping;
mod media;
mod members;
mod message_changes;
mod messaging;
mod people;
mod readstate;
mod resync;
mod rich_bodies;
mod talk;
mod workspace_settings;

/// The id these 16 bytes are, typed by where it goes.
fn id<T>(bytes: &[u8; 16]) -> Id<T> {
    Id::from_bytes(*bytes)
}

/// The server's `FORBIDDEN`, in its words (no error id: the tests' frames
/// leave it out).
fn forbidden(why: &str) -> Result<Reply, BackendError> {
    Err(BackendError::Api(ApiError::new(ErrorCode::Forbidden, why)))
}

/// The app's answer, as the live backend hands it over.
fn result(command: &Command, answer: Option<reply::Result>) -> Result<Reply, BackendError> {
    super::reply(command, answer).map_err(BackendError::from)
}

/// A push, as the live backend hands it over (a bad id: skipped).
fn pushed(kind: &str, payload: &[u8]) -> Option<Push> {
    super::push(kind, payload).unwrap_or(None)
}

/// What `command` puts on the wire, as the contract's message `M`, once
/// its type is checked to be `r#type`.
fn sent<M: kizuna_contract_envelope::Message + Default>(command: &Command, r#type: &str) -> M {
    let request = super::request(command);
    assert_eq!(request.r#type, r#type);
    M::decode(request.payload.as_slice()).expect("the contract's message")
}

/// The server's yes: `message`, as `type_url`.
fn yes(type_url: &str, message: &impl kizuna_contract_envelope::Message) -> Option<reply::Result> {
    Some(reply::Result::Ok(kizuna_contract_envelope::Any {
        type_url: type_url.into(),
        value: message.encode_to_vec(),
    }))
}

/// The frame for `command`.
fn wire(req_id: u64, idempotency_key: Option<Vec<u8>>, command: &Command) -> Frame {
    super::command_frame(req_id, idempotency_key, command)
}

/// A bad id in a yes is named for the log: which answer, and why.
#[test]
fn a_bad_id_names_the_answer() {
    use kizuna_client_core::backend::{IdError, IdentityCommand};
    use kizuna_contract_envelope::{Any, Message as _};
    use kizuna_contract_identity::profiles;

    let found = profiles::Profiles {
        profiles: vec![profiles::Profile {
            principal_id: vec![1, 2],
            ..Default::default()
        }],
    };
    let got = super::reply(
        &Command::Identity(IdentityCommand::FetchProfiles { ids: Vec::new() }),
        Some(reply::Result::Ok(Any {
            type_url: profiles::PROFILES_TYPE.into(),
            value: found.encode_to_vec(),
        })),
    );
    assert_eq!(
        got,
        Err(super::Unread::BadId {
            type_url: profiles::PROFILES_TYPE.into(),
            error: IdError::Length(2),
        })
    );
    assert_eq!(
        got.map_err(BackendError::from),
        Err(BackendError::NotUnderstood)
    );
}

/// An event of a context this build doesn't know is skipped.
#[test]
fn events_of_unknown_contexts_are_skipped() {
    assert_eq!(pushed("something.newer", &[]), None);
    assert_eq!(pushed("no-dot", &[]), None);
}
