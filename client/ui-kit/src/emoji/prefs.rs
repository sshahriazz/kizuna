//! `EmojiPrefs` (docs/04 §8.8.4 "Frequently used", "Skin tones"; contracts/catalog.toml
//! `[[local]] EmojiPrefs`): up to 16 frequently used emoji, each with a use count and when it
//! was last used, and the skin tone. Kept on this device: the app loads it into the kit with
//! [`set`] and saves it when the kit's copy changes (observe the [`PrefsGlobal`] global).
//!
//! - The section is ordered by count, then by the latest use.
//! - Picking an emoji (or a variant) counts one use. When the list is full, a new emoji
//!   replaces the least used one (the oldest on a tie).
//! - When any count reaches 50, every count is halved (rounded up), so old favourites fade.
//! - Until the first use it shows 👍 ❤️ 😂 🎉 😮 😢 🙏 👀.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{App, Global};

use super::catalog::SkinTone;

/// The most emoji Frequently used holds.
pub const FREQUENT_MAX: usize = 16;

/// A count that reaches this halves every count.
pub const HALVE_AT: u32 = 50;

/// What Frequently used shows until the first use.
pub const DEFAULT_FREQUENT: [&str; 8] = [
    "\u{1f44d}",
    "\u{2764}\u{fe0f}",
    "\u{1f602}",
    "\u{1f389}",
    "\u{1f62e}",
    "\u{1f622}",
    "\u{1f64f}",
    "\u{1f440}",
];

/// One frequently used emoji.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    /// The emoji as picked, fully qualified: a base emoji (shown in your tone) or a variant.
    pub emoji: String,
    pub count: u32,
    /// When it was last used, in seconds since the Unix epoch; never the same for two uses.
    pub last: u64,
}

/// The picker's preferences on this device.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EmojiPrefs {
    uses: Vec<Use>,
    tone: SkinTone,
}

impl EmojiPrefs {
    /// Preferences as stored: `uses` (any order; the first 16 by count are kept) and `tone`.
    #[must_use]
    pub fn new(mut uses: Vec<Use>, tone: SkinTone) -> Self {
        uses.retain(|u| u.count > 0 && !u.emoji.is_empty());
        sort(&mut uses);
        uses.truncate(FREQUENT_MAX);
        Self { uses, tone }
    }

    /// The skin tone you chose.
    #[must_use]
    pub const fn tone(&self) -> SkinTone {
        self.tone
    }

    pub const fn set_tone(&mut self, tone: SkinTone) {
        self.tone = tone;
    }

    /// Every entry, ordered by count, then by the latest use (to store them).
    #[must_use]
    pub fn uses(&self) -> &[Use] {
        &self.uses
    }

    /// What Frequently used shows: the entries in order, or the defaults until the first use.
    #[must_use]
    pub fn frequent(&self) -> Vec<&str> {
        if self.uses.is_empty() {
            DEFAULT_FREQUENT.to_vec()
        } else {
            self.uses.iter().map(|u| u.emoji.as_str()).collect()
        }
    }

    /// How often `emoji` was used (0 if it isn't in the list).
    #[must_use]
    pub fn count(&self, emoji: &str) -> u32 {
        self.uses
            .iter()
            .find(|u| u.emoji == emoji)
            .map_or(0, |u| u.count)
    }

    /// Counts one use of `emoji` now.
    pub fn used(&mut self, emoji: &str) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.used_at(emoji, now);
    }

    /// Counts one use of `emoji` at `now` (seconds since the epoch; a later use in the same
    /// second is still later).
    pub fn used_at(&mut self, emoji: &str, now: u64) {
        let latest = self.uses.iter().map(|u| u.last).max().unwrap_or(0);
        let stamp = now.max(latest.saturating_add(1));
        match self.uses.iter_mut().find(|u| u.emoji == emoji) {
            Some(entry) => {
                entry.count = entry.count.saturating_add(1);
                entry.last = stamp;
            }
            None => {
                if self.uses.len() >= FREQUENT_MAX
                    && let Some(least) = self
                        .uses
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, u)| (u.count, u.last))
                        .map(|(i, _)| i)
                {
                    self.uses.remove(least);
                }
                self.uses.push(Use {
                    emoji: emoji.to_owned(),
                    count: 1,
                    last: stamp,
                });
            }
        }
        if self.uses.iter().any(|u| u.count >= HALVE_AT) {
            for entry in &mut self.uses {
                entry.count = entry.count.div_ceil(2);
            }
        }
        sort(&mut self.uses);
    }
}

