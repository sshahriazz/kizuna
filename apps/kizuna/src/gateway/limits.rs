//! Rate limits at the gateway (slice 2.3; docs/02 §8): token buckets
//! (governor's GCRA), checked before any work.
//!
//! - **Per session and command class**: each session has its own bucket per
//!   class ([`CLASSES`]); past it, the command is answered `RATE_LIMITED`
//!   with `retry_after_ms` and nothing runs. Per-principal buckets join
//!   with sign-in (3.1); until then sessions are anonymous.
//! - **Per connection**: frames of any kind ([`FRAMES`]); a client past
//!   it is flooding, and the socket closes.
//! - **Per IP address**: new connections per minute and open sessions
//!   (`[gateway]`), answered HTTP 429 before the upgrade.
//!
//! One client over its limits never slows anyone else: every bucket is its
//! own, and a refused command costs a reply, nothing more.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::http::HeaderMap;
use governor::clock::{Clock as _, DefaultClock};
use governor::{DefaultDirectRateLimiter, DefaultKeyedRateLimiter, Quota, RateLimiter};

/// A command class and its per-session bucket.
#[derive(Debug, PartialEq, Eq)]
pub struct Class {
    /// A name from code (a metric attribute; never the client's text).
    pub name: &'static str,
    pub per_second: u32,
    pub burst: u32,
}

