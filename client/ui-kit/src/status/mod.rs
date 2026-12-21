//! Status and feedback (docs/04 §9.8, K19): banners and the connection banner, toned panels
//! (callouts), empty states, inline and screen errors, skeletons, the spinner, the progress
//! bar, the live line, and the screen-state frame that draws any screen's seven states.
//!
//! **What screen readers hear** (§10.3, §11.3):
//!
//! | Component | Role | Read out |
//! |---|---|---|
//! | [`Banner`] | `Status` (`Alert` for danger), named by its message | when it appears: politely, assertively for danger |
//! | [`ConnectionBanner`] | `Status`, named by its message | politely |
//! | [`Callout`] | `Note`, named by its text | no: it is content |
//! | [`EmptyState`] | its headline a `Heading`, its sentence a `Label` | no |
//! | [`InlineError`] | its line an `Alert`; "Try again" a button | assertively |
//! | [`ScreenError`] | `Alert` named by its headline, its sentence the description; permission denied a `Status` | assertively; permission denied politely |
//! | [`Skeleton`] | a `Group` named for what is loading, marked busy; its blocks aren't in the tree | no |
//! | [`Spinner`] | `ProgressIndicator` named by its label | politely, once it shows |
//! | [`ProgressBar`] | `ProgressIndicator` named by its label, its value a percentage (0–100) | no |
//! | [`LiveLine`] | `Status`, named by its text | politely, in every tone |
//!
//! Live regions go through the press core's one accessibility slot ([`crate::press::live`]),
//! and so does the skeleton's busy mark ([`crate::press::busy_region`]); nothing here touches
//! the slot itself (T1's rule 6).
//!
//! **Motion**: the connection banner grows and its text fades on K4's samplers (§7.3 row 14,
//! [`BannerMotion`]); content replacing a skeleton fades in once (row 20, [`ScreenFrame`]);
//! a progress bar's fill follows its value on `spring-snug` (row 46); the skeleton pulses and
//! the spinner turns as SVG timed transformations ([`crate::motion::loops`], rows 62–63). Each
//! holds still or jumps under reduce motion as its row says. Skeletons and spinners wait for
//! `delay-pending` before they show, so a fast load never flashes them.
//!
//! **Tones**: banners, toned panels and live lines take a [`Tone`], each drawn in its own
//! colours: a status's `-bg`, `-border`, `-text` and `-solid`; accent's
//! `accent-subtle`, `accent-border`, `accent-text` and `accent-solid`; neutral `bg-sunken` with
//! a `border-subtle` edge, its icon `text-secondary` and a toned panel's bar `text-muted` (the
//! neutral tone's text and solid). Neutral and accent take `info-circle` unless the caller
//! names an icon.

mod action;
mod banner;
mod banner_motion;
mod callout;
mod connection;
mod details;
mod empty;
mod error;
mod frame;
mod live_line;
mod pending;
mod preview;
mod preview_frame;
mod preview_loading;
mod progress;
pub(crate) mod skeleton;
pub(crate) mod skeleton_block;
mod spinner;

use std::sync::Arc;

use gpui::{App, ElementId, FocusHandle, SharedString, Window};

pub use banner::{Banner, banner};
pub use banner_motion::{BannerFrame, BannerMotion};
pub use callout::{Callout, callout};
pub use connection::{
    CANT_CONNECT_MESSAGE, Connection, ConnectionBanner, OFFLINE_MESSAGE, RECONNECTING,
    connection_banner,
};
pub use empty::{EmptyState, Placement, empty_state, inline_empty};
pub use error::{InlineError, ScreenError, inline_error, permission_denied, screen_error};
pub use frame::{OFFLINE, ScreenFrame, ScreenState, screen_frame};
pub use live_line::{LiveLine, live_line};
pub use progress::{ProgressBar, progress_bar};
pub use skeleton::{Skeleton, SkeletonShape, skeleton};
pub use spinner::{Spinner, spinner};

use crate::Theme;
use crate::icon::{Icon, IconColor};
use crate::press::Politeness;
use crate::theme::{Tone, ToneColors};

