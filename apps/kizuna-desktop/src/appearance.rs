//! The appearance switch in the app menu (docs/04 §0, Preferences): the identity (Matsuri,
//! Washi, Sumi) and light, dark or the system's, until Settings → Appearance (task S17) takes
//! over. This file is the one place outside Settings and the Gallery allowed to name the
//! identity (`xtask/src/boundaries/v2.rs`, `IDENTITY_SCREENS`); S17 moves it there.
//!
//! - **On this device:** what was last chosen is kept in the app's state folder
//!   ([`Prefs::app`], `appearance.json`), so the window opens in it before the server answers.
//! - **Synced:** signed in to a server, a choice goes to the person's preferences
//!   (`identity.update_preferences`, one field at a time), and the server's preferences, once
//!   loaded, win: what was chosen on another device shows here too.
//! - **A refused change** keeps showing here (it was applied at once) and is reported as C17
//!   says ([`failure`]): the main view shows it with Retry when trying again can work. It is
//!   the signed-in person's: signing out, or someone else signing in, forgets it.

use gpui::{App, Global, Menu, MenuItem, Subscription, actions};
use kizuna_client_core::backend::preferences::{
    Contrast as WireContrast, Density as WireDensity, Identity as WireIdentity, Mode as WireMode,
};
use kizuna_session::{
    BackendError, CommandId, Preferences as Synced, PreferencesPatch, Prefs, SessionEvent,
};
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity};
use serde::{Deserialize, Serialize};

use crate::failure::Failure;

actions!(
    appearance,
    [
        /// Show the Matsuri identity.
        UseMatsuri,
        /// Show the Washi identity.
        UseWashi,
        /// Show the Sumi identity.
        UseSumi,
        /// Light or dark as the system is.
        FollowSystem,
        /// Always light.
        UseLight,
        /// Always dark.
        UseDark,
    ]
);

/// The file in the app's state folder.
const FILE: &str = "appearance";

/// What this device keeps: ids, so a file from another build never breaks the window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    identity: Option<String>,
    mode: Option<String>,
    contrast: Option<String>,
    density: Option<String>,
}

/// What can be chosen in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Identity(Identity),
    Mode(Mode),
}

/// The switch's state, app-wide.
struct Appearance {
    prefs: Option<Prefs>,
    /// Who is signed in (their id): the changes below are theirs.
    person: Option<String>,
    /// The change on its way to the server, and the command carrying it.
    pending: Option<(CommandId, PreferencesPatch)>,
    /// The last change the server refused, and how that shows.
    refused: Option<(PreferencesPatch, Failure)>,
    _session: Option<Subscription>,
}

impl Global for Appearance {}

/// What this device last chose (the kit's defaults if nothing was kept). Read before the
/// first window opens.
#[must_use]
pub fn saved(prefs: Option<&Prefs>) -> Preferences {
    prefs
        .and_then(|p| p.load::<Saved>(FILE))
        .map_or_else(Preferences::default, |s| from_saved(&s))
}

/// Binds the menu's actions and follows the person's synced preferences; then
/// [`crate::menus::refresh`] shows the menu.
pub fn install(prefs: Option<Prefs>, cx: &mut App) {
    let session = kizuna_session::session(cx).map(|session| {
        cx.subscribe(&session, |session, event: &SessionEvent, cx| match event {
            SessionEvent::Preferences => {
                let shown = {
                    let synced = session.read(cx).settings();
                    synced.loaded().then(|| from_synced(synced.preferences()))
                };
                if let Some(shown) = shown {
                    apply(shown, cx);
                }
            }
            SessionEvent::Reply(id, answer) => answered(*id, answer.as_ref().err(), cx),
            SessionEvent::Account | SessionEvent::SignedOut(_) => {
                let person = person_of(&session, cx);
                someone_else(person, cx);
            }
            _ => {}
        })
    });
    let person = kizuna_session::session(cx).and_then(|s| person_of(&s, cx));
    cx.set_global(Appearance {
        prefs,
        person,
        pending: None,
        refused: None,
        _session: session,
    });
    cx.on_action(|_: &UseMatsuri, cx| choose(Choice::Identity(Identity::Matsuri), cx));
    cx.on_action(|_: &UseWashi, cx| choose(Choice::Identity(Identity::Washi), cx));
    cx.on_action(|_: &UseSumi, cx| choose(Choice::Identity(Identity::Sumi), cx));
    cx.on_action(|_: &FollowSystem, cx| choose(Choice::Mode(Mode::System), cx));
    cx.on_action(|_: &UseLight, cx| choose(Choice::Mode(Mode::Light), cx));
    cx.on_action(|_: &UseDark, cx| choose(Choice::Mode(Mode::Dark), cx));
}

