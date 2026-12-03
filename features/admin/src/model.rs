//! The workspace's administration state (mock, in memory): roles and their
//! permissions, who has which role, time-outs and bans, channel overwrites
//! and the audit log. One [`Admin`] entity is shared by every page of
//! [`WorkspaceSettings`](crate::WorkspaceSettings), so a ban made in Members
//! shows in Moderation's bans and in the audit log at once.
//!
//! Everything here is invented and deterministic; people and channels come
//! from `client-core::mock`.

use std::collections::HashMap;

use gpui::{Hsla, SharedString};
use kizuna_client_core::mock;
use kizuna_ui_kit::Theme;

/// "Now" in the made-up day: 11:20 (as the messages).
pub const NOW: u32 = 11 * 60 + 20;

/// "11:20" from minutes since midnight (wrapping).
#[must_use]
pub fn clock(minutes: u32) -> String {
    let m = minutes % (24 * 60);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// "Today 11:20": when something done now happened.
#[must_use]
pub fn now_label() -> SharedString {
    format!("Today {}", clock(NOW)).into()
}

/// "1,284".
#[must_use]
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

// ── permissions ─────────────────────────────────────────────────────────────

/// What a role can be allowed to do, in the matrix's order.
pub const PERMISSIONS: [&str; 12] = [
    "View channels",
    "Send messages",
    "Manage messages",
    "Pin messages",
    "Manage channels",
    "Manage roles",
    "Kick members",
    "Ban members",
    "Time out members",
    "Manage invites",
    "View audit log",
    "Manage integrations",
];

/// A set of [`PERMISSIONS`], one bit each.
pub type Perms = u16;

/// Every permission.
pub const ALL: Perms = (1 << PERMISSIONS.len()) - 1;

const fn perms(list: &[usize]) -> Perms {
    let mut out = 0;
    let mut i = 0;
    while i < list.len() {
        out |= 1 << list[i];
        i += 1;
    }
    out
}

// Indices into PERMISSIONS.
const VIEW: usize = 0;
const SEND: usize = 1;
const MANAGE_MESSAGES: usize = 2;
const PIN: usize = 3;
const MANAGE_CHANNELS: usize = 4;
const KICK: usize = 6;
const BAN: usize = 7;
const TIME_OUT: usize = 8;
const INVITES: usize = 9;
const AUDIT: usize = 10;
const INTEGRATIONS: usize = 11;

// ── colours ─────────────────────────────────────────────────────────────────

/// A role's colour: named swatches drawn with theme tokens (the avatar
/// hues and the accent), so every theme keeps their contrast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    Default,
    Indigo,
    Red,
    Amber,
    Green,
    Teal,
    Blue,
    Violet,
}

impl Swatch {
    pub const ALL: [Self; 8] = [
        Self::Default,
        Self::Indigo,
        Self::Red,
        Self::Amber,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Violet,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Grey",
            Self::Indigo => "Indigo",
            Self::Red => "Red",
            Self::Amber => "Amber",
            Self::Green => "Green",
            Self::Teal => "Teal",
            Self::Blue => "Blue",
            Self::Violet => "Violet",
        }
    }

    #[must_use]
    pub fn color(self, theme: &Theme) -> Hsla {
        let c = theme.colors;
        match self {
            Self::Default => c.text_muted,
            Self::Indigo => c.accent_solid,
            Self::Red => c.avatar_1,
            Self::Amber => c.avatar_2,
            Self::Green => c.avatar_3,
            Self::Teal => c.avatar_4,
            Self::Blue => c.avatar_5,
            Self::Violet => c.avatar_6,
        }
    }

    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

// ── roles ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    pub id: SharedString,
    pub name: SharedString,
    pub colour: Swatch,
    /// Anyone can @mention it.
    pub mentionable: bool,
    pub perms: Perms,
}

impl Role {
    #[must_use]
    pub fn has(&self, perm: usize) -> bool {
        self.perms & (1 << perm) != 0
    }

    /// The owner's role: always first, always everything.
    #[must_use]
    pub fn is_owner(&self) -> bool {
        self.id == "owner"
    }

