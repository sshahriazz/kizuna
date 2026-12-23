//! Topics: the units the UI redraws by (plan step C2.1), each with a
//! [`Revision`] that only grows.
//!
//! A topic names a piece of state a view shows, small enough that a change
//! to it rarely redraws a view that doesn't show it (GPUI re-renders a
//! notified view and every view above it, and its cache is keyed on a view's
//! own `notify`: docs/CLIENT-WORK.md, "What GPUI rewards"). The GPUI
//! binding (C16) keeps one small entity per topic and notifies it when the
//! topic is in [`crate::Update::topics`]; Flutter's providers (later)
//! subscribe the same way.

use std::collections::{BTreeSet, HashMap};

use kizuna_client_core::backend::{ChannelId, WorkspaceId};

/// A piece of state views show, and redraw by.
///
/// Each names what it covers and where a view reads it on the
/// [`crate::Engine`]. Plain `Copy` data: no references into the stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Topic {
    /// The connection: its status (with the round trip), whether it
    /// dropped since it was last up (what screens show: a banner over what
    /// was saved), who the server is, whether it wants a newer build, and
    /// the network Developer → Network simulates.
    /// [`crate::Engine::status`], [`crate::Engine::was_down`],
    /// [`crate::Engine::server`], [`crate::Engine::update_required`],
    /// [`crate::Engine::network`].
    Connection,
    /// The "Slow down" countdown after a send of yours was refused for
    /// going too fast (a refused fetch waits quietly): it started or ended ([`crate::Engine::slow_down`]). The
    /// seconds in between are the view's to redraw.
    SlowDown,
    /// Commands sent and not yet answered, and those waiting for the
    /// connection (the status bar): [`crate::Engine::unanswered`],
    /// [`crate::Engine::waiting`].
    Outbox,
    /// Who is signed in, and why the server ended a sign-in:
    /// [`crate::Engine::account`], [`crate::Engine::signed_out`].
    Account,
    /// Who people are: the signed-in person, the authors known, and whose
    /// names are on their way ([`crate::Engine::people`]).
    People,
    /// The person's workspaces and the policy, with loading and failure
    /// ([`crate::Engine::workspaces`]).
    Workspaces,
    /// One workspace's channels and categories, with loading and failure
    /// (`engine.channels().get(workspace)`).
    Channels(WorkspaceId),
    /// Which channel is open, the recently opened, and which channels this
    /// connection receives (`Messages::open`, `wanted`, `subscribed`,
    /// `refused` on [`crate::Engine::messages`]).
    Subscriptions,
    /// One channel's window of messages (loaded, loading, failed, unseen)
    /// and your messages on their way to it (`Messages::window`,
    /// `Messages::outgoing`).
    Messages(ChannelId),
    /// One channel's head moved (`Messages::head`): unread, badges.
    Head(ChannelId),
    /// Where the person is signed in, with loading and failure
    /// ([`crate::Engine::sessions`]).
    Sessions,
    /// The person's preferences (appearance, accessibility, shortcuts),
    /// with loading and failure ([`crate::Engine::settings`]).
    Preferences,
    /// Who is online: the presence of the people watched, and whom
    /// ([`crate::Engine::presences`]).
    Presence,
    /// The person's layout: widths, what is collapsed, sidebar sections
    /// ([`crate::Engine::layout`]).
    Layout,
    /// The invites to the person, with loading and failure
    /// ([`crate::Engine::invitations`]).
    Invitations,
    /// The person's DMs and groups, with loading and failure
    /// ([`crate::Engine::dms`]).
    Dms,
    /// The threads inbox and the threads known by their root, with
    /// loading and failure ([`crate::Engine::threads`]).
    Threads,
    /// One forum's posts and tags, with loading and failure
    /// (`engine.forums().posts(forum)`).
    Forum(ChannelId),
    /// One channel's pins panel, with loading and failure
    /// (`engine.pins().get(channel)`).
    Pins(ChannelId),
    /// The person's saved messages, with loading and failure
    /// ([`crate::Engine::saved`]).
    Saved,
    /// The person's scheduled messages, with loading and failure
    /// ([`crate::Engine::scheduled`]).
    Scheduled,
    /// The person's drafts: where each is, and each one's updates
    /// ([`crate::Engine::drafts`]).
    Drafts,
    /// What the person searched for lately, on this device
    /// ([`crate::Engine::recent_searches`]).
    RecentSearches,
    /// One workspace's held messages, with loading and failure
    /// (`engine.held_messages().get(workspace)`).
    Held(WorkspaceId),
    /// Who is typing in one conversation (`engine.typing().typing_line(…)`).
    Typing(ChannelId),
    /// Where each conversation is read up to, its mentions and the "New
    /// messages" divider, with loading and failure
    /// ([`crate::Engine::read_states`]): unread and badges.
    ReadStates,
    /// The inbox and its unread counts, with loading and failure
    /// ([`crate::Engine::notifications`]).
    Inbox,
    /// The notification preferences (mutes, levels, the do not disturb
    /// schedule, the email digest), with loading and failure
    /// ([`crate::Engine::notifications`]).
    NotificationPrefs,
    /// The files being uploaded, with their progress and failures
    /// ([`crate::Engine::uploads`], C24).
    Uploads,
    /// The download links given and the files refused
    /// ([`crate::Engine::downloads`]).
    Downloads,
    /// The files downloaded to this device, with their progress and
    /// failures ([`crate::Engine::file_saves`], C24).
    FileSaves,
    /// One channel's files, with loading and failure
    /// (`engine.channel_files().files(channel)`).
    ChannelFiles(ChannelId),
    /// One workspace's access: its roles and grants, what the person may
    /// do there, its screening, automod, bans, the roles members hold and
    /// its channels' lists, with loading and failure
    /// ([`crate::Engine::access`], C20).
    Access(WorkspaceId),
    /// The audit log shown (security activity or a workspace's), with
    /// loading and failure ([`crate::Engine::audit_log`], C25).
    AuditLog,
    /// The person's data requests and their downloads, with loading and
    /// failure ([`crate::Engine::data_requests`]).
    DataRequests,
}

