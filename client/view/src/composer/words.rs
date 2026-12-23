//! What the composer says (rule 5 in the crate docs: one place each):
//! docs/04 §9.3's "Composer" and "Upload tile", §12's voice, and the
//! sample's tool names (`docs/design/identity/src/chat.html`: "Add",
//! "Mention", "Emoji", "Attach", "Send").
//!
//! **Not in docs/04 yet** (written here for the copy pass to settle):
//!
//! - The Add menu's reasons for not scheduling, beyond the one docs/04
//!   gives, and [`not_there_yet`]'s reasons beyond "still sending".
//! - [`NO_FOLDERS`], [`unreadable`] and [`PASTE_FAILED`], files left out.
//! - [`MESSAGE`] "Message", the placeholder where the conversation has no
//!   name yet (a DM before its people are known); a DM's names them
//!   ("Message Aiko", [`placeholder_dm`]); a thread's is [`REPLY`]
//!   "Reply…" (the sample's thread pane).
//! - [`REPLY_IN_THREAD`] "Reply in thread", a thread's composer's landmark;
//!   a forum post's thread says "Reply…" too (S16).
//! - [`WRITE_POST`] "Write your post…", a forum's placeholder (a new post's
//!   first message), and [`START_POST`] "Start a post", its landmark (S16).
//! - [`COMPOSER`] "Composer", the composer's landmark (docs/04 calls the F6
//!   region that; no screen shows the word).
//! - [`read_only`] without a channel name: "You can read this
//!   conversation but not post."
//! - [`CANCEL_REPLY`] "Cancel reply" and [`CANCEL_EDIT`] "Cancel editing",
//!   the context bar's `x`.
//! - [`remove`] "Remove design.fig", an upload tile's `x`.
//! - The sizes under 1 MB: "340 KB" and "12 B" ([`size`]; docs/04 shows
//!   only MB).
//! - [`slow_spoken`] keeps §12.2's "Slow mode is on. You can send again in
//!   12 s." for screen readers; the line shows "12 s" (§9.3).
//! - [`TOO_BIG_TO_SYNC`], said once when a draft stops syncing.

use kizuna_client_core::backend::media::limits::{NOT_READY, TOO_MANY_ATTACHMENTS};
use kizuna_client_store::Delivery;

/// The placeholder without a name (a DM before its people are known).
pub const MESSAGE: &str = "Message";
/// A thread's placeholder and field name (the sample's thread pane).
pub const REPLY: &str = "Reply…";
/// A thread's composer's landmark, beside the main one's [`COMPOSER`].
pub const REPLY_IN_THREAD: &str = "Reply in thread";
/// A forum's placeholder and field name: a new post's first message (S16).
pub const WRITE_POST: &str = "Write your post…";
/// A new post's composer's landmark (S16), beside the main one's.
pub const START_POST: &str = "Start a post";