    /// Owner and Member (everyone's) can't be deleted.
    #[must_use]
    pub fn deletable(&self) -> bool {
        self.id != "owner" && self.id != "member"
    }
}

fn role(id: &'static str, name: &'static str, colour: Swatch, perms: Perms) -> Role {
    Role {
        id: id.into(),
        name: name.into(),
        colour,
        mentionable: false,
        perms,
    }
}

fn roles() -> Vec<Role> {
    vec![
        role("owner", "Owner", Swatch::Amber, ALL),
        role("admin", "Admin", Swatch::Red, ALL),
        Role {
            mentionable: true,
            ..role(
                "moderator",
                "Moderator",
                Swatch::Green,
                perms(&[VIEW, SEND, MANAGE_MESSAGES, PIN, KICK, BAN, TIME_OUT, AUDIT]),
            )
        },
        Role {
            mentionable: true,
            ..role(
                "release-manager",
                "Release manager",
                Swatch::Teal,
                perms(&[VIEW, SEND, PIN, MANAGE_CHANNELS, INTEGRATIONS]),
            )
        },
        role(
            "member",
            "Member",
            Swatch::Default,
            perms(&[VIEW, SEND, INVITES]),
        ),
        role("guest", "Guest", Swatch::Blue, perms(&[VIEW, SEND])),
    ]
}

/// The role id of a mock person's role ("Admin" → "admin").
#[must_use]
pub fn base_role(person: &mock::Person) -> SharedString {
    person.role.to_lowercase().into()
}

// ── members' standing ───────────────────────────────────────────────────────

/// Whether someone can take part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    Active,
    /// Timed out until this time ("12:20", "tomorrow 11:20").
    TimedOut(SharedString),
    Banned,
    /// Kicked: no longer in the workspace (they can rejoin with an invite).
    Removed,
}

/// How long a time-out lasts.
pub const TIMEOUTS: [(&str, u32); 5] = [
    ("60 seconds", 1),
    ("5 minutes", 5),
    ("1 hour", 60),
    ("1 day", 24 * 60),
    ("1 week", 7 * 24 * 60),
];

/// When a time-out of `minutes` from now ends.
#[must_use]
pub fn timeout_until(minutes: u32) -> SharedString {
    match minutes {
        m if m >= 7 * 24 * 60 => format!("10 Dec {}", clock(NOW)).into(),
        m if m >= 24 * 60 => format!("tomorrow {}", clock(NOW)).into(),
        m => clock(NOW + m).into(),
    }
}

/// How much of a banned person's history goes with them.
pub const DELETE_MESSAGES: [&str; 4] = [
    "Don't delete any",
    "Last hour",
    "Last 24 hours",
    "Last 7 days",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ban {
    /// Who: a name, or the username of an account that's gone.
    pub who: SharedString,
    /// The mock person, when they were a member here.
    pub person: Option<&'static str>,
    /// Who banned them (a person id).
    pub by: &'static str,
    pub reason: SharedString,
    pub when: SharedString,
}

fn bans() -> Vec<Ban> {
    let ban = |who: &'static str, by, reason: &'static str, when: &'static str| Ban {
        who: who.into(),
        person: None,
        by,
        reason: reason.into(),
        when: when.into(),
    };
    vec![
        ban(
            "promo.deals",
            "elena",
            "Spam links in four channels",
            "Today 09:01",
        ),
        ban("quick.cash", "noah", "Scam offers in DMs", "22 Nov"),
        ban(
            "spam.relay",
            "priya",
            "Automated posting from a bot account",
            "18 Nov",
        ),
    ]
}

// ── channel overwrites ──────────────────────────────────────────────────────

/// A permission in one channel: allowed, denied, or as the roles say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tri {
    Allow,
    #[default]
    Inherit,
    Deny,
}

impl Tri {
    pub const ALL: [Self; 3] = [Self::Allow, Self::Inherit, Self::Deny];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Allow => "Allow",
            Self::Inherit => "Inherit",
            Self::Deny => "Deny",
        }
    }

    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Self::Allow => 0,
            Self::Inherit => 1,
            Self::Deny => 2,
        }
    }
}

