//! Made-up data for the mock screens (slice 1.10): the same people,
//! workspaces and channels on every screen, so the whole product can be
//! clicked through before the server has any of it. Plain data, fixed (no
//! randomness), shared by every feature; the mock backend (slice 1.11)
//! serves it.
//!
//! Nothing here is real: names, servers and messages are invented.

use std::sync::{Mutex, OnceLock};

use crate::backend::{DeviceSession, DeviceSessionId, PersonId, Platform};

/// Someone's availability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Online,
    Idle,
    DoNotDisturb,
    Offline,
}

/// A custom status: an emoji and a few words, maybe until a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub emoji: &'static str,
    pub text: &'static str,
    pub until: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Person {
    pub id: &'static str,
    pub name: &'static str,
    pub username: &'static str,
    pub presence: Presence,
    pub status: Option<Status>,
    /// Their highest role in the current workspace. The owner is a
    /// person, not a role ([`Person::is_owner`]).
    pub role: &'static str,
    pub title: &'static str,
    pub pronouns: &'static str,
    pub timezone: &'static str,
}

impl Person {
    /// Whether they own the current workspace.
    #[must_use]
    pub fn is_owner(&self) -> bool {
        self.id == WORKSPACES[0].owner
    }
}

/// A person with no status; `about` is their title, pronouns and time zone.
const fn person(
    id: &'static str,
    name: &'static str,
    username: &'static str,
    presence: Presence,
    role: &'static str,
    about: (&'static str, &'static str, &'static str),
) -> Person {
    let (title, pronouns, timezone) = about;
    Person {
        id,
        name,
        username,
        presence,
        status: None,
        role,
        title,
        pronouns,
        timezone,
    }
}

/// The person using the app.
pub const ME: &str = "ada";

/// The id the mock server knows the person with handle `handle` by
/// ([`Person::id`] is the mock screens' handle, "ada"; the server's ids are
/// UUIDs): fixed, made from the handle (128-bit FNV-1a, shaped as a
/// version 8 UUID), so the same handle always has the same id.
#[must_use]
pub const fn person_id(handle: &str) -> PersonId {
    const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut hash = OFFSET;
    let mut rest = handle.as_bytes();
    while let Some((byte, more)) = rest.split_first() {
        hash = (hash ^ *byte as u128).wrapping_mul(PRIME);
        rest = more;
    }
    // Version 8 (custom), variant 10: a UUID's shape, never nil.
    let version = (hash & !(0xf << 76)) | (0x8 << 76);
    PersonId::from_u128((version & !(0x3 << 62)) | (0x2 << 62))
}

/// [`ME`]'s id at the mock server.
pub const ME_ID: PersonId = person_id(ME);

/// The named person (not the crowd) the mock server knows by `id`.
#[must_use]
pub fn person_with_id(id: PersonId) -> Option<&'static Person> {
    PEOPLE.iter().find(|p| person_id(p.id) == id)
}