/// The composer's own name, as a form landmark (docs/04 §12's F6 regions name it so).
pub const COMPOSER: &str = "Composer";
/// The reply bar's words before the author's name (§9.3).
pub const REPLYING_TO: &str = "Replying to ";
/// The edit bar (§9.3).
pub const EDITING: &str = "Editing message";
/// The send button (the sample's title).
pub const SEND: &str = "Send";
/// The send button in edit mode (§9.3).
pub const SAVE: &str = "Save";
/// The tools (the sample's titles).
pub const ADD: &str = "Add";
pub const MENTION: &str = "Mention";
pub const EMOJI: &str = "Emoji";
pub const ATTACH: &str = "Attach";
/// "Add"'s menu: files, and sending what is written later.
pub const ATTACH_FILES: &str = "Attach files…";
pub const SCHEDULE: &str = "Schedule message";
pub const SCHEDULE_AT: &str = "Choose a time…";
/// The dialog that picks a scheduled message's day and time.
pub const SCHEDULE_TITLE: &str = "Schedule message";
pub const SCHEDULE_IN_AN_HOUR: &str = "In an hour";
pub const SCHEDULE_DATE: &str = "Date";
pub const SCHEDULE_TIME: &str = "Time";
pub const SCHEDULE_NO_DATE: &str = "Choose a date.";
pub const CANCEL: &str = "Cancel";
pub const SCHEDULE_CONFIRM: &str = "Schedule";
/// Why what is written can't be scheduled.
pub const SCHEDULE_EMPTY: &str = "Write a message first.";
pub const SCHEDULE_FILES: &str = "A message with files can't be scheduled.";
pub const SCHEDULE_REPLY: &str = "A reply can't be scheduled.";
pub const SCHEDULE_POST: &str = "A new post can't be scheduled.";
pub const SCHEDULE_EDITING: &str = "Finish editing first.";
/// The server keeps it until then, so it is asked now.
pub const SCHEDULE_OFFLINE: &str = "You're offline. Schedule it when you're back online.";
/// It is on its way to the server.
pub const SCHEDULING: &str = "Scheduling…";
/// The context bar's `x`.
pub const CANCEL_REPLY: &str = "Cancel reply";
pub const CANCEL_EDIT: &str = "Cancel editing";
/// Offline (§9.3's status text).
pub const OFFLINE: &str = "Will send when you're back online";
/// A failed upload, before its "Try again" link (§9.3 "Upload tile").
pub const UPLOAD_FAILED: &str = "Couldn't upload.";
/// A file picked whose preview is still being made: its tile shows at
/// once, before it begins uploading.
pub const PREPARING: &str = "Preparing…";
/// The failed upload's link.
pub const TRY_AGAIN: &str = "Try again";
/// A draft too big to keep across devices: it is kept on this one.
pub const TOO_BIG_TO_SYNC: &str = "This draft is too long to sync. It's saved on this device only.";
/// ↑ while your newest message is still in the outbox ([`not_there_yet`]).
pub const STILL_SENDING: &str = "Your last message is still sending. Edit it once it's sent.";
pub const STILL_QUEUED: &str = "Your last message sends when you're back online. Edit it then.";
pub const NOT_SENT: &str = "Your last message wasn't sent. Retry or delete it from its actions.";
pub const IN_REVIEW: &str = "Your last message is waiting for a moderator's review.";
pub const NOT_APPROVED: &str = "Your last message wasn't approved, so it can't be edited.";
/// Replying to a message that just went.
pub const CANNOT_REPLY: &str = "This message can't be replied to any more.";
/// Editing a message that is gone, or has no words of yours to change.
pub const CANNOT_EDIT: &str = "This message can't be edited.";
/// Files dropped while the workspace's rules still wait to be agreed to.
pub const RULES_FIRST: &str = "Agree to the rules before you add files.";
/// Files dropped or pasted that don't go in, said over the frame.
pub const NO_FOLDERS: &str = "Folders can't be attached. Attach the files inside.";
pub const PASTE_FAILED: &str = "Couldn't paste this picture.";
/// What a pasted picture is called: "Pasted picture.png".
#[must_use]
pub fn pasted(extension: &str) -> String {
    format!("Pasted picture.{extension}")
}
/// A dropped file that would go nowhere: no more fit in one message (the
/// contract's words).
pub const NO_MORE_FILES: &str = TOO_MANY_ATTACHMENTS;
/// Enter while a file is still on its way (the server's words, F-C24).
pub const FILES_NOT_READY: &str = NOT_READY;

/// @here's and @channel's second line in the `@` picker.
pub const HERE_DETAIL: &str = "Everyone online in this channel";
pub const EVERYONE_DETAIL: &str = "Everyone in this channel";
/// The `@` picker with nothing to list: the members are being searched, can't
/// be, or weren't.
pub const MEMBERS_SEARCHING: &str = "Searching members…";
pub const MEMBERS_OFFLINE: &str = "No one seen here matches. You're offline.";
pub const MEMBERS_FAILED: &str = "Couldn't search members.";

/// A role's second line in the `@` picker: "12 members".
#[must_use]
pub fn members(count: u32) -> String {
    if count == 1 {
        "1 member".to_owned()
    } else {
        format!("{count} members")
    }
}

/// Why ↑ can't edit your newest message, while it is in the outbox.
#[must_use]
pub const fn not_there_yet(delivery: &Delivery) -> &'static str {
    match delivery {
        Delivery::Sending => STILL_SENDING,
        Delivery::Queued => STILL_QUEUED,
        Delivery::Failed(_) => NOT_SENT,
        Delivery::Held(_) => IN_REVIEW,
        Delivery::Rejected(_) => NOT_APPROVED,
    }
}

/// Files that can't be read any more, or never could: "Couldn't read
/// design.fig." or "Couldn't read 3 files."
#[must_use]
pub fn unreadable(names: &[String]) -> String {
    match names {
        [one] => format!("Couldn't read {one}."),
        many => format!("Couldn't read {} files.", many.len()),
    }
}

