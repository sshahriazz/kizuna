//! Workspace settings' and Discover's words (the sample's, docs/design/identity/*). The
//! server's own words (why something isn't allowed, a field's rule) come from the contract.

// Side navigation.
pub const SETTINGS_TITLE: &str = "settings";
pub const NAV_LABEL: &str = "Workspace settings";
pub const CLOSE: &str = "Close settings";
pub const GROUP_WORKSPACE: &str = "Workspace";
pub const GROUP_SAFETY: &str = "Safety";
pub const GROUP_COMPLIANCE: &str = "Compliance";
pub const GROUP_APPS: &str = "Apps";

// Pages.
pub const OVERVIEW: &str = "Overview";
pub const OVERVIEW_INTRO: &str = "How the workspace looks to everyone in it.";
pub const ROLES: &str = "Roles";
pub const ROLES_INTRO: &str =
    "Roles decide what people can do. A role can manage the roles below it.";
pub const CHANNEL_ACCESS: &str = "Channel access";
pub const CHANNEL_ACCESS_INTRO: &str =
    "Who can see, post in and manage each channel. Levels include the ones below them.";
pub const MEMBERS: &str = "Members";
pub const MEMBERS_INTRO: &str = "Everyone in the workspace and their roles. Choose someone to change their roles, time them out, kick or ban them.";
pub const INVITES: &str = "Invites";
pub const INVITES_INTRO: &str =
    "Links that let people join the workspace. Revoke one to stop it working.";
pub const MODERATION: &str = "Moderation";
pub const MODERATION_INTRO: &str = "Slow things down, keep spam out, and see who is banned.";
pub const SCREENING: &str = "Rules screening";
pub const SCREENING_INTRO: &str = "Ask people who join to agree to the rules before they post.";
pub const AUDIT_LOG: &str = "Audit log";
pub const AUDIT_LOG_INTRO: &str =
    "What admins and moderators did, newest first. Open an entry to see what changed.";
pub const RETENTION: &str = "Retention";
pub const RETENTION_INTRO: &str = "How long messages and files are kept.";
pub const RETENTION_SOON: &str = "Retention rules are coming soon.";
pub const LEGAL_HOLDS: &str = "Legal holds";
pub const LEGAL_HOLDS_INTRO: &str = "Keep people's messages and files past retention for a case.";
pub const LEGAL_HOLDS_SOON: &str = "Legal holds are coming soon.";
pub const EDISCOVERY: &str = "eDiscovery export";
pub const EDISCOVERY_INTRO: &str = "Export messages and files for a legal request.";
pub const EDISCOVERY_SOON: &str = "eDiscovery exports are coming soon.";
pub const INTEGRATIONS: &str = "Integrations";
pub const INTEGRATIONS_INTRO: &str = "Apps and webhooks connected to the workspace.";
pub const INTEGRATIONS_SOON: &str = "Integrations are coming soon.";
pub const AGENTS: &str = "Agents";
pub const AGENTS_INTRO: &str = "AI agents that can work in the workspace.";
pub const AGENTS_SOON: &str = "Agents are coming soon.";

// Shared.
pub const NO_NUMBER: &str = "—";
pub const NOT_ALLOWED: &str = "You can't do that here.";
pub const SAVE: &str = "Save";
pub const SAVED: &str = "Saved.";
pub const CANCEL: &str = "Cancel";
pub const TRY_AGAIN: &str = "Try again";
pub const LOAD_MORE: &str = "Load more";
pub const LOADING_FAILED: &str = "This didn't load.";
pub const FOR_GOOD: &str = "For good";
pub const UNTIL: &str = "Until";
pub const NEVER: &str = "Never";
pub const NOTHING: &str = "nothing";
pub const IN: &str = "in";
pub const BY: &str = "by";
pub const TO: &str = "to";
pub const A_CHANNEL: &str = "a channel";
pub const OWNER_WORD: &str = "owner";
pub const YOU_WORD: &str = "you";
pub const REASON: &str = "Reason:";
pub const REASON_LABEL: &str = "Reason (optional)";
pub const NO_REASON: &str = "No reason given";

