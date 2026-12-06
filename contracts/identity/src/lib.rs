//! Contract for signing in (slice 3.1, ADR 027): the published language
//! between the `kizuna` server and its apps.
//!
//! 1. `GET` [`SIGN_IN_CONFIG_PATH`] (no session): where to sign in, as
//!    [`SignInConfig`]. The app opens the identity server's authorization
//!    page in the system browser (OIDC code flow with PKCE, a loopback
//!    redirect, RFC 8252) and trades the code for an ID token itself: it is
//!    a public client, with no secret.
//! 2. `POST` [`EXCHANGE_PATH`] (no session): an [`ExchangeRequest`] with that
//!    ID token; the answer is [`SignedIn`], with Kizuna's own session token.
//!    A first sign-in creates the person (the principal).
//! 3. `POST` [`USERNAME_PATH`] (with the session): a person who hasn't yet
//!    confirms their @username once ([`ConfirmUsername`]); it is fixed after
//!    that (docs/03 §5.2).
//! 4. `GET` [`ME_PATH`] (with the session): who is signed in, as
//!    [`Principal`] (after a restart, from the session in the keychain).
//! 5. `POST` [`SIGN_OUT_PATH`] (with the session): ends this session; the
//!    answer is `204 No Content`.
//!
//! Then, over the WebSocket gateway (slice 3.3), the [`sessions`] commands
//! and events: the person's sessions and devices, and revoking them.
//!
//! Errors are [`ApiError`] with a non-2xx status. The session token goes in
//! `Authorization: Bearer <token>` over HTTP and in `Hello.session_token` on
//! the WebSocket. Changing a field name is a breaking change: bump
//! [`SCHEMA_VERSION`].

use serde::{Deserialize, Serialize};

/// Generated from `proto/kizuna/identity/v1/*.proto` (one package).
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.identity.v1.rs"));
}

/// Profiles by id (slice 6.1): the protobuf payloads of
/// `identity.fetch_profiles`, from `proto/kizuna/identity/v1/profiles.proto`.
pub mod profiles {
    use super::generated;

    pub use generated::{FetchProfiles, Profile, Profiles};
    pub use prost::Message;

    /// `Command.type`: [`FetchProfiles`] → [`Profiles`].
    pub const FETCH_PROFILES: &str = "identity.fetch_profiles";
    /// The `Any` type of a [`Profiles`] reply.
    pub const PROFILES_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.Profiles";
    /// The most ids one [`FetchProfiles`] may ask for (a history page's
    /// authors fit easily).
    pub const PROFILES_MAX: usize = 100;
    /// Asked for more than [`PROFILES_MAX`] ids.
    pub const TOO_MANY_PROFILES: &str = "Too many people at once.";
}

/// Presence (slice 8.1): the protobuf payloads of `identity.set_presence`,
/// `identity.subscribe_presence` and `identity.presence_changed`, from
/// `proto/kizuna/identity/v1/presence.proto`.
pub mod presence {
    use super::generated;

    pub use generated::{Presence, PresenceState, Presences, SetPresence, SubscribePresence};
    pub use prost::Message;

    /// `Command.type`: [`SetPresence`] → [`Presence`] (yours).
    pub const SET_PRESENCE: &str = "identity.set_presence";
    /// `Command.type`: [`SubscribePresence`] → [`Presences`].
    pub const SUBSCRIBE_PRESENCE: &str = "identity.subscribe_presence";
    /// `Event.type`: [`Presence`].
    pub const PRESENCE_CHANGED: &str = "identity.presence_changed";
    /// The `Any` type of a [`Presence`] reply.
    pub const PRESENCE_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.Presence";
    /// The `Any` type of a [`Presences`] reply.
    pub const PRESENCES_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.Presences";
    /// The most people one connection watches (a long member list's
    /// visible rows, its DMs and a few profile cards fit).
    pub const WATCH_MAX: usize = 500;
    /// Asked to watch more than [`WATCH_MAX`].
    pub const TOO_MANY_PEOPLE: &str = "Too many people at once.";
    /// `SetPresence.state` OFFLINE: appearing offline is `invisible`.
    pub const NOT_A_CHOICE: &str =
        "Choose online, idle or do not disturb; to appear offline, use invisible.";
}

