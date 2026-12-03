//! The Inbox's made-up notifications: mentions, replies and reactions from
//! the mock people (`client-core::mock::PEOPLE`) in the mock channels and
//! DMs, newest first. The first [`kizuna_client_core::mock::INBOX_UNREAD`]
//! are unread.

use crate::inbox::{InboxItem, InboxKind, InboxTarget};

const fn item(
    id: u32,
    kind: InboxKind,
    from: &'static str,
    text: &'static str,
    target: InboxTarget,
    when: &'static str,
    unread: bool,
) -> InboxItem {
    InboxItem {
        id,
        kind,
        from,
        text,
        target,
        when,
        unread,
    }
}

const fn channel(channel: &'static str, message: u32) -> InboxTarget {
    InboxTarget::Channel {
        channel,
        message: Some(message),
    }
}

const fn thread(channel: &'static str, root: u32) -> InboxTarget {
    InboxTarget::Thread { channel, root }
}

use InboxKind::{Mention, Reaction, Reply};

/// Every notification, newest first. For a reaction, `text` is your
/// message they reacted to.
pub const ITEMS: [InboxItem; 20] = [
    item(
        1,
        Mention,
        "mei",
        "@ada can you check the new rail spacing before the review?",
        channel("design", 214),
        "4m",
        true,
    ),
    item(
        2,
        Reply,
        "priya",
        "Rolled back the canary; the alert has cleared.",
        thread("dev-ops", 188),
        "12m",
        true,
    ),
    item(
        3,
        Reaction("🎉"),
        "lukas",
        "The new shell is on main. Try it and tell me what feels off.",
        channel("general", 256),
        "25m",
        true,
    ),
    item(
        4,
        Mention,
        "mateo",
        "@ada the rollback plan is in the doc. Can you sign it off?",
        InboxTarget::Dm("dm-launch"),
        "1h",
        true,
    ),
    item(
        5,
        Reply,
        "elena",
        "Patched in 2.4.1. I'll write the advisory this afternoon.",
        thread("security", 97),
        "2h",
        false,
    ),
    item(
        6,
        Mention,
        "noah",
        "Thanks @ada for the onboarding walkthrough, support loved it.",
        channel("general", 240),
        "2h",
        false,
    ),
    item(
        7,
        Reaction("👀"),
        "mei",
        "Draft dark theme tokens are up for review.",
        channel("design", 201),
        "3h",
        false,
    ),
    item(
        8,
        Reply,
        "sofia",
        "Love the softer greys. Could the hover step be one lighter?",
        channel("design", 199),
        "3h",
        false,
    ),
    item(
        9,
        Mention,
        "hana",
        "@ada I drew three icon options for the inbox. Which one?",
        channel("design", 176),
        "4h",
        false,
    ),
    item(
        10,
        Reaction("✅"),
        "priya",
        "Merged the read-state fix.",
        InboxTarget::Dm("dm-priya"),
        "Yesterday",
        false,
    ),
    item(
        11,
        Reply,
        "kwame",
        "Mobile picks this up next sprint.",
        thread("general", 132),
        "Yesterday",
        false,
    ),
    item(
        12,
        Mention,
        "yusuf",
        "@ada the metrics export runs at 02:00 now.",
        channel("dev-ops", 150),
        "Yesterday",
        false,
    ),
    item(
        13,
        Reaction("❤️"),
        "aiko",
        "Welcome to the team, Omar!",
        channel("general", 118),
        "Yesterday",
        false,
    ),
    item(
        14,
        Reply,
        "lukas",
        "Pushed a fix for the focus ring in the sidebar.",
        thread("design", 160),
        "Yesterday",
        false,
    ),
    item(
        15,
        Mention,
        "omar",
        "Hi @ada, where do contractors send their expenses?",
        channel("general", 97),
        "Mon",
        false,
    ),
    item(
        16,
        Reaction("🚀"),
        "elena",
        "Release 2.4 is out.",
        channel("dev-ops", 88),
        "Mon",
        false,
    ),
    item(
        17,
        Reply,
        "mei",
        "Sure, sending the spacing specs now.",
        InboxTarget::Dm("dm-mei"),
        "Mon",
        false,
    ),
    item(
        18,
        Mention,
        "priya",
        "@ada could you review the retry backoff?",
        thread("dev-ops", 72),
        "Mon",
        false,
    ),
    item(
        19,
        Reaction("😂"),
        "noah",
        "The coffee machine has opinions about Mondays.",
        channel("random", 41),
        "Nov 28",
        false,
    ),
    item(
        20,
        Reply,
        "lena",
        "Audit notes are in the thread.",
        thread("security", 30),
        "Nov 28",
        false,
    ),
];