/// The classes, by command type prefix (first match wins); [`OTHER`] for
/// the rest. Commands arrive with their slices; their classes are here
/// already so the limits are one table.
pub const CLASSES: [(&str, Class); 39] = [
    (
        "gateway.ping",
        Class {
            name: "ping",
            per_second: 1,
            burst: 5,
        },
    ),
    // Sending (slice 6.1). People rarely write more than one message a
    // second; 5 a second goes well past that. The burst of 20 lets a paste
    // of a few lines, or the client's offline outbox catching up after a
    // reconnect, through at once. Each send is one transaction and a
    // fan-out, so this also bounds what one session costs the database.
    // Message search (slice 12.2): each is a SpiceDB lookup (cached), an
    // OpenSearch query and a page read and decrypted, so fewer than the
    // switcher. The apps search as the person types, one search at a time
    // and at most one a second, so typing stays under this however slow it
    // is; Enter, a filter and the next page don't wait and take the burst.
    (
        "messaging.search_messages",
        Class {
            name: "search",
            per_second: 1,
            burst: 5,
        },
    ),
    (
        "messaging.send",
        Class {
            name: "send",
            per_second: 5,
            burst: 20,
        },
    ),
    // Choosing the live channels (slice 6.1): sent when a conversation
    // opens or closes, so a burst of clicking through channels (10) and
    // about one change every quarter second after it. Each checks `see`
    // for up to SUBSCRIBE_MAX channels (cached decisions).
    (
        "messaging.subscribe",
        Class {
            name: "subscribe",
            per_second: 4,
            burst: 10,
        },
    ),
    // Reading history (slice 6.2). Opening a channel reads one page;
    // scrolling back reads one per HISTORY_PAGE_MAX (120) messages, a few a
    // second at a fast fling; a reconnect catches up each subscribed
    // channel with one `after_seq` page, up to SUBSCRIBE_MAX (24) at once,
    // which the burst of 30 lets through together. Each page costs at most
    // two primary-key range scans of 121 rows and the head's row, one
    // batch unwrap for keys not cached (usually none) and opening up to
    // 120 bodies (microseconds each); 5 a second keeps a session that
    // scrolls nonstop well under a millisecond of database time a second.
    (
        "messaging.fetch_history",
        Class {
            name: "history",
            per_second: 5,
            burst: 30,
        },
    ),
    // Resync (slice 2.4): one request after a reconnect that couldn't
    // resume, after `Control.Resync`, or when a heartbeat shows a head past
    // what the app has; heavier than a page (up to DELTAS_CURSORS_MAX
    // cached checks, SUBSCRIBE_MAX open channels' pages in one snapshot),
    // so a burst of 3, then one a second.
    (
        "messaging.fetch_channel_deltas",
        Class {
            name: "resync",
            per_second: 1,
            burst: 3,
        },
    ),
    // Reactions (slice 7.3): a click each, toggled on and off; a burst for
    // a few in a row. Each is one short transaction on the message's row.
    (
        "messaging.add_reaction",
        Class {
            name: "react",
            per_second: 4,
            burst: 10,
        },
    ),
    (
        "messaging.remove_reaction",
        Class {
            name: "react",
            per_second: 4,
            burst: 10,
        },
    ),
    // Pins (slice 7.5): a pin also posts "pinned a message", so fewer
    // than reactions; pin and unpin share one bucket.
    (
        "messaging.pin_message",
        Class {
            name: "pin",
            per_second: 1,
            burst: 5,
        },
    ),
    (
        "messaging.unpin_message",
        Class {
            name: "pin",
            per_second: 1,
            burst: 5,
        },
    ),
    // Saving (slice 7.5): a click each, one short transaction (and a job
    // for a reminder).
    (
        "messaging.set_saved",
        Class {
            name: "save",
            per_second: 2,
            burst: 10,
        },
    ),
    // Scheduled messages (slice 7.5): each seals a body or moves a job.
    (
        "messaging.schedule_message",
        Class {
            name: "schedule",
            per_second: 1,
            burst: 5,
        },
    ),
    (
        "messaging.reschedule_message",
        Class {
            name: "schedule",
            per_second: 1,
            burst: 5,
        },
    ),
    (
        "messaging.cancel_scheduled_message",
        Class {
            name: "schedule",
            per_second: 1,
            burst: 5,
        },
    ),
    // Edit and delete (slice 7.1) share one bucket: each is one
    // transaction on the message's row and a seq.
    (
        "messaging.edit",
        Class {
            name: "edit",
            per_second: 2,
            burst: 5,
        },
    ),
    (
        "messaging.delete",
        Class {
            name: "edit",
            per_second: 2,
            burst: 5,
        },
    ),
    // Drafts (slice 6.4): the app sends its Loro updates coalesced as the
    // person types (a few a second at most), and a snapshot now and then.
    // Each is one short statement on the draft's head row.
    (
        "messaging.update_draft",
        Class {
            name: "draft",
            per_second: 5,
            burst: 20,
        },
    ),
    // The draft list on connect, and a draft when a conversation opens or
    // an update was missed.
    (
        "messaging.fetch_draft",
        Class {
            name: "draft_fetch",
            per_second: 2,
            burst: 10,
        },
    ),
    (
        "messaging.start_typing",
        Class {
            name: "typing",
            per_second: 1,
            burst: 3,
        },
    ),
    (
        "directory.create_workspace",
        Class {
            name: "create_workspace",
            per_second: 1,
            burst: 2,
        },
    ),
    // The rest of directory: invites (made, listed, revoked, accepted) and
    // the workspace list. Accepting is also how codes would be guessed;
    // 60-bit codes make that hopeless anyway.
    (
        // The `@` picker (slice 7.4) asks as the person types: a few a
        // second, three reads each.
        "directory.fetch_members",
        Class {
            name: "members",
            per_second: 5,
            burst: 20,
        },
    ),
    (
        "directory.",
        Class {
            name: "directory",
            per_second: 1,
            burst: 5,
        },
    ),
    // Making a thread (slice 9.3): sent with the first reply under a
    // message, so about as often as replies start; one short transaction,
    // told only to the channel's subscribers. Before `conversation.create_`
    // (first match wins), which is for what every member hears.
    (
        "conversation.create_thread",
        Class {
            name: "thread",
            per_second: 2,
            burst: 5,
        },
    ),
    // The quick switcher (slice 12.1) asks as the person types: a few a
    // second, one statement and a page of cached checks each.
    (
        "conversation.search_channels",
        Class {
            name: "switcher",
            per_second: 5,
            burst: 20,
        },
    ),
    // Making channels and categories (slice 5.1): every one is fanned out
    // to the workspace's members, so tighter than reading.
    (
        "conversation.create_",
        Class {
            name: "conversation_create",
            per_second: 1,
            burst: 3,
        },
    ),
    // The rest of conversation: the channel list (fetched on every
    // workspace switch and reconnect).
    (
        "conversation.",
        Class {
            name: "conversation",
            per_second: 2,
            burst: 10,
        },
    ),
    // People search (slice 4.7): the invite modal asks as the person
    // types, so a few a second; each is two short index ranges across the
    // server, then the profiles found (at most PEOPLE_MAX). Tighter than
    // the member picker: it looks past the asker's workspaces.
    (
        "identity.search_people",
        Class {
            name: "people",
            per_second: 3,
            burst: 10,
        },
    ),
    // Profile edits (slice 3.4): a Save now and then, told to everyone
    // watching the person.
    (
        "identity.update_profile",
        Class {
            name: "profile",
            per_second: 1,
            burst: 5,
        },
    ),
    // A custom status (slice 8.4): the same bucket as profile edits (the
    // class name keys it), told the same way.
    (
        "identity.set_status",
        Class {
            name: "profile",
            per_second: 1,
            burst: 5,
        },
    ),
    // Who wrote what (slice 6.1): one batch of up to PROFILES_MAX ids per
    // page of history the client hasn't met the authors of. Scrolling back
    // quickly asks a few in a row (burst 20); one query each.
    (
        "identity.fetch_profiles",
        Class {
            name: "profiles",
            per_second: 5,
            burst: 20,
        },
    ),
    // Presence (slice 8.1): a choice now and then, auto-idle on and off,
    // and a new watch list as a member list scrolls (a burst while it
    // flings). Each watch is one co-member query. One bucket for both (by
    // name).
    (
        "identity.set_presence",
        Class {
            name: "presence",
            per_second: 5,
            burst: 20,
        },
    ),
    (
        "identity.subscribe_presence",
        Class {
            name: "presence",
            per_second: 5,
            burst: 20,
        },
    ),
    // Read marks (slice 8.3) are coalesced by the app (1–2 s), one batch
    // for many channels; fetches come on connect and workspace switch.
    (
        "readstate.",
        Class {
            name: "readstate",
            per_second: 2,
            burst: 10,
        },
    ),
    (
        "search.",
        Class {
            name: "search",
            per_second: 1,
            burst: 3,
        },
    ),
    // Files (slice 11.1): a drop of up to 10 files begins 10 uploads at
    // once; a page of files asks for its download links together.
    (
        "media.",
        Class {
            name: "media",
            per_second: 2,
            burst: 12,
        },
    ),
    // Preferences and layout (slice 3.6): a click per setting, a drag sends
    // once it ends, a category collapsed now and then; the app coalesces.
    // Each is one short transaction on the person's row.
    (
        "identity.update_preferences",
        Class {
            name: "prefs",
            per_second: 2,
            burst: 10,
        },
    ),
    (
        "identity.update_layout",
        Class {
            name: "prefs",
            per_second: 2,
            burst: 10,
        },
    ),
    // Roles, grants and channel access (slices 7.4, 10.1-10.3): admin
    // edits and the settings pages' reads; a handful of statements each.
    (
        "access.",
        Class {
            name: "access",
            per_second: 5,
            burst: 20,
        },
    ),
    // Security activity (slice 3.5): opened now and then, a page per
    // scroll; each page is one index range read and a capped count.
    (
        "audit.",
        Class {
            name: "audit",
            per_second: 1,
            burst: 5,
        },
    ),
];

