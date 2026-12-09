//! A pane opening and closing (docs/04 §7.3 rows 1–4), on K4's caller-owned samplers: the
//! surface on a retargetable spring (`spring-settle` opening, `spring-snug` closing), the
//! content's fade (`pane_content`, riding on the surface's booking) and the scrim's
//! (`choreography::scrim`).
//!
//! - **Beside the main pane** (rows 1, 2, 4): the surface widens from 0 in a slot that is its
//!   full width at once, so the main pane lays out once; its content, laid out at full width
//!   and clipped, fades in after `delay-content`. Closing, the content fades out first, then
//!   the surface narrows to 0, then the slot goes. Under reduce motion the surface snaps and
//!   the content takes the reduced fade.
//! - **Over the main pane** (row 3): it slides in its full width from its window edge and the
//!   scrim fades in; closing runs backwards. Under reduce motion the pane and the scrim take
//!   the reduced fade together, at the pane's open position.
//!
//! Only showing and hiding animate: the width comes from the [`Placement`] each frame, so a
//! splitter drag or a window resize follows at once (row 4), and a pane that moves from beside
//! the main pane to over it stays open. The view sampling this asks for frames for itself only
//! ([`super::Pane`]); nothing here touches the shell's view.

use std::time::Instant;

use gpui::{App, Window};

use super::Placement;
use crate::ActiveTheme as _;
use crate::motion::choreography::{self, Sprung};
use crate::motion::{Presence, PresencePolicy, PresenceSample, Spring, SpringPolicy};
use crate::theme::Motion;

/// What to draw this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaneFrame {
    /// Where the pane is drawn: where it was last shown, so it is drawn while it closes too.
    pub placement: Placement,
    /// How far open the surface is, 0–1: a docked pane is this share of its width; one over
    /// the main pane is this far in from its edge.
    pub open: f32,
    /// The surface's opacity: 1, except a pane over the main pane under reduce motion.
    pub opacity: f32,
    /// The content's opacity.
    pub content: f32,
    /// The scrim's opacity (0 beside the main pane).
    pub scrim: f32,
    /// Takes clicks and focus: a closing pane takes neither (§7.1 rule 4).
    pub interactive: bool,
}

/// The caller-owned state of one pane's motion; keep it with the pane.
#[derive(Debug, Clone)]
pub struct PaneMotion {
    /// 0 shut … 1 open.
    surface: Spring,
    content: Presence,
    scrim: Presence,
    shown: Placement,
}

impl Default for PaneMotion {
    fn default() -> Self {
        Self::new()
    }
}

/// The two clocks: GPUI's while rendering (frames requested, the budget checked), or a given
/// instant (tests, pure).
enum Clock<'a> {
    Frame(&'a mut Window, &'a mut App),
    At(Instant, bool),
}

impl Clock<'_> {
    fn presence(&mut self, p: &Presence, present: bool, policy: &PresencePolicy) -> PresenceSample {
        match self {
            Self::Frame(window, cx) => p.sample(present, policy, window, cx),
            Self::At(now, reduced) => p.sample_at(present, policy, *now, *reduced),
        }
    }

    fn spring(&mut self, s: &Spring, target: f32, policy: &SpringPolicy) -> f32 {
        match self {
            Self::Frame(window, cx) => s.sample(target, policy, window, cx),
            Self::At(now, reduced) => s.sample_at(target, policy, *now, *reduced).value,
        }
    }

    fn reduce_motion(&self) -> bool {
        match self {
            Self::Frame(_, cx) => cx.reduce_motion(),
            Self::At(_, reduced) => *reduced,
        }
    }
}

impl PaneMotion {
    /// At rest wherever it is first sampled: a window that opens with a pane shown draws it
    /// open, with no animation (§7.1 rule 9).
    #[must_use]
    pub fn new() -> Self {
        Self {
            surface: Spring::new(),
            content: Presence::settled(),
            scrim: Presence::settled(),
            shown: Placement::Hidden,
        }
    }

