//! Type-ahead: typing letters in a list jumps to the next item whose label starts with them.

use std::time::{Duration, Instant};

/// What has been typed so far, and when.
///
/// The time and the pause come from the caller: [`super::RovingList`] passes the executor's
/// clock (`cx.background_executor().now()`, which tests can advance, never the real one) and
/// `delay-type-ahead` from the theme.
#[derive(Debug, Default, Clone)]
pub struct TypeAhead {
    typed: String,
    last: Option<Instant>,
}

impl TypeAhead {
    /// Starts a new search (after an arrow key or a click).
    pub fn reset(&mut self) {
        self.typed.clear();
        self.last = None;
    }

    /// Adds `typed` and returns the item to jump to, if any. A pause longer than `reset`
    /// (`delay-type-ahead`) since the last letter starts a new search.
    ///
    /// One letter (or the same letter repeated) cycles through the items that start with it,
    /// beginning after `current`; a longer prefix keeps the current item while it still
    /// matches. Matching ignores case.
    pub fn find<S: AsRef<str>>(
        &mut self,
        typed: &str,
        now: Instant,
        reset: Duration,
        labels: &[S],
        current: usize,
    ) -> Option<usize> {
        if self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) > reset)
        {
            self.typed.clear();
        }
        self.last = Some(now);
        self.typed.push_str(&typed.to_lowercase());

        let n = labels.len();
        let first = self.typed.chars().next()?;
        let repeated = self.typed.chars().all(|c| c == first);
        let (needle, start) = if repeated {
            (first.to_string(), current + 1)
        } else {
            (self.typed.clone(), current)
        };
        (0..n).map(|k| (start + k) % n).find(|&i| {
            labels
                .get(i)
                .is_some_and(|label| label.as_ref().to_lowercase().starts_with(&needle))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESET: Duration = Duration::from_secs(1);

    #[test]
    fn type_ahead_cycles_and_matches_prefixes() {
        let labels = ["general", "design", "dev-ops", "Deploys", "music"];
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut ta = TypeAhead::default();
        // One letter: the next match after the current item, cycling.
        assert_eq!(ta.find("d", ms(0), RESET, &labels, 0), Some(1));
        assert_eq!(
            ta.find("d", ms(100), RESET, &labels, 1),
            Some(2),
            "dd cycles"
        );
        assert_eq!(
            ta.find("d", ms(200), RESET, &labels, 2),
            Some(3),
            "case-insensitive"
        );
        assert_eq!(ta.find("d", ms(300), RESET, &labels, 3), Some(1), "wraps");
        // A pause starts over; a longer prefix keeps the current item if it matches.
        assert_eq!(ta.find("d", ms(2000), RESET, &labels, 4), Some(1));
        assert_eq!(ta.find("e", ms(2100), RESET, &labels, 1), Some(1));
        assert_eq!(
            ta.find("p", ms(2200), RESET, &labels, 1),
            Some(3),
            "dep → Deploys"
        );
        assert_eq!(ta.find("x", ms(5000), RESET, &labels, 0), None);
        assert_eq!(
            TypeAhead::default().find("a", t0, RESET, &[] as &[&str], 0),
            None
        );
    }

    #[test]
    fn a_clock_that_goes_back_never_panics() {
        let t0 = Instant::now() + Duration::from_secs(10);
        let mut ta = TypeAhead::default();
        assert_eq!(ta.find("m", t0, RESET, &["music"], 0), Some(0));
        let earlier = t0 - Duration::from_secs(5);
        assert_eq!(ta.find("u", earlier, RESET, &["music"], 0), Some(0), "mu");
    }
}