/// Every other command.
pub const OTHER: Class = Class {
    name: "other",
    per_second: 10,
    burst: 20,
};

/// Frames of any kind on one connection (heartbeats, commands, garbage).
pub const FRAMES: Class = Class {
    name: "frames",
    per_second: 30,
    burst: 60,
};

/// The class of command `type`.
#[must_use]
pub fn class_of(command_type: &str) -> &'static Class {
    CLASSES
        .iter()
        .find(|(prefix, _)| command_type.starts_with(prefix))
        .map_or(&OTHER, |(_, class)| class)
}

fn nonzero(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap_or(NonZeroU32::MIN)
}

fn bucket(class: &Class) -> DefaultDirectRateLimiter {
    RateLimiter::direct(
        Quota::per_second(nonzero(class.per_second)).allow_burst(nonzero(class.burst)),
    )
}

/// One session's buckets.
pub struct SessionLimits {
    commands: HashMap<&'static str, DefaultDirectRateLimiter>,
    frames: DefaultDirectRateLimiter,
}

impl Default for SessionLimits {
    fn default() -> Self {
        Self {
            commands: HashMap::new(),
            frames: bucket(&FRAMES),
        }
    }
}

impl SessionLimits {
    /// Takes one command of `class`; `Err(wait)` when over the limit.
    ///
    /// # Errors
    /// How long until the next one would pass.
    pub fn command(&mut self, class: &'static Class) -> Result<(), Duration> {
        self.commands
            .entry(class.name)
            .or_insert_with(|| bucket(class))
            .check()
            .map_err(|not_until| not_until.wait_time_from(DefaultClock::default().now()))
    }