pub const PEOPLE: [Person; 14] = [
    Person {
        status: Some(Status {
            emoji: "🎧",
            text: "Heads down on the shell",
            until: Some("17:00"),
        }),
        ..person(
            "ada",
            "Ada Okafor",
            "ada",
            Presence::Online,
            "Admin",
            ("Design engineer", "she/her", "Lagos (UTC+1)"),
        )
    },
    person(
        "mei",
        "Mei Chen",
        "mei.chen",
        Presence::Online,
        "Admin",
        ("Product designer", "she/her", "Taipei (UTC+8)"),
    ),
    Person {
        status: Some(Status {
            emoji: "🌴",
            text: "Away until Monday",
            until: Some("Monday"),
        }),
        ..person(
            "priya",
            "Priya Raman",
            "priya",
            Presence::Idle,
            "Moderator",
            ("Backend engineer", "she/her", "Bengaluru (UTC+5:30)"),
        )
    },
    person(
        "mateo",
        "Mateo Silva",
        "mateo",
        Presence::DoNotDisturb,
        "Member",
        ("Site reliability", "he/him", "São Paulo (UTC−3)"),
    ),
    person(
        "lukas",
        "Lukas Becker",
        "lukas.b",
        Presence::Online,
        "Member",
        ("Frontend engineer", "he/him", "Berlin (UTC+1)"),
    ),
    person(
        "aiko",
        "Aiko Tanaka",
        "aiko",
        Presence::Offline,
        "Member",
        ("Researcher", "she/her", "Osaka (UTC+9)"),
    ),
    person(
        "noah",
        "Noah Williams",
        "noah",
        Presence::Online,
        "Moderator",
        ("Support lead", "he/him", "Toronto (UTC−5)"),
    ),
    person(
        "sofia",
        "Sofia Rossi",
        "sofia.r",
        Presence::Idle,
        "Member",
        ("Writer", "she/her", "Milan (UTC+1)"),
    ),
    person(
        "yusuf",
        "Yusuf Demir",
        "yusuf",
        Presence::Offline,
        "Member",
        ("Data engineer", "he/him", "Istanbul (UTC+3)"),
    ),
    person(
        "elena",
        "Elena Petrova",
        "elena",
        Presence::Online,
        "Admin",
        ("Security engineer", "she/her", "Tallinn (UTC+2)"),
    ),
    person(
        "kwame",
        "Kwame Mensah",
        "kwame",
        Presence::Offline,
        "Member",
        ("Mobile engineer", "he/him", "Accra (UTC+0)"),
    ),
    person(
        "hana",
        "Hana Kim",
        "hana.kim",
        Presence::Online,
        "Member",
        ("Illustrator", "she/her", "Seoul (UTC+9)"),
    ),
    person(
        "omar",
        "Omar Haddad",
        "omar",
        Presence::Idle,
        "Guest",
        ("Contractor", "he/him", "Amman (UTC+3)"),
    ),
    person(
        "lena",
        "Lena Fischer",
        "lena",
        Presence::Offline,
        "Guest",
        ("Auditor", "they/them", "Vienna (UTC+1)"),
    ),
];

/// The person with `id`, if there is one (mock data is fixed, so `None`
/// is a typo).
#[must_use]
pub fn person_by_id(id: &str) -> Option<&'static Person> {
    PEOPLE.iter().chain(crowd().iter()).find(|p| p.id == id)
}

/// The name of the person with `id`; the id itself if there is no such
/// person.
#[must_use]
pub fn name_of(id: &str) -> &str {
    person_by_id(id).map_or(id, |p| p.name)
}

// ── the crowd ───────────────────────────────────────────────────────────────

/// How many made-up people fill the big channels (ids `m-0`, `m-1`…).
pub const CROWD: usize = 1_400;

const FIRST: [&str; 24] = [
    "Abel", "Bea", "Chidi", "Dana", "Emre", "Farah", "Goran", "Ines", "Jun", "Kofi", "Lia",
    "Milan", "Nadia", "Oskar", "Paz", "Quinn", "Rosa", "Sami", "Tomas", "Uma", "Vera", "Wen",
    "Ximena", "Yara",
];
const LAST: [&str; 20] = [
    "Abara",
    "Berg",
    "Costa",
    "Dubois",
    "Eriksen",
    "Fujita",
    "Garcia",
    "Horvat",
    "Ivanova",
    "Jensen",
    "Kaur",
    "Lindqvist",
    "Moreau",
    "Nakamura",
    "Okoye",
    "Park",
    "Quispe",
    "Rahman",
    "Santos",
    "Tran",
];
const TITLES: [&str; 8] = [
    "Engineer",
    "Designer",
    "Product manager",
    "Researcher",
    "Writer",
    "Support",
    "Data analyst",
    "Community",
];
const ZONES: [&str; 6] = [
    "London (UTC+0)",
    "New York (UTC−5)",
    "Nairobi (UTC+3)",
    "Singapore (UTC+8)",
    "Madrid (UTC+1)",
    "Mexico City (UTC−6)",
];
const CROWD_STATUSES: [Status; 3] = [
    Status {
        emoji: "📅",
        text: "In a meeting",
        until: Some("12:00"),
    },
    Status {
        emoji: "🏡",
        text: "Working remotely",
        until: None,
    },
    Status {
        emoji: "🤒",
        text: "Out sick",
        until: Some("Today"),
    },
];

