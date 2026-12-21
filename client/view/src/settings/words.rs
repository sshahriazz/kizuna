//! Settings' words (docs/04 §0, §9.4, §11.1; the sample's settings pages), one place each.
//!
//! **Not in docs/04 yet** (S17's, for the next copy pass): the group labels ([`GROUP_ACCOUNT`],
//! [`GROUP_PREFERENCES`], [`GROUP_APP`]), [`BACK`], every page's intro line, the coming-soon
//! reasons, the session limits line ([`SESSION_LIMITS`]), the export and deletion states, the
//! owner-first advice ([`OWNER_FIRST_ADVICE`]), "This wasn't me" advice without the identity
//! server's name, the keybinding recorder's words, and About's lines. The page titles, the
//! sessions' and security activity's rows and the deletion dialog are the sample's.

/// The side navigation's name, and the settings' landmark.
pub const SETTINGS: &str = "Settings";
/// The side navigation's first row (Esc): back to where you were.
pub const BACK: &str = "Back";
/// The side navigation's group labels.
pub const GROUP_ACCOUNT: &str = "Account";
pub const GROUP_PREFERENCES: &str = "Preferences";
pub const GROUP_APP: &str = "Kizuna";

/// Page titles (the sample's, and docs/04 §9.4's icons by page).
pub const PROFILE: &str = "Profile";
pub const SESSIONS: &str = "Sessions and devices";
pub const SECURITY: &str = "Security activity";
pub const PRIVACY: &str = "Privacy";
pub const NOTIFICATIONS: &str = "Notifications";
pub const APPEARANCE: &str = "Appearance";
pub const ACCESSIBILITY: &str = "Accessibility";
pub const KEYBINDINGS: &str = "Keybindings";
pub const ABOUT: &str = "About Kizuna";

/// Each page's line under its title.
pub const PROFILE_INTRO: &str = "How others see you.";
pub const SESSIONS_INTRO: &str = "Where you're signed in.";
pub const SECURITY_INTRO: &str = "The last 90 days. Times are in your time zone.";
pub const PRIVACY_INTRO: &str = "Your data, and your account.";
pub const NOTIFICATIONS_INTRO: &str = "What reaches you, and when.";
pub const APPEARANCE_INTRO: &str = "Kizuna's look, on every device you use.";
pub const ACCESSIBILITY_INTRO: &str = "Motion, emoji, seeing and hearing, on every device you use.";
pub const KEYBINDINGS_INTRO: &str = "Change any shortcut. Your changes follow you to every device.";
pub const ABOUT_INTRO: &str = "This build, and the work it stands on.";

/// Profile: S11 shows your profile; editing it is a later step.
pub const PROFILE_SOON: &str = "Editing your profile here is coming soon.";

/// Sessions and devices (the sample's).
pub const WHERE_SIGNED_IN: &str = "Where you're signed in";
pub const SESSIONS_LIST: &str = "Sessions";
pub const THIS_DEVICE: &str = "This device";
pub const ACTIVE_NOW: &str = "Active now";
pub const REVOKE: &str = "Revoke";
pub const REVOKE_TITLE: &str = "Revoke this session?";
pub const REVOKE_CONFIRM: &str = "Revoke session";
pub const EVERYWHERE_ELSE: &str = "Everywhere else";
pub const EVERYWHERE_ELSE_ABOUT: &str = "Signs out every session except this device.";
pub const SIGN_OUT_OTHERS: &str = "Sign out of all other sessions";
pub const SIGN_OUT_OTHERS_TITLE: &str = "Sign out of all other sessions?";
pub const SIGN_OUT_OTHERS_CONFIRM: &str = "Sign out other sessions";
pub const NO_OTHER_SESSIONS: &str = "You aren't signed in anywhere else.";
pub const CANCEL: &str = "Cancel";
/// The owner's limits (2026-12-04): 90 days without use, a year at most.
pub const SESSION_LIMITS: &str = "A session ends after 90 days without use, and after a year at most. Signing in again starts a new one.";
pub const SESSIONS_LOADING: &str = "Loading your sessions";
pub const SESSIONS_FAILED: &str = "Couldn't load your sessions";
pub const SESSIONS_FAILED_SENTENCE: &str = "Check your connection, then try again.";