// Overview.
pub const TILE_MEMBERS: &str = "Members";
pub const TILE_CHANNELS: &str = "Channels";
pub const TILE_MESSAGES: &str = "Messages this week";
pub const NUMBERS: &str = "The workspace in numbers";
pub const MEMBERS_BY_ROLE: &str = "Members by role";
pub const MEMBERS_BY_ROLE_ABOUT: &str = "How many hold each role. Everyone holds the base role.";
pub const ACTIVITY: &str = "Activity over time";
pub const ACTIVITY_SOON: &str = "Messages per day over time are coming soon.";
pub const COLUMN_ROLE: &str = "Role";
pub const COLUMN_MEMBERS: &str = "Members";
pub const TEAM: &str = "Team";
pub const COMMUNITY: &str = "Community";
pub const DETAILS: &str = "Details";
pub const NAME: &str = "Name";
pub const DESCRIPTION: &str = "Description";
pub const DESCRIPTION_ABOUT: &str = "Shown on invites and, for a public community, in Discover.";
pub const DEFAULT_CHANNEL: &str = "Default channel";
pub const DEFAULT_CHANNEL_ABOUT: &str = "Where new members land.";
pub const ICON_COLOUR: &str = "Icon colour";
pub const ICON_COLOUR_SOON: &str = "Choosing the icon colour here is coming soon.";
pub const OWNER: &str = "Owner";
pub const TRANSFER: &str = "Transfer ownership";
pub const TRANSFER_SOON: &str = "Handing the workspace to someone else is coming soon.";

// Roles.
pub const HIERARCHY: &str = "Roles, most powerful first";
/// Under the hierarchy (the sample's).
pub const HIERARCHY_HINT: &str = "Drag to reorder, or press ⌥⇧↑ / ⌥⇧↓. The owner is a person, not a role: they can always do everything.";
/// Over the permission matrix (the sample's).
pub const MATRIX_HINT: &str = "Arrows move between cells; Space turns one on or off. Who can see and post in a channel is set in Channel access.";
pub const NEW_ROLE: &str = "New role";
pub const NEW_ROLE_NAME: &str = "New role";
pub const EDIT: &str = "Edit";
pub const DELETE: &str = "Delete";
pub const DELETE_ROLE: &str = "Delete role";
pub const DELETE_ROLE_BODY: &str =
    "Everyone who holds it loses what it grants. This can't be undone.";
pub const ROLE_NAME: &str = "Role name";
pub const ROLE_COLOUR: &str = "Colour";
pub const ROLE_COLOUR_SOON: &str = "Choosing a role's colour is coming soon.";
pub const MENTIONABLE: &str = "Anyone can mention this role";
pub const MENTION_ON: &str = "notifies everyone who has it.";
pub const MENTION_OFF: &str = "Only people who may mention everyone can mention it.";
pub const HOIST: &str = "Show its members apart";
pub const HOIST_ABOUT: &str = "They get their own group in the member list.";
pub const MOVE_UP: &str = "Move up";
pub const MOVE_DOWN: &str = "Move down";
pub const BASE_ROLE: &str = "Member";
pub const BASE_ROLE_ABOUT: &str = "Everyone holds this role. It keeps its name and place.";
pub const MATRIX: &str = "Who can do what, by role";
pub const UNKNOWN_CAPABILITY: &str = "Something else";
pub const UNKNOWN_ROLE: &str = "A role";

/// The capabilities' names, in the contract's order (docs/04 §9.4 *Permission matrix*).
pub const CAPABILITY_LABELS: [(&str, &str); 14] = [
    ("manage_workspace", "Manage workspace"),
    ("manage_roles", "Manage roles"),
    ("create_channels", "Create channels"),
    ("manage_channels", "Manage channels"),
    ("manage_messages", "Manage messages"),
    ("pin_messages", "Pin messages"),
    ("mention_everyone", "Mention everyone"),
    ("kick_members", "Kick members"),
    ("ban_members", "Ban members"),
    ("timeout_members", "Time members out"),
    ("manage_invites", "Manage invites"),
    ("view_audit_log", "View audit log"),
    ("manage_integrations", "Manage integrations"),
    ("manage_compliance", "Manage compliance"),
];

// Channel access.
pub const CHANNEL: &str = "Channel";
pub const PEOPLE_AND_ROLES: &str = "People and roles";
pub const KIND_ROLE: &str = "Role";
pub const KIND_PERSON: &str = "Person";
pub const CAN_SEE: &str = "Can see";
pub const CAN_POST: &str = "Can post";
pub const CAN_MANAGE: &str = "Can manage";
pub const ACCESS: &str = "Access";
pub const FOR_HOW_LONG: &str = "For how long";
pub const ONE_DAY: &str = "1 day";
pub const ONE_WEEK: &str = "1 week";
pub const ONE_HOUR: &str = "1 hour";
pub const ADD: &str = "Add people or roles";
pub const ADD_ROLE: &str = "Add a role";
pub const ADD_PERSON: &str = "Add a person";
pub const FIND_PERSON: &str = "Find a member to add";
pub const REMOVE: &str = "Remove";
pub const PRIVATE_LINE: &str = "Private: only the people and roles below can see it.";
pub const PUBLIC_LINE: &str =
    "Public: everyone in the workspace can see it. The list below adds who may do more.";
