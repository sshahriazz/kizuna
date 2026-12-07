//! Pins (slice 7.5): the payloads in `proto/kizuna/messaging/v1/pins.proto`
//! (the op table is there), the commands' names and the limit.

pub use super::generated::{FetchPins, Pin, PinChanged, PinMessage, Pinned, Pins, UnpinMessage};

/// `Command.type`: [`PinMessage`] → [`Pinned`] (may pin in the channel).
pub const PIN_MESSAGE: &str = "messaging.pin_message";
/// `Command.type`: [`UnpinMessage`] → [`Pinned`] (may pin in the channel).
pub const UNPIN_MESSAGE: &str = "messaging.unpin_message";
/// `Command.type`: [`FetchPins`] → [`Pins`] (sees the channel).
pub const FETCH_PINS: &str = "messaging.fetch_pins";
/// `Event.type`: [`PinChanged`], to the channel's subscribers.
pub const MESSAGE_PINNED: &str = "messaging.message_pinned";
/// `Event.type`: [`PinChanged`], to the channel's subscribers.
pub const MESSAGE_UNPINNED: &str = "messaging.message_unpinned";
/// [`Pinned`] as the reply's `Any`.
pub const PINNED_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Pinned";
/// [`Pins`] as the reply's `Any`.
pub const PINS_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Pins";

/// The most pins a channel holds (as Discord): the pins panel is one page.
pub const PINS_MAX: i32 = 50;

/// Without pin in the channel (or no such channel: the same answer).
pub const CANNOT_PIN: &str = "You can't pin messages in this channel.";
/// A new pin in a channel that has [`PINS_MAX`].
pub const TOO_MANY_PINS: &str = "This channel has as many pins as it can. Unpin one to make room.";
