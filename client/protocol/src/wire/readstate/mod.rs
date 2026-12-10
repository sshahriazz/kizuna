//! Read state on the wire (C23): marks and every conversation's position
//! (slice 8.3) here; the inbox and alerts (13.1, 13.2: `inbox`) and the
//! notification preferences (8.3, 13.3, 13.4: `prefs`) in their own
//! files. This file routes each command, answer and push.

mod inbox;
mod prefs;

use kizuna_client_core::backend::{
    IdError, Push, ReadState, ReadStateCommand, ReadStatePush, ReadStateReply,
};
use kizuna_contract_envelope::{Any, Message as _};
use kizuna_contract_readstate as readstate;

use super::ids::{all, id, maybe_id};
use super::{Fault, Request, decode};

pub(super) fn request(command: &ReadStateCommand) -> Request {
    match command {
        ReadStateCommand::MarkRead { marks } => Request::new(
            readstate::MARK_READ,
            &readstate::MarkRead {
                marks: marks
                    .iter()
                    .map(|m| readstate::ReadMark {
                        channel_id: m.channel.to_wire(),
                        seq: m.seq,
                    })
                    .collect(),
            },
        ),
        ReadStateCommand::FetchReadStates { workspace } => Request::new(
            readstate::FETCH_READ_STATES,
            &readstate::FetchReadStates {
                workspace_ids: workspace.iter().map(|w| w.to_wire()).collect(),
            },
        ),
        ReadStateCommand::FetchNotifications(query) => inbox::fetch(query),
        ReadStateCommand::SetNotificationsRead { target, read } => inbox::set_read(target, *read),
        ReadStateCommand::FetchNotificationPrefs => Request::new(
            readstate::FETCH_NOTIFICATION_PREFS,
            &readstate::FetchNotificationPrefs {},
        ),
        ReadStateCommand::SetNotificationPrefs(prefs) => prefs::set(prefs),
    }
}

pub(super) fn reply(command: &ReadStateCommand, any: &Any) -> Result<ReadStateReply, Fault> {
    Ok(match command {
        ReadStateCommand::MarkRead { .. } => ReadStateReply::Marked(read_states(any)?),
        ReadStateCommand::FetchReadStates { .. } => ReadStateReply::ReadStates(read_states(any)?),
        ReadStateCommand::FetchNotifications(_) => inbox::page(any)?,
        ReadStateCommand::SetNotificationsRead { .. } => inbox::updated(any)?,
        ReadStateCommand::FetchNotificationPrefs => ReadStateReply::NotificationPrefs(
            prefs::prefs(decode(any, readstate::NOTIFICATION_PREFS_TYPE)?)?,
        ),
        ReadStateCommand::SetNotificationPrefs(_) => ReadStateReply::NotificationPrefsSet(
            prefs::prefs(decode(any, readstate::NOTIFICATION_PREFS_TYPE)?)?,
        ),
    })
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    let pushed = match kind {
        readstate::READ_STATE_UPDATED => readstate::ReadStates::decode(payload)
            .ok()
            .map(|s| all(s.states, state))
            .transpose()?
            .map(ReadStatePush::ReadStates),
        readstate::NOTIFICATION_CREATED => readstate::Notification::decode(payload)
            .ok()
            .map(inbox::notification)
            .transpose()?
            .flatten()
            .map(|n| ReadStatePush::NotificationCreated(Box::new(n))),
        readstate::NOTIFICATION_UPDATED => readstate::NotificationsUpdated::decode(payload)
            .ok()
            .map(inbox::changed)
            .transpose()?
            .map(ReadStatePush::NotificationsUpdated),
        readstate::ALERT => readstate::Alert::decode(payload)
            .ok()
            .map(inbox::alert)
            .transpose()?
            .flatten()
            .map(|a| ReadStatePush::Alert(Box::new(a))),
        readstate::NOTIFICATION_PREFS_UPDATED => readstate::NotificationPrefs::decode(payload)
            .ok()
            .map(prefs::prefs)
            .transpose()?
            .map(ReadStatePush::Prefs),
        _ => None,
    };
    Ok(pushed.map(Push::ReadState))
}

/// The states of a `ReadStates` answer.
fn read_states(any: &Any) -> Result<Vec<ReadState>, Fault> {
    let got: readstate::ReadStates = decode(any, readstate::READ_STATES_TYPE)?;
    Ok(all(got.states, state)?)
}

/// A conversation's state as the app keeps it.
fn state(s: readstate::ReadState) -> Result<ReadState, IdError> {
    Ok(ReadState {
        channel: id(&s.channel_id)?,
        workspace: maybe_id(&s.workspace_id)?,
        last_read_seq: s.last_read_seq,
        last_read_message: maybe_id(&s.last_read_message_id)?,
        mention_count: s.mention_count,
        last_mention_seq: s.last_mention_seq,
    })
}