/// Security activity (the sample's).
pub const SHOW: &str = "Show";
pub const ALL_ACTIVITY: &str = "All activity";
pub const ACTIVITY_LIST: &str = "Security activity";
pub const NOT_ME: &str = "This wasn't me";
pub const NOT_ME_TITLE: &str = "Wasn't you? Secure your account";
pub const NOT_ME_STEP_1: &str = "1. From a device you trust, change your password or remove the passkey where you sign in to Kizuna.";
pub const NOT_ME_STEP_2: &str =
    "2. In Sessions and devices, revoke any session you don't recognise.";
pub const NOT_ME_STEP_3: &str = "3. Tell a workspace admin, so they can watch for anything odd.";
pub const GOT_IT: &str = "Got it";
pub const NOTHING_LATELY: &str = "Nothing of that kind lately.";
pub const ACTIVITY_LOADING: &str = "Loading your security activity";
pub const ACTIVITY_FAILED: &str = "Couldn't load your security activity";
pub const ACTIVITY_MORE_FAILED: &str = "Couldn't load older activity.";
pub const SHOW_MORE: &str = "Show older activity";
pub const UNKNOWN_DEVICE: &str = "Unknown device";

/// Privacy: export my data (the sample's).
pub const EXPORT: &str = "Export my data";
pub const EXPORT_ABOUT: &str = "A copy of your profile, messages and files, as a zip archive.";
pub const EXPORT_PREPARING: &str =
    "Preparing your export… We'll keep going if you leave this page.";
pub const EXPORT_FAILED: &str = "Your export couldn't be prepared. Ask for it again.";
pub const EXPORT_EXPIRED: &str = "Your last export has expired. Ask for a new one.";
pub const DOWNLOAD: &str = "Download";
pub const DOWNLOADING: &str = "Downloading your export…";
pub const SAVE_EXPORT_AS: &str = "kizuna-export.zip";
pub const REQUESTS_LOADING: &str = "Loading your requests";
pub const REQUESTS_FAILED: &str = "Couldn't load your data requests.";

/// Privacy: consents (14.7: no contract yet).
pub const CONSENTS: &str = "Consents";
pub const CONSENTS_SOON: &str = "Choosing what you agree to is coming soon.";

/// Privacy: delete my account (the sample's, and the owner's rule of 2026-12-08).
pub const DELETE: &str = "Delete my account";
pub const DELETE_ABOUT: &str = "Deletes your account, your messages and your files after 30 days.";
pub const DELETE_BUTTON: &str = "Delete my account…";
pub const DELETE_TITLE: &str = "Delete your account?";
pub const DELETE_FIELD: &str = "Type delete my account";
pub const UNDO: &str = "Undo";
/// After the server's words naming them: what to do first.
pub const OWNER_FIRST_ADVICE: &str =
    "Give each a new owner in its workspace settings first, then come back to delete your account.";

/// Notifications: S10's settings, here.
pub const NOTIFICATIONS_ABOUT: &str =
    "Desktop notifications, what you're told about, and quiet hours.";

/// Appearance (docs/04 §0).
pub const IDENTITY: &str = "Look";
pub const IDENTITY_ABOUT: &str = "Colour, type, shape and motion change together.";
/// The section of mode, contrast, density and text size.
pub const THEME_AND_SIZE: &str = "Theme and size";
pub const MODE: &str = "Mode";
pub const CONTRAST: &str = "Contrast";
pub const DENSITY: &str = "Density";
pub const TEXT_SIZE: &str = "Text size";
pub const TEXT_SIZE_ABOUT: &str =
    "⌘= and ⌘- change it anywhere; ⌘0 goes back to your system's size.";