    /// Takes one frame; false when the connection is flooding.
    #[must_use]
    pub fn frame(&self) -> bool {
        self.frames.check().is_ok()
    }
}

/// New connections per IP address.
pub struct IpLimits {
    connects: DefaultKeyedRateLimiter<IpAddr>,
    checks: AtomicU64,
}

impl IpLimits {
    #[must_use]
    pub fn new(per_minute: u32, burst: u32) -> Self {
        Self {
            connects: RateLimiter::keyed(
                Quota::per_minute(nonzero(per_minute)).allow_burst(nonzero(burst)),
            ),
            checks: AtomicU64::new(0),
        }
    }

    /// Takes one connection from `ip`.
    ///
    /// # Errors
    /// How long until `ip` may connect again.
    pub fn connect(&self, ip: IpAddr) -> Result<(), Duration> {
        // Forget idle addresses now and then, so the table stays small.
        if self.checks.fetch_add(1, Ordering::Relaxed) % 4096 == 4095 {
            self.connects.retain_recent();
        }
        self.connects
            .check_key(&ip)
            .map_err(|not_until| not_until.wait_time_from(DefaultClock::default().now()))
    }
}

/// The client's address: the last value of `header` when one is configured
/// and parses (the proxy in front appends it), else the TCP peer.
#[must_use]
pub fn client_ip(peer: SocketAddr, headers: &HeaderMap, header: Option<&str>) -> IpAddr {
    header
        .and_then(|name| headers.get_all(name).iter().next_back())
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.rsplit(',').next())
        .and_then(|last| last.trim().parse().ok())
        .unwrap_or_else(|| peer.ip())
}

