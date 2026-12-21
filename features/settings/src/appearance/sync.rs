//! The person's preferences on this device and on their account (docs/04 §0 *Preferences*,
//! §11.1, §11.2; slice 3.6), app-wide: what Settings → Appearance, Accessibility and
//! Keybindings change, applied at once and kept.
//!
//! - **On this device:** the appearance last shown (identity, mode, contrast, density) is kept
//!   in the app's state folder ([`Prefs::app`], `appearance.json`), so the window opens in it
//!   before the server answers ([`saved`]).
//! - **Synced:** signed in to a server, a change goes to the person's preferences
//!   (`identity.update_preferences`, one field at a time), and the server's preferences, once
//!   loaded, win: the appearance, the text size, reduce motion, underline links, always show
//!   focus rings and the rebound shortcuts chosen on another device show here too
//!   ([`install`]).
//! - **A refused change** keeps showing here (it was applied at once) and is reported as C17
//!   says ([`refused`]): the main pane shows it with Retry when trying again can work
//!   ([`retry`]). It is the signed-in person's: signing out, or someone else signing in,
//!   forgets it.
//!
//! Moved here from the app's appearance menu (S1) by S17: the identity is named only in
//! Settings, the token layer and the Gallery (`xtask/src/boundaries/v2.rs`).

use std::time::Instant;

use gpui::{App, Entity, Global, Subscription};
use kizuna_client_core::backend::preferences::{
    Contrast as WireContrast, Density as WireDensity, Identity as WireIdentity, Mode as WireMode,
};
use kizuna_client_view::settings::{accessibility as a11y_changes, appearance as changes};
use kizuna_session::{
    BackendError, CommandId, Preferences as Synced, PreferencesPatch, Prefs, Session, SessionEvent,
};
use kizuna_ui_kit::shortcuts::actions::{TextBigger, TextReset, TextSmaller};
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity};
use kizuna_ui_kit::{a11y, shortcuts};
use serde::{Deserialize, Serialize};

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

/// One change a settings page makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Identity(Identity),
    Mode(Mode),
    Contrast(Contrast),
    Density(Density),
    /// The text size, in percent (90 to 130).
    TextSize(u32),
    /// The text size back to the default (⌘0): the OS size where it has one for apps.
    DefaultTextSize,
    ReduceMotion(bool),
    Announce(bool),
    /// Every link underlined, not only links in running text.
    UnderlineLinks(bool),
    /// Focus rings after a click too.
    FocusRings(bool),
    /// Shortcut `id` was rebound to `keys` here (the kit's registry has it already).
    Keys {
        id: String,
        keys: String,
    },
    /// Shortcuts put back to their defaults here.
    ResetKeys(Vec<String>),
}

/// The preferences' state, app-wide.
struct State {
    prefs: Option<Prefs>,
    /// Who is signed in (their id): the changes below are theirs.
    person: Option<String>,
    /// The change on its way to the server, and the command carrying it.
    pending: Option<(CommandId, PreferencesPatch)>,
    /// The last change the server refused, why, and when the answer came (the executor's
    /// clock).
    refused: Option<(PreferencesPatch, BackendError, Instant)>,
    /// The text size the server's preferences last said (`Some(None)`: the default), once
    /// heard: a preferences event that doesn't change it leaves this device's (⌘+ and ⌘−
    /// send theirs) alone.
    synced_text: Option<Option<u32>>,
    _session: Option<Subscription>,
}

impl Global for State {}

/// What this device last chose (the kit's defaults if nothing was kept). Read before the
/// first window opens.
#[must_use]
pub fn saved(prefs: Option<&Prefs>) -> Preferences {
    prefs
        .and_then(|p| p.load::<Saved>(FILE))
        .map_or_else(Preferences::default, |s| from_saved(&s))
}

