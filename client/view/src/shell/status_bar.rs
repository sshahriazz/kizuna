//! The status bar and the connection banner (docs/04 §9.5 "Status bar",
//! "Connection banner"; §11.3: the connection's state and slow mode are
//! announced politely).
//!
//! Two models on the same topic, so each region redraws only for what it
//! shows: the round trip moves with every heartbeat and redraws the status
//! bar alone; the banner's model changes only when the connection goes
//! down or comes back.
//!
//! - [`StatusBarModel`]: [`Topic::Connection`] (the status and its round
//!   trip, whether it was down), [`Topic::Outbox`] (what is unanswered or
//!   waiting: syncing) and [`Topic::SlowDown`] (the server limiting you).
//!   Its arguments carry the time (rule 7: no clock reads here), for
//!   [`Engine::slow_down`].
//! - [`BannerModel`]: [`Topic::Connection`] only.

use kizuna_client_core::backend::Status;
use kizuna_client_core::time::Moment;
use kizuna_client_engine::{Engine, Topic};

use crate::{Tone, ViewModel};

/// "Connected".
pub const CONNECTED: &str = "Connected";
/// "Connecting…" (at start, before the first connection).
pub const CONNECTING: &str = "Connecting…";
/// "Reconnecting…" (it was up, and is coming back).
pub const RECONNECTING: &str = "Reconnecting…";
/// "Offline".
pub const OFFLINE: &str = "Offline";
/// "Can't connect" (it stopped trying by itself: Retry, owner D13).
pub const CANT_CONNECT: &str = "Can't connect";
/// Nothing waiting.
pub const SYNCED: &str = "Synced";
/// Something sent and not yet answered, or waiting to go.
pub const SYNCING: &str = "Syncing…";
/// The server is limiting you.
pub const SLOW_DOWN: &str = "Slow down";

/// The connection, as the status bar and the banner show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Link {
    /// Opening the first connection (or asleep before ever being down).
    Connecting,
    Connected,
    /// It was up, and is coming back.
    Reconnecting,
    Offline,
    /// It failed again and again and stopped trying: Retry.
    CantConnect,
}

impl Link {
    /// The connection now: connecting again after being down counts as
    /// reconnecting; asleep reads as it was (nobody sees it).
    #[must_use]
    pub fn of(status: Status, was_down: bool) -> Self {
        match status {
            Status::Connected { .. } => Self::Connected,
            Status::Offline => Self::Offline,
            Status::Failed => Self::CantConnect,
            Status::Reconnecting { .. } => Self::Reconnecting,
            Status::Connecting | Status::Suspended if was_down => Self::Reconnecting,
            Status::Connecting | Status::Suspended => Self::Connecting,
        }
    }

    /// Its words.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Connecting => CONNECTING,
            Self::Connected => CONNECTED,
            Self::Reconnecting => RECONNECTING,
            Self::Offline => OFFLINE,
            Self::CantConnect => CANT_CONNECT,
        }
    }

    /// Its dot's tone: success connected, warning on the way, danger
    /// offline or failing.
    #[must_use]
    pub const fn tone(self) -> Tone {
        match self {
            Self::Connected => Tone::Success,
            Self::Connecting | Self::Reconnecting => Tone::Warning,
            Self::Offline | Self::CantConnect => Tone::Danger,
        }
    }
}

/// What the status bar shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBarModel {
    pub link: Link,
    /// "Connected".
    pub link_label: String,
    /// "42 ms", while connected.
    pub round_trip: Option<String>,
    /// Something is unanswered or waiting (the view shows "Syncing…" once
    /// it has lasted `delay-pending`; [`SYNCED`] until then).
    pub syncing: bool,
    /// The server is limiting you: [`SLOW_DOWN`].
    pub slow_down: bool,
    /// What screen readers hear, politely, when it changes: the connection,
    /// and "Slow down" while limited. Neither the round trip nor syncing is
    /// in it: they change all the time and would interrupt.
    pub a11y_label: String,
}

impl ViewModel for StatusBarModel {
    /// The time now (for the slow-down countdown).
    type Args = Moment;

    fn topics(_engine: &Engine, _now: &Moment) -> Vec<Topic> {
        vec![Topic::Connection, Topic::Outbox, Topic::SlowDown]
    }

    fn build(engine: &Engine, now: &Moment) -> Self {
        let status = engine.status();
        let link = Link::of(status, engine.was_down());
        let round_trip = match status {
            Status::Connected { rtt } => Some(format!("{} ms", rtt.as_millis())),
            _ => None,
        };
        let slow_down = engine.slow_down(*now).is_some();
        let a11y_label = if slow_down {
            format!("{}, {}", link.label(), SLOW_DOWN.to_lowercase())
        } else {
            link.label().to_owned()
        };
        Self {
            link,
            link_label: link.label().to_owned(),
            round_trip,
            syncing: engine.unanswered() > 0 || engine.waiting() > 0,
            slow_down,
            a11y_label,
        }
    }
}

/// What the connection banner says, when it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkBanner {
    /// "You're offline. Messages will send when you're back."
    Offline,
    /// "Reconnecting…"
    Reconnecting,
    /// "Can't connect to the server. Messages will send once it's back."
    /// with Retry.
    CantConnect,
}

/// The connection banner: shown while offline, reconnecting or failing, nothing
/// otherwise (connecting at start shows what was saved, no banner).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BannerModel {
    pub banner: Option<LinkBanner>,
}

impl ViewModel for BannerModel {
    type Args = ();

    fn topics(_engine: &Engine, _args: &()) -> Vec<Topic> {
        vec![Topic::Connection]
    }

    fn build(engine: &Engine, _args: &()) -> Self {
        let banner = match Link::of(engine.status(), engine.was_down()) {
            Link::Offline => Some(LinkBanner::Offline),
            Link::Reconnecting => Some(LinkBanner::Reconnecting),
            Link::CantConnect => Some(LinkBanner::CantConnect),
            Link::Connecting | Link::Connected => None,
        };
        Self { banner }
    }
}
