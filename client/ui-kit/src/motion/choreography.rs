//! The choreography catalogue (docs/04 §7.3) as kit functions: each kit-level row's timing,
//! movement, reduce-motion rule and cost class, built from the theme's tokens. A component
//! asks for its row (`choreography::dialog(&theme.motion)`) and samples a caller-owned
//! [`Presence`](super::Presence), [`Spring`](super::Spring) or
//! [`Transition`](super::Transition) with it.
//!
//! Rows with no animation (hover, press, focus, switches, resizing, theme changes, presence,
//! unread dots, editing: rows 16–19, 24, 31, 36, 39–41, 45, 47, 50, 58, 59, 64) need nothing
//! here: they change in one render. Loops are [`super::loops`], tints [`super::Tint`], icon
//! moments [`super::icon`]; animated emoji are the emoji clock's (K20).

use gpui::Pixels;

use super::policy::reduced_fade;
use super::{Cost, Mover, Reach, SpringToken, Toward, Travel, Unit, change, enter, exit, spring};
use crate::theme::Motion;
use crate::vendored::motion::{
    Curve, PresencePolicy, Reduced, SpringPolicy, Timing, TransitionPolicy,
};

/// An overlay's entrance and exit, and how far it moves while entering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entrance {
    pub presence: PresencePolicy,
    pub travel: Option<Travel>,
}

/// Fades in over `duration`'s in time and out over its exit time, with the reduced fade.
fn fade(m: &Motion, duration: crate::tokens::DurationPair, cost: Cost) -> PresencePolicy {
    let (reduced_enter, reduced_exit) = reduced_fade(m);
    PresencePolicy {
        enter: enter(m, duration),
        exit: exit(m, duration),
        reduced_enter,
        reduced_exit,
        cost,
    }
}

fn travel(m: &Motion, mover: Mover, toward: Toward) -> Option<Travel> {
    match mover.reach(m) {
        Reach::Distance(distance) => Some(Travel { toward, distance }),
        _ => None,
    }
}

fn entrance(presence: PresencePolicy, travel: Option<Travel>) -> Entrance {
    Entrance { presence, travel }
}

/// Row 6–7: the dialog fades in and rises 8 px; both fade out where they are.
#[must_use]
pub fn dialog(m: &Motion) -> Entrance {
    let travel = travel(m, Mover::Dialog, Toward::Up);
    entrance(fade(m, m.duration.medium, Cost::Leaf), travel)
}

/// Rows 3, 5, 6: a scrim fades with its dialog, sheet or pane.
#[must_use]
pub fn scrim(m: &Motion) -> Entrance {
    entrance(fade(m, m.duration.large, Cost::Leaf), None)
}

/// Rows 5–7: a modal's scrim, under `panel` (the dialog's or sheet's row). It fades in on its
/// own time (`duration-large`, row 6) and out with its panel, on the panel's exit and reduced
/// exit (row 7: "both fade out where they are"; row 5: the sheet "fades out with its scrim").
#[must_use]
pub fn modal_scrim(m: &Motion, panel: &Entrance) -> Entrance {
    let mut presence = scrim(m).presence;
    presence.exit = panel.presence.exit;
    presence.reduced_exit = panel.presence.reduced_exit;
    entrance(presence, None)
}

/// Row 8: the quick switcher rises 4 px. Choosing a result closes it at once
/// (`Presence::hide_now`); Esc fades it out in `duration-micro`. Reduced: fade in, close at once.
#[must_use]
pub fn quick_switcher(m: &Motion) -> Entrance {
    let mut presence = fade(m, m.duration.small, Cost::Leaf);
    presence.exit = exit(m, m.duration.micro);
    presence.reduced_exit = Reduced::Instant;
    entrance(presence, travel(m, Mover::QuickSwitcher, Toward::Up))
}

/// Row 9 (and 57, 60 at `duration-small`): a popover moves 4 px away from its anchor, toward
/// where it opens; exits fade where they are.
#[must_use]
pub fn popover(m: &Motion, opens: Toward) -> Entrance {
    entrance(
        fade(m, m.duration.medium, Cost::Leaf),
        travel(m, Mover::Overlay, opens),
    )
}

/// Row 60: the skin tone selector, a popover at `duration-small`.
#[must_use]
pub fn skin_tones(m: &Motion, opens: Toward) -> Entrance {
    entrance(
        fade(m, m.duration.small, Cost::Leaf),
        travel(m, Mover::Overlay, opens),
    )
}