/// How many times a topic has changed, as the engine-wide count of
/// changes at its latest one: a view that drew a topic at revision `r`
/// is up to date while [`crate::Engine::revision`] still says `r`.
///
/// Per topic it only grows. Because the count is engine-wide, a topic
/// whose state is forgotten (a channel dropped from the recently opened)
/// and later made again still continues above every revision it had.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Revision(u64);

impl Revision {
    /// A topic that never changed.
    pub const ZERO: Self = Self(0);

    /// The count, for logs and tests.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The engine's bookkeeping of topics: each topic's revision, and which
/// changed since the host last polled.
#[derive(Debug, Default)]
pub(crate) struct Topics {
    /// Every change so far (the next revision is one more).
    changes: u64,
    revisions: HashMap<Topic, Revision>,
    /// Changed since [`Topics::take`].
    changed: BTreeSet<Topic>,
}

impl Topics {
    /// `topic` changed: its revision moves past every revision so far, and
    /// it is reported at the next [`Topics::take`] (once, however often it
    /// changes until then).
    pub(crate) fn mark(&mut self, topic: Topic) {
        self.changes = self.changes.saturating_add(1);
        self.revisions.insert(topic, Revision(self.changes));
        self.changed.insert(topic);
    }

    /// `topic`'s revision ([`Revision::ZERO`] if it never changed).
    pub(crate) fn revision(&self, topic: Topic) -> Revision {
        self.revisions.get(&topic).copied().unwrap_or_default()
    }

    /// Whether a topic `which` picks changed since last taken.
    pub(crate) fn changed(&self, which: impl Fn(&Topic) -> bool) -> bool {
        self.changed.iter().any(which)
    }

    /// The topics changed since last taken, each once, in [`Topic`]'s order.
    pub(crate) fn take(&mut self) -> Vec<Topic> {
        std::mem::take(&mut self.changed).into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_topic_is_reported_once_however_often_it_changes() {
        let mut t = Topics::default();
        t.mark(Topic::Outbox);
        t.mark(Topic::Connection);
        t.mark(Topic::Outbox);
        assert_eq!(t.take(), [Topic::Connection, Topic::Outbox]);
        assert!(t.take().is_empty(), "taken");
    }

    #[test]
    fn revisions_only_grow_and_only_for_the_topic_changed() {
        let mut t = Topics::default();
        assert_eq!(t.revision(Topic::Outbox), Revision::ZERO);
        t.mark(Topic::Outbox);
        let first = t.revision(Topic::Outbox);
        assert!(first > Revision::ZERO);
        t.mark(Topic::Connection);
        assert_eq!(t.revision(Topic::Outbox), first, "untouched");
        t.mark(Topic::Outbox);
        assert!(t.revision(Topic::Outbox) > first);
        assert!(t.revision(Topic::Outbox) > t.revision(Topic::Connection));
        // Taking reports; it doesn't reset.
        t.take();
        assert!(t.revision(Topic::Outbox) > first);
    }
}
