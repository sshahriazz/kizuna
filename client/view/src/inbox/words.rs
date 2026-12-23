//! The inbox's and notifications' words, one place each (rule 5). From
//! docs/04 (§9.11, §12) and the sample (`ui-v1`: `features/notifications`,
//! `features/settings/src/notifications.rs`) unless marked.
//!
//! **Not in docs/04 yet** (S10's wording, for a later copy pass):
//! [`LOADING`], [`LOAD_FAILED`] and [`LOAD_MORE_FAILED`] (the channel's
//! pattern), [`SUMMARY_TITLE`] (the contract's example, `readstate.alert`),
//! [`NOTHING_NEW`], [`NEW_MESSAGE`], [`SAVE_OFFLINE`],
//! [`save_failed`], [`NOTIFICATION_SETTINGS`]
//! as a dialog's title (the sample's menu item), [`ZONE_UNKNOWN`],
//! [`saved_zone_line`], the sentences of an opening that ends nowhere
//! ([`OPEN_GONE`] and the next five), [`OPEN_INBOX`], and [`SHOW`] (the sample's tab list's name).

/// The filters (the sample's tabs; docs/04 §9.11's filter chips).
pub const ALL: &str = "All";
pub const MENTIONS: &str = "Mentions";
pub const REPLIES: &str = "Replies";
pub const REACTIONS: &str = "Reactions";
/// The filters' group, heard before them.
pub const SHOW: &str = "Show";

/// The toolbar's buttons.
pub const MARK_ALL_READ: &str = "Mark all read";
pub const PREVIEW: &str = "Preview a notification";
pub const NOTIFICATION_SETTINGS: &str = "Notification settings";
pub const DND_SCHEDULE: &str = "Do not disturb schedule…";

/// The unread line beside the toolbar.
pub const ALL_CAUGHT_UP: &str = "All caught up";

/// The list's states.
pub const LOADING: &str = "Loading your inbox";
pub const LOAD_FAILED: &str = "Couldn't load your inbox";
pub const LOAD_FAILED_SENTENCE: &str = "Check your connection and try again.";
pub const LOADING_MORE: &str = "Loading older notifications…";
pub const LOAD_MORE_FAILED: &str = "Couldn't load older notifications.";

/// Under the last row, once as many are held as are kept ("Only the newest
/// 5,000 notifications show here.").
#[must_use]
pub fn full() -> String {
    let most = crate::channel::words::grouped(kizuna_client_store::INBOX_MAX);
    format!("Only the newest {most} notifications show here.")
}

/// The empty filters: headline and sentence (the sample's; docs/04 §12
/// has the first as one line).
pub const EMPTY_ALL: (&str, &str) = (
    "Nothing in your inbox",
    "Mentions, replies and reactions to your messages show here.",
);
pub const EMPTY_MENTIONS: (&str, &str) = (
    "No mentions yet",
    "When someone @mentions you, it shows here.",
);
pub const EMPTY_REPLIES: (&str, &str) = (
    "No replies yet",
    "Replies to you and in threads you're in show here.",
);
pub const EMPTY_REACTIONS: (&str, &str) = (
    "No reactions yet",
    "When someone reacts to your message, it shows here.",
);

/// What happened.
pub const MENTIONED: &str = "mentioned you";
pub const REPLIED: &str = "replied";

/// "reacted 🎉 to your message".
#[must_use]
pub fn reacted(emoji: &str) -> String {
    if emoji.is_empty() {
        "reacted to your message".to_owned()
    } else {
        format!("reacted {emoji} to your message")
    }
}

/// "3 unread", or "All caught up".
#[must_use]
pub fn unread(count: u32) -> String {
    if count == 0 {
        ALL_CAUGHT_UP.to_owned()
    } else {
        format!("{count} unread")
    }
}

/// A filter chip's words: "Mentions (2)", or "Mentions" with none unread.
#[must_use]
pub fn filter(label: &str, unread: u32) -> String {
    if unread == 0 {
        label.to_owned()
    } else {
        format!("{label} ({unread})")
    }
}

/// The list's name: "All, 4 unread".
#[must_use]
pub fn list(label: &str, unread: u32) -> String {
    format!("{label}, {unread} unread")
}

/// The OS notification's buttons (the sample's).
pub const MARK_AS_READ: &str = "Mark as read";
pub const REPLY: &str = "Reply";

/// A summary's title: what was held during do not disturb.
pub const SUMMARY_TITLE: &str = "While you were away";
/// A summary that held nothing countable.
pub const NOTHING_NEW: &str = "Nothing new";

/// Why a notification can't be opened (G50, G86). Gone, left and never
/// seen are one answer from the server, so one sentence here.
pub const OPEN_GONE: &str = "That message is gone, or you're not in its conversation any more.";
pub const OPEN_NOT_IN_WORKSPACE: &str = "You're not in that workspace any more.";
pub const OPEN_OFFLINE: &str = "You're offline. Open it again once you're connected.";
pub const OPEN_SLOW: &str = "It's taking too long to open. Check your connection and try again.";

/// A search result in a channel the person can read but hasn't joined.
pub const OPEN_NOT_JOINED: &str =
    "You're not in that channel. Join it in Browse channels to open the message.";
/// A notification of an account not signed in here now.
pub const OPEN_OTHER_ACCOUNT: &str = "That notification is for another account.";
/// The button of an alert that has no conversation (a summary, an invite).
pub const OPEN_INBOX: &str = "Open Inbox";