/// Milliseconds for the wire, rounded up (never 0 while limited).
#[must_use]
pub fn retry_ms(wait: Duration) -> u32 {
    u32::try_from(wait.as_millis().max(1)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_come_from_the_type_prefix() {
        assert_eq!(class_of("gateway.ping").name, "ping");
        assert_eq!(class_of("messaging.send").name, "send");
        assert_eq!(class_of("messaging.send_message").name, "send");
        assert_eq!(class_of("messaging.search_messages").name, "search");
        assert_eq!(class_of("messaging.subscribe_channels").name, "subscribe");
        assert_eq!(class_of("messaging.fetch_history").name, "history");
        assert!(
            class_of("messaging.fetch_history").burst
                > u32::try_from(kizuna_contract_messaging::SUBSCRIBE_MAX).unwrap()
        );
        assert_eq!(class_of("identity.fetch_profiles").name, "profiles");
        assert_eq!(class_of("identity.subscribe_presence").name, "presence");
        assert_eq!(class_of("messaging.add_reaction").name, "react");
        assert_eq!(class_of("messaging.remove_reaction").name, "react");
        assert_eq!(class_of("messaging.fetch_reactions").name, "other");
        assert_eq!(class_of("messaging.edit_message").name, "edit");
        assert_eq!(class_of("messaging.delete_message").name, "edit");
        assert_eq!(class_of("messaging.fetch_revisions").name, "other");
        assert_eq!(class_of("messaging.pin_message").name, "pin");
        assert_eq!(class_of("messaging.unpin_message").name, "pin");
        assert_eq!(class_of("messaging.fetch_pins").name, "other");
        assert_eq!(class_of("messaging.set_saved").name, "save");
        assert_eq!(class_of("messaging.fetch_saved").name, "other");
        assert_eq!(class_of("messaging.schedule_message").name, "schedule");
        assert_eq!(class_of("messaging.reschedule_message").name, "schedule");
        assert_eq!(
            class_of("messaging.cancel_scheduled_message").name,
            "schedule"
        );
        assert_eq!(class_of("messaging.fetch_scheduled").name, "other");
        assert_eq!(class_of("directory.fetch_members").name, "members");
        assert_eq!(class_of("identity.search_people").name, "people");
        assert_eq!(class_of("directory.invite_members").name, "directory");
        assert_eq!(class_of("readstate.mark_read").name, "readstate");
        assert_eq!(class_of("directory.fetch_invites").name, "directory");
        assert_eq!(class_of("identity.fetch_sessions").name, "other");
        assert_eq!(class_of("identity.update_layout").name, "prefs");
        assert_eq!(class_of("audit.fetch_audit_events").name, "audit");
        assert_eq!(class_of("access.grant").name, "access");
        assert_eq!(class_of("access.fetch_roles").name, "access");
        assert_eq!(class_of("search.messages").name, "search");
        assert_eq!(class_of("media.begin_upload").name, "media");
        assert_eq!(class_of("media.fetch_channel_files").name, "media");
        assert_eq!(class_of("media.begin_picture").name, "media");
        assert_eq!(
            class_of("conversation.create_channel").name,
            "conversation_create"
        );
        assert_eq!(
            class_of("conversation.create_category").name,
            "conversation_create"
        );
        assert_eq!(class_of("conversation.fetch_channels").name, "conversation");
        let (create, fetch) = (
            class_of("conversation.create_channel"),
            class_of("conversation.fetch_channels"),
        );
        assert!(create.per_second <= fetch.per_second && create.burst < fetch.burst);
        assert_eq!(class_of("whatever").name, "other");
        assert_eq!(class_of("").name, "other");
    }

    #[test]
    fn a_session_is_limited_per_class_and_classes_are_separate() {
        let mut limits = SessionLimits::default();
        let ping = class_of("gateway.ping");
        for _ in 0..ping.burst {
            assert!(limits.command(ping).is_ok());
        }
        let wait = limits.command(ping).unwrap_err();
        assert!(
            wait > Duration::ZERO && wait <= Duration::from_secs(1),
            "{wait:?}"
        );
        // Another class still has its whole bucket.
        assert!(limits.command(class_of("messaging.send")).is_ok());
        // And another session is untouched.
        assert!(SessionLimits::default().command(ping).is_ok());
    }

    #[test]
    fn a_flooding_connection_runs_out_of_frames() {
        let limits = SessionLimits::default();
        let passed = (0..FRAMES.burst * 2).filter(|_| limits.frame()).count();
        assert!(passed >= FRAMES.burst as usize && passed < (FRAMES.burst * 2) as usize);
    }

    #[test]
    fn connects_are_limited_per_ip() {
        let limits = IpLimits::new(60, 2);
        let a: IpAddr = "203.0.113.1".parse().unwrap();
        let b: IpAddr = "203.0.113.2".parse().unwrap();
        assert!(limits.connect(a).is_ok() && limits.connect(a).is_ok());
        assert!(limits.connect(a).is_err());
        assert!(limits.connect(b).is_ok(), "another address is unaffected");
    }

    #[test]
    fn the_client_ip_comes_from_the_configured_header_only() {
        let peer: SocketAddr = "10.0.0.9:5555".parse().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", "198.51.100.7".parse().unwrap());
        headers.insert("x-forwarded-for", "1.1.1.1, 198.51.100.8".parse().unwrap());
        assert_eq!(client_ip(peer, &headers, None), peer.ip(), "not trusted");
        assert_eq!(
            client_ip(peer, &headers, Some("cf-connecting-ip")).to_string(),
            "198.51.100.7"
        );
        assert_eq!(
            client_ip(peer, &headers, Some("x-forwarded-for")).to_string(),
            "198.51.100.8",
            "the last hop"
        );
        assert_eq!(
            client_ip(peer, &headers, Some("x-real-ip")),
            peer.ip(),
            "absent"
        );
        headers.insert("x-real-ip", "not an ip".parse().unwrap());
        assert_eq!(
            client_ip(peer, &headers, Some("x-real-ip")),
            peer.ip(),
            "garbage"
        );
    }

    #[test]
    fn retry_is_never_zero() {
        assert_eq!(retry_ms(Duration::ZERO), 1);
        assert_eq!(retry_ms(Duration::from_millis(1500)), 1500);
    }
}