pub const NOBODY_LISTED: &str = "Nobody is listed by name.";
pub const MUTED_IN: &str = "Muted in";
pub const MUTED_ABOUT: &str =
    "Muted people still see the channel and read it, but don't post or react until it ends.";
pub const NOBODY_MUTED: &str = "Nobody is muted here.";
pub const MUTE_FOR: &str = "Mute for";
pub const MUTE_SOMEONE: &str = "Mute someone";
pub const UNMUTE: &str = "Unmute";
pub const NO_CHANNELS: &str = "No channels yet.";

// Members.
pub const FIND_MEMBER: &str = "Find a member";
pub const ROLES_OF: &str = "'s roles";
pub const CHANGE_ROLES: &str = "Roles";
pub const TIME_OUT: &str = "Time out";
pub const END_TIMEOUT: &str = "End timeout";
pub const KICK: &str = "Kick";
pub const BAN: &str = "Ban";
pub const TIMED_OUT_UNTIL: &str = "Timed out until";
pub const TIMEOUT_FOR: &str = "Time out for";
pub const TIMEOUT_ABOUT: &str = "They can look and read, but do nothing else until it ends.";
pub const KICK_ABOUT: &str = "They leave the workspace and can come back with an invite.";
pub const BAN_ABOUT: &str = "They leave the workspace and can't come back until unbanned.";
pub const DELETE_MESSAGES: &str = "Delete their messages from";
pub const DELETE_NONE: &str = "Don't delete";
pub const LAST_HOUR: &str = "The last hour";
pub const LAST_DAY: &str = "The last day";
pub const LAST_WEEK: &str = "The last week";
/// The members search's empty state (v1's): its headline, then the line under it.
pub const NOBODY_FOUND: &str = "Nobody by that name";
pub const NOBODY_FOUND_ABOUT: &str = "Try a username, or part of a name.";
pub const PICK_MEMBER: &str = "Choose someone to see what you can do.";
/// A member row's tags (the sample's; docs/04 §9.4 *List item*, member rows).
pub const OWNER_TAG: &str = "Owner";
pub const YOU_TAG: &str = "You";
/// Why a role in the Roles menu can't be given or taken (docs/04 §9.4 *Action bar*).
pub const ROLE_LOCKED: &str = "Only roles below your own can be given or taken.";
pub const WHO: &str = "Who";
/// Why a member's roles can't be changed here yet (no read gives a role's end), and what the
/// person can still do: the second when they may time out, kick or ban this member.
pub const ROLE_ENDS_UNKNOWN: &str =
    "Roles given elsewhere can't be changed here yet, as when each ends isn't known.";
pub const ROLE_ENDS_UNKNOWN_ACT: &str = "Roles given elsewhere can't be changed here yet, as when each ends isn't known. You can still time them out, kick or ban them below.";
pub const ONE_MINUTE: &str = "1 minute";
pub const FIVE_MINUTES: &str = "5 minutes";
/// Said once a member is kicked or banned: "Priya Raman was kicked.", "Priya Raman was
/// banned."
#[must_use]
pub fn member_removed(name: &str, banned: bool) -> String {
    let how = if banned { "banned" } else { "kicked" };
    format!("{name} was {how}.")
}

/// "Time out Priya Raman?", "Kick Priya Raman?", "Ban Priya Raman?".
#[must_use]
pub fn question(verb: &str, name: &str) -> String {
    format!("{verb} {name}?")
}