/// What a drop does here, over the pane while files are dragged on it:
/// "Drop to attach to #design", "Drop to attach".
#[must_use]
pub fn drop_to_attach(placeholder: &str) -> String {
    match placeholder.strip_prefix(MESSAGE).map(str::trim) {
        Some(to) if !to.is_empty() => format!("Drop to attach to {to}"),
        _ => "Drop to attach".to_owned(),
    }
}

/// The placeholder and the field's accessible name: "Message #design".
#[must_use]
pub fn placeholder(channel: Option<&str>) -> String {
    channel.map_or_else(|| MESSAGE.to_owned(), |name| format!("{MESSAGE} #{name}"))
}

/// A DM's placeholder and field name: "Message Aiko" (a group's title:
/// "Message Mei Chen, Priya Nair").
#[must_use]
pub fn placeholder_dm(title: &str) -> String {
    format!("{MESSAGE} {title}")
}

/// The read-only strip (§9.3): "You can read #deploys but not post."
#[must_use]
pub fn read_only(channel: Option<&str>) -> String {
    match channel {
        Some(name) => format!("You can read #{name} but not post."),
        None => "You can read this conversation but not post.".to_owned(),
    }
}

/// The reply bar as screen readers hear it: "Replying to Aiko Tanaka".
#[must_use]
pub fn replying_to(name: &str) -> String {
    format!("{REPLYING_TO}{name}")
}

/// Slow mode's countdown on the status line (§9.3): "12 s".
#[must_use]
pub fn slow(seconds: u64) -> String {
    format!("{seconds} s")
}

/// Slow mode's countdown as screen readers hear it (§12.2).
#[must_use]
pub fn slow_spoken(seconds: u64) -> String {
    format!("Slow mode is on. You can send again in {seconds} s.")
}

/// An upload tile's `x`: "Remove design.fig".
#[must_use]
pub fn remove(file: &str) -> String {
    format!("Remove {file}")
}

/// An upload's progress bar: "Uploading design.fig".
#[must_use]
pub fn uploading(file: &str) -> String {
    format!("Uploading {file}")
}

const KB: u64 = 1_000;
const MB: u64 = 1_000_000;

/// The unit a size is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    B,
    Kb,
    Mb,
}

const fn unit_of(bytes: u64) -> Unit {
    if bytes >= MB {
        Unit::Mb
    } else if bytes >= KB {
        Unit::Kb
    } else {
        Unit::B
    }
}

/// `bytes` in `unit`, without the unit: MB with one decimal ("4.8"),
/// KB and bytes whole.
fn amount(bytes: u64, unit: Unit) -> String {
    match unit {
        Unit::Mb => {
            // Tenths of a megabyte, rounded half up.
            let tenths = bytes.saturating_add(MB / 20) / (MB / 10);
            format!("{}.{}", tenths / 10, tenths % 10)
        }
        Unit::Kb => (bytes.saturating_add(KB / 2) / KB).to_string(),
        Unit::B => bytes.to_string(),
    }
}

const fn unit_word(unit: Unit) -> &'static str {
    match unit {
        Unit::Mb => "MB",
        Unit::Kb => "KB",
        Unit::B => "B",
    }
}

/// A file's size: "4.8 MB", "340 KB", "12 B".
#[must_use]
pub fn size(bytes: u64) -> String {
    let unit = unit_of(bytes);
    format!("{} {}", amount(bytes, unit), unit_word(unit))
}

/// How far an upload is, in the whole file's unit: "1.2 of 4.8 MB".
#[must_use]
pub fn progress(sent: u64, total: u64) -> String {
    let unit = unit_of(total);
    format!(
        "{} of {} {}",
        amount(sent.min(total), unit),
        amount(total, unit),
        unit_word(unit)
    )
}

/// A file that is in: its kind (its extension, in capitals) and size,
/// "PDF · 2.4 MB"; the size alone when it has no extension.
#[must_use]
pub fn ready(file: &str, bytes: u64) -> String {
    match kind(file) {
        Some(kind) => format!("{kind} · {}", size(bytes)),
        None => size(bytes),
    }
}

/// A file name's extension in capitals ("PDF"), if it has one.
#[must_use]
pub fn kind(file: &str) -> Option<String> {
    let (stem, ext) = file.rsplit_once('.')?;
    let fits = !stem.is_empty()
        && !ext.is_empty()
        && ext.chars().count() <= 8
        && ext.chars().all(char::is_alphanumeric);
    fits.then(|| ext.to_uppercase())
}

/// An upload tile as screen readers hear it: "design.fig, 1.2 of 4.8 MB".
#[must_use]
pub fn tile_spoken(file: &str, detail: &str) -> String {
    format!("{file}, {detail}")
}