/// The menu's "Appearance" submenu, the current choices checked.
#[must_use]
pub fn menu(cx: &App) -> MenuItem {
    let shown = theme::preferences(cx);
    let identity = shown.identity.unwrap_or_default();
    let identities = [
        (
            Identity::Matsuri,
            MenuItem::action(Identity::Matsuri.name(), UseMatsuri),
        ),
        (
            Identity::Washi,
            MenuItem::action(Identity::Washi.name(), UseWashi),
        ),
        (
            Identity::Sumi,
            MenuItem::action(Identity::Sumi.name(), UseSumi),
        ),
    ]
    .map(|(i, item)| item.checked(i == identity));
    let modes = [
        (Mode::System, MenuItem::action("System", FollowSystem)),
        (Mode::Light, MenuItem::action("Light", UseLight)),
        (Mode::Dark, MenuItem::action("Dark", UseDark)),
    ]
    .map(|(m, item)| item.checked(m == shown.mode));
    let items = identities
        .into_iter()
        .chain([MenuItem::separator()])
        .chain(modes);
    MenuItem::submenu(Menu::new("Appearance").items(items))
}

/// The last change the server refused, if it still stands.
#[must_use]
pub fn failure(cx: &App) -> Option<Failure> {
    let state = cx.try_global::<Appearance>()?;
    state.refused.as_ref().map(|(_, failure)| failure.clone())
}

/// Retry: sends the refused change again.
pub fn retry(cx: &mut App) {
    let Some(patch) = cx
        .try_global::<Appearance>()
        .and_then(|s| s.refused.as_ref().map(|(patch, _)| patch.clone()))
    else {
        return;
    };
    send(patch, cx);
}

/// Who `session` is signed in as (their id), if anyone.
fn person_of(session: &gpui::Entity<kizuna_session::Session>, cx: &App) -> Option<String> {
    session
        .read(cx)
        .account()
        .map(|account| account.principal.id.clone())
}

/// Who is signed in changed to `person` (or nobody): the last person's change on its way
/// and the one the server refused are theirs, so they go (the menu's checks stay: they are
/// this device's, until the new person's preferences load).
fn someone_else(person: Option<String>, cx: &mut App) {
    let Some(state) = cx.try_global::<Appearance>() else {
        return;
    };
    if state.person == person {
        return;
    }
    let state = cx.global_mut::<Appearance>();
    state.person = person;
    state.pending = None;
    state.refused = None;
    cx.refresh_windows();
}

/// Shows `choice` at once, keeps it here, and sends it to the server when signed in.
fn choose(choice: Choice, cx: &mut App) {
    let mut shown = theme::preferences(cx);
    let mut set = Synced::default();
    match choice {
        Choice::Identity(identity) => {
            shown.identity = Some(identity);
            set.0.identity = Some(i32::from(wire_identity(identity)));
        }
        Choice::Mode(mode) => {
            shown.mode = mode;
            set.0.mode = Some(i32::from(wire_mode(mode)));
        }
    }
    apply(shown, cx);
    send(
        PreferencesPatch {
            set,
            reset_keybindings: Vec::new(),
        },
        cx,
    );
}

/// Shows `shown`, keeps it on this device and updates the menu's checks.
fn apply(shown: Preferences, cx: &mut App) {
    if theme::preferences(cx) != shown {
        theme::set_preferences(shown, cx);
    }
    let prefs = cx.try_global::<Appearance>().and_then(|s| s.prefs.clone());
    if let Some(prefs) = prefs
        && let Err(err) = prefs.save(FILE, &to_saved(shown))
    {
        log::warn!("keeping the appearance on this device: {err}");
    }
    crate::menus::refresh(cx);
}

/// Sends `patch` when a live session is signed in (the simulation keeps it here only).
fn send(patch: PreferencesPatch, cx: &mut App) {
    let Some(session) = kizuna_session::session(cx).filter(|_| cx.has_global::<Appearance>())
    else {
        return;
    };
    let signed_in = {
        let s = session.read(cx);
        s.is_live() && s.account().is_some()
    };
    if !signed_in {
        return;
    }
    let sent = session.update(cx, |s, cx| s.update_preferences(patch.clone(), cx));
    let now = cx.background_executor().now();
    let state = cx.global_mut::<Appearance>();
    match sent {
        Ok(Some(id)) => {
            state.pending = Some((id, patch));
            state.refused = None;
        }
        Ok(None) => state.refused = None,
        Err(refusal) => {
            let error = BackendError::Refused(refusal);
            state.refused = Some((patch, Failure::of(&error, now)));
        }
    }
    cx.refresh_windows();
}

