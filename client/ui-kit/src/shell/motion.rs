//! A pane opening and closing (docs/04 §7.3 rows 1–5), on K4's caller-owned samplers: the
//! surface on a retargetable spring (`spring-settle` opening, `spring-snug` closing), the
//! content's fade (`pane_content`, riding on the surface's booking), the scrim's
//! (`choreography::scrim`) and a sheet's own fade out (`choreography::sheet`). Panes book the
//! budget's `pane` class, so a banner or a first-load fade holding the region slot never makes
//! a pane snap.
//!
//! - **Beside the main pane** (rows 1, 2, 4): the surface widens from 0 in a slot that is its
//!   full width at once, so the main pane lays out once; its content fades in after
//!   `delay-content`. Closing, the content fades out as the surface narrows to 0 (together, so
//!   no blank column is left), then the slot goes. Under reduce motion the surface snaps and the
//!   content takes the reduced fade, at full width both ways.
//! - **Over the main pane** (row 3): it slides in its full width from its window edge and the
//!   scrim fades in; closing runs backwards. Under reduce motion the pane and the scrim take
//!   the reduced fade together, at the pane's open position.
//! - **A sheet** (row 5, a compact window's right panel): it rises its full height from the
//!   bottom as the scrim fades in; it leaves fading out where it is, with its scrim. Under
//!   reduce motion it takes the reduced fade both ways.
//!
//! Only showing and hiding animate: the width comes from the [`Placement`] each frame, so a
//! splitter drag or a window resize follows at once (row 4). A pane that moves from one kind
//! of place to another while it shows (a window resized across a breakpoint) is there at once,
//! with nothing fading again (row 16). The view sampling this asks for frames for itself only
//! ([`super::Pane`]); nothing here touches the shell's view.

use std::time::Instant;

use gpui::{App, Window};

use super::Placement;
use crate::ActiveTheme as _;
use crate::motion::choreography::{self, Sprung};
use crate::motion::{Cost, Presence, PresencePolicy, PresenceSample, Spring, SpringPolicy};
use crate::theme::Motion;

/// What to draw this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaneFrame {
    /// Where the pane is drawn: where it was last shown, so it is drawn while it closes too.
    pub placement: Placement,
    /// How far open the surface is, 0–1: a docked pane is this share of its width; one over
    /// the main pane is this far in from its edge; a sheet this far up from the bottom.
    pub open: f32,
    /// The surface's opacity: 1, except a pane over the main pane under reduce motion and a
    /// sheet as it leaves.
    pub opacity: f32,
    /// The content's opacity (beside the main pane; 1 over it).
    pub content: f32,
    /// The scrim's opacity (0 beside the main pane).
    pub scrim: f32,
    /// Takes clicks and focus: a closing pane takes neither (§7.1 rule 4).
    pub interactive: bool,
}

impl PaneFrame {
    /// Nothing moves: fully open and shown, taking clicks.
    #[must_use]
    pub fn at_rest(&self) -> bool {
        let scrim = !self.placement.is_over() || self.scrim >= 1.0;
        self.interactive && self.open >= 1.0 && self.opacity >= 1.0 && self.content >= 1.0 && scrim
    }
}

/// The caller-owned state of one pane's motion; keep it with the pane.
#[derive(Debug, Clone)]
pub struct PaneMotion {
    /// 0 shut … 1 open.
    surface: Spring,
    content: Presence,
    scrim: Presence,
    /// A sheet's own fade: it comes in at once and leaves fading where it is.
    sheet: Presence,
    shown: Placement,
    /// Whether it was shown when last sampled.
    was_shown: bool,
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

    fn now(&self) -> Instant {
        match self {
            Self::Frame(_, cx) => cx.background_executor().now(),
            Self::At(now, _) => *now,
        }
    }
}