/// Row 10: a menu moves 4 px from its anchor side (`submenu`: fade only). Choosing an item
/// closes it at once (`Presence::hide_now`); Esc or clicking away fades it out.
/// Reduced: fade in, close at once.
#[must_use]
pub fn menu(m: &Motion, opens: Toward, submenu: bool) -> Entrance {
    let mut presence = fade(m, m.duration.small, Cost::Leaf);
    presence.reduced_exit = Reduced::Instant;
    let travel = if submenu {
        None
    } else {
        travel(m, Mover::Overlay, opens)
    };
    entrance(presence, travel)
}

/// Row 11: a tooltip fades in and out with no movement; instant under reduce motion. The
/// wait before it (`delay-tooltip`, pointer only) is the tooltip's own timer.
#[must_use]
pub fn tooltip(m: &Motion) -> Entrance {
    entrance(
        instant_when_reduced(fade(m, m.duration.micro, Cost::Leaf)),
        None,
    )
}

/// Row 5: a sheet slides in its full width from the window's edge (compact: its full height
/// from the bottom) on the caller's [`Sprung::PaneOpen`] spring, so its presence comes in at
/// once; it fades out with its scrim (`duration-large` exit, `ease-exit`). Reduced: the spring
/// snaps and the sheet takes the reduced fade both ways.
#[must_use]
pub fn sheet(m: &Motion) -> Entrance {
    let mut presence = fade(m, m.duration.large, Cost::Region);
    presence.enter = Timing::INSTANT;
    entrance(presence, None)
}

/// Rows 12–13: a toast rises `move-toast` from the bottom edge and fades in; it fades out
/// where it is.
#[must_use]
pub fn toast(m: &Motion) -> Entrance {
    entrance(
        fade(m, m.duration.medium, Cost::Leaf),
        travel(m, Mover::Toast, Toward::Up),
    )
}

/// Rows 32 and 34: the pill moves `move-pill` toward its resting place and fades in.
#[must_use]
pub fn pill(m: &Motion, toward: Toward) -> Entrance {
    entrance(
        fade(m, m.duration.medium, Cost::Leaf),
        travel(m, Mover::Pill, toward),
    )
}

/// Row 15: the drop zone fades in and out; instant under reduce motion.
#[must_use]
pub fn drop_zone(m: &Motion) -> Entrance {
    entrance(
        instant_when_reduced(fade(m, m.duration.small, Cost::Leaf)),
        None,
    )
}

/// Row 37: the typing line fades in and out (its space is reserved); instant when reduced.
#[must_use]
pub fn typing_line(m: &Motion) -> Entrance {
    entrance(
        instant_when_reduced(fade(m, m.duration.small, Cost::Leaf)),
        None,
    )
}

/// Rows 1 and 2: a pane's content fades in `delay-content` after its surface starts to open,
/// and fades out first when it closes; the reduced fade both ways. It rides on the surface's
/// booking (§7.3 "Region (the pane only)"): sample it only beside the surface's spring
/// ([`Sprung::PaneOpen`], [`Sprung::PaneClose`]).
#[must_use]
pub fn pane_content(m: &Motion) -> Entrance {
    let mut presence = fade(m, m.duration.small, Cost::Rides);
    presence.enter = presence.enter.after(m.delay.content);
    entrance(presence, None)
}

/// Row 14: the connection banner's text fades in `delay-content` after the banner starts to
/// grow, and fades out before it shrinks. Under reduce motion it takes the reduced fade in and
/// goes at once. It rides on the banner spring's booking, like a pane's content.
#[must_use]
pub fn banner_text(m: &Motion) -> Entrance {
    let mut presence = pane_content(m).presence;
    presence.reduced_exit = Reduced::Instant;
    entrance(presence, None)
}

/// Row 20: content replacing a skeleton fades in once per load; instant when reduced.
#[must_use]
pub fn first_load(m: &Motion) -> Entrance {
    entrance(
        instant_when_reduced(fade(m, m.duration.small, Cost::Region)),
        None,
    )
}

/// Row 21: signing in to the shell, onboarding steps (rare by design).
#[must_use]
pub fn screen(m: &Motion) -> Entrance {
    entrance(fade(m, m.duration.page, Cost::Region), None)
}

/// Row 69: the launch mark fades in once, in place.
#[must_use]
pub fn launch_mark(m: &Motion) -> Entrance {
    entrance(fade(m, m.duration.medium, Cost::Leaf), None)
}

/// Rows 25 and 30: a new message fades in (`duration-arrive`; 0 means the same frame). Its
/// room is made at once; the tint is a [`super::Tint`].
#[must_use]
pub fn arrival(m: &Motion) -> Entrance {
    entrance(fade(m, m.duration.arrive, Cost::Row), None)
}