/// The sample notification "Preview a notification" shows (`ui-v1`): from
/// nobody real.
pub const PREVIEW_TITLE: &str = "Mei Chen in #design";
pub const PREVIEW_NAME: &str = "Mei Chen";
/// Whom her picture is drawn for (no account's id).
pub const PREVIEW_PERSON: &str = "mei";

/// Its words, to `you` (a username; empty: not known).
#[must_use]
pub fn preview(you: &str) -> String {
    let words = "Can you check the new rail spacing before the review? I moved the workspace icons up by 4 px so the unread dots line up with the channel names.";
    if you.is_empty() {
        words.to_owned()
    } else {
        format!("@{you} {}", words.replacen('C', "c", 1))
    }
}

/// "Couldn't open it. <the server's sentence>".
#[must_use]
pub fn open_failed(why: &str) -> String {
    let why = why.trim_end_matches('.');
    if why.is_empty() {
        "Couldn't open it. Try again.".to_owned()
    } else {
        format!("Couldn't open it. {why}.")
    }
}

/// "The schedule isn't saved. <the server's sentence>".
#[must_use]
pub fn save_failed(why: &str) -> String {
    let why = why.trim_end_matches('.');
    if why.is_empty() {
        "The schedule isn't saved. Try again.".to_owned()
    } else {
        format!("The schedule isn't saved. {why}.")
    }
}

/// An alert's title when nobody can say who it is from, nor where.
pub const NEW_MESSAGE: &str = "New message";

/// Notification levels (the sample's Settings → Notifications).
pub const LEVEL_ALL: &str = "All new messages";
pub const LEVEL_MENTIONS: &str = "Mentions and direct messages";
pub const LEVEL_NOTHING: &str = "Nothing";
/// Its second line is the level it stands for now ("Mentions and direct
/// messages").
pub const USE_DEFAULT: &str = "Use default";
/// The global level's group.
pub const NOTIFY_ME_ABOUT: &str = "Notify me about";
/// The bell's menu, named for screen readers.
pub const NOTIFICATIONS: &str = "Notifications";

/// The settings dialog's rows (the sample's).
pub const HOW_NOTIFIED: &str = "How you're notified";
pub const DESKTOP: &str = "Desktop notifications";
/// (Not the sample's words: while the app is in use they show in it, G155.)
pub const DESKTOP_ABOUT: &str =
    "Shown in Kizuna while you're using it, and by your system the rest of the time.";
pub const SOUNDS: &str = "Sounds";

/// The email digest (the sample's "Email" section).
pub const EMAIL: &str = "Email";
pub const EMAIL_ABOUT: &str = "A summary of what you missed, if you weren't around.";
pub const DIGEST: &str = "Email digest";
pub const DIGEST_ABOUT: &str = "Unread mentions, replies and direct messages, at 8:00 in your time zone (weekly: on Mondays). Sent only when something is new.";
pub const DIGEST_NEVER: &str = "Never";
pub const DIGEST_DAILY: &str = "Daily";
pub const DIGEST_WEEKLY: &str = "Weekly";

/// Said once the digest changes ("Email digest: Weekly.").
#[must_use]
pub fn digest_set(choice: &str) -> String {
    format!("{DIGEST}: {choice}.")
}

/// The schedule (the sample's dialog).
pub const SCHEDULE_TITLE: &str = "Do not disturb schedule";
pub const SCHEDULE_INTRO: &str = "Pause notifications at the same times every week.";
pub const SCHEDULE_SWITCH: &str = "Pause notifications on a schedule";
pub const SCHEDULE_ABOUT: &str =
    "While it's on, notifications wait until it ends and you show as Do not disturb.";
pub const FROM: &str = "From";
pub const TO: &str = "To";
pub const DAYS: &str = "Days";
pub const URGENT: &str = "Let urgent mentions through";
pub const CANCEL: &str = "Cancel";
pub const SAVE: &str = "Save";
/// Save with no connection: it stays open, nothing is lost.
pub const SAVE_OFFLINE: &str =
    "You're offline, so the schedule isn't saved. Save it again once you're connected.";
pub const EVERY_DAY: &str = "Every day";
pub const WEEKDAYS: &str = "Weekdays";
pub const WEEKENDS: &str = "Weekends";
pub const NO_DAYS: &str = "No days";
pub const OFF: &str = "Off";
pub const ALL_DAY: &str = ", all day";
/// The time zone's line when the device can't name its zone.
pub const ZONE_UNKNOWN: &str = "Times are in your time zone.";

/// "Times are in your time zone, Lagos (UTC+1)."
#[must_use]
pub fn zone_line(place: &str, offset_s: i32) -> String {
    if place.is_empty() {
        return ZONE_UNKNOWN.to_owned();
    }
    format!("Times are in your time zone, {place} ({}).", utc(offset_s))
}

/// A schedule saved in another zone: "Times are in Tokyo (UTC+9), where
/// this schedule was set." (without the offset when it can't be read).
#[must_use]
pub fn saved_zone_line(place: &str, offset_s: Option<i32>) -> String {
    match offset_s {
        Some(offset) => format!(
            "Times are in {place} ({}), where this schedule was set.",
            utc(offset)
        ),
        None => format!("Times are in {place}, where this schedule was set."),
    }
}

/// "UTC", "UTC+1", "UTC-3:30".
#[must_use]
pub fn utc(offset_s: i32) -> String {
    let sign = if offset_s < 0 { '-' } else { '+' };
    let minutes = offset_s.unsigned_abs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => "UTC".to_owned(),
        (h, 0) => format!("UTC{sign}{h}"),
        (h, m) => format!("UTC{sign}{h}:{m:02}"),
    }
}
