//! Each context's commands out as the gateway expects them, and its
//! replies and pushes back as the app keeps them (moved from the live
//! backend's tests, C12): a wrong type or a bad id is not understood.

use kizuna_client_core::backend::{ApiError, BackendError, Command, ErrorCode, Id, Push, Reply};
use kizuna_contract_envelope::Frame;
use kizuna_contract_envelope::v1::reply;

mod conversation;
mod directory;
mod identity;
mod ids;
mod messaging;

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

/// The simulation's post stays off the server; every other command is
/// the server's.
#[test]
fn only_the_simulations_post_is_off_the_server() {
    use kizuna_client_core::backend::{
        ChannelKind, ConversationCommand, DirectoryCommand, HistoryAnchor, IdentityCommand,
        MessagingCommand, RevokeTarget, WorkspaceKind,
    };

    let (workspace, channel) = (id(&[1; 16]), id(&[2; 16]));
    let post = Command::Messaging(MessagingCommand::Post {
        conversation: "c".into(),
        text: "hi".into(),
    });
    let servers: Vec<Command> = vec![
        Command::Ping,
        IdentityCommand::FetchSessions.into(),
        IdentityCommand::RevokeSessions(RevokeTarget::AllOthers).into(),
        IdentityCommand::FetchProfiles { ids: Vec::new() }.into(),
        DirectoryCommand::FetchMyWorkspaces.into(),
        DirectoryCommand::CreateWorkspace {
            name: "w".into(),
            kind: WorkspaceKind::Team,
        }
        .into(),
        DirectoryCommand::CreateInvite {
            workspace,
            expires_in_s: 0,
            max_uses: 0,
        }
        .into(),
        DirectoryCommand::FetchInvites { workspace }.into(),
        DirectoryCommand::RevokeInvite {
            workspace,
            code: "x".into(),
        }
        .into(),
        DirectoryCommand::AcceptInvite { code: "x".into() }.into(),
        ConversationCommand::FetchChannels { workspace }.into(),
        ConversationCommand::CreateChannel {
            workspace,
            name: "c".into(),
            kind: ChannelKind::Text,
            category: None,
            private: false,
            topic: String::new(),
        }
        .into(),
        ConversationCommand::CreateCategory {
            workspace,
            name: "c".into(),
        }
        .into(),
        MessagingCommand::SubscribeChannels {
            channels: vec![channel],
        }
        .into(),
        MessagingCommand::SendMessage {
            channel,
            text: "hi".into(),
        }
        .into(),
        MessagingCommand::FetchHistory {
            channel,
            anchor: HistoryAnchor::Latest,
            limit: 0,
        }
        .into(),
    ];
    for command in &servers {
        assert!(super::on_server(command), "{command:?} is the server's");
    }
    assert!(!super::on_server(&post));
    // It still goes as a type the server refuses (`UNAVAILABLE`).
    assert_eq!(super::request(&post).r#type, "messaging.send");
    assert_eq!(
        result(
            &post,
            Some(reply::Result::Ok(kizuna_contract_envelope::Any::default()))
        ),
        Err(BackendError::NotUnderstood),
        "never a yes"
    );
    // An event of a context this build doesn't know is skipped.
    assert_eq!(pushed("something.newer", &[]), None);
    assert_eq!(pushed("no-dot", &[]), None);
}