// Invites.
pub const INVITE: &str = "Invite";
pub const USES: &str = "uses";
pub const EXPIRES: &str = "expires";
pub const COLUMN_CODE: &str = "Code";
pub const COLUMN_MADE_BY: &str = "Made by";
pub const COLUMN_USES: &str = "Uses";
pub const COLUMN_EXPIRES: &str = "Expires";
pub const REVOKE: &str = "Revoke";
/// Revoking asks first (v1's words): "Revoke invite ABCD-EFGH-JKMN?", this, "Revoke invite".
pub const REVOKE_BODY: &str = "The link stops working at once. People who joined with it stay.";
pub const REVOKE_CONFIRM: &str = "Revoke invite";
/// The empty state (v1's): its headline, then the line under it.
pub const NO_INVITES: &str = "No invites";
/// "Revoke invite ABCD-EFGH-JKMN?"
#[must_use]
pub fn revoke_title(shown: &str) -> String {
    format!("{REVOKE_CONFIRM} {shown}?")
}
/// Said once an invite is revoked (v1's): "Invite ABCD-EFGH-JKMN revoked."
#[must_use]
pub fn invite_revoked(shown: &str) -> String {
    format!("{INVITE} {shown} revoked.")
}
/// What screen readers hear for a new invite's panel (v1's): "Invite ABCD-EFGH-JKMN created".
#[must_use]
pub fn invite_created(shown: &str) -> String {
    format!("{INVITE} {shown} created")
}
pub const INVITE_ACTIONS: &str = "Actions";
/// Making an invite on the page (the sample's).
pub const CREATE_INVITE: &str = "Create invite";
pub const NEW_INVITE: &str = "New invite";
pub const CREATE: &str = "Create";
/// A row's menu (docs/04 §9.4 *Table*), and the new invite's copy button.
pub const COPY_LINK: &str = "Copy link";
pub const REVOKE_INVITE: &str = "Revoke invite…";
/// Said once the link is on the clipboard (docs/04 §9.3 *Copy field*).
pub const LINK_COPIED: &str = "Link copied";
/// Over a new invite's link (the sample's "Invite kz-Q4mR is ready").
pub const INVITE_READY: &str = "is ready";
/// The empty state's line under its headline.
pub const NO_INVITES_ABOUT: &str = "Create an invite to bring people in.";

// Moderation.
pub const SLOW_MODE: &str = "Slow mode";
pub const SLOW_MODE_ABOUT: &str = "How long each person waits between messages in a channel.";
pub const SLOW_MODE_IN: &str = "Slow mode in";
pub const OFF: &str = "Off";
pub const AUTOMOD: &str = "Automod";
pub const BLOCK_LINKS: &str = "Block links from new members";
pub const NEW_FOR: &str = "Members are new for";
pub const FILTER_WORDS: &str = "Filter listed words";
pub const FILTER_ABOUT: &str = "Messages with these words are held until a moderator looks.";
pub const WORDS: &str = "Listed words, one per line";
pub const HELD: &str = "Held for review";
pub const NOTHING_HELD: &str = "Nothing is waiting for review.";
pub const APPROVE: &str = "Approve";
pub const REJECT: &str = "Reject";
/// Approving or rejecting a held message asks first, with an optional reason (docs/04 §9.9
/// *Dialog*): "Reject the message from Tom?" / "Approve the message from Tom?".
pub const REJECT_FROM: &str = "Reject the message from";
pub const REJECT_ABOUT: &str = "It won't be posted.";
pub const APPROVE_FROM: &str = "Approve the message from";
pub const APPROVE_ABOUT: &str = "It's posted in its channel.";
/// Said once a held message is approved or rejected: "The message from Tom was approved."
#[must_use]
pub fn held_reviewed(author: &str, approved: bool) -> String {
    let how = if approved { "approved" } else { "rejected" };
    format!("The message from {author} was {how}.")
}
pub const MATCHED: &str = "Matched";
pub const CANT_OPEN: &str = "This message can't be opened now.";
pub const BANS: &str = "Bans";
pub const NOBODY_BANNED: &str = "Nobody is banned.";
pub const UNBAN: &str = "Unban";
pub const TIMEOUTS: &str = "Timeouts";
pub const NOBODY_TIMED_OUT: &str = "Nobody is timed out.";
pub const SAVE_AUTOMOD: &str = "Save automod";

/// "10 minutes", "hour", "2 days": a span of `minutes` as a sentence says it ("in the last …").
#[must_use]
pub fn span(minutes: u32) -> String {
    match minutes {
        1 => "minute".to_owned(),
        m if m % 1_440 == 0 && m >= 1_440 => match m / 1_440 {
            1 => "day".to_owned(),
            d => format!("{d} days"),
        },
        m if m % 60 == 0 && m >= 60 => match m / 60 {
            1 => "hour".to_owned(),
            h => format!("{h} hours"),
        },
        m => format!("{m} minutes"),
    }
}

/// "People who joined in the last 10 minutes can't post links."
#[must_use]
pub fn links_about(minutes: u32) -> String {
    format!(
        "People who joined in the last {} can't post links.",
        span(minutes)
    )
}

/// How long members count as new, as the select offers it.
pub const NEW_MEMBER_MINUTES: [u32; 6] = [5, 10, 30, 60, 1_440, 10_080];

