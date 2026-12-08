//! The workspace's administration state (mock, in memory): roles (groups of
//! people) and what each may do, who has which role, time-outs and bans,
//! who can see, post in and manage each channel, mutes, and the audit log.
//! The same model as the server's (Zanzibar-native, slice 2.9; docs/03
//! §5.3): no allow/deny layers; taking away is a ban, a time-out or a
//! mute. One [`Admin`] entity is shared by every page of
//! [`WorkspaceSettings`](crate::WorkspaceSettings), so a ban made in Members
//! shows in Moderation's bans and in the audit log at once.
//!
//! Everything here is invented and deterministic; people and channels come
//! from `client-core::mock`.

use std::collections::HashMap;

use gpui::{Hsla, SharedString};
use kizuna_client_core::mock::{self, Person};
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

// ── who can do what ─────────────────────────────────────────────────────────

/// What a role may do in the workspace, in the matrix's order (the
/// server's capabilities, `contracts/authz` `Capability::ALL`). Seeing and
/// posting are per channel: [`Level`].
pub const CAPABILITIES: [&str; 13] = [
    "Manage workspace",
    "Manage roles",
    "Manage channels",
    "Manage messages",
    "Pin messages",
    "Mention everyone",
    "Kick members",
    "Ban members",
    "Time out members",
    "Manage invites",
    "View audit log",
    "Manage integrations",
    "Manage compliance",
];

/// A set of [`CAPABILITIES`], one bit each.
pub type Caps = u16;

/// Every capability.
pub const ALL: Caps = (1 << CAPABILITIES.len()) - 1;

const fn caps(list: &[usize]) -> Caps {
    let mut out = 0;
    let mut i = 0;
    while i < list.len() {
        out |= 1 << list[i];
        i += 1;
    }
    out
}

// Indices into CAPABILITIES.
const MANAGE_CHANNELS: usize = 2;
const MANAGE_MESSAGES: usize = 3;
const PIN: usize = 4;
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
    /// What it may do ([`CAPABILITIES`]).
    pub caps: Caps,
}

impl Role {
    #[must_use]
    pub fn has(&self, cap: usize) -> bool {
        self.caps & (1 << cap) != 0
    }

    /// Member (the base role: everyone's) can't be deleted.
    #[must_use]
    pub fn deletable(&self) -> bool {
        self.id != "member"
    }
}

fn role(id: &'static str, name: &'static str, colour: Swatch, caps: Caps) -> Role {
    Role {
        id: id.into(),
        name: name.into(),
        colour,
        mentionable: false,
        caps,
    }
}

fn roles() -> Vec<Role> {
    vec![
        role("admin", "Admin", Swatch::Red, ALL),
        Role {
            mentionable: true,
            ..role(
                "moderator",
                "Moderator",
                Swatch::Green,
                caps(&[MANAGE_MESSAGES, PIN, KICK, BAN, TIME_OUT, AUDIT]),
            )
        },
        Role {
            mentionable: true,
            ..role(
                "release-manager",
                "Release manager",
                Swatch::Teal,
                caps(&[PIN, MANAGE_CHANNELS, INTEGRATIONS]),
            )
        },
        role("member", "Member", Swatch::Default, caps(&[INVITES])),
        role("guest", "Guest", Swatch::Blue, 0),
    ]
}

/// The role id of a mock person's role ("Admin" → "admin").
#[must_use]
pub fn base_role(person: &Person) -> SharedString {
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

// ── channel access ──────────────────────────────────────────────────────────

/// What a role or a person may do in one channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// See it and read its history (viewer).
    See,
    /// …and post, reply and react (viewer and poster).
    Post,
    /// …and change its settings and this list (manager).
    Manage,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::See, Self::Post, Self::Manage];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::See => "Can see",
            Self::Post => "Can post",
            Self::Manage => "Can manage",
        }
    }

    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Self::See => 0,
            Self::Post => 1,
            Self::Manage => 2,
        }
    }
}

/// How long an entry lasts: for good, or until a time (sharing on the fly).
pub const UNTIL: [(&str, Option<u32>); 3] = [
    ("For good", None),
    ("1 day", Some(24 * 60)),
    ("1 week", Some(7 * 24 * 60)),
];

/// How long a mute lasts.
pub const MUTES: [(&str, u32); 3] = [("1 hour", 60), ("1 day", 24 * 60), ("1 week", 7 * 24 * 60)];

/// A person's name.
fn name_of(id: &str) -> &'static str {
    mock::person_by_id(id).name
}