/// The server answered command `id`: `error` if it refused.
fn answered(id: CommandId, error: Option<&BackendError>, cx: &mut App) {
    let Some(state) = cx.try_global::<Appearance>() else {
        return;
    };
    if state
        .pending
        .as_ref()
        .is_none_or(|(pending, _)| *pending != id)
    {
        return;
    }
    let now = cx.background_executor().now();
    let state = cx.global_mut::<Appearance>();
    let patch = state.pending.take().map(|(_, patch)| patch);
    state.refused = error
        .zip(patch)
        .map(|(e, patch)| (patch, Failure::of(e, now)));
    cx.refresh_windows();
}

fn wire_identity(identity: Identity) -> WireIdentity {
    match identity {
        Identity::Matsuri => WireIdentity::Matsuri,
        Identity::Washi => WireIdentity::Washi,
        Identity::Sumi => WireIdentity::Sumi,
    }
}

fn wire_mode(mode: Mode) -> WireMode {
    match mode {
        Mode::System => WireMode::System,
        Mode::Light => WireMode::Light,
        Mode::Dark => WireMode::Dark,
    }
}

/// The person's synced preferences as the kit shows them (a field not set: the default).
fn from_synced(synced: &Synced) -> Preferences {
    let identity = synced.identity.and_then(|i| WireIdentity::try_from(i).ok());
    let mode = synced.mode.and_then(|m| WireMode::try_from(m).ok());
    let contrast = synced.contrast.and_then(|c| WireContrast::try_from(c).ok());
    let density = synced.density.and_then(|d| WireDensity::try_from(d).ok());
    Preferences {
        identity: match identity {
            Some(WireIdentity::Matsuri) => Some(Identity::Matsuri),
            Some(WireIdentity::Washi) => Some(Identity::Washi),
            Some(WireIdentity::Sumi) => Some(Identity::Sumi),
            Some(WireIdentity::Unspecified) | None => None,
        },
        mode: match mode {
            Some(WireMode::Light) => Mode::Light,
            Some(WireMode::Dark) => Mode::Dark,
            Some(WireMode::System | WireMode::Unspecified) | None => Mode::System,
        },
        contrast: match contrast {
            Some(WireContrast::Standard) => Contrast::Standard,
            Some(WireContrast::High) => Contrast::High,
            Some(WireContrast::System | WireContrast::Unspecified) | None => Contrast::System,
        },
        density: match density {
            Some(WireDensity::Compact) => Density::Compact,
            Some(WireDensity::Comfortable | WireDensity::Unspecified) | None => {
                Density::Comfortable
            }
        },
    }
}

const MODES: [(Mode, &str); 3] = [
    (Mode::System, "system"),
    (Mode::Light, "light"),
    (Mode::Dark, "dark"),
];
const CONTRASTS: [(Contrast, &str); 3] = [
    (Contrast::System, "system"),
    (Contrast::Standard, "standard"),
    (Contrast::High, "high"),
];

fn to_saved(shown: Preferences) -> Saved {
    Saved {
        identity: shown.identity.map(|i| i.id().to_owned()),
        mode: id_in(&MODES, shown.mode),
        contrast: id_in(&CONTRASTS, shown.contrast),
        density: Some(shown.density.id().to_owned()),
    }
}

fn from_saved(saved: &Saved) -> Preferences {
    Preferences {
        identity: saved.identity.as_deref().and_then(Identity::from_id),
        mode: find_in(&MODES, saved.mode.as_deref()),
        contrast: find_in(&CONTRASTS, saved.contrast.as_deref()),
        density: Density::ALL
            .into_iter()
            .find(|d| Some(d.id()) == saved.density.as_deref())
            .unwrap_or_default(),
    }
}

/// `value`'s id in `list`.
fn id_in<T: PartialEq>(list: &[(T, &'static str)], value: T) -> Option<String> {
    list.iter()
        .find(|(v, _)| *v == value)
        .map(|(_, id)| (*id).to_owned())
}

/// The value with `id` in `list`, else the default.
fn find_in<T: Copy + Default>(list: &[(T, &str)], id: Option<&str>) -> T {
    list.iter()
        .find(|(_, i)| Some(*i) == id)
        .map_or_else(T::default, |(v, _)| *v)
}

#[cfg(test)]
mod tests;