/// Who an overwrite is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A role id.
    Role(SharedString),
    /// A person id.
    Member(&'static str),
}

impl Target {
    /// "role:moderator", "member:elena": for menus and selectors.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Role(id) => format!("role:{id}"),
            Self::Member(id) => format!("member:{id}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overwrite {
    pub target: Target,
    pub values: [Tri; PERMISSIONS.len()],
}

impl Overwrite {
    #[must_use]
    pub fn new(target: Target) -> Self {
        Self {
            target,
            values: [Tri::Inherit; PERMISSIONS.len()],
        }
    }

    fn with(mut self, perm: usize, value: Tri) -> Self {
        self.values[perm] = value;
        self
    }

    /// How many permissions it changes.
    #[must_use]
    pub fn changed(&self) -> usize {
        self.values.iter().filter(|v| **v != Tri::Inherit).count()
    }
}

fn overwrites() -> HashMap<&'static str, Vec<Overwrite>> {
    let role = |id: &'static str| Overwrite::new(Target::Role(id.into()));
    HashMap::from([
        (
            "announcements",
            vec![
                role("member").with(SEND, Tri::Deny),
                role("admin").with(SEND, Tri::Allow),
            ],
        ),
        ("general", vec![role("guest").with(PIN, Tri::Deny)]),
        (
            "deploys",
            vec![
                role("member").with(SEND, Tri::Deny),
                role("release-manager").with(SEND, Tri::Allow),
            ],
        ),
        (
            "security",
            vec![
                role("member").with(VIEW, Tri::Deny),
                role("guest").with(VIEW, Tri::Deny),
                Overwrite::new(Target::Member("elena"))
                    .with(VIEW, Tri::Allow)
                    .with(MANAGE_MESSAGES, Tri::Allow),
            ],
        ),
    ])
}

// ── the audit log ───────────────────────────────────────────────────────────

/// One thing an admin or moderator did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Who (a person id).
    pub actor: &'static str,
    /// What: "Banned member".
    pub action: SharedString,
    /// To what: a person, channel, role, invite…
    pub target: SharedString,
    pub time: SharedString,
    /// What changed: (field, before, after).
    pub changes: Vec<(SharedString, SharedString, SharedString)>,
}

type RawEntry = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str, &'static str)],
);

