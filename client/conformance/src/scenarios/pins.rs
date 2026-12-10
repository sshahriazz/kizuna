//! Messaging's pins: pinning a message (with the "pinned a message" note
//! after it), unpinning, and a channel's pins.

use kizuna_client_core::backend::{
    ChannelId, ErrorCode, MessageId, MessageKind, MessagingCommand, MessagingReply, Push,
};
use kizuna_contract_messaging::{self as messaging, pins};

use super::message_changes::hi_in_general;
use super::{say, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "pin_message",
        covers: &[pins::PIN_MESSAGE],
        run: pin_message,
    },
    Scenario {
        name: "unpin_message",
        covers: &[pins::UNPIN_MESSAGE],
        run: unpin_message,
    },
    Scenario {
        name: "fetch_pins",
        covers: &[pins::FETCH_PINS],
        run: fetch_pins,
    },
];

fn pin(on: bool, channel: ChannelId, message: MessageId) -> MessagingCommand {
    if on {
        MessagingCommand::PinMessage { channel, message }
    } else {
        MessagingCommand::UnpinMessage { channel, message }
    }
}

const PIN_UNCHANGED: MessagingReply = MessagingReply::Pinned {
    changed: false,
    seq: 0,
    pin_count: 0,
};

fn pin_message(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (general, hi) = hi_in_general(w)?;
    same!(
        w.me().messaging(pin(true, general, hi))?,
        MessagingReply::Pinned {
            changed: true,
            seq: 2,
            pin_count: 1
        },
        "pinned"
    );
    let heard = w.me().expect_push("message_pinned", |p| match p {
        Push::MessagePinned(c) if c.message == hi => Some(*c),
        _ => None,
    })?;
    same!(
        (heard.channel, heard.person, heard.pin_count, heard.seq),
        (general, me, 1, 2),
        "heard"
    );
    let note = w
        .me()
        .expect_push("message_posted (pinned a message)", |p| match p {
            Push::MessagePosted(m, _) if m.kind == MessageKind::Pinned { message: hi } => {
                Some((m.seq, m.author_id))
            }
            _ => None,
        })?;
    same!(note, (3, me), "\"pinned a message\" after it");
    same!(
        w.me().messaging(pin(true, general, hi))?,
        PIN_UNCHANGED,
        "pinned already: unchanged"
    );
    w.me().expect_quiet("message_pinned again", |p| {
        matches!(p, Push::MessagePinned(_))
    })?;
    w.me().refused(
        pin(true, general, unknown()),
        ErrorCode::NotFound,
        messaging::NO_SUCH_MESSAGE,
    )?;
    w.me().refused(
        pin(true, unknown(), hi),
        ErrorCode::Forbidden,
        pins::CANNOT_PIN,
    )
}

fn unpin_message(w: &mut dyn World) -> Result<(), Failure> {
    let (general, hi) = hi_in_general(w)?;
    w.me().messaging(pin(true, general, hi))?;
    same!(
        w.me().messaging(pin(false, general, hi))?,
        MessagingReply::Pinned {
            changed: true,
            seq: 4,
            pin_count: 0
        },
        "unpinned, after the pin and its note"
    );
    w.me().expect_push("message_unpinned", |p| match p {
        Push::MessageUnpinned(c) if c.message == hi => Some(c.pin_count),
        _ => None,
    })?;
    same!(
        w.me().messaging(pin(false, general, hi))?,
        PIN_UNCHANGED,
        "not pinned: unchanged"
    );
    w.me().refused(
        pin(false, unknown(), hi),
        ErrorCode::Forbidden,
        pins::CANNOT_PIN,
    )
}

fn fetch_pins(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (general, hi) = hi_in_general(w)?;
    let pinned = |w: &mut dyn World| -> Result<Vec<(MessageId, Option<_>)>, Failure> {
        let got = w
            .me()
            .messaging(MessagingCommand::FetchPins { channel: general })?;
        let got = want!(got, MessagingReply::Pins(p) => p);
        Ok(got.iter().map(|p| (p.message.id, p.pinned_by)).collect())
    };
    same!(pinned(w)?, [], "none yet");
    let later = say(w, general, "later")?;
    for message in [hi, later] {
        w.me().messaging(pin(true, general, message))?;
    }
    same!(
        pinned(w)?,
        [(later, Some(me)), (hi, Some(me))],
        "newest pin first, with who pinned it"
    );
    w.me().messaging(pin(false, general, later))?;
    same!(pinned(w)?, [(hi, Some(me))], "unpinned: gone");
    w.me().refused(
        MessagingCommand::FetchPins { channel: unknown() },
        ErrorCode::Forbidden,
        messaging::CANNOT_READ,
    )
}