/// The made-up people of the big channels: plain members (a few guests),
/// fixed (made once from their number, the same every run).
pub fn crowd() -> &'static [Person] {
    static CROWD_PEOPLE: OnceLock<Vec<Person>> = OnceLock::new();
    CROWD_PEOPLE.get_or_init(|| (0..CROWD).map(crowd_person).collect())
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// `items[i % len]`, the generator's cyclic pick; `None` only when empty.
pub(crate) fn nth<T: Copy>(items: &[T], i: usize) -> Option<T> {
    items.get(i.checked_rem(items.len())?).copied()
}

fn crowd_person(i: usize) -> Person {
    let first = nth(&FIRST, i).unwrap_or_default();
    let last = nth(&LAST, i / FIRST.len() + i * 7).unwrap_or_default();
    let presence = match (i * 13) % 10 {
        0..=2 => Presence::Online,
        3 => Presence::Idle,
        4 => Presence::DoNotDisturb,
        _ => Presence::Offline,
    };
    let pronouns = match i % 3 {
        0 => "she/her",
        1 => "he/him",
        _ => "they/them",
    };
    Person {
        id: leak(format!("m-{i}")),
        name: leak(format!("{first} {last}")),
        username: leak(format!(
            "{}.{}{i}",
            first.to_lowercase(),
            last.to_lowercase()
        )),
        presence,
        status: (i % 11 == 5).then(|| nth(&CROWD_STATUSES, i)).flatten(),
        role: if i % 40 == 39 { "Guest" } else { "Member" },
        title: nth(&TITLES, i * 5).unwrap_or_default(),
        pronouns,
        timezone: nth(&ZONES, i * 3).unwrap_or_default(),
    }
}

/// The people in channel `id`: everyone named first, then the crowd. Small
/// channels have a few of the named people (always you). None for a
/// channel that does not exist.
#[must_use]
pub fn channel_members(id: &str) -> Vec<&'static Person> {
    let Some(channel) = channel_by_id(id) else {
        return Vec::new();
    };
    let n = channel.members as usize;
    if n >= PEOPLE.len() {
        return PEOPLE
            .iter()
            .chain(crowd().iter().take(n - PEOPLE.len()))
            .collect();
    }
    // A fixed pick per channel: you, then by a hash of channel and person.
    let seed = id
        .bytes()
        .fold(7u32, |h, b| h.wrapping_mul(31) ^ u32::from(b));
    let mut others: Vec<&'static Person> = PEOPLE.iter().filter(|p| p.id != ME).collect();
    others.sort_by_key(|p| {
        p.id.bytes()
            .fold(seed, |h, b| h.wrapping_mul(16_777_619) ^ u32::from(b))
    });
    person_by_id(ME)
        .into_iter()
        .chain(others.into_iter().take(n - 1))
        .collect()
}

// ── servers ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Reachable { rtt_ms: u32 },
    Unreachable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Server {
    pub name: &'static str,
    pub url: &'static str,
    pub health: Health,
    /// Its identity server (ZITADEL, ADR 027): where people sign in or
    /// create an account, in their browser, with a passkey or password.
    pub identity: &'static str,
}

/// The identity server of the account the mock app is signed in to.
pub const IDENTITY_HOST: &str = "idm.example.org";