    /// Moves the pane on to now, toward `placement`, asking the view being rendered for
    /// another frame while it moves. `None`: shut, draw nothing.
    pub fn frame(
        &mut self,
        placement: Placement,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<PaneFrame> {
        let motion = cx.theme().motion;
        self.step(placement, &motion, Clock::Frame(window, cx))
    }

    /// [`Self::frame`] at `now`, with no frame requests and no budget: for tests.
    pub fn frame_at(
        &mut self,
        placement: Placement,
        motion: &Motion,
        now: Instant,
        reduce_motion: bool,
    ) -> Option<PaneFrame> {
        self.step(placement, motion, Clock::At(now, reduce_motion))
    }

    fn step(
        &mut self,
        placement: Placement,
        m: &Motion,
        mut clock: Clock<'_>,
    ) -> Option<PaneFrame> {
        let shown = placement.is_shown();
        if shown {
            self.shown = placement;
        }
        let over = matches!(self.shown, Placement::Overlay(_));
        let reduced = clock.reduce_motion();
        // Both are sampled every frame, so each has seen the pane shut before it first shows
        // and enters then; the one this placement doesn't use stays absent and asks nothing.
        let content_policy = choreography::pane_content(m).presence;
        let content = clock.presence(&self.content, shown && !over, &content_policy);
        let scrim_policy = choreography::scrim(m).presence;
        let scrim = clock.presence(&self.scrim, shown && over, &scrim_policy);
        // Beside the main pane the content fades out before the surface closes (row 2).
        let content_leaving = !over && !shown && content.should_render();
        let target_open = shown || content_leaving;
        let row = if target_open {
            Sprung::PaneOpen
        } else {
            Sprung::PaneClose
        };
        let mut policy = choreography::sprung(m, row);
        // The spring runs from 0 to 1; its tolerance is in pixels of the pane's width (a zero
        // width can't run, and snaps).
        policy.epsilon /= self.shown.width().as_f32();
        let target = if target_open { 1.0 } else { 0.0 };
        let mut open = clock.spring(&self.surface, target, &policy);
        let mut opacity = 1.0;
        // Over the main pane, reduce motion fades the pane with its scrim, at its open place.
        if over && reduced {
            open = if scrim.should_render() { 1.0 } else { 0.0 };
            opacity = scrim.opacity();
        }
        let open = open.clamp(0.0, 1.0);
        let fading = if over {
            scrim.should_render()
        } else {
            content.should_render()
        };
        (shown || open > 0.0 || fading).then(|| PaneFrame {
            placement: self.shown,
            open,
            opacity,
            content: if over { 1.0 } else { content.opacity() },
            scrim: if over { scrim.opacity() } else { 0.0 },
            interactive: shown,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::px;

    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    const MS: Duration = Duration::from_millis(1);

    fn motion() -> Motion {
        Theme::new(Identity::ALL[0], Variant::Light, Density::Comfortable, 1.0).motion
    }

    #[test]
    fn a_pane_shown_at_first_is_open_at_once() {
        let m = motion();
        let t0 = Instant::now();
        let mut pane = PaneMotion::new();
        let frame = pane.frame_at(Placement::Docked(px(300.0)), &m, t0, false);
        let frame = frame.expect("drawn");
        assert_eq!((frame.open, frame.content), (1.0, 1.0));
        let mut shut = PaneMotion::new();
        assert_eq!(shut.frame_at(Placement::Hidden, &m, t0, false), None);
    }

    #[test]
    fn a_docked_pane_widens_then_its_content_fades_in_and_closes_backwards() {
        let m = motion();
        let t0 = Instant::now();
        let docked = Placement::Docked(px(300.0));
        let mut pane = PaneMotion::new();
        pane.frame_at(Placement::Hidden, &m, t0, false);
        let start = pane.frame_at(docked, &m, t0, false).expect("opening");
        assert_eq!(start.content, 0.0, "the content waits for delay-content");
        assert!(start.interactive);
        let mid = pane
            .frame_at(docked, &m, t0 + MS * 80, false)
            .expect("opening");
        assert!(mid.open > 0.0 && mid.open < 1.0, "on its way: {}", mid.open);
        let mut t = t0 + MS * 80;
        for _ in 0..200 {
            t += MS * 16;
            pane.frame_at(docked, &m, t, false);
        }
        let open = pane.frame_at(docked, &m, t, false).expect("open");
        assert_eq!((open.open, open.content), (1.0, 1.0));

        // Closing: the content fades first while the surface stays open…
        let first = pane
            .frame_at(Placement::Hidden, &m, t, false)
            .expect("closing");
        assert!(!first.interactive, "a closing pane takes no clicks");
        assert_eq!(first.placement, docked, "drawn where it was");
        assert_eq!(first.open, 1.0);
        // …then the surface narrows and the pane goes.
        let mut gone = false;
        for _ in 0..200 {
            t += MS * 16;
            if pane.frame_at(Placement::Hidden, &m, t, false).is_none() {
                gone = true;
                break;
            }
        }
        assert!(gone, "it closes and stops drawing");
    }

    #[test]
    fn a_pane_over_the_main_pane_slides_and_under_reduce_motion_fades_in_place() {
        let m = motion();
        let t0 = Instant::now();
        let over = Placement::Overlay(px(300.0));
        let mut pane = PaneMotion::new();
        pane.frame_at(Placement::Hidden, &m, t0, false);
        pane.frame_at(over, &m, t0, false);
        let mid = pane
            .frame_at(over, &m, t0 + MS * 60, false)
            .expect("sliding");
        assert!(mid.open > 0.0 && mid.open < 1.0 && mid.opacity == 1.0);
        assert!(mid.scrim > 0.0, "the scrim fades in with it");
        assert_eq!(mid.content, 1.0, "its content doesn't fade");

        let mut reduced = PaneMotion::new();
        reduced.frame_at(Placement::Hidden, &m, t0, true);
        let first = reduced.frame_at(over, &m, t0, true).expect("fading");
        assert_eq!(first.open, 1.0, "at its open position");
        let half = m.duration.reduced.enter / 2;
        let mid = reduced.frame_at(over, &m, t0 + half, true).expect("fading");
        assert!(mid.opacity > 0.0 && mid.opacity < 1.0, "{}", mid.opacity);
        assert_eq!(mid.opacity, mid.scrim, "the pane and its scrim together");
    }

    #[test]
    fn zeroed_motion_opens_and_closes_at_once() {
        let m = motion().zeroed();
        let t0 = Instant::now();
        let docked = Placement::Docked(px(300.0));
        let mut pane = PaneMotion::new();
        pane.frame_at(Placement::Hidden, &m, t0, false);
        let open = pane.frame_at(docked, &m, t0, false).expect("open");
        assert_eq!((open.open, open.content), (1.0, 1.0));
        assert_eq!(pane.frame_at(Placement::Hidden, &m, t0, false), None);
    }
}