/// The log, newest first (40 entries).
const LOG: [RawEntry; 40] = [
    (
        "elena",
        "Updated role",
        "Moderator",
        "Today 10:58",
        &[("Time out members", "Off", "On")],
    ),
    (
        "noah",
        "Timed out member",
        "Omar Haddad",
        "Today 10:41",
        &[
            ("Time-out", "None", "Until 10:46"),
            ("Reason", "—", "Repeated off-topic posts"),
        ],
    ),
    (
        "mei",
        "Created invite",
        "kz-Q4mR",
        "Today 10:12",
        &[("Max uses", "—", "25"), ("Expires", "—", "In 7 days")],
    ),
    (
        "ada",
        "Changed slow mode",
        "#general",
        "Today 09:30",
        &[("Slow mode", "10 seconds", "30 seconds")],
    ),
    (
        "priya",
        "Deleted message",
        "#random",
        "Today 09:02",
        &[("Author", "—", "promo.deals"), ("Reason", "—", "Spam")],
    ),
    (
        "elena",
        "Banned member",
        "promo.deals",
        "Today 09:01",
        &[
            ("Reason", "—", "Spam links in four channels"),
            ("Messages deleted", "—", "Last 24 hours"),
        ],
    ),
    (
        "ada",
        "Updated channel permissions",
        "#announcements",
        "Yesterday 17:45",
        &[("Member · Send messages", "Inherit", "Deny")],
    ),
    (
        "mei",
        "Added webhook",
        "Release notes",
        "Yesterday 16:20",
        &[("Channel", "—", "#deploys")],
    ),
    (
        "lukas",
        "Pinned message",
        "#dev-ops",
        "Yesterday 15:03",
        &[("Pinned", "No", "Yes")],
    ),
    (
        "noah",
        "Kicked member",
        "drive.by",
        "Yesterday 14:47",
        &[("Reason", "—", "Pretending to be staff")],
    ),
    (
        "elena",
        "Created legal hold",
        "Vendor dispute 2026",
        "Yesterday 11:30",
        &[
            ("Custodians", "—", "Mateo Silva, Yusuf Demir"),
            ("Channels", "—", "#dev-ops, #deploys"),
        ],
    ),
    (
        "ada",
        "Changed retention",
        "Workspace default",
        "Yesterday 10:05",
        &[("Keep messages", "Forever", "1 year")],
    ),
    (
        "mei",
        "Updated role",
        "Release manager",
        "Yesterday 09:40",
        &[("Colour", "Grey", "Teal")],
    ),
    (
        "ada",
        "Created role",
        "Release manager",
        "Yesterday 09:38",
        &[("Name", "—", "Release manager")],
    ),
    (
        "priya",
        "Timed out member",
        "Lena Fischer",
        "1 Dec 18:22",
        &[("Time-out", "None", "Until 18:27")],
    ),
    (
        "elena",
        "Revoked invite",
        "kz-8xTb",
        "1 Dec 16:10",
        &[("Uses", "—", "3 / 10")],
    ),
    (
        "noah",
        "Unbanned member",
        "night.owl",
        "1 Dec 15:55",
        &[("Ban", "Active", "Lifted")],
    ),
    (
        "ada",
        "Updated workspace",
        "Kizuna",
        "1 Dec 12:00",
        &[(
            "Description",
            "A place to talk",
            "Where the Kizuna team builds Kizuna.",
        )],
    ),
    (
        "mei",
        "Created channel",
        "#ideas",
        "1 Dec 11:15",
        &[("Kind", "—", "Forum")],
    ),
    (
        "elena",
        "Updated channel permissions",
        "#security",
        "1 Dec 10:48",
        &[("Member · View channels", "Inherit", "Deny")],
    ),
    (
        "elena",
        "Exported messages",
        "Vendor dispute 2026",
        "30 Nov 17:30",
        &[("Format", "—", "EML"), ("Size", "—", "48.2 MB")],
    ),
    (
        "ada",
        "Connected agent",
        "Release assistant",
        "30 Nov 14:02",
        &[("Channels", "—", "#deploys, #dev-ops")],
    ),
    (
        "mei",
        "Changed member roles",
        "Lukas Becker",
        "30 Nov 13:20",
        &[("Roles", "Member", "Member, Release manager")],
    ),
    (
        "mei",
        "Changed member roles",
        "Mateo Silva",
        "30 Nov 13:19",
        &[("Roles", "Member", "Member, Release manager")],
    ),
    (
        "priya",
        "Deleted message",
        "#general",
        "30 Nov 09:44",
        &[("Author", "—", "quick.cash"), ("Reason", "—", "Scam link")],
    ),
    (
        "noah",
        "Changed slow mode",
        "#random",
        "29 Nov 20:10",
        &[("Slow mode", "5 seconds", "Off")],
    ),
    (
        "ada",
        "Updated automod",
        "Block links from new members",
        "29 Nov 18:00",
        &[("Enabled", "Off", "On")],
    ),
    (
        "elena",
        "Banned member",
        "night.owl",
        "29 Nov 02:14",
        &[("Reason", "—", "Harassment in DMs")],
    ),
    (
        "mei",
        "Created invite",
        "kz-8xTb",
        "28 Nov 10:00",
        &[("Max uses", "—", "10"), ("Expires", "—", "In 7 days")],
    ),
    (
        "ada",
        "Added bot",
        "Standup bot",
        "27 Nov 16:45",
        &[("Channel", "—", "#general")],
    ),
    (
        "lukas",
        "Created channel",
        "#deploys",
        "27 Nov 11:02",
        &[("Kind", "—", "Text")],
    ),
    (
        "priya",
        "Pinned message",
        "#general",
        "26 Nov 15:30",
        &[("Pinned", "No", "Yes")],
    ),
    (
        "elena",
        "Updated role",
        "Admin",
        "26 Nov 09:12",
        &[("Manage integrations", "Off", "On")],
    ),
    (
        "noah",
        "Deleted message",
        "#music",
        "25 Nov 21:40",
        &[("Reason", "—", "Pirated download link")],
    ),
    (
        "ada",
        "Updated workspace",
        "Kizuna",
        "25 Nov 10:00",
        &[("Default channel", "#announcements", "#general")],
    ),
    (
        "mei",
        "Revoked invite",
        "kz-3nPa",
        "24 Nov 17:20",
        &[("Uses", "—", "25 / 25")],
    ),
    (
        "priya",
        "Changed slow mode",
        "#general",
        "24 Nov 09:00",
        &[("Slow mode", "Off", "10 seconds")],
    ),
    (
        "ada",
        "Changed retention",
        "#random",
        "23 Nov 12:30",
        &[("Keep messages", "Workspace default", "30 days")],
    ),
    (
        "elena",
        "Created channel",
        "#security",
        "21 Nov 08:15",
        &[("Private", "—", "Yes")],
    ),
    (
        "ada",
        "Created workspace",
        "Kizuna",
        "20 Nov 09:00",
        &[("Name", "—", "Kizuna")],
    ),
];