fn sort(uses: &mut [Use]) {
    uses.sort_by(|a, b| b.count.cmp(&a.count).then(b.last.cmp(&a.last)));
}

/// The kit's copy of the preferences. The app observes it (`cx.observe_global`) to save.
#[derive(Debug, Default)]
pub struct PrefsGlobal(pub EmojiPrefs);

impl Global for PrefsGlobal {}

/// The preferences the picker uses now.
#[must_use]
pub fn get(cx: &App) -> EmojiPrefs {
    cx.try_global::<PrefsGlobal>()
        .map(|g| g.0.clone())
        .unwrap_or_default()
}

/// Loads `prefs` (the app's stored copy) into the kit.
pub fn set(prefs: EmojiPrefs, cx: &mut App) {
    cx.set_global(PrefsGlobal(prefs));
}

/// Changes the kit's copy (a pick, a new tone); observers of [`PrefsGlobal`] hear it.
pub fn update(cx: &mut App, change: impl FnOnce(&mut EmojiPrefs)) {
    let mut prefs = get(cx);
    change(&mut prefs);
    set(prefs, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn until_the_first_use_it_shows_the_defaults() {
        let prefs = EmojiPrefs::default();
        assert_eq!(prefs.frequent(), DEFAULT_FREQUENT);
        assert_eq!(prefs.tone(), SkinTone::Default);
    }

    #[test]
    fn ordered_by_count_then_latest_use() {
        let mut prefs = EmojiPrefs::default();
        prefs.used_at("a", 10);
        prefs.used_at("b", 10);
        prefs.used_at("a", 11);
        prefs.used_at("c", 12);
        assert_eq!(
            prefs.frequent(),
            ["a", "c", "b"],
            "a twice; c is later than b"
        );
        assert_eq!(prefs.count("a"), 2);
        let stamps: Vec<u64> = prefs.uses().iter().map(|u| u.last).collect();
        assert!(stamps.iter().all(|s| *s >= 10), "{stamps:?}");
    }

    #[test]
    fn a_full_list_drops_its_least_used_and_oldest() {
        let mut prefs = EmojiPrefs::default();
        for i in 0..FREQUENT_MAX {
            let name = format!("e{i}");
            prefs.used_at(&name, i as u64);
            if i != 3 && i != 5 {
                prefs.used_at(&name, 100 + i as u64);
            }
        }
        prefs.used_at("new", 300);
        assert_eq!(prefs.uses().len(), FREQUENT_MAX);
        assert_eq!(
            prefs.count("e3"),
            0,
            "the least used went, the oldest of the two"
        );
        assert_eq!(prefs.count("e5"), 1, "the newer of the two stays");
        assert_eq!(prefs.count("new"), 1);
    }

    #[test]
    fn a_count_reaching_fifty_halves_every_count_rounded_up() {
        let mut prefs = EmojiPrefs::default();
        prefs.used_at("rare", 1);
        for t in 0..u64::from(HALVE_AT - 1) {
            prefs.used_at("often", 2 + t);
        }
        assert_eq!(prefs.count("often"), HALVE_AT - 1);
        prefs.used_at("often", 1_000);
        assert_eq!(prefs.count("often"), HALVE_AT / 2);
        assert_eq!(prefs.count("rare"), 1, "1 halves to 1");
    }

    #[test]
    fn stored_preferences_are_trimmed_and_ordered() {
        let uses = (0..20)
            .map(|i| Use {
                emoji: format!("e{i}"),
                count: i,
                last: u64::from(i),
            })
            .collect();
        let prefs = EmojiPrefs::new(uses, SkinTone::Dark);
        assert_eq!(prefs.uses().len(), FREQUENT_MAX);
        assert_eq!(prefs.frequent().first(), Some(&"e19"));
        assert_eq!(prefs.count("e0"), 0, "a zero count isn't kept");
        assert_eq!(prefs.tone(), SkinTone::Dark);
    }
}