/// `p` present or absent at once.
fn settle(p: &Presence, present: bool) {
    if present {
        p.show_now();
    } else {
        p.hide_now();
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
            sheet: Presence::settled(),
            shown: Placement::Hidden,
            was_shown: false,
        }
    }

    /// Puts the pane at its end state for `placement` at once, ending whatever runs (the
    /// window changed size class: nothing animates, §7.3 row 16).
    pub fn settle(&mut self, placement: Placement, now: Instant) {
        let shown = placement.is_shown();
        if shown {
            self.shown = placement;
        }
        self.was_shown = shown;
        settle(
            &self.content,
            shown && matches!(placement, Placement::Docked(_)),
        );
        settle(&self.scrim, shown && placement.is_over());
        settle(
            &self.sheet,
            shown && matches!(placement, Placement::Sheet(_)),
        );
        self.surface.jump_to(if shown { 1.0 } else { 0.0 }, now);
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
        // Shown and moved to another kind of place (resized across a breakpoint): there at
        // once, nothing fading in again (row 16).
        let moved = shown && self.was_shown && !placement.same_kind(self.shown);
        self.was_shown = shown;
        if shown {
            self.shown = placement;
        }
        let kind = self.shown;
        let docked = matches!(kind, Placement::Docked(_));
        let sheet = matches!(kind, Placement::Sheet(_));
        let over = kind.is_over();
        if moved {
            settle(&self.content, docked);
            settle(&self.scrim, over);
            settle(&self.sheet, sheet);
            self.surface.jump_to(1.0, clock.now());
        }
        let reduced = clock.reduce_motion();
        // Each is sampled every frame, so each has seen the pane shut before it first shows
        // and enters then; the ones this placement doesn't use stay absent and ask nothing.
        let content_policy = choreography::pane_content(m).presence;
        let content = clock.presence(&self.content, shown && docked, &content_policy);
        let scrim_policy = choreography::scrim(m).presence;
        let scrim = clock.presence(&self.scrim, shown && over, &scrim_policy);
        let mut sheet_policy = choreography::sheet(m).presence;
        sheet_policy.cost = Cost::Pane;
        let fade = clock.presence(&self.sheet, shown && sheet, &sheet_policy);
        // A sheet leaves fading where it is (row 5), so its surface stays up until it has
        // faded, then is back at the bottom for its next rise. Everything else goes back the
        // way it came; beside the main pane the surface narrows as its content fades (row 2).
        let fading_sheet = sheet && fade.should_render();
        if sheet && !shown && !fading_sheet {
            self.surface.jump_to(0.0, clock.now());
        }
        let target_open = shown || fading_sheet;
        let row = if target_open {
            Sprung::PaneOpen
        } else {
            Sprung::PaneClose
        };
        let mut policy = choreography::sprung(m, row);
        // The spring runs from 0 to 1; its tolerance is in pixels of the pane's size.
        policy.epsilon /= kind.width().as_f32().max(1.0);
        let target = if target_open { 1.0 } else { 0.0 };
        let mut open = clock.spring(&self.surface, target, &policy);
        let mut opacity = 1.0;
        if reduced && docked {
            // The reduced fade at full width, both ways (rows 1, 2).
            open = if shown || content.should_render() {
                1.0
            } else {
                0.0
            };
        } else if reduced && over {
            // Over the main pane, it fades with its scrim (a sheet with its own fade), at its
            // open place.
            let faded = if sheet { fade } else { scrim };
            open = if faded.should_render() { 1.0 } else { 0.0 };
            opacity = faded.opacity();
        } else if sheet {
            opacity = fade.opacity();
        }
        let open = open.clamp(0.0, 1.0);
        let fading = match kind {
            Placement::Docked(_) => content.should_render(),
            Placement::Sheet(_) => fading_sheet || scrim.should_render(),
            _ => scrim.should_render(),
        };
        let moving = open > 0.0 && !sheet;
        (shown || moving || fading).then(|| PaneFrame {
            placement: self.shown,
            open,
            opacity,
            content: if docked { content.opacity() } else { 1.0 },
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

        // Closing (D2): the content fades out as the surface narrows, together…
        let first = pane
            .frame_at(Placement::Hidden, &m, t, false)
            .expect("closing");
        assert!(!first.interactive, "a closing pane takes no clicks");
        assert_eq!(first.placement, docked, "drawn where it was");
        let fade_out = m.duration.small.exit;
        let early = pane
            .frame_at(Placement::Hidden, &m, t + fade_out / 2, false)
            .expect("closing");
        assert!(
            early.content > 0.0 && early.content < 1.0,
            "fading: {}",
            early.content
        );
        assert!(early.open < 1.0, "already narrowing: {}", early.open);
        // …so the content has gone well before the surface has (no blank column waits).
        let later = pane
            .frame_at(Placement::Hidden, &m, t + fade_out + MS, false)
            .expect("still narrowing");
        assert_eq!(later.content, 0.0);
        assert!(later.open > 0.0 && later.open < 1.0, "{}", later.open);
        t += fade_out + MS;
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
    fn under_reduce_motion_a_docked_pane_fades_at_full_width_both_ways() {
        let m = motion();
        let t0 = Instant::now();
        let docked = Placement::Docked(px(300.0));
        let mut pane = PaneMotion::new();
        pane.frame_at(Placement::Hidden, &m, t0, true);
        let first = pane.frame_at(docked, &m, t0, true).expect("open");
        assert_eq!(first.open, 1.0, "no slide");
        assert!(first.content < 1.0, "the reduced fade in");
        let t = t0 + m.duration.reduced.enter * 2;
        let open = pane.frame_at(docked, &m, t, true).expect("open");
        assert!(open.at_rest());
        pane.frame_at(Placement::Hidden, &m, t, true);
        let leaving = pane
            .frame_at(Placement::Hidden, &m, t + m.duration.reduced.exit / 2, true)
            .expect("fading out");
        assert_eq!(leaving.open, 1.0, "at full width");
        assert!(leaving.content < 1.0 && !leaving.interactive);
        let t = t + MS + m.duration.reduced.exit * 2;
        assert_eq!(pane.frame_at(Placement::Hidden, &m, t, true), None);
    }

    #[test]
    fn a_pane_resized_across_a_breakpoint_is_there_at_once() {
        let m = motion();
        let t0 = Instant::now();
        let (docked, over) = (Placement::Docked(px(300.0)), Placement::Overlay(px(300.0)));
        let mut pane = PaneMotion::new();
        let open = pane.frame_at(docked, &m, t0, false).expect("open");
        assert!(open.at_rest());
        // Narrower: over the main pane, its scrim there at once (no fade replays).
        let moved = pane.frame_at(over, &m, t0 + MS, false).expect("over");
        assert_eq!((moved.open, moved.scrim, moved.content), (1.0, 1.0, 1.0));
        assert!(moved.at_rest(), "{moved:?}");
        // Wider again: beside it, the content there at once.
        let back = pane
            .frame_at(docked, &m, t0 + MS * 2, false)
            .expect("docked");
        assert!(back.at_rest(), "{back:?}");
        // And a compact window's sheet, the same.
        let sheet = Placement::Sheet(px(500.0));
        let up = pane.frame_at(sheet, &m, t0 + MS * 3, false).expect("sheet");
        assert!(up.at_rest(), "{up:?}");
    }

    #[test]
    fn settling_ends_a_run_at_once() {
        let m = motion();
        let t0 = Instant::now();
        let docked = Placement::Docked(px(300.0));
        let mut pane = PaneMotion::new();
        pane.frame_at(Placement::Hidden, &m, t0, false);
        pane.frame_at(docked, &m, t0, false);
        pane.settle(docked, t0 + MS * 30);
        let open = pane
            .frame_at(docked, &m, t0 + MS * 30, false)
            .expect("open");
        assert!(open.at_rest(), "{open:?}");
        pane.frame_at(Placement::Hidden, &m, t0 + MS * 40, false);
        pane.settle(Placement::Hidden, t0 + MS * 50);
        assert_eq!(
            pane.frame_at(Placement::Hidden, &m, t0 + MS * 50, false),
            None
        );
    }

    #[test]
    fn a_sheet_rises_from_the_bottom_and_leaves_fading_where_it_is() {
        let m = motion();
        let t0 = Instant::now();
        let sheet = Placement::Sheet(px(500.0));
        let mut pane = PaneMotion::new();
        pane.frame_at(Placement::Hidden, &m, t0, false);
        pane.frame_at(sheet, &m, t0, false);
        let mid = pane
            .frame_at(sheet, &m, t0 + MS * 60, false)
            .expect("rising");
        assert!(mid.open > 0.0 && mid.open < 1.0, "{}", mid.open);
        assert_eq!(mid.opacity, 1.0, "it comes in opaque");
        assert!(mid.scrim > 0.0);
        let mut t = t0 + MS * 60;
        for _ in 0..100 {
            t += MS * 16;
            pane.frame_at(sheet, &m, t, false);
        }
        assert!(pane.frame_at(sheet, &m, t, false).expect("up").at_rest());
        // Leaving: it fades where it is, with its scrim, then is gone.
        let half = m.duration.large.exit / 2;
        pane.frame_at(Placement::Hidden, &m, t, false);
        let out = pane
            .frame_at(Placement::Hidden, &m, t + half, false)
            .expect("fading");
        assert_eq!(out.open, 1.0, "it doesn't move");
        assert!(out.opacity > 0.0 && out.opacity < 1.0, "{}", out.opacity);
        let t = t + m.duration.large.exit + MS * 16;
        assert_eq!(pane.frame_at(Placement::Hidden, &m, t, false), None);
        // Shown again, it rises from the bottom again.
        pane.frame_at(sheet, &m, t, false);
        let again = pane
            .frame_at(sheet, &m, t + MS * 30, false)
            .expect("rising");
        assert!(again.open < 1.0, "{}", again.open);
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