/// Sessions and devices (slice 3.3): the protobuf payloads of the
/// identity commands and events on the gateway, from
/// `proto/kizuna/identity/v1/sessions.proto`.
pub mod sessions {
    use super::generated;

    pub use generated::revoke_session::Target;
    pub use generated::{
        FetchSessions, Platform, RevokeSession, Session, SessionList, SessionOpened,
        SessionRevoked, SessionsRevoked,
    };
    pub use prost::Message;

    /// `Command.type`: [`FetchSessions`] → [`SessionList`].
    pub const FETCH_SESSIONS: &str = "identity.fetch_sessions";
    /// `Command.type`: [`RevokeSession`] → [`SessionsRevoked`].
    pub const REVOKE_SESSION: &str = "identity.revoke_session";
    /// `Event.type`: [`SessionOpened`].
    pub const SESSION_OPENED: &str = "identity.session_opened";
    /// `Event.type`: [`SessionRevoked`].
    pub const SESSION_REVOKED: &str = "identity.session_revoked";
    /// The `Any` type of a [`SessionList`] reply.
    pub const SESSION_LIST_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.SessionList";
    /// The `Any` type of a [`SessionsRevoked`] reply.
    pub const SESSIONS_REVOKED_TYPE: &str =
        "type.googleapis.com/kizuna.identity.v1.SessionsRevoked";

    impl Platform {
        /// From the database's `identity.devices.platform`.
        #[must_use]
        pub fn from_db(platform: &str) -> Self {
            match platform {
                "macos" => Self::Macos,
                "windows" => Self::Windows,
                "linux" => Self::Linux,
                "ios" => Self::Ios,
                "android" => Self::Android,
                _ => Self::Other,
            }
        }

        /// The name people know it by ("macOS").
        #[must_use]
        pub fn label(self) -> &'static str {
            match self {
                Self::Macos => "macOS",
                Self::Windows => "Windows",
                Self::Linux => "Linux",
                Self::Ios => "iOS",
                Self::Android => "Android",
                Self::Other | Self::Unspecified => "another system",
            }
        }
    }
}

/// `GET`: [`SignInConfig`].
pub const SIGN_IN_CONFIG_PATH: &str = "/v1/identity/sign-in-config";
/// `POST` [`ExchangeRequest`] → [`SignedIn`].
pub const EXCHANGE_PATH: &str = "/v1/identity/exchange";
/// `POST` [`ConfirmUsername`] → [`Principal`] (needs the session).
pub const USERNAME_PATH: &str = "/v1/identity/username";
/// `GET` → [`Principal`] (needs the session).
pub const ME_PATH: &str = "/v1/identity/me";
/// `POST`, no body → `204` (needs the session).
pub const SIGN_OUT_PATH: &str = "/v1/identity/sign-out";
/// Version of these JSON shapes.
pub const SCHEMA_VERSION: u32 = 1;

/// Where and how to sign in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInConfig {
    pub schema: u32,
    /// The OIDC issuer: the app reads its discovery document
    /// (`<issuer>/.well-known/openid-configuration`) for the endpoints.
    pub issuer: String,
    /// The app's public client (PKCE, no secret).
    pub client_id: String,
    /// What to ask for, space-separated in the request.
    pub scopes: Vec<String>,
}

/// The ID token from the identity server, for a Kizuna session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExchangeRequest {
    pub id_token: String,
    pub device: DeviceInfo,
}