/// Where the mock person is signed in: id, device, platform, app version,
/// place, how long ago it was last active; this device first. A few
/// minutes are added to each age so the words shown ("2 hours ago") hold
/// while a test runs.
const SESSIONS: [(u128, &str, Platform, &str, &str, i64); 5] = [
    (
        0x0192e0a0_0000_7000_8000_000000000001,
        "MacBook Pro",
        Platform::Macos,
        "0.4.2",
        "Lagos, Nigeria",
        0,
    ),
    (
        0x0192e0a0_0000_7000_8000_000000000002,
        "iPhone 15",
        Platform::Ios,
        "0.4.1",
        "Lagos, Nigeria",
        2 * HOUR + 5 * MINUTE,
    ),
    (
        0x0192e0a0_0000_7000_8000_000000000003,
        "Framework Laptop",
        Platform::Linux,
        "0.4.2",
        "Berlin, Germany",
        26 * HOUR,
    ),
    (
        0x0192e0a0_0000_7000_8000_000000000004,
        "Windows desktop",
        Platform::Windows,
        "0.3.9",
        "Accra, Ghana",
        12 * DAY + HOUR,
    ),
    (
        0x0192e0a0_0000_7000_8000_000000000005,
        "Pixel 8",
        Platform::Android,
        "0.4.0",
        "Nairobi, Kenya",
        21 * DAY + HOUR,
    ),
];
const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// The mock person's sessions as of `now_ms` (Unix milliseconds).
#[must_use]
pub fn device_sessions(now_ms: i64) -> Vec<DeviceSession> {
    SESSIONS
        .iter()
        .enumerate()
        .map(
            |(ix, &(id, device, platform, version, place, ago))| DeviceSession {
                id: DeviceSessionId::from_u128(id),
                device_name: device.to_owned(),
                platform,
                app_version: version.to_owned(),
                place: place.to_owned(),
                last_seen_at_ms: now_ms - ago,
                is_current: ix == 0,
            },
        )
        .collect()
}

/// Servers the app knows (example addresses, never real ones).
pub const SERVERS: [Server; 3] = [
    Server {
        name: "This computer",
        url: "http://127.0.0.1:7400",
        health: Health::Reachable { rtt_ms: 2 },
        identity: "localhost:8443",
    },
    Server {
        name: "Team server",
        url: "https://chat.example.org",
        health: Health::Reachable { rtt_ms: 38 },
        identity: IDENTITY_HOST,
    },
    Server {
        name: "Old staging",
        url: "https://staging.example.net",
        health: Health::Unreachable,
        identity: "idm.staging.example.net",
    },
];

// ── workspaces and channels ─────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Workspace {
    pub id: &'static str,
    pub name: &'static str,
    /// The person who owns it (a person, not a role).
    pub owner: &'static str,
    pub initials: &'static str,
    /// Unread messages somewhere in it.
    pub unread: bool,
    /// Mentions of me waiting in it.
    pub mentions: u32,
}

pub const WORKSPACES: [Workspace; 4] = [
    Workspace {
        id: "kizuna",
        owner: "ada",
        name: "Kizuna",
        initials: "K",
        unread: true,
        mentions: 0,
    },
    Workspace {
        id: "design-guild",
        owner: "mei",
        name: "Design guild",
        initials: "DG",
        unread: true,
        mentions: 3,
    },
    Workspace {
        id: "open-source",
        owner: "lukas",
        name: "Open source",
        initials: "OS",
        unread: false,
        mentions: 0,
    },
    Workspace {
        id: "book-club",
        owner: "priya",
        name: "Book club",
        initials: "BC",
        unread: true,
        mentions: 12,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelKind {
    Text,
    /// Posts with tags, shown as a grid.
    Forum,
    /// Only some roles post.
    Announcement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Channel {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: ChannelKind,
    pub topic: &'static str,
    pub private: bool,
    pub muted: bool,
    pub unread: bool,
    pub mentions: u32,
    pub members: u32,
    pub pins: u32,
}

const fn channel(id: &'static str, topic: &'static str, members: u32) -> Channel {
    Channel {
        id,
        name: id,
        kind: ChannelKind::Text,
        topic,
        private: false,
        muted: false,
        unread: false,
        mentions: 0,
        members,
        pins: 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    pub name: &'static str,
    pub channels: &'static [Channel],
}

pub const CATEGORIES: [Category; 3] = [
    Category {
        name: "General",
        channels: &[
            Channel {
                kind: ChannelKind::Announcement,
                pins: 2,
                ..channel("announcements", "News from the team. Only admins post.", 42)
            },
            Channel {
                unread: true,
                pins: 3,
                ..channel("general", "Anything and everything", 1_284)
            },
            Channel {
                unread: true,
                mentions: 2,
                pins: 4,
                ..channel("design", "Pixels, type and motion", 14)
            },
            Channel {
                kind: ChannelKind::Forum,
                ..channel("ideas", "One post per idea; vote with reactions", 42)
            },
        ],
    },
    Category {
        name: "Engineering",
        channels: &[
            Channel {
                unread: true,
                ..channel("dev-ops", "Deploys, alerts and on-call", 9)
            },
            Channel {
                muted: true,
                unread: true,
                ..channel("deploys", "Bot posts from the release pipeline", 9)
            },
            Channel {
                private: true,
                ..channel("security", "Reports and fixes, before they're public", 4)
            },
        ],
    },
    Category {
        name: "Social",
        channels: &[
            channel("music", "What's playing", 27),
            Channel {
                muted: true,
                ..channel("random", "Off topic", 40)
            },
        ],
    },
];

/// Every channel, in sidebar order.
pub fn channels() -> impl Iterator<Item = &'static Channel> {
    CATEGORIES.iter().flat_map(|c| c.channels.iter())
}

/// The channel with `id`, if there is one.
#[must_use]
pub fn channel_by_id(id: &str) -> Option<&'static Channel> {
    channels().find(|c| c.id == id)
}

/// Unread items in the Inbox (mentions, replies, reactions).
pub const INBOX_UNREAD: u32 = 4;

/// A direct conversation: one person, or a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dm {
    pub id: &'static str,
    /// Who else is in it.
    pub with: &'static [&'static str],
    pub unread: u32,
    pub last: &'static str,
    pub when: &'static str,
}

