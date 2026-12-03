//! People (slice 1.10, §6.3 "People"):
//!
//! - [`MemberList`]: a channel's members grouped by role, loaded a page at a
//!   time and drawn only where they show (the right panel).
//! - [`ProfileCard`]: the profile popover (a name, a message's author).
//! - [`FullProfile`]: everything about someone (the right panel).
//! - [`StatusEditor`]: your custom status (a dialog's content).
//! - [`presence_items`]: the presence picker (your menu on the rail).
//!
//! Your own presence and status are app state ([`Me`]); everyone else's
//! come from the mock data (`client-core::mock`).

mod card;
mod members;
mod presence;
mod profile;
mod status;

pub use card::{ProfileCard, ProfileEvent};
pub use members::{MemberList, MemberListEvent, PAGE};
pub use presence::{Me, MyStatus, Picked, init, me, pick, presence_items, set_status};
pub use profile::FullProfile;
pub use status::{ClearAfter, PRESETS, StatusEditor, StatusEditorEvent};

use gpui::{App, SharedString};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::Presence;
use kizuna_ui_kit::screen::{Place, ScreenInfo};

/// This crate's parts of the inventory (§6.3 "People").
pub const SCREENS: [ScreenInfo; 5] = [
    ScreenInfo {
        id: "people.members",
        name: "Member list",
        area: "People",
        place: Place::Panel,
        covers: &[
            "Member list",
            "Member list › grouped by role",
            "Member list › lazy",
            "Right panel › members",
        ],
        path: "The members button in a channel's header",
    },
    ScreenInfo {
        id: "people.profile-card",
        name: "Profile popover",
        area: "People",
        place: Place::Overlay,
        covers: &["Profile popover"],
        path: "Enter on a member, or a message's author",
    },
    ScreenInfo {
        id: "people.profile",
        name: "Full profile",
        area: "People",
        place: Place::Panel,
        covers: &["Full profile", "Right panel › profile"],
        path: "\"View full profile\" in the profile popover",
    },
    ScreenInfo {
        id: "people.status",
        name: "Custom status editor",
        area: "People",
        place: Place::Overlay,
        covers: &["Custom status editor"],
        path: "Your avatar on the rail → Set a status",
    },
    ScreenInfo {
        id: "people.presence",
        name: "Presence picker",
        area: "People",
        place: Place::Overlay,
        covers: &["Presence picker"],
        path: "Your avatar on the rail",
    },
];

/// "Now" in the made-up day, in your time zone: 11:20 (as the messages).
pub const NOW: u32 = 11 * 60 + 20;

/// The kit's presence for a mock person's.
#[must_use]
pub fn kit_presence(p: mock::Presence) -> Presence {
    match p {
        mock::Presence::Online => Presence::Online,
        mock::Presence::Idle => Presence::Idle,
        mock::Presence::DoNotDisturb => Presence::DoNotDisturb,
        mock::Presence::Offline => Presence::Offline,
    }
}

/// Someone's presence: yours is what you picked.
#[must_use]
pub fn presence_of(person: &mock::Person, cx: &App) -> Presence {
    if person.id == mock::ME {
        kit_presence(me(cx).presence)
    } else {
        kit_presence(person.presence)
    }
}

/// What a presence is called in menus and profiles.
#[must_use]
pub fn presence_name(p: Presence) -> &'static str {
    match p {
        Presence::Online => "Online",
        Presence::Idle => "Away",
        Presence::DoNotDisturb => "Do not disturb",
        Presence::Offline => "Offline",
    }
}

/// Someone's status as shown: emoji, words and "until …" (yours is what
/// you set).
#[must_use]
pub fn status_of(
    person: &mock::Person,
    cx: &App,
) -> Option<(SharedString, SharedString, Option<String>)> {
    if person.id == mock::ME {
        let me = me(cx);
        let s = me.status.as_ref()?;
        return Some((s.emoji.clone(), s.text.clone(), s.clear.until()));
    }
    person.status.map(|s| {
        (
            s.emoji.into(),
            s.text.into(),
            s.until.map(|u| format!("until {u}")),
        )
    })
}

/// "11:20" from minutes since midnight (wrapping).
#[must_use]
pub fn clock(minutes: i32) -> String {
    let m = minutes.rem_euclid(24 * 60);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// A time zone's offset from UTC in minutes: "Lagos (UTC+1)" → 60,
/// "Bengaluru (UTC+5:30)" → 330, "São Paulo (UTC−3)" → −180.
#[must_use]
pub fn utc_offset(timezone: &str) -> i32 {
    let Some(at) = timezone.find("UTC") else {
        return 0;
    };
    let rest = timezone[at + 3..].trim_end_matches(')');
    let (sign, rest) = match rest.chars().next() {
        Some('+') => (1, &rest[1..]),
        Some('-') => (-1, &rest[1..]),
        Some('−') => (-1, &rest['−'.len_utf8()..]),
        _ => return 0,
    };
    let (h, m) = rest.split_once(':').unwrap_or((rest, "0"));
    sign * (h.parse::<i32>().unwrap_or(0) * 60 + m.parse::<i32>().unwrap_or(0))
}

/// Someone's local time now, and how it compares with yours.
#[must_use]
pub fn local_time(person: &mock::Person) -> (String, String) {
    let mine = utc_offset(mock::person_by_id(mock::ME).timezone);
    let theirs = utc_offset(person.timezone);
    let diff = theirs - mine;
    let time = clock(NOW as i32 + diff);
    let hours = |m: i32| {
        let (h, r) = (m / 60, m % 60);
        let n = if r == 0 {
            h.to_string()
        } else {
            format!("{h}½")
        };
        if h == 1 && r == 0 {
            "1 hour".to_owned()
        } else {
            format!("{n} hours")
        }
    };
    let compared = match diff {
        0 => "same time as you".to_owned(),
        d if d > 0 => format!("{} ahead of you", hours(d)),
        d => format!("{} behind you", hours(-d)),
    };
    (time, compared)
}

#[cfg(test)]
mod tests;
