//! The inbox (slice 13.1): mentions of the person, replies to their
//! messages and reactions to them; and the alerts that ask this device
//! for an OS notification (13.2).

use super::limits;
use crate::backend::{ChannelId, Id, MessageId, PersonId, WorkspaceId};

/// A notification's id.
pub type NotificationId = Id<Notification>;

/// What a notification is about (the inbox's tabs, besides All).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NotificationKind {
    /// Someone mentioned the person.
    Mention,
    /// Someone replied to their message.
    Reply,
    /// Someone reacted to their message.
    Reaction,
}

/// One of the person's notifications (the catalog's `Notification`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub id: NotificationId,
    pub kind: NotificationKind,
    /// `None`: in a DM or group DM.
    pub workspace: Option<WorkspaceId>,
    pub channel: ChannelId,
    /// The message it is about (theirs, or the one reacted to).
    pub message: MessageId,
    /// Who mentioned, replied or reacted.
    pub actor: PersonId,
    /// A reaction's emoji (empty otherwise).
    pub emoji: String,
    pub created_at_ms: i64,
    pub read: bool,
    /// The message's text, opened for the person (empty when
    /// `unreadable`).
    pub text: String,
    /// The message couldn't be opened, or is gone.
    pub unreadable: bool,
}

/// Unread notifications, in all and per tab (the catalog's
/// `inbox_unread_count`, as the server counts them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InboxCounts {
    pub all: u32,
    pub mentions: u32,
    pub replies: u32,
    pub reactions: u32,
}

impl InboxCounts {
    /// The count of a tab: `kind`'s, or all (`None`).
    #[must_use]
    pub fn of(&self, kind: Option<NotificationKind>) -> u32 {
        match kind {
            None => self.all,
            Some(NotificationKind::Mention) => self.mentions,
            Some(NotificationKind::Reply) => self.replies,
            Some(NotificationKind::Reaction) => self.reactions,
        }
    }

    /// One more unread of `kind` (`up`), or one fewer, never below zero.
    pub fn count(&mut self, kind: NotificationKind, up: bool) {
        let step = |n: &mut u32| {
            *n = if up {
                n.saturating_add(1)
            } else {
                n.saturating_sub(1)
            };
        };
        step(&mut self.all);
        step(match kind {
            NotificationKind::Mention => &mut self.mentions,
            NotificationKind::Reply => &mut self.replies,
            NotificationKind::Reaction => &mut self.reactions,
        });
    }
}

/// A page of the inbox to ask for (`readstate.fetch_notifications`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NotificationsQuery {
    /// One tab's (`None`: every kind).
    pub kind: Option<NotificationKind>,
    /// Older than this one (the next page); `None`: the newest.
    pub before: Option<NotificationId>,
    /// 0: [`limits::NOTIFICATIONS_PAGE_DEFAULT`]; at most
    /// [`limits::NOTIFICATIONS_PAGE_MAX`].
    pub limit: u32,
}

/// A page of the inbox, newest first, with the unread counts now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotificationsPage {
    pub notifications: Vec<Notification>,
    /// Older ones follow.
    pub more: bool,
    pub unread: InboxCounts,
}

/// Which notifications `readstate.set_notifications_read` changes:
/// exactly one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationTarget {
    /// These (at most [`limits::NOTIFICATION_IDS_MAX`]).
    Ids(Vec<NotificationId>),
    /// Every one of the person's.
    All,
    /// Every one in a conversation.
    Channel(ChannelId),
}

impl NotificationTarget {
    /// Whether the server takes it: some ids, not too many.
    ///
    /// # Errors
    /// [`limits::ONE_TARGET`] for no ids; [`limits::TOO_MANY_NOTIFICATIONS`].
    pub fn check(&self) -> Result<(), &'static str> {
        match self {
            Self::Ids(ids) if ids.is_empty() => Err(limits::ONE_TARGET),
            Self::Ids(ids) if ids.len() > limits::NOTIFICATION_IDS_MAX => {
                Err(limits::TOO_MANY_NOTIFICATIONS)
            }
            _ => Ok(()),
        }
    }
}

/// Notifications marked read or unread (the answer, and what the other
/// sessions hear), or taken away: what changed and the unread counts now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotificationsUpdated {
    pub ids: Vec<NotificationId>,
    pub all: bool,
    pub channel: Option<ChannelId>,
    /// Read (`true`) or unread, for `ids`, `all` or `channel`.
    pub read: bool,
    /// Taken away (a reaction undone, a message deleted).
    pub removed: Vec<NotificationId>,
    /// The counts now, when the server says them.
    pub unread: Option<InboxCounts>,
}

impl NotificationsUpdated {
    /// Whether it marks `n` read or unread (`Some(read)`), or leaves it.
    #[must_use]
    pub fn marks(&self, n: &Notification) -> Option<bool> {
        let named = self.all || self.ids.contains(&n.id) || self.channel == Some(n.channel);
        named.then_some(self.read)
    }
}

/// What an alert is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlertKind {
    Mention,
    Reply,
    Reaction,
    /// A message in a DM or group DM.
    DirectMessage,
    /// Any new message, at level all (13.3).
    Message,
    /// What was held during the do not disturb schedule, once it ends.
    Summary,
    /// Someone invited the person to a workspace (G27). Never on the wire: the app makes it
    /// from `directory.invite_received`, so the invite is posted through the OS as the
    /// server's alerts are (desktop notifications on here, do not disturb not holding it).
    Invite,
}

/// What was held during the do not disturb schedule ([`AlertKind::Summary`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AlertSummary {
    /// Mentions of the person and replies to them.
    pub mentions: u32,
    pub reactions: u32,
    /// DMs and groups with unread messages from the window.
    pub direct_messages: u32,
    pub from_ms: i64,
    pub to_ms: i64,
}

/// The server's half of the catalog's `should_notify` (13.2): this device
/// may post an OS notification about it, unless its conversation is open
/// and focused or desktop notifications are off here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub kind: AlertKind,
    pub workspace: Option<WorkspaceId>,
    /// `None` for a summary.
    pub channel: Option<ChannelId>,
    pub message: Option<MessageId>,
    /// The message's seq (Mark as read reads up to it; 0 for a reaction).
    pub seq: u64,
    pub actor: Option<PersonId>,
    pub emoji: String,
    pub text: String,
    pub unreadable: bool,
    /// The inbox's notification it is about, if any (Mark as read).
    pub notification: Option<NotificationId>,
    pub created_at_ms: i64,
    pub summary: Option<AlertSummary>,
    /// Passed the do not disturb schedule (an urgent mention).
    pub urgent: bool,
}
