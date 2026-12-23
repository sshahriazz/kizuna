//! The pins panel (slice 7.5; the right panel's "Pinned messages", the
//! sample's `messaging.pins`): the channel's pinned messages, newest pin
//! first, each with its author, time and words, and Unpin for those who
//! may pin.
//!
//! - **Topics:** [`Topic::Pins`] of the channel (the list, loading,
//!   failure), [`Topic::Head`] of the channel (its pin count, the header's
//!   too, for the heading), [`Topic::People`] (names) and [`Topic::Access`] of the
//!   workspace (may the person pin here: a DM's pins have no workspace,
//!   and its people may).

use std::sync::Arc;

use kizuna_client_core::backend::{
    ChannelId, ChatMessage, MessageId, MessageKind, PersonId, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};

use super::words::{PINS_EMPTY, PINS_FAILED, PINS_LOADING, pins_label};
use crate::ViewModel;
use crate::channel::Calendar;
use crate::channel::attachments::words::count_spoken;
use crate::channel::attachments::{AttachmentKind, kind_of};
use crate::channel::words::{DELETED, UNREADABLE};

/// Which channel, and the clock (times are said from now).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinsArgs {
    pub channel: ChannelId,
    /// `None`: a DM's.
    pub workspace: Option<WorkspaceId>,
    pub calendar: Arc<Calendar>,
    pub now_ms: i64,
}

/// A pinned message.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PinRow {
    pub message: MessageId,
    pub author_id: PersonId,
    pub author: String,
    /// "Today 09:14".
    pub time: String,
    pub text: String,
    /// "Priya Raman, Today 09:14: the words".
    pub a11y_label: String,
}

/// The pins panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinsModel {
    pub channel: ChannelId,
    /// "Pinned messages, 4".
    pub heading: String,
    /// Loading, failed, or nothing pinned.
    pub note: Option<&'static str>,
    /// The server's words when the fetch failed (Retry offered).
    pub failed: Option<String>,
    pub rows: Vec<PinRow>,
    /// Unpin is offered; else why not.
    pub may_unpin: bool,
    pub unpin_reason: Option<&'static str>,
}

impl ViewModel for PinsModel {
    type Args = PinsArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        let mut topics = vec![
            Topic::Pins(args.channel),
            Topic::Head(args.channel),
            Topic::People,
        ];
        topics.extend(args.workspace.map(Topic::Access));
        topics
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let pins = engine.pins();
        let channel = args.channel;
        let loaded = pins.loaded(channel);
        let failed = pins.error(channel).map(str::to_owned);
        let today = args.calendar.day(args.now_ms);
        let rows: Vec<PinRow> = pins
            .get(channel)
            .iter()
            .map(|pin| {
                let (author, text) = said(engine, &pin.message);
                let time = args.calendar.time(pin.message.created_at_ms, today).label;
                PinRow {
                    message: pin.message.id,
                    author_id: pin.message.author_id,
                    a11y_label: format!("{author}, {time}: {text}"),
                    author,
                    time,
                    text,
                }
            })
            .collect();
        let note = match (loaded, &failed) {
            (false, Some(_)) => Some(PINS_FAILED),
            (false, None) => Some(PINS_LOADING),
            (true, _) if rows.is_empty() => Some(PINS_EMPTY),
            (true, _) => None,
        };
        let allowed = args
            .workspace
            .map(|w| engine.access().may_in(w, channel, "pin"));
        let (may_unpin, unpin_reason) = match allowed {
            None => (true, None),
            Some(a) if a.is_yes() => (true, None),
            Some(kizuna_client_core::backend::Allowed::No { because, .. }) => {
                (false, Some(because.explain()))
            }
            Some(_) => (false, None),
        };
        // The head's count, as the header says it; the list's own while the
        // head doesn't know of any.
        let count = match engine.messages().pin_count(channel) {
            0 => u32::try_from(rows.len()).unwrap_or(u32::MAX),
            head => head,
        };
        Self {
            channel,
            heading: pins_label(count),
            note,
            failed: failed.filter(|_| !loaded),
            rows,
            may_unpin,
            unpin_reason,
        }
    }
}

/// Who wrote `message` and what it says, as a line.
pub(crate) fn said(engine: &Engine, message: &ChatMessage) -> (String, String) {
    let author = engine.people().name(message.author_id);
    let text = match &message.kind {
        // A picture or a file without words says what it is.
        MessageKind::Text(body) if body.text().trim().is_empty() => {
            let images = message
                .attachments
                .iter()
                .filter(|f| kind_of(f) == AttachmentKind::Image)
                .count();
            count_spoken(images, message.attachments.len() - images)
        }
        MessageKind::Text(body) => body.text().to_owned(),
        MessageKind::Deleted => DELETED.to_owned(),
        MessageKind::Unreadable => UNREADABLE.to_owned(),
        MessageKind::Joined | MessageKind::Pinned { .. } => String::new(),
    };
    (author, text)
}
