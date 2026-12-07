//! Pins, saved messages and scheduled messages (slice 7.5). Split from
//! [`super`] to keep it small.

use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_messaging::{Message as _, pins as p, saved as s, scheduled as sch};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::channels;
use crate::gateway::registry::Push;
use crate::workspaces;

/// `messaging.pin_message` / `messaging.unpin_message` (`pin`): committed,
/// answered `Pinned`, then the channel's subscribers who may see it (this
/// connection included) hear `messaging.message_pinned` or `_unpinned`,
/// and a pin's "pinned a message" goes out as any message. Doing it twice
/// is answered unchanged and nobody hears.
pub(super) async fn pin(command: &Command, commands: &Commands, pin: bool) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let done = if pin {
        let Ok(asked) = p::PinMessage::decode(command.payload.as_slice()) else {
            return invalid(workspaces::MALFORMED);
        };
        commands
            .workspaces
            .pin_message(caller.principal, &asked)
            .await
    } else {
        let Ok(asked) = p::UnpinMessage::decode(command.payload.as_slice()) else {
            return invalid(workspaces::MALFORMED);
        };
        commands
            .workspaces
            .unpin_message(caller.principal, &asked)
            .await
    };
    match done {
        Ok((pinned, update)) => {
            if let Some(update) = update {
                channels::deliver_pin(commands.here(), &update).await;
            }
            ok(p::PINNED_TYPE, pinned.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.fetch_pins` (see): the channel's pins, newest first.
pub(super) async fn fetch_pins(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = p::FetchPins::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_pins(caller.principal, &asked)
        .await
    {
        Ok(pins) => ok(p::PINS_TYPE, pins.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `messaging.set_saved`: committed, answered `SavedUpdated`, then the
/// person's other sessions hear `messaging.saved_updated` (unsaving what
/// wasn't saved: nobody).
pub(super) async fn set_saved(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = s::SetSaved::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .set_saved(caller.principal, &asked)
        .await
    {
        Ok((updated, changed)) => {
            let payload = updated.encode_to_vec();
            if changed {
                commands.sessions.push_to(
                    caller.principal,
                    caller.session,
                    &Push::new(s::SAVED_UPDATED, payload.clone()),
                );
            }
            ok(s::SAVED_UPDATED_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.fetch_saved`: your saved messages, a page, newest first.
pub(super) async fn fetch_saved(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = s::FetchSaved::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_saved(caller.principal, &asked)
        .await
    {
        Ok(items) => ok(s::SAVED_ITEMS_TYPE, items.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `messaging.schedule_message`, `reschedule_message` and
/// `cancel_scheduled_message`: committed, answered `ScheduledUpdated`,
/// then the author's other sessions hear `messaging.scheduled_updated`.
pub(super) async fn scheduled(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let w = &commands.workspaces;
    let payload = command.payload.as_slice();
    let done = match command.r#type.as_str() {
        sch::SCHEDULE_MESSAGE => match sch::ScheduleMessage::decode(payload) {
            Ok(asked) => w.schedule_message(caller.principal, &asked).await,
            Err(_) => return invalid(workspaces::MALFORMED),
        },
        sch::RESCHEDULE_MESSAGE => match sch::RescheduleMessage::decode(payload) {
            Ok(asked) => w.reschedule_message(caller.principal, &asked).await,
            Err(_) => return invalid(workspaces::MALFORMED),
        },
        _ => match sch::CancelScheduledMessage::decode(payload) {
            Ok(asked) => w.cancel_scheduled_message(caller.principal, &asked).await,
            Err(_) => return invalid(workspaces::MALFORMED),
        },
    };
    match done {
        Ok(updated) => {
            let payload = updated.encode_to_vec();
            commands.sessions.push_to(
                caller.principal,
                caller.session,
                &Push::new(sch::SCHEDULED_UPDATED, payload.clone()),
            );
            ok(sch::SCHEDULED_UPDATED_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.fetch_scheduled`: your messages waiting to be sent.
pub(super) async fn fetch_scheduled(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if sch::FetchScheduled::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    match commands.workspaces.fetch_scheduled(caller.principal).await {
        Ok(waiting) => ok(sch::SCHEDULED_MESSAGES_TYPE, waiting.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