pub const SYSTEM: &str = "System";
pub const LIGHT: &str = "Light";
pub const DARK: &str = "Dark";
pub const STANDARD: &str = "Standard";
pub const HIGH: &str = "High";
pub const COMFORTABLE: &str = "Comfortable";
pub const COMPACT: &str = "Compact";
pub const MODE_ABOUT: &str = "System follows your computer's light or dark appearance.";
pub const CONTRAST_ABOUT: &str = "System follows your computer's increase contrast setting.";
pub const DENSITY_ABOUT: &str = "Compact fits more on screen.";
/// A change the server refused: shown at once, it stays on this device only.
pub const NOT_SYNCED: &str = "Couldn't save this to your account.";

/// Accessibility (the sample's, and docs/04 §8.8.4, §11.1).
pub const MOTION_AND_EMOJI: &str = "Motion and emoji";
pub const SEEING_AND_HEARING: &str = "Seeing and hearing";
pub const REDUCE_MOTION: &str = "Reduce motion";
pub const REDUCE_MOTION_ABOUT: &str = "Things appear and move without animating.";
pub const REDUCE_MOTION_OS: &str =
    "Things appear and move without animating. On because your system asks for it.";
pub const ANIMATE_EMOJI: &str = "Animate emoji";
pub const ANIMATE_EMOJI_SOON: &str = "Stilling only emoji is coming soon.";
pub const ANNOUNCE: &str = "Announce new messages";
pub const ANNOUNCE_ABOUT: &str = "Screen readers read new messages in the open conversation aloud.";
pub const UNDERLINE_LINKS: &str = "Underline links";
pub const UNDERLINE_LINKS_ABOUT: &str =
    "Every link is underlined, not only links in messages: names, replies and the rest.";
pub const FOCUS_RINGS: &str = "Always show focus rings";
pub const FOCUS_RINGS_ABOUT: &str =
    "Show where focus is after a click too, not only from the keyboard.";

/// Keybindings (the sample's).
pub const FIND_SHORTCUT: &str = "Find a shortcut";
pub const SHORTCUTS: &str = "Shortcuts";
pub const CHANGE: &str = "Change";
pub const RESET: &str = "Reset";
pub const RESET_ALL: &str = "Reset all shortcuts";
pub const NOT_SET: &str = "not set";
pub const PRESS_KEYS: &str = "Press the new keys, or Esc to stop.";
pub const NO_SHORTCUT_MATCHES: &str = "No shortcut matches.";

/// The recorder's refusals: `keys` as their key caps show them.
#[must_use]
pub fn keys_taken(keys: &str, by: &str) -> String {
    format!("{keys} is already used by {by}.")
}

/// A plain character would be typed instead; `add` names the modifiers to add ("⌘, ⌃ or ⌥").
#[must_use]
pub fn keys_need_modifier(keys: &str, add: &str) -> String {
    format!("{keys} alone would get in the way of typing. Add {add}.")
}

/// Keys no shortcut may use.
#[must_use]
pub fn keys_not_allowed(keys: &str) -> String {
    format!("{keys} can't be a shortcut.")
}

/// The modifiers a plain character needs, as each OS names them.
pub const ADD_MODIFIER_MAC: &str = "⌘, ⌃ or ⌥";
pub const ADD_MODIFIER: &str = "Ctrl or Alt";

/// About.
pub const VERSION: &str = "Version";
pub const LICENCES: &str = "Open-source licences";
pub const LICENCES_ABOUT: &str = "Every library, font and icon set in this app, with its licence.";
pub const SHOW_LICENCES: &str = "Show licences";
pub const PLACES: &str = "Where sign-ins happened";
/// DB-IP Lite's licence asks for this attribution (CC BY 4.0; the owner's choice, 2026-12-11).
pub const PLACES_ABOUT: &str = "Places in Sessions and devices and Security activity come from IP Geolocation by DB-IP (db-ip.com), under CC BY 4.0.";
pub const DB_IP_LINK: &str = "IP Geolocation by DB-IP";
pub const DB_IP_URL: &str = "https://db-ip.com";
