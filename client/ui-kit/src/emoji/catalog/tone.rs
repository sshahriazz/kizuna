//! Skin tones (docs/04 §8.8.4 "Skin tones"): the default (yellow), then CLDR's five, light to
//! dark. The tone you choose applies to every emoji that takes one; emoji showing two people
//! take it for both.

/// The variation selector that asks for an emoji's colour form (U+FE0F).
pub(super) const VS16: char = '\u{fe0f}';

/// The first of the five skin-tone modifiers (U+1F3FB, light); the others follow it.
const FIRST_MODIFIER: u32 = 0x1F3FB;

/// Which skin tones an emoji takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tones {
    /// None (most emoji).
    #[default]
    None,
    /// One, for its one person or hand.
    One,
    /// One for each of its two people; your tone sets both.
    Two,
}

impl Tones {
    /// From the table's field (`0`, `1`, `2`).
    pub(super) fn from_field(field: &str) -> Self {
        match field {
            "1" => Self::One,
            "2" => Self::Two,
            _ => Self::None,
        }
    }
}

/// A skin tone you can choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub enum SkinTone {
    /// The yellow default: no modifier.
    #[default]
    Default,
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}

impl SkinTone {
    /// The six choices, in the popover's order.
    pub const ALL: [Self; 6] = [
        Self::Default,
        Self::Light,
        Self::MediumLight,
        Self::Medium,
        Self::MediumDark,
        Self::Dark,
    ];

    /// Its place among the five modifiers (light is 0), or `None` for the default.
    #[must_use]
    pub const fn index(self) -> Option<usize> {
        match self {
            Self::Default => None,
            Self::Light => Some(0),
            Self::MediumLight => Some(1),
            Self::Medium => Some(2),
            Self::MediumDark => Some(3),
            Self::Dark => Some(4),
        }
    }

    /// The tone a modifier character gives, if it is one.
    #[must_use]
    pub fn of_modifier(c: char) -> Option<Self> {
        let offset = (c as u32).checked_sub(FIRST_MODIFIER)?;
        Self::ALL.get(offset as usize + 1).copied()
    }

    /// Its modifier character, or `None` for the default.
    #[must_use]
    pub fn modifier(self) -> Option<char> {
        self.index()
            .and_then(|i| char::from_u32(FIRST_MODIFIER + i as u32))
    }

    /// CLDR's word for it ("medium-light"), as the skin-tone button says it ("Skin tone:
    /// medium-light") and as `EmojiPrefs` stores it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Light => "light",
            Self::MediumLight => "medium-light",
            Self::Medium => "medium",
            Self::MediumDark => "medium-dark",
            Self::Dark => "dark",
        }
    }

    /// The tone stored as [`Self::word`], or `None` for anything else.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.word() == word)
    }

    /// Its choice's accessible name: "Default skin tone", "Medium-light skin tone".
    #[must_use]
    pub fn name(self) -> String {
        let word = self.word();
        let mut chars = word.chars();
        let first: String = chars
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default();
        format!("{first}{} skin tone", chars.as_str())
    }

    /// ✋ in this tone: what the skin-tone button and its choices show.
    #[must_use]
    pub fn hand(self) -> String {
        let mut hand = String::from('\u{270b}');
        hand.extend(self.modifier());
        hand
    }
}

/// Whether `c` is one of the five skin-tone modifiers.
pub(super) fn is_modifier(c: char) -> bool {
    SkinTone::of_modifier(c).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_are_named_as_cldr_names_them() {
        let names: Vec<String> = SkinTone::ALL.iter().map(|t| t.name()).collect();
        assert_eq!(
            names,
            [
                "Default skin tone",
                "Light skin tone",
                "Medium-light skin tone",
                "Medium skin tone",
                "Medium-dark skin tone",
                "Dark skin tone",
            ]
        );
        for tone in SkinTone::ALL {
            assert_eq!(
                SkinTone::from_word(tone.word()),
                Some(tone),
                "stored and read back"
            );
        }
    }

    #[test]
    fn modifiers_map_to_tones_and_back() {
        assert_eq!(SkinTone::Default.modifier(), None);
        assert_eq!(SkinTone::Light.modifier(), Some('\u{1f3fb}'));
        assert_eq!(SkinTone::Dark.modifier(), Some('\u{1f3ff}'));
        for tone in &SkinTone::ALL[1..] {
            let m = tone.modifier().expect("a modifier");
            assert_eq!(SkinTone::of_modifier(m), Some(*tone));
            assert!(is_modifier(m));
        }
        assert!(!is_modifier('a'));
        assert_eq!(SkinTone::Medium.hand(), "\u{270b}\u{1f3fd}");
    }
}
