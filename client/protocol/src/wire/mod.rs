//! Commands to frames, and replies, pushes and error frames back, routed
//! by context. Each context's file maps its own commands, replies and
//! pushes; this file names contexts, never a context's command. The one
//! exception is the gateway's own ping (`Command::Ping` / `Reply::Pong`),
//! which belongs to no context (crate docs: how to add a command).

mod access;
mod audit;
mod compliance;
mod conversation;
mod directory;
mod error;
mod gateway;
mod identity;
mod ids;
mod media;
mod messaging;
mod readstate;

use kizuna_client_core::backend::{BackendError, Command, IdError, Push, Reply};
use kizuna_contract_envelope::v1::reply;
use kizuna_contract_envelope::{Any, Body, Frame, Message, frame};

pub use self::error::api_error;
pub use self::gateway::{ClientInfo, heads, hello, hello_resuming, server_info, signed_out_reason};
pub use self::media::uploaded_file;

/// A command as the gateway takes it: its type and payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The catalog's name (`directory.create_invite`).
    pub r#type: &'static str,
    /// The contract's request message, encoded.
    pub payload: Vec<u8>,
}

impl Request {
    /// `message`, sent as `r#type`.
    fn new(r#type: &'static str, message: &impl Message) -> Self {
        Self {
            r#type,
            payload: message.encode_to_vec(),
        }
    }

    /// `r#type` with nothing more to say.
    fn bare(r#type: &'static str) -> Self {
        Self {
            r#type,
            payload: Vec::new(),
        }
    }
}

/// `command` as it goes on the wire: command `req_id`, with
/// `idempotency_key` (`None`: proto3's empty bytes).
#[must_use]
pub fn command_frame(req_id: u64, idempotency_key: Option<Vec<u8>>, command: &Command) -> Frame {
    let Request { r#type, payload } = request(command);
    frame(Body::Command(kizuna_contract_envelope::Command {
        req_id,
        idempotency_key: idempotency_key.unwrap_or_default(),
        r#type: r#type.to_owned(),
        payload,
        ..kizuna_contract_envelope::Command::default()
    }))
}

/// `command`'s type and payload, from its context's file.
#[must_use]
pub fn request(command: &Command) -> Request {
    match command {
        Command::Ping => gateway::ping(),
        Command::Identity(c) => identity::request(c),
        Command::Directory(c) => directory::request(c),
        Command::Conversation(c) => conversation::request(c),
        Command::Messaging(c) => messaging::request(c),
        Command::ReadState(c) => readstate::request(c),
        Command::Media(c) => media::request(c),
        Command::Access(c) => access::request(c),
        Command::Audit(c) => audit::request(c),
        Command::Compliance(c) => compliance::request(c),
    }
}

/// Why the server's answer is not the app's [`Reply`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    /// The server said no (its error frame, kept whole), or the answer
    /// isn't the one the command takes: another type, undecodable, or
    /// none.
    Error(BackendError),
    /// The yes carries a bad id (not 16 bytes, or nil): not understood,
    /// whole, since an id is never guessed or left out. `type_url` says
    /// which answer, for the host's log; never its contents.
    BadId { type_url: String, error: IdError },
}

impl From<Unread> for BackendError {
    fn from(unread: Unread) -> Self {
        match unread {
            Unread::Error(e) => e,
            Unread::BadId { .. } => Self::NotUnderstood,
        }
    }
}

/// The app's answer to `command` from the server's `answer`.
///
/// # Errors
/// The server's refusal, an answer that isn't `command`'s, or one with a
/// bad id ([`Unread`]).
pub fn reply(command: &Command, answer: Option<reply::Result>) -> Result<Reply, Unread> {
    match answer {
        Some(reply::Result::Ok(any)) => answered(command, &any).map_err(|fault| match fault {
            Fault::NotUnderstood => Unread::Error(BackendError::NotUnderstood),
            Fault::Id(error) => Unread::BadId {
                type_url: any.type_url.clone(),
                error,
            },
        }),
        Some(reply::Result::Error(e)) => Err(Unread::Error(BackendError::Api(api_error(e)))),
        None => Err(Unread::Error(BackendError::NotUnderstood)),
    }
}

/// The server's yes to `command`, read by its context.
fn answered(command: &Command, any: &Any) -> Result<Reply, Fault> {
    match command {
        Command::Ping => Ok(Reply::Pong),
        Command::Identity(c) => identity::reply(c, any).map(Reply::Identity),
        Command::Directory(c) => directory::reply(c, any).map(Reply::Directory),
        Command::Conversation(c) => conversation::reply(c, any).map(Reply::Conversation),
        Command::Messaging(c) => messaging::reply(c, any).map(Reply::Messaging),
        Command::ReadState(c) => readstate::reply(c, any).map(Reply::ReadState),
        Command::Media(c) => media::reply(c, any).map(Reply::Media),
        Command::Access(c) => access::reply(c, any).map(Reply::Access),
        Command::Audit(c) => audit::reply(c, any).map(Reply::Audit),
        Command::Compliance(c) => compliance::reply(c, any).map(Reply::Compliance),
    }
}

/// A pushed event this build knows, by its context (the event type's
/// prefix): `None` for one it doesn't know (a newer server's) or can't
/// decode.
///
/// # Errors
/// The bad id of an event that carries one: skipped, and the host's log
/// says so (nothing waits on a push, so there is nobody else to tell).
pub fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    match kind.split_once('.').map(|(context, _)| context) {
        Some("identity") => identity::push(kind, payload),
        Some("directory") => directory::push(kind, payload),
        Some("conversation") => conversation::push(kind, payload),
        Some("messaging") => messaging::push(kind, payload),
        Some("readstate") => readstate::push(kind, payload),
        Some("access") => access::push(kind, payload),
        Some("audit") => audit::push(kind, payload),
        Some("compliance") => compliance::push(kind, payload),
        _ => Ok(None),
    }
}

/// Why a yes from the server wasn't read (inside the crate; [`reply`]
/// adds which answer).
#[derive(Debug)]
enum Fault {
    /// Not the answer the command takes, or undecodable.
    NotUnderstood,
    /// It carries a bad id.
    Id(IdError),
}

impl From<IdError> for Fault {
    fn from(e: IdError) -> Self {
        Self::Id(e)
    }
}

/// `any` as message `M`, when it is of type `type_url`; another type, or
/// bytes that don't decode, aren't understood.
fn decode<M: Message + Default>(any: &Any, type_url: &str) -> Result<M, Fault> {
    if any.type_url != type_url {
        return Err(Fault::NotUnderstood);
    }
    M::decode(any.value.as_slice()).map_err(|_| Fault::NotUnderstood)
}

#[cfg(test)]
mod tests;