/// The device signing in, as its owner sees it in their session list (3.3).
/// Never used to authenticate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// "Polash's MacBook" (the computer's name).
    pub name: String,
    pub platform: Platform,
    pub app_version: String,
    /// This device's id from an earlier sign-in, if the app kept it: the
    /// server reuses the device when it belongs to the same person.
    #[serde(default)]
    pub device_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Macos,
    Windows,
    Linux,
    Other,
}

impl Platform {
    /// This build's platform.
    #[must_use]
    pub fn current() -> Self {
        match std::env::consts::OS {
            "macos" => Self::Macos,
            "windows" => Self::Windows,
            "linux" => Self::Linux,
            _ => Self::Other,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Macos => "macos",
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::Other => "other",
        }
    }
}

/// Signed in: Kizuna's session, and who it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedIn {
    pub schema: u32,
    /// Secret: keep it in the OS keychain, never in logs or files.
    pub session_token: String,
    pub session_id: String,
    pub device_id: String,
    pub principal: Principal,
    /// First sign-in: the person was created just now.
    pub created: bool,
}

/// A person, as they see themselves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Principal {
    /// UUIDv7.
    pub id: String,
    /// `@username`; see [`check_username`].
    pub username: String,
    /// False until the person confirms it (once, right after the first
    /// sign-in); then it's fixed.
    pub username_confirmed: bool,
    pub display_name: String,
}

/// The @username the person keeps (the proposal, or their edit of it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmUsername {
    pub username: String,
}

/// Why a request failed. `message` is safe to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
    /// Correlates with the server's logs and traces.
    #[serde(default)]
    pub error_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The ID token isn't valid here (signature, issuer, audience, expiry).
    InvalidToken,
    /// The person's account is suspended or being erased.
    AccountDisabled,
    /// No session, or it expired or was revoked: sign in again.
    Unauthenticated,
    UsernameInvalid,
    UsernameTaken,
    /// Already confirmed: usernames are fixed.
    UsernameFixed,
    RateLimited,
    /// The request was malformed.
    Invalid,
    /// Something the server depends on is down; try again later.
    Unavailable,
}

/// Names nobody may take: mentions that mean a group, and names that
/// could pass for the service or its staff.
pub const RESERVED_USERNAMES: &[&str] = &[
    "everyone",
    "here",
    "channel",
    "all",
    "admin",
    "administrator",
    "kizuna",
    "system",
    "support",
    "help",
    "moderator",
    "staff",
    "root",
    "null",
    "undefined",
    "erased",
];

/// Shortest and longest @username.
pub const USERNAME_LEN: std::ops::RangeInclusive<usize> = 3..=32;

/// Whether `username` may be used: 3–32 of `a-z`, `0-9`, `_` and `.`
/// (the database's own check, docs/03 §5.2). Err: what's wrong, in words.
pub fn check_username(username: &str) -> Result<(), &'static str> {
    if !USERNAME_LEN.contains(&username.len()) {
        return Err("Use 3 to 32 characters.");
    }
    if !username
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
    {
        return Err("Use lowercase letters, digits, _ and . only.");
    }
    if RESERVED_USERNAMES.contains(&username) {
        return Err("That name is reserved.");
    }
    Ok(())
}

/// The @username proposed at the first sign-in, from the identity server's
/// `preferred_username` (an email address or a login name): its local part,
/// lowercased, with anything not allowed dropped, padded to 3 characters.
/// The server adds a number when it's taken or reserved.
#[must_use]
pub fn propose_username(preferred: &str) -> String {
    let local = preferred.split('@').next().unwrap_or_default();
    let mut out: String = local
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c == '-' || c == ' ' { '_' } else { c })
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_' || *c == '.')
        .take(*USERNAME_LEN.end())
        .collect();
    while out.len() < *USERNAME_LEN.start() {
        out.push('_');
    }
    out
}

