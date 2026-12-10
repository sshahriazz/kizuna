//! The connection banner appearing and going (docs/04 §7.3 row 14), on K4's caller-owned
//! samplers, as a pane opens beside the main pane (`shell::motion`): the bar grows down from
//! under the title bar on `spring-settle`, pushing the content below it (never over it), and
//! its text fades in `delay-content` after it starts (`choreography::banner_text`, riding on
//! the bar's booking). Going, the text fades out first, then the bar shrinks on `spring-snug`.
//! Under reduce motion the bar is at full height at once and fades in with the reduced fade;
//! going is instant. The bar grows from 0 to its full height in a slot that clips it, so the
//! text inside never re-wraps (Region: only the viewport under it gets shorter).

use std::time::Instant;

use gpui::{App, Pixels, Window};

use crate::ActiveTheme as _;
use crate::motion::choreography::{self, Sprung};
use crate::motion::{Presence, PresencePolicy, PresenceSample, Spring, SpringPolicy};
use crate::theme::Motion;

/// What to draw this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BannerFrame {
    /// How far grown the bar is, 0–1 of its full height.
    pub open: f32,
    /// The whole bar's opacity: 1, except under reduce motion (the reduced fade).
    pub opacity: f32,
    /// The text's (icon, message and action) opacity.
    pub text: f32,
    /// Takes clicks: a going banner's action does nothing (§7.1 rule 4).
    pub interactive: bool,
}

/// The caller-owned state of one banner's motion; keep it with the banner. Clones share it.
#[derive(Debug, Clone)]
pub struct BannerMotion {
    /// 0 gone … 1 full height.
    bar: Spring,
    text: Presence,
}

impl Default for BannerMotion {
    fn default() -> Self {
        Self::new()
    }
}

/// GPUI's clock while rendering (frames requested, the budget checked), or a given instant
/// (tests, pure).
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

impl BannerMotion {
    /// At rest wherever it is first sampled: a window that opens offline shows the banner at
    /// once, with no animation (§7.1 rule 9).
    #[must_use]
    pub fn new() -> Self {
        Self {
            bar: Spring::new(),
            text: Presence::settled(),
        }
    }