/// Follows the person's synced preferences and keeps what this device shows; call once, after
/// the session starts.
pub fn install(prefs: Option<Prefs>, cx: &mut App) {
    let session = kizuna_session::session(cx).map(|session| {
        cx.subscribe(&session, |session, event: &SessionEvent, cx| match event {
            SessionEvent::Preferences => {
                let synced = {
                    let settings = session.read(cx).settings();
                    settings.loaded().then(|| settings.preferences().clone())
                };
                if let Some(synced) = synced {
                    apply_synced(&synced, cx);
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
    cx.set_global(State {
        prefs,
        person,
        pending: None,
        refused: None,
        synced_text: None,
        _session: session,
    });
}

/// Applies `change` here at once, keeps it on this device, and sends it to the server when
/// signed in.
pub fn change(change: Change, cx: &mut App) {
    let mut shown = theme::preferences(cx);
    let patch = match change {
        Change::Identity(identity) => {
            shown.identity = Some(identity);
            changes::set_identity(wire_identity(identity))
        }
        Change::Mode(mode) => {
            shown.mode = mode;
            changes::set_mode(wire_mode(mode))
        }
        Change::Contrast(contrast) => {
            shown.contrast = contrast;
            changes::set_contrast(wire_contrast(contrast))
        }
        Change::Density(density) => {
            shown.density = density;
            changes::set_density(wire_density(density))
        }
        Change::TextSize(percent) => {
            a11y::set_text_scale(Some(percent_scale(percent)), cx);
            changes::set_text_size(percent)
        }
        Change::DefaultTextSize => {
            a11y::set_text_scale(None, cx);
            changes::default_text_size()
        }
        Change::ReduceMotion(on) => {
            a11y::set_reduce_motion(on, cx);
            a11y_changes::set_reduce_motion(on)
        }
        Change::Announce(on) => a11y_changes::set_announce(on),
        Change::UnderlineLinks(on) => {
            a11y::set_underline_links(on, cx);
            a11y_changes::set_underline_links(on)
        }
        Change::FocusRings(on) => {
            a11y::set_focus_rings(on, cx);
            a11y_changes::set_focus_rings(on)
        }
        Change::Keys { id, keys } => changes::set_keys(&id, &keys),
        Change::ResetKeys(ids) => changes::reset_keys(ids),
    };
    show(shown, cx);
    send(patch, cx);
}

/// The last change the server refused, why and when the answer came, if it still stands.
#[must_use]
pub fn refused(cx: &App) -> Option<(BackendError, Instant)> {
    let state = cx.try_global::<State>()?;
    state
        .refused
        .as_ref()
        .map(|(_, error, at)| (error.clone(), *at))
}

/// Retry: sends the refused change again.
pub fn retry(cx: &mut App) {
    let Some(patch) = cx
        .try_global::<State>()
        .and_then(|s| s.refused.as_ref().map(|(patch, ..)| patch.clone()))
    else {
        return;
    };
    send(patch, cx);
}

/// Who `session` is signed in as (their id), if anyone.
fn person_of(session: &Entity<Session>, cx: &App) -> Option<String> {
    session
        .read(cx)
        .account()
        .map(|account| account.principal.id.clone())
}

/// Who is signed in changed to `person` (or nobody): the last person's change on its way,
/// the one the server refused and their shortcuts are theirs, so they go (what shows stays:
/// it is this device's, until the new person's preferences load).
fn someone_else(person: Option<String>, cx: &mut App) {
    let Some(state) = cx.try_global::<State>() else {
        return;
    };
    if state.person == person {
        return;
    }
    let state = cx.global_mut::<State>();
    state.person = person;
    state.pending = None;
    state.refused = None;
    state.synced_text = None;
    shortcuts::replace(cx, []);
    cx.refresh_windows();
}

/// The server's preferences, loaded or changed: they show here. The text size only when the
/// server's changed (a step taken here and not sent yet stays); the shortcuts as a whole set
/// (one reset or swapped on another device is reset or swapped here).
fn apply_synced(synced: &Synced, cx: &mut App) {
    show(from_synced(synced), cx);
    let text = synced.text_size_percent;
    let last = cx.try_global::<State>().and_then(|s| s.synced_text);
    if Some(text) != last {
        match text {
            Some(percent) => a11y::set_text_scale(Some(percent_scale(percent)), cx),
            // Put back to the default on another device (⌘0 there): the default here too.
            None if last.flatten().is_some() => a11y::set_text_scale(None, cx),
            None => {}
        }
        if cx.has_global::<State>() {
            cx.global_mut::<State>().synced_text = Some(text);
        }
    }
    a11y::set_reduce_motion(synced.reduce_motion.unwrap_or(false), cx);
    a11y::set_underline_links(a11y_changes::underline_links(synced), cx);
    a11y::set_focus_rings(a11y_changes::focus_rings(synced), cx);
    let keys = synced
        .keybindings
        .iter()
        .map(|(id, keys)| (id.as_str(), keys.as_str()));
    for (id, error) in shortcuts::replace(cx, keys) {
        log::warn!("a synced shortcut ({id}) couldn't be bound here: {error}");
    }
}

/// ⌘+ and ⌘− (the kit's text size steps) and ⌘0 (back to the default: the OS size where it
/// has one for apps), sent to the person's preferences, so every device follows.
pub(crate) fn follow_text_size(cx: &mut App) {
    cx.on_action(|_: &TextBigger, cx: &mut App| step_text(1, cx));
    cx.on_action(|_: &TextSmaller, cx: &mut App| step_text(-1, cx));
    cx.on_action(|_: &TextReset, cx: &mut App| change(Change::DefaultTextSize, cx));
}

/// One text size step, sent.
fn step_text(steps: i8, cx: &mut App) {
    a11y::step_text_scale(steps, cx);
    change(
        Change::TextSize(scale_percent(a11y::prefs(cx).text_scale())),
        cx,
    );
}

/// Shows `shown` and keeps it on this device.
fn show(shown: Preferences, cx: &mut App) {
    if theme::preferences(cx) != shown {
        theme::set_preferences(shown, cx);
    }
    let prefs = cx.try_global::<State>().and_then(|s| s.prefs.clone());
    if let Some(prefs) = prefs
        && let Err(err) = prefs.save(FILE, &to_saved(shown))
    {
        log::warn!("keeping the appearance on this device: {err}");
    }
}

/// Sends `patch` when a live session is signed in (the simulation keeps it here only).
fn send(patch: PreferencesPatch, cx: &mut App) {
    let Some(session) = kizuna_session::session(cx).filter(|_| cx.has_global::<State>()) else {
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
    let state = cx.global_mut::<State>();
    match sent {
        Ok(Some(id)) => {
            state.pending = Some((id, patch));
            state.refused = None;
        }
        Ok(None) => state.refused = None,
        Err(refusal) => state.refused = Some((patch, BackendError::Refused(refusal), now)),
    }
    cx.refresh_windows();
}

/// The server answered command `id`: `error` if it refused.
fn answered(id: CommandId, error: Option<&BackendError>, cx: &mut App) {
    let Some(state) = cx.try_global::<State>() else {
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
    let state = cx.global_mut::<State>();
    let patch = state.pending.take().map(|(_, patch)| patch);
    state.refused = error.zip(patch).map(|(e, patch)| (patch, e.clone(), now));
    cx.refresh_windows();
}

/// The kit's text factor in percent.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0.9 to 1.3
fn scale_percent(scale: f32) -> u32 {
    (scale * 100.0).round() as u32
}

/// A text size in percent as the kit's factor.
#[allow(clippy::cast_precision_loss)] // 90 to 130
fn percent_scale(percent: u32) -> f32 {
    percent as f32 / 100.0
}

pub(crate) const fn wire_identity(identity: Identity) -> WireIdentity {
    match identity {
        Identity::Matsuri => WireIdentity::Matsuri,
        Identity::Washi => WireIdentity::Washi,
        Identity::Sumi => WireIdentity::Sumi,
    }
}

const fn wire_mode(mode: Mode) -> WireMode {
    match mode {
        Mode::System => WireMode::System,
        Mode::Light => WireMode::Light,
        Mode::Dark => WireMode::Dark,
    }
}

const fn wire_contrast(contrast: Contrast) -> WireContrast {
    match contrast {
        Contrast::System => WireContrast::System,
        Contrast::Standard => WireContrast::Standard,
        Contrast::High => WireContrast::High,
    }
}

const fn wire_density(density: Density) -> WireDensity {
    match density {
        Density::Comfortable => WireDensity::Comfortable,
        Density::Compact => WireDensity::Compact,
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
