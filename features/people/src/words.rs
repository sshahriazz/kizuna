//! Why something the sample shows can't be used yet (docs/04 §10.3: a disabled control says
//! why). The screens' other words are the view models' (`kizuna_client_view::people::words`).
//!
//! **Not in docs/04 yet** (written here for the copy pass to settle): every one of these.

/// "Message" on someone's profile, until direct messages open (S8).
pub const MESSAGE_SOON: &str = "Direct messages are coming soon.";
/// The presence picker's "Do not disturb schedule…", until the schedule opens from here (S10).
pub const DND_SCHEDULE_SOON: &str = "The do not disturb schedule is coming soon.";
/// The presence picker's "Settings", until Settings is built (S17).
pub const SETTINGS_SOON: &str = "Settings are coming soon.";
/// The full profile's channels in common while no workspace is open.
pub const COMMON_NEEDS_WORKSPACE: &str = "Open a workspace to see the channels you share.";