    /// Moves the banner on to now, toward shown (`present`) or gone, asking the view being
    /// rendered for another frame while it moves. `height` is the bar's full height. `None`:
    /// gone, draw nothing.
    pub fn frame(
        &self,
        present: bool,
        height: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<BannerFrame> {
        let motion = cx.theme().motion;
        self.step(present, height, &motion, Clock::Frame(window, cx))
    }

    /// [`Self::frame`] at `now`, with no frame requests and no budget: for tests.
    #[must_use]
    pub fn frame_at(
        &self,
        present: bool,
        height: Pixels,
        motion: &Motion,
        now: Instant,
        reduce_motion: bool,
    ) -> Option<BannerFrame> {
        self.step(present, height, motion, Clock::At(now, reduce_motion))
    }

    fn step(
        &self,
        present: bool,
        height: Pixels,
        m: &Motion,
        mut clock: Clock<'_>,
    ) -> Option<BannerFrame> {
        let reduced = clock.reduce_motion();
        let text_policy = choreography::banner_text(m).presence;
        let text = clock.presence(&self.text, present, &text_policy);
        // Going, the text fades out before the bar shrinks.
        let target_open = present || text.should_render();
        let row = if target_open {
            Sprung::PaneOpen
        } else {
            Sprung::PaneClose
        };
        let mut policy = choreography::sprung(m, row);
        // The spring runs from 0 to 1; its tolerance is in pixels of the bar's height.
        policy.epsilon /= height.as_f32();
        let target = if target_open { 1.0 } else { 0.0 };
        let open = clock.spring(&self.bar, target, &policy).clamp(0.0, 1.0);
        let frame = if reduced {
            // At full height with the reduced fade; going is instant.
            BannerFrame {
                open: if text.should_render() { 1.0 } else { 0.0 },
                opacity: text.opacity(),
                text: 1.0,
                interactive: present,
            }
        } else {
            BannerFrame {
                open,
                opacity: 1.0,
                text: text.opacity(),
                interactive: present,
            }
        };
        (present || frame.open > 0.0 || text.should_render()).then_some(frame)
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

    fn height() -> Pixels {
        px(33.0)
    }

    #[test]
    fn a_banner_shown_at_first_is_there_at_once() {
        let m = motion();
        let t0 = Instant::now();
        let shown = BannerMotion::new().frame_at(true, height(), &m, t0, false);
        let shown = shown.expect("drawn");
        assert_eq!((shown.open, shown.text, shown.opacity), (1.0, 1.0, 1.0));
        let gone = BannerMotion::new().frame_at(false, height(), &m, t0, false);
        assert_eq!(gone, None);
    }

    #[test]
    fn it_grows_then_its_text_fades_in_and_going_runs_backwards() {
        let m = motion();
        let t0 = Instant::now();
        let banner = BannerMotion::new();
        let _ = banner.frame_at(false, height(), &m, t0, false);
        let start = banner
            .frame_at(true, height(), &m, t0, false)
            .expect("growing");
        assert_eq!(start.text, 0.0, "the text waits for delay-content");
        let mid = banner
            .frame_at(true, height(), &m, t0 + MS * 60, false)
            .expect("growing");
        assert!(mid.open > 0.0 && mid.open < 1.0, "on its way: {}", mid.open);
        let mut t = t0 + MS * 60;
        for _ in 0..200 {
            t += MS * 16;
            let _ = banner.frame_at(true, height(), &m, t, false);
        }
        let shown = banner
            .frame_at(true, height(), &m, t, false)
            .expect("shown");
        assert_eq!((shown.open, shown.text), (1.0, 1.0));

        // Going: the text fades first while the bar keeps its height…
        let first = banner
            .frame_at(false, height(), &m, t, false)
            .expect("going");
        assert!(!first.interactive, "a going banner's action does nothing");
        assert_eq!(first.open, 1.0);
        // …then the bar shrinks and the banner goes.
        let mut gone = false;
        for _ in 0..200 {
            t += MS * 16;
            if banner.frame_at(false, height(), &m, t, false).is_none() {
                gone = true;
                break;
            }
        }
        assert!(gone, "it shrinks away and stops drawing");
    }

    #[test]
    fn under_reduce_motion_it_fades_in_at_full_height_and_goes_at_once() {
        let m = motion();
        let t0 = Instant::now();
        let banner = BannerMotion::new();
        let _ = banner.frame_at(false, height(), &m, t0, true);
        let first = banner
            .frame_at(true, height(), &m, t0, true)
            .expect("fading");
        assert_eq!(first.open, 1.0, "at full height at once");
        assert_eq!(first.text, 1.0, "the bar fades as one");
        let half = m.duration.reduced.enter / 2;
        let mid = banner
            .frame_at(true, height(), &m, t0 + half, true)
            .expect("fading");
        assert!(mid.opacity > 0.0 && mid.opacity < 1.0, "{}", mid.opacity);
        let later = t0 + m.duration.reduced.enter * 2;
        let _ = banner.frame_at(true, height(), &m, later, true);
        assert_eq!(
            banner.frame_at(false, height(), &m, later, true),
            None,
            "going is instant"
        );
    }

    #[test]
    fn zeroed_motion_shows_and_hides_at_once() {
        let m = motion().zeroed();
        let t0 = Instant::now();
        let banner = BannerMotion::new();
        let _ = banner.frame_at(false, height(), &m, t0, false);
        let shown = banner
            .frame_at(true, height(), &m, t0, false)
            .expect("shown");
        assert_eq!((shown.open, shown.text), (1.0, 1.0));
        assert_eq!(banner.frame_at(false, height(), &m, t0, false), None);
    }
}
