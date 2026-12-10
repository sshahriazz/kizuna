//! When a toast leaves by itself (docs/04 §9.9 *Toast*, as built in v1): `delay-toast` after
//! it arrives, paused while the pointer is on it or one of its buttons has focus, and
//! `delay-toast-resume` more once both have left. Errors stay until dismissed, and so does
//! every toast while motion is zeroed (a zero `delay-toast` means "no timer", in tests).

use std::time::{Duration, Instant};

/// One toast's timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Timer {
    /// When it leaves; none while it is held or stays.
    deadline: Option<Instant>,
    held: bool,
    stays: bool,
}

impl Timer {
    /// A timer started at `now` for `delay` (`delay-toast`); `stays` (an error, or asked for)
    /// never runs out.
    pub(super) fn start(now: Instant, delay: Duration, stays: bool) -> Self {
        let stays = stays || delay.is_zero();
        Self {
            deadline: if stays { None } else { now.checked_add(delay) },
            held: false,
            stays,
        }
    }

    /// Steps it at `now`: `hold` (the pointer on it, or focus in it) pauses it; letting go
    /// gives it `resume` (`delay-toast-resume`) more. Whether it has run out.
    pub(super) fn step(&mut self, now: Instant, hold: bool, resume: Duration) -> bool {
        if self.stays {
            return false;
        }
        if hold {
            self.held = true;
            self.deadline = None;
            return false;
        }
        if self.held {
            self.held = false;
            self.deadline = now.checked_add(resume);
        }
        self.deadline.is_some_and(|at| now >= at)
    }

    /// When it runs out, if it is running.
    pub(super) const fn deadline(&self) -> Option<Instant> {
        self.deadline
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_toast_leaves_after_its_delay() {
        let t0 = Instant::now();
        let mut timer = Timer::start(t0, MS * 5000, false);
        assert!(!timer.step(t0 + MS * 4999, false, MS * 2000));
        assert!(timer.step(t0 + MS * 5000, false, MS * 2000));
    }

    #[test]
    fn holding_it_pauses_the_timer_and_letting_go_resumes_it_for_the_resume_delay() {
        let t0 = Instant::now();
        let mut timer = Timer::start(t0, MS * 5000, false);
        assert!(!timer.step(t0 + MS * 1000, true, MS * 2000), "hovered");
        assert!(
            !timer.step(t0 + MS * 9000, true, MS * 2000),
            "still hovered: no timer"
        );
        assert_eq!(timer.deadline(), None);
        assert!(
            !timer.step(t0 + MS * 9500, false, MS * 2000),
            "let go: resumes"
        );
        assert_eq!(timer.deadline(), Some(t0 + MS * 11_500));
        assert!(!timer.step(t0 + MS * 11_499, false, MS * 2000));
        assert!(timer.step(t0 + MS * 11_500, false, MS * 2000));
    }

    #[test]
    fn errors_and_zeroed_motion_stay() {
        let t0 = Instant::now();
        let mut error = Timer::start(t0, MS * 5000, true);
        assert!(!error.step(t0 + MS * 60_000, false, MS * 2000));
        let mut zeroed = Timer::start(t0, Duration::ZERO, false);
        assert!(!zeroed.step(t0 + MS * 60_000, false, Duration::ZERO));
        assert_eq!(zeroed.deadline(), None);
    }
}