/// Who an entry is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// A role id: whoever holds it.
    Role(SharedString),
    /// A person id.
    Person(&'static str),
}

impl Who {
    /// "role:moderator", "person:elena": for menus and selectors.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Role(id) => format!("role:{id}"),
            Self::Person(id) => format!("person:{id}"),
        }
    }
}

/// One line of a channel's access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    pub who: Who,
    pub level: Level,
    /// When it ends ("tomorrow 11:20"); `None`: for good.
    pub until: Option<SharedString>,
}

impl Access {
    fn new(who: Who, level: Level) -> Self {
        Self {
            who,
            level,
            until: None,
        }
    }

    /// "Can post", "Can post until tomorrow 11:20".
    #[must_use]
    pub fn describe(&self) -> String {
        match &self.until {
            Some(until) => format!("{} until {until}", self.level.label()),
            None => self.level.label().to_owned(),
        }
    }
}

/// Someone muted in one channel: they still see and read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mute {
    pub person: &'static str,
    /// When it ends ("12:20").
    pub until: SharedString,
}

/// Every channel's access: public channels list Member (everyone) as able
/// to post; #announcements and #deploys let everyone see and one role
/// post; #security is private.
fn channel_access() -> HashMap<&'static str, Vec<Access>> {
    let role = |id: &'static str, level| Access::new(Who::Role(id.into()), level);
    let mut all: HashMap<&'static str, Vec<Access>> = mock::channels()
        .map(|c| (c.id, vec![role("member", Level::Post)]))
        .collect();
    all.insert(
        "announcements",
        vec![role("member", Level::See), role("admin", Level::Post)],
    );
    all.insert(
        "deploys",
        vec![
            role("member", Level::See),
            role("release-manager", Level::Post),
        ],
    );
    all.insert(
        "security",
        vec![
            role("admin", Level::Post),
            role("moderator", Level::Post),
            role("release-manager", Level::Post),
            Access::new(Who::Person("elena"), Level::Manage),
        ],
    );
    all
}