/// Rows 35, 51, 55, 56: a deleted message or a reaction chip fades out (the gap closes at
/// once after); a new chip fades in. Removed or shown at once under reduce motion.
#[must_use]
pub fn row_item(m: &Motion) -> Entrance {
    let mut presence = instant_when_reduced(fade(m, m.duration.small, Cost::Row));
    presence.enter = change(m, m.duration.small);
    entrance(presence, None)
}

/// Rows 26 and 48: the "Sending…" note or a mention badge fades in (`duration-micro`) and
/// goes at once; instant when reduced.
#[must_use]
pub fn note(m: &Motion, cost: Cost) -> Entrance {
    let mut presence = instant_when_reduced(fade(m, m.duration.micro, cost));
    presence.exit = Timing::INSTANT;
    entrance(presence, None)
}

/// Rows 33, 49, 53: a number cross-fades in place (`duration-micro`, or `duration-small` for a
/// reaction count, `ease-move`); instant when reduced. Drive the new number's opacity.
#[must_use]
pub fn cross_fade(m: &Motion, reaction: bool, cost: Cost) -> TransitionPolicy {
    let duration = if reaction {
        m.duration.small
    } else {
        m.duration.micro
    };
    TransitionPolicy::new(change(m, duration), Reduced::Instant, cost)
}

/// Rows 28, 29, 42 (the track), 51: a colour changing in place (`duration-small`, `ease-move`);
/// instant when reduced. Drive a phase and mix the theme's colours when drawing.
#[must_use]
pub fn recolour(m: &Motion, cost: Cost) -> TransitionPolicy {
    TransitionPolicy::new(change(m, m.duration.small), Reduced::Instant, cost)
}

/// Springs of the catalogue: rows 1–5 and 14 (panes, sheets, the sidebar, the banner: their
/// surface opens on `spring-settle` and closes on `spring-snug`), 13 (the toast gap), 23
/// (scrolling to the latest), 42 (the knob), 44 (underlines), 46 (progress), 52 (the reaction
/// emoji) and 65/67 (the reorder gap).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sprung {
    PaneOpen,
    PaneClose,
    ToastGap,
    ScrollToLatest,
    SwitchKnob,
    Underline,
    Progress,
    ReactionEmoji,
    ReorderGap,
}

/// The spring a catalogue row uses, with its unit and cost class.
#[must_use]
pub fn sprung(m: &Motion, row: Sprung) -> SpringPolicy {
    let (token, unit, cost) = match row {
        Sprung::PaneOpen => (SpringToken::Settle, Unit::Size, Cost::Region),
        Sprung::PaneClose => (SpringToken::Snug, Unit::Size, Cost::Region),
        Sprung::ToastGap => (SpringToken::Settle, Unit::Offset, Cost::Leaf),
        Sprung::ScrollToLatest => (SpringToken::Settle, Unit::Offset, Cost::Region),
        Sprung::SwitchKnob => (SpringToken::Snug, Unit::Offset, Cost::Region),
        Sprung::Underline => (SpringToken::Snug, Unit::Offset, Cost::Region),
        Sprung::Progress => (SpringToken::Snug, Unit::Size, Cost::Leaf),
        Sprung::ReactionEmoji => (SpringToken::Lift, Unit::Size, Cost::Row),
        Sprung::ReorderGap => (SpringToken::Snug, Unit::Size, Cost::Region),
    };
    spring(m, token, unit, cost)
}

/// One frame of the reaction burst (row 54): the ring's radius, the dots' scale and alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BurstFrame {
    pub radius: Pixels,
    pub scale: f32,
    pub alpha: f32,
}

/// The burst's timing (`duration-burst`, `ease-enter`), in a leaf at up to 60 fps (the
/// budget's spin cap, §7.4). Under reduce motion there is none: don't mount it.
#[must_use]
pub fn burst(m: &Motion) -> TransitionPolicy {
    let timing = Timing::new(m.duration.burst.enter, Curve::of(&m.easing.enter));
    TransitionPolicy::new(timing, Reduced::Instant, Cost::Leaf).capped(m.budget.gpu_spin_max_fps)
}

/// The burst at eased progress `t` (0–1): the identity's ring radii, scales and alpha.
#[must_use]
pub fn burst_frame(m: &Motion, t: f32) -> BurstFrame {
    let b = &m.burst;
    let mix = |[from, to]: [f32; 2]| from + (to - from) * t;
    BurstFrame {
        radius: b.radius[0] + (b.radius[1] - b.radius[0]) * t,
        scale: mix(b.scale),
        alpha: mix(b.alpha).clamp(0.0, 1.0),
    }
}