pub const DMS: [Dm; 5] = [
    Dm {
        id: "dm-mei",
        with: &["mei"],
        unread: 2,
        last: "Can you look at the rail spacing?",
        when: "10:42",
    },
    Dm {
        id: "dm-priya",
        with: &["priya"],
        unread: 0,
        last: "Merged, thanks!",
        when: "Yesterday",
    },
    Dm {
        id: "dm-launch",
        with: &["mateo", "lukas", "elena"],
        unread: 5,
        last: "Mateo: rollback plan is in the doc",
        when: "09:15",
    },
    Dm {
        id: "dm-noah",
        with: &["noah"],
        unread: 0,
        last: "See you at the retro",
        when: "Mon",
    },
    Dm {
        id: "dm-aiko",
        with: &["aiko"],
        unread: 0,
        last: "Interview notes attached",
        when: "Nov 28",
    },
];

/// `"Mei Chen"`, or `"Mateo, Lukas and Elena"` for a group.
#[must_use]
pub fn dm_title(dm: &Dm) -> String {
    match dm.with {
        [one] => name_of(one).to_owned(),
        many => {
            let first: Vec<&str> = many
                .iter()
                .map(|id| name_of(id).split(' ').next().unwrap_or_default())
                .collect();
            match first.split_last() {
                Some((last, rest)) if !rest.is_empty() => {
                    format!("{} and {last}", rest.join(", "))
                }
                _ => first.join(""),
            }
        }
    }
}

// ── direct messages started while the app runs ──────────────────────────────

/// DMs started in this run (newest last). Mock only: each is leaked so it
/// can be named by `&'static str` like the fixed ones; the real client keys
/// conversations by server ids.
static STARTED: Mutex<Vec<&'static Dm>> = Mutex::new(Vec::new());

fn started() -> Vec<&'static Dm> {
    STARTED.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Every DM: the ones started in this run (newest first), then the fixed
/// ones.
#[must_use]
pub fn dms() -> Vec<&'static Dm> {
    let mut all: Vec<&'static Dm> = started().into_iter().rev().collect();
    all.extend(DMS.iter());
    all
}

/// The DM with `id`, if there is one.
#[must_use]
pub fn dm_by_id(id: &str) -> Option<&'static Dm> {
    dms().into_iter().find(|d| d.id == id)
}

/// The DM with exactly these people (besides you), in any order.
#[must_use]
pub fn find_dm(with: &[&str]) -> Option<&'static Dm> {
    let mut want: Vec<&str> = with.iter().copied().filter(|p| *p != ME).collect();
    want.sort_unstable();
    want.dedup();
    dms().into_iter().find(|d| {
        let mut have = d.with.to_vec();
        have.sort_unstable();
        have == want
    })
}

