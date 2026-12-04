//! Made-up settings data: your sessions, your security log, consents, time
//! zones. Fixed, so every run (and every snapshot) looks the same.

/// "Today" in the mock data.
pub const TODAY: &str = "3 December 2026";
/// Today as a file name's date.
pub const TODAY_ISO: &str = "2026-12-03";
/// 30 days after [`TODAY`]: when a deleted account goes for good.
pub const DELETION_DATE: &str = "2 January 2027";

/// One signed-in device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session {
    pub id: &'static str,
    pub device: &'static str,
    pub app: &'static str,
    pub place: &'static str,
    pub active: &'static str,
    /// The device you are using now (it can't be revoked from here).
    pub this_device: bool,
}

const fn session(
    id: &'static str,
    device: &'static str,
    app: &'static str,
    place: &'static str,
    active: &'static str,
) -> Session {
    Session {
        id,
        device,
        app,
        place,
        active,
        this_device: false,
    }
}

pub const SESSIONS: [Session; 5] = [
    Session {
        this_device: true,
        ..session(
            "mac",
            "MacBook Pro",
            "Kizuna 0.4.2 for macOS",
            "Lagos, Nigeria",
            "Active now",
        )
    },
    session(
        "phone",
        "iPhone 15",
        "Kizuna 0.4.1 for iOS",
        "Lagos, Nigeria",
        "2 hours ago",
    ),
    session(
        "linux",
        "Framework Laptop",
        "Kizuna 0.4.2 for Linux",
        "Berlin, Germany",
        "Yesterday at 18:04",
    ),
    session(
        "windows",
        "Windows desktop",
        "Kizuna 0.3.9 for Windows",
        "Accra, Ghana",
        "12 days ago",
    ),
    session(
        "pixel",
        "Pixel 8",
        "Kizuna 0.4.0 for Android",
        "Nairobi, Kenya",
        "3 weeks ago",
    ),
];

/// What kind of thing happened to your account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    SignedIn,
    MethodChanged,
    NewDevice,
    FailedSignIn,
    SessionRevoked,
}

impl EventKind {
    pub const ALL: [Self; 5] = [
        Self::SignedIn,
        Self::MethodChanged,
        Self::NewDevice,
        Self::FailedSignIn,
        Self::SessionRevoked,
    ];

    /// The filter's name for events of this kind.
    #[must_use]
    pub fn plural(self) -> &'static str {
        match self {
            Self::SignedIn => "Sign-ins",
            Self::MethodChanged => "Sign-in method changes",
            Self::NewDevice => "New devices",
            Self::FailedSignIn => "Failed sign-ins",
            Self::SessionRevoked => "Revoked sessions",
        }
    }

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::SignedIn => "signed-in",
            Self::MethodChanged => "method-changed",
            Self::NewDevice => "new-device",
            Self::FailedSignIn => "failed-sign-in",
            Self::SessionRevoked => "session-revoked",
        }
    }
}

/// One entry of your security log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecurityEvent {
    pub kind: EventKind,
    pub what: &'static str,
    pub when: &'static str,
    pub device: &'static str,
    pub place: &'static str,
}

const fn event(
    kind: EventKind,
    what: &'static str,
    when: &'static str,
    device: &'static str,
    place: &'static str,
) -> SecurityEvent {
    SecurityEvent {
        kind,
        what,
        when,
        device,
        place,
    }
}

pub const SECURITY_EVENTS: [SecurityEvent; 8] = [
    event(
        EventKind::SignedIn,
        "Signed in",
        "Today at 08:12",
        "MacBook Pro",
        "Lagos, Nigeria",
    ),
    event(
        EventKind::FailedSignIn,
        "3 failed sign-ins",
        "Yesterday at 23:41",
        "Unknown Windows device",
        "Rotterdam, Netherlands",
    ),
    event(
        EventKind::SignedIn,
        "Signed in",
        "Yesterday at 18:02",
        "Framework Laptop",
        "Berlin, Germany",
    ),
    event(
        EventKind::SessionRevoked,
        "Session revoked",
        "28 November at 10:15",
        "iPad Air",
        "Lagos, Nigeria",
    ),
    event(
        EventKind::MethodChanged,
        "Passkey added",
        "21 November at 09:30",
        "MacBook Pro",
        "Lagos, Nigeria",
    ),
    event(
        EventKind::NewDevice,
        "New device signed in",
        "12 November at 14:55",
        "Pixel 8",
        "Nairobi, Kenya",
    ),
    event(
        EventKind::FailedSignIn,
        "1 failed sign-in",
        "12 November at 14:53",
        "Pixel 8",
        "Nairobi, Kenya",
    ),
    event(
        EventKind::NewDevice,
        "New device signed in",
        "21 October at 19:20",
        "Windows desktop",
        "Accra, Ghana",
    ),
];

/// Something you agreed to (or not): id, name, what it means, when granted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Consent {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// When you agreed, if you have.
    pub granted: Option<&'static str>,
}

pub const CONSENTS: [Consent; 4] = [
    Consent {
        id: "analytics",
        name: "Product analytics",
        about: "Which features get used, never what you write.",
        granted: Some("14 March 2026"),
    },
    Consent {
        id: "crashes",
        name: "Crash reports",
        about: "What the app was doing when it crashed.",
        granted: Some("14 March 2026"),
    },
    Consent {
        id: "announcements",
        name: "Product announcements by email",
        about: "A few emails a year about new features.",
        granted: None,
    },
    Consent {
        id: "research",
        name: "Research invitations",
        about: "Now and then, an invitation to try something early.",
        granted: Some("2 June 2026"),
    },
];

/// Time zones on offer, as profiles show them.
pub const TIME_ZONES: [&str; 12] = [
    "Honolulu (UTC−10)",
    "Los Angeles (UTC−8)",
    "Mexico City (UTC−6)",
    "São Paulo (UTC−3)",
    "London (UTC+0)",
    "Lagos (UTC+1)",
    "Berlin (UTC+1)",
    "Nairobi (UTC+3)",
    "Bengaluru (UTC+5:30)",
    "Taipei (UTC+8)",
    "Tokyo (UTC+9)",
    "Sydney (UTC+11)",
];

/// Profile picture colours on offer (the avatar's initials on each).
pub const PICTURE_COLOURS: [&str; 6] = ["red", "amber", "green", "teal", "blue", "violet"];
