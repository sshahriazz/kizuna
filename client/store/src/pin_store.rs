//! Pinned messages (slice 7.5): each channel's pins panel, newest pin
//! first, fetched when it opens (`messaging.fetch_pins`, one page) and
//! again on every signed-in connection not resumed.
//!
//! - A pin pushed (or yours) makes the panel stale: the pinned message
//!   isn't in the push, so the caller fetches it again
//!   ([`Pins::take_stale`]). An unpin, an edit or a delete pushed changes
//!   the panel at once.
//! - The count the header shows is the channel's head's
//!   ([`crate::Messages::pin_count`]).
//! - Signing out or in forgets them.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, MessageId, MessagingReply, Pin, Push, Reply,
};

/// One channel's pins panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Panel {
    pins: Vec<Pin>,
    loaded: bool,
    fetching: Option<CommandId>,
    error: Option<String>,
    /// A pin came that the list hasn't got: fetch it again.
    stale: bool,
}

/// The pins store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pins {
    panels: BTreeMap<ChannelId, Panel>,
}

impl Pins {
    /// `channel`'s pins, newest pin first (empty until fetched).
    #[must_use]
    pub fn get(&self, channel: ChannelId) -> &[Pin] {
        self.panels.get(&channel).map_or(&[], |p| &p.pins)
    }

    /// `channel`'s pins have arrived once.
    #[must_use]
    pub fn loaded(&self, channel: ChannelId) -> bool {
        self.panels.get(&channel).is_some_and(|p| p.loaded)
    }

    /// A fetch of `channel`'s pins is on its way.
    #[must_use]
    pub fn fetching(&self, channel: ChannelId) -> bool {
        self.panels
            .get(&channel)
            .is_some_and(|p| p.fetching.is_some())
    }

    /// Why the last fetch of `channel`'s pins failed, if it did.
    #[must_use]
    pub fn error(&self, channel: ChannelId) -> Option<&str> {
        self.panels.get(&channel)?.error.as_deref()
    }

    /// The channels whose pins were asked for (fetched again on every
    /// signed-in connection).
    pub fn channels(&self) -> impl Iterator<Item = ChannelId> + '_ {
        self.panels.keys().copied()
    }

    /// Fetch `id` of `channel`'s pins went; true if loading starts to show.
    pub fn asked(&mut self, id: CommandId, channel: ChannelId) -> bool {
        let panel = self.panels.entry(channel).or_default();
        panel.stale = false;
        panel.fetching.replace(id).is_none()
    }

    /// The panels a pin came to that they haven't got (once each): the
    /// caller fetches them again.
    pub fn take_stale(&mut self) -> Vec<ChannelId> {
        self.panels
            .iter_mut()
            .filter_map(|(c, p)| std::mem::take(&mut p.stale).then_some(*c))
            .collect()
    }

    /// Forgets them (signed out, or someone else signed in); the channels
    /// that had a panel.
    pub fn clear(&mut self) -> Vec<ChannelId> {
        std::mem::take(&mut self.panels).into_keys().collect()
    }

    /// The server's answer to command `id`; the channel whose pins it
    /// changed, if any.
    pub fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<ChannelId> {
        let (channel, panel) = self
            .panels
            .iter_mut()
            .find(|(_, p)| p.fetching == Some(id))?;
        panel.fetching = None;
        match result {
            Ok(Reply::Messaging(MessagingReply::Pins(pins))) => {
                panel.pins.clone_from(pins);
                panel.loaded = true;
                panel.error = None;
            }
            Ok(_) => panel.error = Some(BackendError::NotUnderstood.message().to_owned()),
            Err(e) => panel.error = Some(e.message().to_owned()),
        }
        Some(*channel)
    }

    /// Something the server pushed; the channel whose pins it changed, if
    /// any.
    pub fn pushed(&mut self, push: &Push) -> Option<ChannelId> {
        match push {
            Push::MessagePinned(change) => {
                let panel = self.panels.get_mut(&change.channel)?;
                let listed = panel.pins.iter().any(|p| p.message.id == change.message);
                panel.stale |= !listed;
                None
            }
            Push::MessageUnpinned(change) => self.unpinned(change.channel, change.message),
            Push::MessageDeleted(gone) => self.unpinned(gone.channel, gone.message),
            Push::MessageEdited(now) => {
                let panel = self.panels.get_mut(&now.channel_id)?;
                let pin = panel.pins.iter_mut().find(|p| p.message.id == now.id)?;
                pin.message = (**now).clone();
                Some(now.channel_id)
            }
            _ => None,
        }
    }

    fn unpinned(&mut self, channel: ChannelId, message: MessageId) -> Option<ChannelId> {
        let panel = self.panels.get_mut(&channel)?;
        let before = panel.pins.len();
        panel.pins.retain(|p| p.message.id != message);
        (panel.pins.len() != before).then_some(channel)
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ChatMessage, MessageGone, MessageKind, Person, PinChange};

    use super::*;
    use crate::test_id as id;

    fn pin(name: &str) -> Pin {
        Pin {
            message: ChatMessage::new(
                id("general"),
                id(name),
                1,
                id("mei"),
                MessageKind::Text(name.into()),
                1,
            ),
            pinned_by: Some(id::<Person>("ada")),
            pinned_at_ms: 2,
        }
    }

    fn change(message: &str) -> PinChange {
        PinChange {
            channel: id("general"),
            message: id(message),
            person: id("ada"),
            pin_count: 1,
            seq: 3,
        }
    }

    #[test]
    fn pins_load_once_asked_and_follow_pins_unpins_and_deletes() {
        let mut p = Pins::default();
        let general = id("general");
        assert!(p.asked(1, general));
        assert!(!p.asked(2, general), "loading already shows");
        assert_eq!(p.replied(1, &Ok(Reply::Pong)), None, "superseded");
        let pins = Ok(Reply::Messaging(MessagingReply::Pins(vec![
            pin("plan"),
            pin("notes"),
        ])));
        assert_eq!(p.replied(2, &pins), Some(general));
        assert!(p.loaded(general) && !p.fetching(general));

        assert_eq!(p.pushed(&Push::MessagePinned(change("plan"))), None);
        assert!(p.take_stale().is_empty(), "listed already");
        p.pushed(&Push::MessagePinned(change("new")));
        assert_eq!(p.take_stale(), [general]);
        assert!(p.take_stale().is_empty(), "once");

        assert_eq!(
            p.pushed(&Push::MessageUnpinned(change("plan"))),
            Some(general)
        );
        assert_eq!(
            p.pushed(&Push::MessageDeleted(MessageGone {
                channel: general,
                message: id("notes"),
            })),
            Some(general)
        );
        assert!(p.get(general).is_empty());
        assert_eq!(p.clear(), [general]);
        assert!(!p.loaded(general));
    }
}