/// The DM with these people: the existing one, or a new, empty one.
///
/// # Panics
/// If `with` names nobody but you.
pub fn start_dm(with: &[&'static str]) -> &'static Dm {
    if let Some(dm) = find_dm(with) {
        return dm;
    }
    let mut people: Vec<&'static str> = with.iter().copied().filter(|p| *p != ME).collect();
    people.dedup();
    assert!(!people.is_empty(), "a DM needs someone besides you");
    let mut started = STARTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let id: &'static str = Box::leak(format!("dm-new-{}", started.len() + 1).into_boxed_str());
    let dm: &'static Dm = Box::leak(Box::new(Dm {
        id,
        with: Box::leak(people.into_boxed_slice()),
        unread: 0,
        last: "",
        when: "Now",
    }));
    started.push(dm);
    dm
}

// ── the forum channel ───────────────────────────────────────────────────────

/// The tags posts in #ideas can carry.
pub const FORUM_TAGS: [&str; 5] = [
    "Design",
    "Performance",
    "Accessibility",
    "Integrations",
    "Mobile",
];

/// A post in a forum channel: a titled thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForumPost {
    pub id: &'static str,
    pub title: &'static str,
    pub author: &'static str,
    pub tags: &'static [&'static str],
    pub preview: &'static str,
    pub replies: u32,
    /// 👍 reactions on the post.
    pub votes: u32,
    /// Days since it was posted.
    pub posted: u32,
    /// Minutes since the last reply.
    pub active: u32,
    pub pinned: bool,
}

pub const FORUM_POSTS: [ForumPost; 8] = [
    ForumPost {
        id: "post-guidelines",
        title: "How to post an idea",
        author: "elena",
        tags: &[],
        preview: "One idea per post, a short title, and what problem it solves. Vote with 👍.",
        replies: 4,
        votes: 21,
        posted: 40,
        active: 60 * 24 * 6,
        pinned: true,
    },
    ForumPost {
        id: "post-compact-density",
        title: "A compact density for big screens",
        author: "lukas",
        tags: &["Design"],
        preview: "Tighter rows (13 / 18) and a 52 px rail would fit a third more messages.",
        replies: 18,
        votes: 34,
        posted: 6,
        active: 12,
        pinned: false,
    },
    ForumPost {
        id: "post-voice-messages",
        title: "Voice messages with transcripts",
        author: "sofia",
        tags: &["Accessibility", "Mobile"],
        preview: "Record up to two minutes; everyone gets the transcript, searchable.",
        replies: 9,
        votes: 27,
        posted: 3,
        active: 45,
        pinned: false,
    },
    ForumPost {
        id: "post-calendar",
        title: "Calendar integration for reminders",
        author: "yusuf",
        tags: &["Integrations"],
        preview: "Turn a message into a reminder that shows up in your calendar.",
        replies: 5,
        votes: 11,
        posted: 9,
        active: 60 * 5,
        pinned: false,
    },
    ForumPost {
        id: "post-search-speed",
        title: "Search as you type in big workspaces",
        author: "noah",
        tags: &["Performance"],
        preview: "Results in under 100 ms for a million messages, even on a laptop.",
        replies: 23,
        votes: 41,
        posted: 12,
        active: 3,
        pinned: false,
    },
    ForumPost {
        id: "post-high-contrast",
        title: "A high-contrast theme for dark mode too",
        author: "priya",
        tags: &["Accessibility", "Design"],
        preview: "Our high-contrast theme is light only; people asked for a dark one.",
        replies: 7,
        votes: 19,
        posted: 2,
        active: 90,
        pinned: false,
    },
    ForumPost {
        id: "post-offline-drafts",
        title: "Keep drafts when the app restarts",
        author: "kwame",
        tags: &["Mobile"],
        preview: "Half-written messages vanish when the app is closed on a phone.",
        replies: 3,
        votes: 8,
        posted: 1,
        active: 30,
        pinned: false,
    },
    ForumPost {
        id: "post-webhooks",
        title: "Outgoing webhooks per channel",
        author: "mateo",
        tags: &["Integrations"],
        preview: "Post each new message in a channel to a URL, signed, with retries.",
        replies: 0,
        votes: 2,
        posted: 0,
        active: 25,
        pinned: false,
    },
];