fn log() -> Vec<Entry> {
    LOG.iter()
        .map(|(actor, action, target, time, changes)| Entry {
            actor,
            action: (*action).into(),
            target: (*target).into(),
            time: (*time).into(),
            changes: changes
                .iter()
                .map(|(f, b, a)| ((*f).into(), (*b).into(), (*a).into()))
                .collect(),
        })
        .collect()
}

// ── the state ───────────────────────────────────────────────────────────────

/// The workspace's administration state, shared by every page.
pub struct Admin {
    /// The workspace's name (Overview saves it).
    pub name: SharedString,
    /// In hierarchy order: Owner first.
    pub roles: Vec<Role>,
    /// Each person's roles, where they differ from their mock role.
    assigned: HashMap<&'static str, Vec<SharedString>>,
    standing: HashMap<&'static str, Standing>,
    pub bans: Vec<Ban>,
    /// Channel id → its overwrites.
    pub overwrites: HashMap<&'static str, Vec<Overwrite>>,
    /// Newest first.
    pub log: Vec<Entry>,
}

impl Default for Admin {
    fn default() -> Self {
        Self::new()
    }
}

impl Admin {
    #[must_use]
    pub fn new() -> Self {
        let release: Vec<SharedString> = vec!["member".into(), "release-manager".into()];
        Self {
            name: mock::WORKSPACES[0].name.into(),
            roles: roles(),
            assigned: HashMap::from([("mateo", release.clone()), ("lukas", release)]),
            standing: HashMap::new(),
            bans: bans(),
            overwrites: overwrites(),
            log: log(),
        }
    }

    #[must_use]
    pub fn role(&self, id: &str) -> Option<&Role> {
        self.roles.iter().find(|r| r.id == id)
    }

    /// A role's name (or its id, if it's gone).
    #[must_use]
    pub fn role_name(&self, id: &str) -> SharedString {
        self.role(id)
            .map_or_else(|| SharedString::from(id.to_owned()), |r| r.name.clone())
    }

    /// `person`'s roles, in hierarchy order.
    #[must_use]
    pub fn roles_of(&self, person: &mock::Person) -> Vec<SharedString> {
        let theirs = self
            .assigned
            .get(person.id)
            .cloned()
            .unwrap_or_else(|| vec![base_role(person)]);
        self.roles
            .iter()
            .filter(|r| theirs.contains(&r.id))
            .map(|r| r.id.clone())
            .collect()
    }

