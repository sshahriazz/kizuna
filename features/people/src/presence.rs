//! Your presence and status ([`Me`]) and the presence picker: the items of
//! your menu (your avatar on the rail). Online, Away, Do not disturb (for a
//! while, from a submenu) and Appear offline, the current one checked; and
//! your status, to set, edit or clear.

use gpui::{App, Global, SharedString};
use kizuna_client_core::mock;
use kizuna_ui_kit::menu::MenuItem;

use crate::status::ClearAfter;
use crate::{NOW, clock};

/// Your custom status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MyStatus {
    pub emoji: SharedString,
    pub text: SharedString,
    pub clear: ClearAfter,
}

/// You: what you picked in the presence picker and the status editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Me {
    pub presence: mock::Presence,
    /// Do not disturb ends then ("11:50", "tomorrow"); `None`: until you
    /// turn it off.
    pub dnd_until: Option<SharedString>,
    pub status: Option<MyStatus>,
}

impl Global for Me {}

impl Default for Me {
    /// As the mock data has you: online, heads down until 17:00.
    fn default() -> Self {
        let person = mock::person_by_id(mock::ME);
        Self {
            presence: person.presence,
            dnd_until: None,
            status: person.status.map(|s| MyStatus {
                emoji: s.emoji.into(),
                text: s.text.into(),
                clear: ClearAfter::Minutes(17 * 60 - NOW),
            }),
        }
    }
}

/// Starts you as the mock data has you.
pub fn init(cx: &mut App) {
    cx.set_global(Me::default());
}

/// You, now.
#[must_use]
pub fn me(cx: &App) -> Me {
    cx.try_global::<Me>().cloned().unwrap_or_default()
}

fn update(cx: &mut App, f: impl FnOnce(&mut Me)) {
    let mut me = me(cx);
    f(&mut me);
    cx.set_global(me);
    cx.refresh_windows();
}

/// The presence picker: your menu's items, before "Sign out".
#[must_use]
pub fn presence_items(cx: &App) -> Vec<MenuItem> {
    let me = me(cx);
    let status = match &me.status {
        Some(s) => MenuItem::new("status", "Edit status…")
            .detail(format!("{} {}", s.emoji, s.text))
            .group("Status"),
        None => MenuItem::new("status", "Set a status…").group("Status"),
    };
    let mut items = vec![status];
    if me.status.is_some() {
        items.push(MenuItem::new("clear-status", "Clear status").group("Status"));
    }
    let on = |p| me.presence == p;
    let dnd = MenuItem::new("presence:dnd", "Do not disturb")
        .group("Presence")
        .checked(on(mock::Presence::DoNotDisturb))
        .submenu(vec![
            MenuItem::new("dnd:30", "For 30 minutes"),
            MenuItem::new("dnd:60", "For 1 hour"),
            MenuItem::new("dnd:tomorrow", "Until tomorrow"),
            MenuItem::new("dnd:off", "Until I turn it off"),
            MenuItem::new("dnd:schedule", "Schedule…").group("Every week"),
        ]);
    let dnd = match (&me.dnd_until, on(mock::Presence::DoNotDisturb)) {
        (Some(until), true) => dnd.detail(format!("Until {until}")),
        _ => dnd.detail("Notifications are paused"),
    };
    items.extend([
        MenuItem::new("presence:online", "Online")
            .group("Presence")
            .checked(on(mock::Presence::Online)),
        MenuItem::new("presence:idle", "Away")
            .group("Presence")
            .checked(on(mock::Presence::Idle)),
        dnd,
        MenuItem::new("presence:offline", "Appear offline")
            .detail("You can still use the app")
            .group("Presence")
            .checked(on(mock::Presence::Offline)),
        MenuItem::new("profile", "View profile").group("You"),
    ]);
    items
}

/// What a pick in your menu asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// Presence or status changed; nothing else to do.
    Done,
    /// Open the status editor.
    EditStatus,
    /// Show your full profile.
    Profile,
    /// Not a presence picker item (the shell's own).
    Other,
}

/// Applies a pick from [`presence_items`].
pub fn pick(id: &str, cx: &mut App) -> Picked {
    let presence = |p: mock::Presence, until: Option<String>| {
        move |me: &mut Me| {
            me.presence = p;
            me.dnd_until = until.map(Into::into);
        }
    };
    match id {
        "status" => return Picked::EditStatus,
        "profile" => return Picked::Profile,
        "clear-status" => update(cx, |me| me.status = None),
        "presence:online" => update(cx, presence(mock::Presence::Online, None)),
        "presence:idle" => update(cx, presence(mock::Presence::Idle, None)),
        "presence:offline" => update(cx, presence(mock::Presence::Offline, None)),
        "presence:dnd" | "dnd:off" => update(cx, presence(mock::Presence::DoNotDisturb, None)),
        "dnd:30" => update(
            cx,
            presence(mock::Presence::DoNotDisturb, Some(clock(NOW as i32 + 30))),
        ),
        "dnd:60" => update(
            cx,
            presence(mock::Presence::DoNotDisturb, Some(clock(NOW as i32 + 60))),
        ),
        "dnd:tomorrow" => update(
            cx,
            presence(mock::Presence::DoNotDisturb, Some("tomorrow".into())),
        ),
        _ => return Picked::Other,
    }
    Picked::Done
}

/// Sets (or, with `None`, clears) your status.
pub fn set_status(status: Option<MyStatus>, cx: &mut App) {
    update(cx, |me| me.status = status);
}