/// How a banner in `tone` is read out when it appears: assertively for danger (an error,
/// §10.3), politely otherwise. A live line is always polite (§9.8 *Live line*).
#[must_use]
pub const fn politeness(tone: Tone) -> Politeness {
    match tone {
        Tone::Danger => Politeness::Assertive,
        _ => Politeness::Polite,
    }
}

/// A banner's or toned panel's colours in `tone` (§9.8): its fill, its edge or rule, its icon
/// and its bar. Neutral is `bg-sunken` with a `border-subtle` edge (§9.8 *Banner*), keeping
/// the neutral tone's text (`text-secondary`) and solid (`text-muted`); the others are the
/// theme's own sets.
fn surface(tone: Tone, theme: &Theme) -> ToneColors {
    let set = *theme.tone(tone);
    match tone {
        Tone::Neutral => ToneColors {
            bg: theme.colors.bg_sunken,
            border: theme.colors.border_subtle,
            ..set
        },
        _ => set,
    }
}

/// A status's icon when the caller names none (§9.8 *Banner*, *Toned panel*, *Live line*).
const fn tone_icon(tone: Tone) -> Icon {
    match tone {
        Tone::Success => Icon::CircleCheck,
        Tone::Warning => Icon::AlertTriangle,
        Tone::Danger => Icon::AlertCircle,
        _ => Icon::InfoCircle,
    }
}

/// A tone's `-text` colour, for its icon and a live line's words (neutral: `text-secondary`,
/// accent: `accent-text`).
const fn tone_colour(tone: Tone) -> IconColor {
    match tone {
        Tone::Neutral => IconColor::Secondary,
        Tone::Accent => IconColor::Accent,
        Tone::Success => IconColor::Success,
        Tone::Warning => IconColor::Warning,
        Tone::Danger => IconColor::Danger,
        Tone::Info => IconColor::Info,
    }
}

/// The element id `name` under `id`, unique per component instance.
fn child_id(id: &ElementId, name: &'static str) -> ElementId {
    ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static(name))
}

/// A Tab stop kept across frames under `id`'s `name`, for a button the component builds itself
/// ("Try again", "Details", "Reconnect now") when its caller gives none.
fn kept_focus(
    id: &ElementId,
    name: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> FocusHandle {
    window
        .use_keyed_state(child_id(id, name), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn errors_are_read_out_at_once_and_the_rest_politely() {
        assert_eq!(politeness(Tone::Danger), Politeness::Assertive);
        for tone in [
            Tone::Neutral,
            Tone::Accent,
            Tone::Success,
            Tone::Warning,
            Tone::Info,
        ] {
            assert_eq!(politeness(tone), Politeness::Polite, "{tone:?}");
        }
    }

    #[test]
    fn each_tone_has_its_icon_and_colour() {
        assert_eq!(tone_icon(Tone::Success), Icon::CircleCheck);
        assert_eq!(tone_icon(Tone::Warning), Icon::AlertTriangle);
        assert_eq!(tone_icon(Tone::Danger), Icon::AlertCircle);
        assert_eq!(tone_icon(Tone::Neutral), Icon::InfoCircle);
        assert_eq!(tone_icon(Tone::Accent), Icon::InfoCircle);
        assert_eq!(tone_colour(Tone::Accent), IconColor::Accent);
        assert_eq!(tone_colour(Tone::Neutral), IconColor::Secondary);
        assert_eq!(tone_colour(Tone::Info), IconColor::Info);
    }

    #[test]
    fn neutral_surfaces_are_sunken_and_the_rest_keep_their_sets() {
        let theme = Theme::new(Identity::Matsuri, Variant::Light, Density::Comfortable, 1.0);
        let neutral = surface(Tone::Neutral, &theme);
        assert_eq!(neutral.bg, theme.colors.bg_sunken);
        assert_eq!(neutral.border, theme.colors.border_subtle);
        assert_eq!(neutral.text, theme.colors.text_secondary);
        assert_eq!(neutral.solid, theme.colors.text_muted);
        let accent = surface(Tone::Accent, &theme);
        assert_eq!(accent.bg, theme.colors.accent_subtle);
        assert_eq!(accent.border, theme.colors.accent_border);
        assert_eq!(accent.text, theme.colors.accent_text);
        assert_eq!(accent.solid, theme.colors.accent_solid);
        assert_eq!(surface(Tone::Info, &theme), *theme.tone(Tone::Info));
    }
}