/// Under reduce motion: shown and removed at once.
fn instant_when_reduced(mut presence: PresencePolicy) -> PresencePolicy {
    presence.reduced_enter = Reduced::Instant;
    presence.reduced_exit = Reduced::Instant;
    presence
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    fn each_motion(check: impl Fn(&Motion)) {
        for identity in Identity::ALL {
            check(&Theme::new(identity, Variant::Dark, Density::Compact, 1.0).motion);
        }
    }

    #[test]
    fn overlays_move_their_table_distance_and_exits_are_shorter() {
        each_motion(|m| {
            let d = dialog(m);
            assert_eq!(d.travel.map(|t| t.distance), Some(m.movement.dialog));
            assert!(d.presence.exit.duration <= d.presence.enter.duration);
            assert_eq!(toast(m).travel.map(|t| t.distance), Some(m.moves.toast));
            assert_eq!(
                menu(m, Toward::Down, true).travel,
                None,
                "a submenu fades only"
            );
            assert_eq!(tooltip(m).presence.reduced_enter, Reduced::Instant);
            assert_eq!(
                dialog(m).presence.reduced_enter,
                Reduced::Fade(m.duration.reduced.enter),
                "entrances take the reduced fade"
            );
            assert_eq!(pane_content(m).presence.enter.delay, m.delay.content);
        });
    }

    #[test]
    fn a_panes_content_and_the_banners_text_ride_on_their_surface() {
        each_motion(|m| {
            let content = pane_content(m).presence;
            let text = banner_text(m).presence;
            assert_eq!((content.cost, text.cost), (Cost::Rides, Cost::Rides));
            assert_eq!(text.enter, content.enter, "the same fade in");
            assert_eq!(
                content.reduced_exit,
                Reduced::Fade(m.duration.reduced.exit),
                "row 2: a reduced fade out"
            );
            assert_eq!(
                text.reduced_exit,
                Reduced::Instant,
                "row 14: going is instant"
            );
            assert_eq!(sprung(m, Sprung::PaneOpen).cost, Cost::Region);
        });
    }

    #[test]
    fn a_modals_scrim_fades_in_on_its_own_time_and_out_with_its_panel() {
        each_motion(|m| {
            let panel = dialog(m);
            let scrim = modal_scrim(m, &panel);
            assert_eq!(scrim.travel, None, "a scrim never moves");
            assert_eq!(scrim.presence.enter, super::scrim(m).presence.enter);
            assert_eq!(
                scrim.presence.reduced_enter,
                super::scrim(m).presence.reduced_enter
            );
            assert_eq!(scrim.presence.exit, panel.presence.exit, "row 7");
            assert_eq!(scrim.presence.reduced_exit, panel.presence.reduced_exit);
            assert_eq!(scrim.presence.cost, Cost::Leaf);
            let quick = quick_switcher(m);
            assert_eq!(
                modal_scrim(m, &quick).presence.reduced_exit,
                Reduced::Instant,
                "it goes when its panel goes"
            );
        });
    }

    #[test]
    fn a_sheet_slides_in_on_its_spring_and_fades_out_with_its_scrim() {
        each_motion(|m| {
            let s = sheet(m);
            assert!(s.presence.enter.is_instant(), "the spring moves it in");
            assert_eq!(s.presence.exit, exit(m, m.duration.large), "row 5");
            assert_eq!(s.travel, None);
            assert_eq!(
                s.presence.reduced_enter,
                Reduced::Fade(m.duration.reduced.enter),
                "reduced fade"
            );
            assert_eq!(modal_scrim(m, &s).presence.exit, s.presence.exit);
        });
    }

    #[test]
    fn the_burst_is_capped_at_sixty_frames() {
        each_motion(|m| {
            assert_eq!(burst(m).max_fps, Some(60));
            assert_eq!(cross_fade(m, true, Cost::Row).max_fps, None);
        });
    }

    #[test]
    fn zeroed_motion_leaves_every_row_instant() {
        each_motion(|m| {
            let z = m.zeroed();
            for e in [
                dialog(&z),
                toast(&z),
                menu(&z, Toward::Up, false),
                arrival(&z),
                screen(&z),
            ] {
                assert!(e.presence.enter.is_instant() && e.presence.exit.is_instant());
                assert!(e.presence.reduced_enter.timing().is_instant());
            }
            assert!(sprung(&z, Sprung::SwitchKnob).snap);
            assert!(burst(&z).timing.is_instant());
        });
    }

    #[test]
    fn the_burst_runs_between_the_identitys_values() {
        each_motion(|m| {
            let start = burst_frame(m, 0.0);
            let end = burst_frame(m, 1.0);
            assert_eq!(
                (start.radius, start.scale),
                (m.burst.radius[0], m.burst.scale[0])
            );
            assert_eq!(
                (end.radius, end.alpha),
                (m.burst.radius[1], m.burst.alpha[1])
            );
        });
    }
}
