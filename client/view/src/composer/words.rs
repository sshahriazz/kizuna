//! What the composer says (rule 5 in the crate docs: one place each):
//! docs/04 §9.3's "Composer" and "Upload tile", §12's voice, and the
//! sample's tool names (`docs/design/identity/src/chat.html`: "Add",
//! "Mention", "Emoji", "Attach", "Send").
//!
//! **Not in docs/04 yet** (written here for the copy pass to settle):
//!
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
//! - [`ADD_LATER`] "More ways to add are coming soon.", the "Add" tool's
//!   reason while it is disabled (docs/04 doesn't say what it opens).
//! - [`CANCEL_REPLY`] "Cancel reply" and [`CANCEL_EDIT`] "Cancel editing",
//!   the context bar's `x`.
//! - [`remove`] "Remove design.fig", an upload tile's `x`.
//! - The sizes under 1 MB: "340 KB" and "12 B" ([`size`]; docs/04 shows
//!   only MB).
//! - [`slow_spoken`] keeps §12.2's "Slow mode is on. You can send again in
//!   12 s." for screen readers; the line shows "12 s" (§9.3).
//! - [`TOO_BIG_TO_SAVE`] is the contract's words for a draft over its
//!   limit, said once when a draft stops being kept.

use kizuna_client_core::backend::media::limits::NOT_READY;
use kizuna_client_core::backend::messaging::limits::DRAFT_FULL;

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
/// Why "Add" is disabled.
pub const ADD_LATER: &str = "More ways to add are coming soon.";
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
/// A draft too big to keep across devices (the contract's words).
pub const TOO_BIG_TO_SAVE: &str = DRAFT_FULL;
/// Enter while a file is still on its way (the server's words, F-C24).
pub const FILES_NOT_READY: &str = NOT_READY;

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