/// `base` with a numeric `suffix`, still within 32 characters.
#[must_use]
pub fn with_suffix(base: &str, suffix: u32) -> String {
    let tail = suffix.to_string();
    let keep = USERNAME_LEN
        .end()
        .saturating_sub(tail.len())
        .min(base.len());
    format!("{}{tail}", &base[..keep])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_follow_the_database_rule() {
        assert!(check_username("polash").is_ok());
        assert!(check_username("a.b_c9").is_ok());
        assert!(check_username("ab").is_err());
        assert!(check_username(&"a".repeat(33)).is_err());
        assert!(check_username("Polash").is_err());
        assert!(check_username("po-lash").is_err());
        assert!(check_username("polash@x").is_err());
        assert!(check_username("everyone").is_err());
        assert!(check_username("here").is_err());
        assert!(check_username("everyone2").is_ok());
    }

    #[test]
    fn proposals_come_from_the_local_part_and_are_always_valid() {
        assert_eq!(propose_username("Polash@example.com"), "polash");
        assert_eq!(propose_username("mary-jane.o'neil@x.io"), "mary_jane.oneil");
        assert_eq!(propose_username("li"), "li_");
        assert_eq!(propose_username("Ünïcödé"), "ncd");
        assert_eq!(propose_username(""), "___");
        assert_eq!(propose_username(&"x".repeat(50)).len(), 32);
        for p in ["Polash@example.com", "", "Ünïcödé", "a b c", "李雷"] {
            assert!(check_username(&propose_username(p)).is_ok(), "{p}");
        }
        // Reserved names are proposed as they are; the server adds a number.
        assert_eq!(propose_username("admin@example.com"), "admin");
    }

    #[test]
    fn suffixes_keep_within_the_limit() {
        assert_eq!(with_suffix("polash", 2), "polash2");
        let long = "x".repeat(32);
        let s = with_suffix(&long, 123);
        assert_eq!(s.len(), 32);
        assert!(s.ends_with("123"));
        assert!(check_username(&s).is_ok());
    }

    #[test]
    fn shapes_are_stable() {
        let signed_in = SignedIn {
            schema: SCHEMA_VERSION,
            session_token: "t".into(),
            session_id: "s".into(),
            device_id: "d".into(),
            principal: Principal {
                id: "p".into(),
                username: "polash".into(),
                username_confirmed: false,
                display_name: "Polash".into(),
            },
            created: true,
        };
        let json = serde_json::to_value(&signed_in).unwrap();
        assert_eq!(json["principal"]["username_confirmed"], false);
        let error: ApiError =
            serde_json::from_str(r#"{"code":"username_taken","message":"Taken."}"#).unwrap();
        assert_eq!(error.code, ErrorCode::UsernameTaken);
        let device: DeviceInfo =
            serde_json::from_str(r#"{"name":"Mac","platform":"macos","app_version":"0.1.0"}"#)
                .unwrap();
        assert_eq!((device.platform, device.device_id), (Platform::Macos, None));
    }

    #[test]
    fn session_payloads_round_trip() {
        use sessions::{Message as _, RevokeSession, SessionList, Target};
        let list = SessionList {
            sessions: vec![sessions::Session {
                id: vec![1; 16],
                device_name: "Mac".into(),
                platform: sessions::Platform::Macos.into(),
                is_current: true,
                ..Default::default()
            }],
        };
        let back = SessionList::decode(list.encode_to_vec().as_slice()).unwrap();
        assert_eq!(back, list);
        assert_eq!(back.sessions[0].platform(), sessions::Platform::Macos);
        let all = RevokeSession {
            target: Some(Target::AllOthers(true)),
        };
        assert_eq!(
            RevokeSession::decode(all.encode_to_vec().as_slice()).unwrap(),
            all
        );
        for p in [Platform::Macos, Platform::Windows, Platform::Linux] {
            assert_ne!(
                sessions::Platform::from_db(p.as_str()),
                sessions::Platform::Other
            );
        }
        assert_eq!(sessions::Platform::from_db("macos").label(), "macOS");
    }
}