fn mutes() -> HashMap<&'static str, Vec<Mute>> {
    HashMap::from([(
        "random",
        vec![Mute {
            person: "omar",
            until: clock(NOW + 40).into(),
        }],
    )])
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
        "Changed channel access",
        "#announcements",
        "Yesterday 17:45",
        &[("Member", "Can post", "Can see")],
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
        "Removed from channel",
        "#security",
        "1 Dec 10:48",
        &[("Member", "Can post", "—")],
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
    /// The owner: a person, not a role. They can do everything, and can't
    /// be kicked, banned or timed out.
    pub owner: &'static str,
    /// Everyone in the workspace.
    pub everyone: Vec<&'static Person>,
    /// In hierarchy order: the most powerful first.
    pub roles: Vec<Role>,
    /// Each person's roles, where they differ from their mock role.
    assigned: HashMap<&'static str, Vec<SharedString>>,
    standing: HashMap<&'static str, Standing>,
    pub bans: Vec<Ban>,
    /// Channel id → who can see, post in and manage it.
    pub access: HashMap<&'static str, Vec<Access>>,
    /// Channel id → who is muted there.
    pub mutes: HashMap<&'static str, Vec<Mute>>,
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
        let ws = &mock::WORKSPACES[0];
        Self {
            name: ws.name.into(),
            owner: ws.owner,
            everyone: mock::channel_members("general"),
            roles: roles(),
            assigned: HashMap::from([("mateo", release.clone()), ("lukas", release)]),
            standing: HashMap::new(),
            bans: bans(),
            access: channel_access(),
            mutes: mutes(),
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
    pub fn roles_of(&self, person: &Person) -> Vec<SharedString> {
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
    pub fn toggle_role(&mut self, person: &'static Person, role: &str) {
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
    pub fn count_with(&self, id: &str, people: &[&'static Person]) -> usize {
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
    pub fn time_out(&mut self, person: &'static Person, minutes: u32, reason: &str) {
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
    pub fn end_time_out(&mut self, person: &'static Person) {
        if let Some(Standing::TimedOut(until)) = self.standing.remove(person.id) {
            self.record(
                "Removed time-out",
                person.name,
                vec![("Time-out", format!("Until {until}"), "None".to_owned())],
            );
        }
    }

    /// Kicks `person` out of the workspace.
    pub fn kick(&mut self, person: &'static Person, reason: &str) {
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
    pub fn ban(&mut self, person: &'static Person, reason: &str, delete: &str) {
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

    /// Moves role `from` to `to` in the hierarchy. Returns where it ended
    /// up.
    pub fn move_role(&mut self, from: usize, to: usize) -> usize {
        let last = self.roles.len().saturating_sub(1);
        if from > last {
            return from;
        }
        let to = to.min(last);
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

    /// Deletes role `id` (not Member): nobody has it any more and
    /// no channel lists it.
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
        for list in self.access.values_mut() {
            list.retain(|a| a.who != Who::Role(role.id.clone()));
        }
        self.record(
            "Deleted role",
            role.name.as_ref(),
            vec![("Name", role.name.to_string(), "—".to_owned())],
        );
    }

    /// Lets role `ix` use capability `cap`, or stops it.
    pub fn toggle_capability(&mut self, ix: usize, cap: usize) {
        let Some(role) = self.roles.get_mut(ix) else {
            return;
        };
        if cap >= CAPABILITIES.len() {
            return;
        }
        role.caps ^= 1 << cap;
        let on = role.has(cap);
        let name = role.name.clone();
        let onoff = |b: bool| if b { "On" } else { "Off" }.to_owned();
        self.record(
            "Updated role",
            name.as_ref(),
            vec![(CAPABILITIES[cap], onoff(!on), onoff(on))],
        );
    }

    /// Channel `id`'s access.
    #[must_use]
    pub fn access_of(&self, channel: &str) -> &[Access] {
        self.access.get(channel).map_or(&[], Vec::as_slice)
    }

    /// Private: Member (everyone) can't see it.
    #[must_use]
    pub fn is_private(&self, channel: &str) -> bool {
        !self
            .access_of(channel)
            .iter()
            .any(|a| a.who == Who::Role("member".into()))
    }

    /// Who an entry is for, as shown.
    #[must_use]
    pub fn who_name(&self, who: &Who) -> SharedString {
        match who {
            Who::Role(id) => self.role_name(id),
            Who::Person(id) => name_of(id).into(),
        }
    }

    /// Adds `who` to `channel`: they can post, for good. Returns where.
    pub fn add_access(&mut self, channel: &'static str, who: Who) -> usize {
        let name = self.who_name(&who);
        let list = self.access.entry(channel).or_default();
        list.push(Access::new(who, Level::Post));
        let at = list.len() - 1;
        self.record(
            "Added to channel",
            &format!("#{channel}"),
            vec![(
                name.to_string(),
                "—".to_owned(),
                Level::Post.label().to_owned(),
            )],
        );
        at
    }

    /// Changes what entry `ix` of `channel` may do.
    pub fn set_level(&mut self, channel: &str, ix: usize, level: Level) {
        let Some(a) = self.access.get_mut(channel).and_then(|l| l.get_mut(ix)) else {
            return;
        };
        if a.level == level {
            return;
        }
        let before = a.describe();
        a.level = level;
        let (after, who) = (a.describe(), a.who.clone());
        let name = self.who_name(&who).to_string();
        self.record(
            "Changed channel access",
            &format!("#{channel}"),
            vec![(name, before, after)],
        );
    }

    /// Entry `ix` of `channel` lasts for good, or `minutes` from now.
    pub fn set_until(&mut self, channel: &str, ix: usize, minutes: Option<u32>) {
        let Some(a) = self.access.get_mut(channel).and_then(|l| l.get_mut(ix)) else {
            return;
        };
        let until = minutes.map(timeout_until);
        if a.until == until {
            return;
        }
        let before = a.describe();
        a.until = until;
        let (after, who) = (a.describe(), a.who.clone());
        let name = self.who_name(&who).to_string();
        self.record(
            "Changed channel access",
            &format!("#{channel}"),
            vec![(name, before, after)],
        );
    }

    /// Takes entry `ix` off `channel`.
    pub fn remove_access(&mut self, channel: &str, ix: usize) {
        let Some(list) = self.access.get_mut(channel) else {
            return;
        };
        if ix >= list.len() {
            return;
        }
        let gone = list.remove(ix);
        let name = self.who_name(&gone.who).to_string();
        self.record(
            "Removed from channel",
            &format!("#{channel}"),
            vec![(name, gone.describe(), "—".to_owned())],
        );
    }

    /// Makes person `id` the owner. The old owner keeps their roles.
    pub fn transfer_ownership(&mut self, id: &'static str) {
        if id == self.owner {
            return;
        }
        let (before, after) = (name_of(self.owner), name_of(id));
        self.owner = id;
        let workspace = self.name.clone();
        self.record(
            "Transferred ownership",
            workspace.as_ref(),
            vec![("Owner", before.to_owned(), after.to_owned())],
        );
    }

    /// Who is muted in `channel`.
    #[must_use]
    pub fn mutes_of(&self, channel: &str) -> &[Mute] {
        self.mutes.get(channel).map_or(&[], Vec::as_slice)
    }

    /// Mutes person `id` in `channel` for `minutes` (replacing a mute
    /// there).
    pub fn mute(&mut self, channel: &'static str, id: &'static str, minutes: u32) {
        let until = timeout_until(minutes);
        let list = self.mutes.entry(channel).or_default();
        list.retain(|m| m.person != id);
        list.push(Mute {
            person: id,
            until: until.clone(),
        });
        self.record(
            "Muted member",
            name_of(id),
            vec![
                ("Channel", "—".to_owned(), format!("#{channel}")),
                ("Mute", "None".to_owned(), format!("Until {until}")),
            ],
        );
    }

    /// Ends mute `ix` of `channel` now.
    pub fn unmute(&mut self, channel: &str, ix: usize) {
        let Some(list) = self.mutes.get_mut(channel) else {
            return;
        };
        if ix >= list.len() {
            return;
        }
        let gone = list.remove(ix);
        let name = name_of(gone.person);
        self.record(
            "Unmuted member",
            name,
            vec![
                ("Channel", format!("#{channel}"), "—".to_owned()),
                ("Mute", format!("Until {}", gone.until), "None".to_owned()),
            ],
        );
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
            let _ = name_of(e.actor);
            assert!(!e.changes.is_empty(), "{}", e.action);
        }
        assert_eq!(admin.roles[0].name.as_ref(), "Admin");
        assert_eq!(admin.roles.len(), 5);
        assert!(
            admin.roles.iter().all(|r| r.id != "owner"),
            "the owner is a person"
        );
        assert_eq!(admin.owner, "ada");
        assert_eq!(admin.everyone.len(), 1_284);
        let mateo = mock::person_by_id("mateo");
        assert_eq!(admin.roles_of(mateo), ["release-manager", "member"]);
        assert_eq!(thousands(1_284), "1,284");
        assert_eq!(timeout_until(60).as_ref(), "12:20");
        assert_eq!(timeout_until(24 * 60).as_ref(), "tomorrow 11:20");
    }

    #[test]
    fn roles_move_and_go_and_ownership_moves_on() {
        let mut admin = Admin::new();
        assert_eq!(admin.move_role(1, 0), 0);
        assert_eq!(admin.roles[0].id.as_ref(), "moderator");
        assert_eq!(admin.move_role(0, 9), 4, "clamped to the bottom");
        admin.delete_role("member");
        assert_eq!(admin.roles.len(), 5, "the base role stays");
        admin.delete_role("release-manager");
        assert_eq!(admin.roles.len(), 4);
        assert!(
            admin
                .access_of("deploys")
                .iter()
                .all(|a| a.who != Who::Role("release-manager".into()))
        );
        admin.transfer_ownership("mei");
        assert_eq!(admin.owner, "mei");
        assert_eq!(admin.log[0].action, "Transferred ownership");
    }

    #[test]
    fn channels_say_who_can_see_post_and_manage() {
        let mut admin = Admin::new();
        assert!(!admin.is_private("general"));
        assert!(admin.is_private("security"), "Member isn't on it");
        assert_eq!(
            admin.access_of("announcements")[0].describe(),
            "Can see",
            "everyone reads; Admin posts"
        );
        let at = admin.add_access("security", Who::Person("omar"));
        admin.set_until("security", at, Some(24 * 60));
        assert_eq!(
            admin.access_of("security")[at].describe(),
            "Can post until tomorrow 11:20"
        );
        admin.set_level("security", at, Level::See);
        assert_eq!(
            admin.log[0].changes[0].2.as_ref(),
            "Can see until tomorrow 11:20"
        );
        admin.remove_access("security", at);
        assert_eq!(admin.access_of("security").len(), 4);
        assert_eq!(admin.log[0].action.as_ref(), "Removed from channel");

        admin.mute("general", "lena", 60);
        admin.mute("general", "lena", 24 * 60);
        assert_eq!(admin.mutes_of("general").len(), 1, "a new mute replaces it");
        admin.unmute("general", 0);
        assert!(admin.mutes_of("general").is_empty());
        assert_eq!(admin.log[0].action.as_ref(), "Unmuted member");
    }
}