// Rules screening.
pub const SCREENING_SWITCH: &str = "Ask newcomers to agree to the rules";
pub const SCREENING_ABOUT: &str = "Until they agree they can read, but not post or react. Turning it off lets in those still waiting.";
pub const RULES_CHANNEL: &str = "Rules channel";
pub const RULES_CHANNEL_ABOUT: &str = "Where the rules are. It must be a channel everyone can see.";
pub const RULES_NAMED: &str = "The channel named #rules";

// Audit log.
pub const ACTOR: &str = "Actor";
pub const ACTION: &str = "Action";
pub const ANYONE: &str = "Anyone";
pub const ANY_ACTION: &str = "Any action";
pub const ENTRY: &str = "entry";
pub const ENTRIES: &str = "entries";
pub const SYSTEM: &str = "Kizuna";
pub const CHANGED_FROM: &str = "changed from";
pub const NOTHING_LOGGED: &str = "Nothing matches these filters.";
pub const EXPORT: &str = "Export";
pub const EXPORT_SOON: &str = "Exporting the audit log is coming soon.";

/// Each workspace action's words (the contract's `WORKSPACE_ACTIONS`).
pub const ACTION_WORDS: [(&str, &str); 30] = [
    ("role.created", "Created role"),
    ("role.updated", "Updated role"),
    ("role.deleted", "Deleted role"),
    ("role.reordered", "Reordered roles"),
    ("permission.granted", "Granted a permission to"),
    ("permission.revoked", "Revoked a permission from"),
    ("member.roles_changed", "Changed the roles of"),
    ("channel.access_set", "Set access to"),
    ("channel.access_removed", "Removed access to"),
    ("member.muted", "Muted"),
    ("member.unmuted", "Unmuted"),
    ("member.kicked", "Kicked"),
    ("member.banned", "Banned"),
    ("member.unbanned", "Unbanned"),
    ("member.timed_out", "Timed out"),
    ("member.timeout_ended", "Ended the timeout of"),
    ("workspace.updated", "Updated the workspace"),
    (
        "workspace.ownership_transferred",
        "Transferred ownership to",
    ),
    ("channel.updated", "Updated channel"),
    ("channel.slow_mode_changed", "Changed slow mode in"),
    ("channel.archived", "Archived channel"),
    ("automod.updated", "Updated automod"),
    ("rules_screening.updated", "Updated rules screening"),
    ("member.joined", "Joined"),
    ("workspace.discover_hidden", "Hid from Discover"),
    ("channel.created", "Created channel"),
    ("invite.created", "Created an invite"),
    ("invite.revoked", "Revoked an invite"),
    ("message.deleted", "Deleted a message in"),
    ("held_message.reviewed", "Reviewed a held message in"),
];

// Discover.
pub const DISCOVER: &str = "Discover communities";
pub const DISCOVER_INTRO: &str = "Public communities anyone can join.";
pub const FIND_COMMUNITY: &str = "Find a community";
pub const CATEGORY: &str = "Category";
pub const LANGUAGE: &str = "Language";
pub const ALL_CATEGORIES: &str = "All categories";
pub const ANY_LANGUAGE: &str = "Any language";
pub const COMMUNITY_ONE: &str = "community";
pub const COMMUNITIES: &str = "communities";
pub const JOINED: &str = "Joined";
pub const JOIN: &str = "Join";
pub const OPEN: &str = "Open";
pub const PREVIEW: &str = "Preview";
pub const CHANNELS_IN_IT: &str = "Channels";
pub const SCREENING_NOTE: &str = "Newcomers agree to its rules before they post.";
pub const NOTHING_FOUND: &str = "No community matches. Try other words or another category.";
pub const BACK: &str = "Back";

/// The languages Discover offers to filter by: a BCP 47 tag and its name.
pub const LANGUAGES: [(&str, &str); 12] = [
    ("en", "English"),
    ("es", "Spanish"),
    ("pt", "Portuguese"),
    ("fr", "French"),
    ("de", "German"),
    ("ja", "Japanese"),
    ("zh", "Chinese"),
    ("ko", "Korean"),
    ("el", "Greek"),
    ("ru", "Russian"),
    ("ar", "Arabic"),
    ("hi", "Hindi"),
];

/// `n` with thousands separated: 18406 → "18,406".
#[must_use]
pub fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// "1 member", "1,284 members".
#[must_use]
pub fn members_count(n: u32) -> String {
    if n == 1 {
        "1 member".to_owned()
    } else {
        format!("{} members", number(n.into()))
    }
}