/// The forum post with `id`, if there is one.
#[must_use]
pub fn forum_post(id: &str) -> Option<&'static ForumPost> {
    FORUM_POSTS.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_lookups_find_them() {
        let mut ids: Vec<_> = PEOPLE.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PEOPLE.len());
        // Their ids at the mock server: as distinct, and found again.
        let mut server_ids: Vec<_> = PEOPLE.iter().map(|p| person_id(p.id)).collect();
        server_ids.sort_unstable();
        server_ids.dedup();
        assert_eq!(server_ids.len(), PEOPLE.len());
        assert_eq!(person_with_id(ME_ID).map(|p| p.id), Some(ME));
        assert_eq!(ME_ID.to_string().as_bytes().get(14), Some(&b'8'), "v8");
        let mut channel_ids: Vec<_> = channels().map(|c| c.id).collect();
        channel_ids.sort_unstable();
        channel_ids.dedup();
        assert_eq!(channel_ids.len(), channels().count());
        assert_eq!(person_by_id(ME).unwrap().name, "Ada Okafor");
        assert_eq!(name_of(ME), "Ada Okafor");
        assert_eq!(name_of("nobody"), "nobody");
        assert_eq!(channel_by_id("design").unwrap().mentions, 2);
        assert!(channel_by_id("nowhere").is_none());
        assert!(channel_members("nowhere").is_empty());
        for dm in &DMS {
            for id in dm.with {
                assert!(person_by_id(id).is_some(), "{id}");
            }
        }
    }

    #[test]
    fn dms_are_found_by_their_people_or_started() {
        assert_eq!(find_dm(&["mei"]).unwrap().id, "dm-mei");
        assert_eq!(
            find_dm(&["elena", "mateo", "lukas", ME]).unwrap().id,
            "dm-launch"
        );
        let dm = start_dm(&["sofia", "omar"]);
        assert!(dm.id.starts_with("dm-new-"));
        assert_eq!(
            start_dm(&["omar", "sofia"]).id,
            dm.id,
            "the same people, the same DM"
        );
        assert_eq!(dms()[0].id, dm.id, "newest first");
        assert_eq!(dm_by_id(dm.id).unwrap().with, ["sofia", "omar"]);
        assert!(dm_by_id("dm-nobody").is_none());
        for post in &FORUM_POSTS {
            assert!(person_by_id(post.author).is_some(), "{}", post.author);
            assert_eq!(forum_post(post.id).unwrap().id, post.id);
            assert!(post.tags.iter().all(|t| FORUM_TAGS.contains(t)));
        }
    }

    #[test]
    fn channels_have_their_members() {
        assert_eq!(channel_members("general").len(), 1_284);
        assert_eq!(channel_members("design").len(), 14);
        let security = channel_members("security");
        assert_eq!(security.len(), 4);
        assert_eq!(security[0].id, ME);
        assert_eq!(security, channel_members("security"), "the same every time");
        let m = person_by_id("m-41").unwrap();
        assert_eq!(m.id, "m-41");
        assert!(crowd().iter().any(|p| p.role == "Guest"));
        let mut names: Vec<_> = crowd().iter().map(|p| p.username).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), CROWD, "usernames are unique");
    }

    #[test]
    fn group_conversations_list_first_names() {
        assert_eq!(dm_title(&DMS[0]), "Mei Chen");
        assert_eq!(dm_title(&DMS[2]), "Mateo, Lukas and Elena");
    }

    #[test]
    fn every_channel_state_is_shown_somewhere() {
        assert!(channels().any(|c| c.private));
        assert!(channels().any(|c| c.muted && c.unread));
        assert!(channels().any(|c| c.mentions > 0));
        assert!(channels().any(|c| c.kind == ChannelKind::Forum));
        assert!(WORKSPACES.iter().any(|w| w.unread && w.mentions == 0));
        assert!(WORKSPACES.iter().any(|w| w.mentions > 0));
    }
}
