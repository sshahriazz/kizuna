//! The people screens' words (docs/04 §9.5 Account strip, §9.7 Presence, §9.9 Presence picker
//! and Profile popover; the sample's people screens), one place each.
//!
//! Not in docs/04 yet: [`ONLINE_DETAIL`], [`AWAY_DETAIL`], [`COPY_USERNAME`],
//! [`NOT_CONNECTED_LINE`], [`MEMBERS_FAILED`], [`MEMBERS_MORE_FAILED`], [`MEMBERS_FAILED_SENTENCE`],
//! [`PROFILE_FAILED`], [`COMMON_FAILED`], [`NO_COMMON`], [`SOMEONE_YOU`]. The rest are docs/04's or
//! the sample's.

/// The presence picker's name (the sample's).
pub const YOUR_ACCOUNT: &str = "Your account";
/// The picker's rows (docs/04 §9.9).
pub const ONLINE: &str = "Online";
pub const AWAY: &str = "Away";
pub const DND: &str = "Do not disturb";
pub const APPEAR_OFFLINE: &str = "Appear offline";
/// What each row does (its second line). Not in docs/04 yet: the first two.
pub const ONLINE_DETAIL: &str = "Others see you're here";
pub const AWAY_DETAIL: &str = "Others see you're away";
/// The sample's.
pub const DND_DETAIL: &str = "Notifications are paused";
/// The sample's.
pub const APPEAR_OFFLINE_DETAIL: &str = "You can still use the app";
/// Do not disturb's submenu (the sample's).
pub const FOR_30_MINUTES: &str = "For 30 minutes";
pub const FOR_1_HOUR: &str = "For 1 hour";
pub const UNTIL_TOMORROW: &str = "Until tomorrow";
pub const UNTIL_TURNED_OFF: &str = "Until I turn it off";
/// docs/04 §9.9.
pub const SET_A_STATUS: &str = "Set a status…";
/// The sample's, with a status set.
pub const EDIT_STATUS: &str = "Edit status…";
pub const CLEAR_STATUS: &str = "Clear status";
pub const DND_SCHEDULE: &str = "Do not disturb schedule…";
pub const SETTINGS: &str = "Settings";
pub const SIGN_OUT: &str = "Sign out";
/// The sample's.
pub const VIEW_PROFILE: &str = "View profile";

/// The account strip's second line while the app isn't connected. Not in docs/04 yet.
pub const NOT_CONNECTED_LINE: &str = "Offline";

/// The profile popover (docs/04 §9.9) and the full profile (the sample's).
pub const MESSAGE: &str = "Message";
pub const VIEW_FULL_PROFILE: &str = "View full profile";
pub const MORE: &str = "More";
/// Not in docs/04 yet.
pub const COPY_USERNAME: &str = "Copy username";
pub const PROFILE: &str = "Profile";
pub const CLOSE_PROFILE: &str = "Close profile";
pub const USERNAME: &str = "Username";
pub const LOCAL_TIME: &str = "Local time";
pub const TIME_ZONE: &str = "Time zone";
pub const ROLE: &str = "Role";
pub const OWNER: &str = "Owner";
pub const CHANNELS_IN_COMMON: &str = "Channels in common";
pub const YOUR_CHANNELS: &str = "Your channels";
/// The sample's, for a profile that can't be shown.
pub const PROFILE_DENIED: &str =
    "You can't see this person's profile. A workspace admin can give you access.";
/// Not in docs/04 yet.
pub const PROFILE_FAILED: &str = "This profile didn't load.";
pub const COMMON_FAILED: &str = "The channels in common didn't load.";
pub const NO_COMMON: &str = "No channels in common.";
/// "(you)" beside your own name (the sample's).
pub const YOU: &str = "you";
/// Not in docs/04 yet: how a screen reader names you in your own profile's title.
pub const SOMEONE_YOU: &str = "You";
/// While a profile loads (the kit's skeleton's name).
pub const LOADING_PROFILE: &str = "Loading profile";

/// The member list (the sample's).
pub const MEMBERS: &str = "Members";
/// A member search waiting on the server (docs/04 §9.3 *Search field*).
pub const SEARCHING: &str = "Searching…";
pub const CLOSE_MEMBERS: &str = "Close members";
pub const FIND_A_MEMBER: &str = "Find a member";
pub const LOADING_MEMBERS: &str = "Loading members";
pub const LOADING_MORE: &str = "Loading more members…";
pub const NOBODY: &str = "Nobody by that name";
pub const NOBODY_SENTENCE: &str = "Try a username, or part of a name.";
/// Not in docs/04 yet.
pub const MEMBERS_FAILED: &str = "The member list didn't load.";
pub const MEMBERS_MORE_FAILED: &str = "More members didn't load.";
pub const MEMBERS_FAILED_SENTENCE: &str = "Check your connection and try again.";

/// The custom status editor (docs/04 §9.10 Dialogs; the sample's words).
pub const STATUS_TITLE: &str = "Set a status";
pub const STATUS_FIELD: &str = "Status";
pub const STATUS_PLACEHOLDER: &str = "What's your status?";
pub const CHOOSE_STATUS_EMOJI: &str = "Choose a status emoji";
pub const CLEAR_AFTER: &str = "Clear after";
pub const SUGGESTIONS: &str = "Suggestions";
pub const CANCEL: &str = "Cancel";
pub const SAVE: &str = "Save";

/// "Members, 14" / "Admins, 3": a list or group and how many are in it, with thousands
/// separated ("Members, 1,204").
#[must_use]
pub fn counted(label: &str, count: u32) -> String {
    format!("{label}, {}", thousands(count))
}

/// `n` with its thousands separated by commas ("1,204").
#[must_use]
pub fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "Emoji: 🎧" (the status editor's emoji button; the sample's).
#[must_use]
pub fn emoji_button(emoji: &str) -> String {
    format!("Emoji: {emoji}")
}

/// "12 / 100": the status text's length against its most (the sample's).
#[must_use]
pub fn length(used: usize, max: usize) -> String {
    format!("{used} / {max}")
}

/// "Mei Chen's profile": the profile popover's name (the sample's).
#[must_use]
pub fn profile_of(name: &str) -> String {
    format!("{name}'s profile")
}

/// "You: Ada Okafor": the account button's label (the sample's; its presence word follows).
#[must_use]
pub fn you(name: &str) -> String {
    format!("You: {name}")
}

/// "Until 14:30": when do not disturb ends (the sample's).
#[must_use]
pub fn until(time: &str) -> String {
    format!("Until {time}")
}

/// "@mei.chen · she/her": a username and pronouns as the popover's second line (either may be
/// missing).
#[must_use]
pub fn handle_line(username: &str, pronouns: &str) -> String {
    let at = (!username.is_empty()).then(|| format!("@{username}"));
    let pronouns = (!pronouns.trim().is_empty()).then(|| pronouns.trim().to_owned());
    [at, pronouns]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The status as one line: "🎧 Heads down" (either part may be empty).
#[must_use]
pub fn status_line(emoji: &str, text: &str) -> String {
    match (emoji.is_empty(), text.is_empty()) {
        (false, false) => format!("{emoji} {text}"),
        (false, true) => emoji.to_owned(),
        _ => text.to_owned(),
    }
}
