//! An OS notification's tag: its identity at the OS (the same alert again
//! replaces it), written so that a press on it still finds its way when the
//! app that posted it is gone. The OS keeps notifications after a quit and
//! hands back only the tag, so it carries whose it is, the conversation and
//! the message: ids, no words and no names.
//!
//! `kizuna:<me>:<notification>:<workspace>:<conversation>:<message>:<seq>`,
//! `-` for what an alert doesn't have.

use kizuna_client_core::backend::{Alert, ChannelId, Id, NotificationId, PersonId};

use super::opening::Destination;

const APP: &str = "kizuna";
const NONE: &str = "-";

/// What a tag says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tag {
    /// Whose notification it is: another account's is nobody's to open.
    pub me: Option<PersonId>,
    pub notification: Option<NotificationId>,
    pub to: Destination,
    /// The message's place in the conversation (0: none, a reaction).
    pub seq: u64,
}

fn written<T>(id: Option<Id<T>>) -> String {
    id.map_or_else(|| NONE.to_owned(), |id| id.to_string())
}

/// An id, or none; `None` for neither.
fn read<T>(text: &str) -> Option<Option<Id<T>>> {
    if text == NONE {
        return Some(None);
    }
    Id::parse(text).ok().map(Some)
}

impl Tag {
    /// `alert`'s, in `conversation`, for `me`.
    #[must_use]
    pub const fn of(alert: &Alert, conversation: ChannelId, me: Option<PersonId>) -> Self {
        Self {
            me,
            notification: alert.notification,
            to: Destination {
                workspace: alert.workspace,
                conversation,
                message: alert.message,
            },
            seq: alert.seq,
        }
    }

    /// The tag `text` is, if it is one of these.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split(':').collect();
        let [APP, me, notification, workspace, conversation, message, seq] = parts[..] else {
            return None;
        };
        Some(Self {
            me: read(me)?,
            notification: read(notification)?,
            to: Destination {
                workspace: read(workspace)?,
                conversation: read(conversation)??,
                message: read(message)?,
            },
            seq: seq.parse().ok()?,
        })
    }
}

impl std::fmt::Display for Tag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{APP}:{}:{}:{}:{}:{}:{}",
            written(self.me),
            written(self.notification),
            written(self.to.workspace),
            self.to.conversation,
            written(self.to.message),
            self.seq,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::id;

    #[test]
    fn a_tag_reads_back_as_it_was_written() {
        let whole = Tag {
            me: Some(id("ada")),
            notification: Some(id("n1")),
            to: Destination {
                workspace: Some(id("team")),
                conversation: id("general"),
                message: Some(id("m1")),
            },
            seq: 7,
        };
        let bare = Tag {
            me: None,
            notification: None,
            to: Destination {
                workspace: None,
                conversation: id("dm"),
                message: None,
            },
            seq: 0,
        };
        for tag in [whole, bare] {
            assert_eq!(Tag::parse(&tag.to_string()), Some(tag));
        }
        for other in [
            "",
            "kizuna-summary-2",
            "kizuna-invite-abc",
            "kizuna:-:-:-:-:-:0",
            "kizuna:-:-:-:x:-:0",
        ] {
            assert_eq!(Tag::parse(other), None, "{other}");
        }
    }
}