    /// Gives `person` role `role`, or takes it away.
    pub fn toggle_role(&mut self, person: &'static mock::Person, role: &str) {
        let mut theirs = self.roles_of(person);
        if let Some(at) = theirs.iter().position(|r| r == role) {
            theirs.remove(at);
        } else {
            theirs.push(SharedString::from(role.to_owned()));
        }
        let names = |ids: &[SharedString]| {
            ids.iter()
                .map(|id| self.role_name(id).to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let before = names(&self.roles_of(person));
        let after = names(&theirs);
        self.assigned.insert(person.id, theirs);
        self.record(
            "Changed member roles",
            person.name,
            vec![("Roles", before, after)],
        );
    }

    /// How many of `people` have role `id`.
    #[must_use]
    pub fn count_with(&self, id: &str, people: &[&'static mock::Person]) -> usize {
        people
            .iter()
            .filter(|p| self.standing(p.id) != Standing::Removed)
            .filter(|p| self.roles_of(p).iter().any(|r| r == id))
            .count()
    }

    #[must_use]
    pub fn standing(&self, person: &str) -> Standing {
        self.standing
            .get(person)
            .cloned()
            .unwrap_or(Standing::Active)
    }

    /// Times `person` out for `minutes`.
    pub fn time_out(&mut self, person: &'static mock::Person, minutes: u32, reason: &str) {
        let until = timeout_until(minutes);
        self.standing
            .insert(person.id, Standing::TimedOut(until.clone()));
        let mut changes = vec![("Time-out", "None".to_owned(), format!("Until {until}"))];
        if !reason.is_empty() {
            changes.push(("Reason", "—".to_owned(), reason.to_owned()));
        }
        self.record("Timed out member", person.name, changes);
    }

    /// Ends `person`'s time-out early.
    pub fn end_time_out(&mut self, person: &'static mock::Person) {
        if let Some(Standing::TimedOut(until)) = self.standing.remove(person.id) {
            self.record(
                "Removed time-out",
                person.name,
                vec![("Time-out", format!("Until {until}"), "None".to_owned())],
            );
        }
    }

    /// Kicks `person` out of the workspace.
    pub fn kick(&mut self, person: &'static mock::Person, reason: &str) {
        self.standing.insert(person.id, Standing::Removed);
        let reason = if reason.is_empty() { "—" } else { reason };
        self.record(
            "Kicked member",
            person.name,
            vec![("Reason", "—".to_owned(), reason.to_owned())],
        );
    }

    /// Bans `person`, deleting their messages from `delete` (one of
    /// [`DELETE_MESSAGES`]).
    pub fn ban(&mut self, person: &'static mock::Person, reason: &str, delete: &str) {
        self.standing.insert(person.id, Standing::Banned);
        let reason: SharedString = if reason.is_empty() {
            "No reason given".into()
        } else {
            reason.to_owned().into()
        };
        self.bans.insert(
            0,
            Ban {
                who: person.name.into(),
                person: Some(person.id),
                by: mock::ME,
                reason: reason.clone(),
                when: now_label(),
            },
        );
        self.record(
            "Banned member",
            person.name,
            vec![
                ("Reason", "—".to_owned(), reason.to_string()),
                ("Messages deleted", "—".to_owned(), delete.to_owned()),
            ],
        );
    }

    /// Lifts ban `ix` (of [`Admin::bans`]).
    pub fn unban(&mut self, ix: usize) {
        if ix >= self.bans.len() {
            return;
        }
        let ban = self.bans.remove(ix);
        if let Some(person) = ban.person {
            self.standing.remove(person);
        }
        self.record(
            "Unbanned member",
            ban.who.as_ref(),
            vec![("Ban", "Active".to_owned(), "Lifted".to_owned())],
        );
    }

    /// Moves role `from` to `to` in the hierarchy (Owner stays first).
    /// Returns where it ended up.
    pub fn move_role(&mut self, from: usize, to: usize) -> usize {
        let last = self.roles.len().saturating_sub(1);
        if from == 0 || from > last {
            return from;
        }
        let to = to.clamp(1, last);
        if to == from {
            return from;
        }
        let role = self.roles.remove(from);
        let name = role.name.clone();
        self.roles.insert(to, role);
        self.record(
            "Moved role",
            name.as_ref(),
            vec![("Position", (from + 1).to_string(), (to + 1).to_string())],
        );
        to
    }

    /// Deletes role `id` (not Owner or Member): nobody has it any more and
    /// channels lose its overwrites.
    pub fn delete_role(&mut self, id: &str) {
        let Some(at) = self.roles.iter().position(|r| r.id == id) else {
            return;
        };
        if !self.roles[at].deletable() {
            return;
        }
        let role = self.roles.remove(at);
        for theirs in self.assigned.values_mut() {
            theirs.retain(|r| r != id);
        }
        for list in self.overwrites.values_mut() {
            list.retain(|o| o.target != Target::Role(role.id.clone()));
        }
        self.record(
            "Deleted role",
            role.name.as_ref(),
            vec![("Name", role.name.to_string(), "—".to_owned())],
        );
    }

    /// Turns permission `perm` of role `ix` on or off (not the Owner's).
    pub fn toggle_perm(&mut self, ix: usize, perm: usize) {
        let Some(role) = self.roles.get_mut(ix) else {
            return;
        };
        if role.is_owner() || perm >= PERMISSIONS.len() {
            return;
        }
        role.perms ^= 1 << perm;
        let on = role.has(perm);
        let name = role.name.clone();
        let onoff = |b: bool| if b { "On" } else { "Off" }.to_owned();
        self.record(
            "Updated role",
            name.as_ref(),
            vec![(PERMISSIONS[perm], onoff(!on), onoff(on))],
        );
    }

    /// The overwrites of channel `id`.
    #[must_use]
    pub fn overwrites_of(&self, channel: &str) -> &[Overwrite] {
        self.overwrites.get(channel).map_or(&[], Vec::as_slice)
    }

    /// Who an overwrite is for, as shown.
    #[must_use]
    pub fn target_name(&self, target: &Target) -> SharedString {
        match target {
            Target::Role(id) => self.role_name(id),
            Target::Member(id) => mock::person_by_id(id).name.into(),
        }
    }

    /// Adds an entry to the top of the log, by you, now.
    pub fn record<F: Into<SharedString>>(
        &mut self,
        action: &str,
        target: &str,
        changes: Vec<(F, String, String)>,
    ) {
        self.log.insert(
            0,
            Entry {
                actor: mock::ME,
                action: action.to_owned().into(),
                target: target.to_owned().into(),
                time: now_label(),
                changes: changes
                    .into_iter()
                    .map(|(f, b, a)| (f.into(), b.into(), a.into()))
                    .collect(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mock_is_consistent() {
        let admin = Admin::new();
        assert_eq!(admin.log.len(), 40);
        for e in &admin.log {
            // Every actor is a mock person.
            let _ = mock::person_by_id(e.actor);
            assert!(!e.changes.is_empty(), "{}", e.action);
        }
        assert_eq!(admin.roles[0].name.as_ref(), "Owner");
        assert_eq!(admin.roles.len(), 6);
        let mateo = mock::person_by_id("mateo");
        assert_eq!(admin.roles_of(mateo), ["release-manager", "member"]);
        assert_eq!(thousands(1_284), "1,284");
        assert_eq!(timeout_until(60).as_ref(), "12:20");
        assert_eq!(timeout_until(24 * 60).as_ref(), "tomorrow 11:20");
    }

    #[test]
    fn the_owner_stays_on_top() {
        let mut admin = Admin::new();
        assert_eq!(admin.move_role(2, 0), 1);
        assert_eq!(admin.roles[1].id.as_ref(), "moderator");
        assert_eq!(admin.move_role(0, 3), 0, "the owner doesn't move");
        admin.toggle_perm(0, 0);
        assert!(admin.roles[0].has(0), "the owner keeps everything");
        admin.delete_role("owner");
        assert_eq!(admin.roles.len(), 6);
        admin.delete_role("release-manager");
        assert_eq!(admin.roles.len(), 5);
        assert!(
            admin
                .overwrites_of("deploys")
                .iter()
                .all(|o| o.target != Target::Role("release-manager".into()))
        );
    }
}
