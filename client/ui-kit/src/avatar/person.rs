//! Who an avatar shows (docs/04 §9.7 "Avatar", §2.2 people hues): a name, its initials, a
//! person hue picked by a stable hash of the account ID (your own hue is the accent's, reserved
//! for you), and maybe a picture. Built once by the caller when the person is known, and cloned
//! into each avatar (every part is shared), so drawing an avatar in a long list works out
//! nothing and allocates no text.

use gpui::{Hsla, SharedString};

use crate::Theme;
use crate::media::MediaSource;

/// A person hue (docs/04 §2.2): one of six slots, or yours. The same slot colours an avatar's
/// fallback fill (`avatar-1` … `avatar-6`, `avatar-self`) and, where names are coloured by
/// person, the name (`name-1` … `name-6`, `name-self`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hue {
    /// A people slot, `0..6`.
    Slot(u8),
    /// You: the accent's hue, which no one else gets.
    You,
}

impl Hue {
    /// How many people slots there are.
    pub const SLOTS: u8 = 6;

    /// Every hue: the six slots, then yours.
    pub const ALL: [Self; 7] = [
        Self::Slot(0),
        Self::Slot(1),
        Self::Slot(2),
        Self::Slot(3),
        Self::Slot(4),
        Self::Slot(5),
        Self::You,
    ];

    /// The slot for an account `id`: FNV-1a (32-bit) over its bytes, so it is the same on every
    /// run, build and platform (std's hashers are seeded or may change).
    #[must_use]
    pub fn of(id: &str) -> Self {
        let mut hash: u32 = 0x811c_9dc5;
        for byte in id.bytes() {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        // Always in 0..6, so the fallback never happens.
        Self::Slot(u8::try_from(hash % u32::from(Self::SLOTS)).unwrap_or(0))
    }

    /// The slot for a colour someone chose from a palette of their own (a workspace's icon
    /// colour, `0..`): the palette's colours take the six slots in turn, so the first six are
    /// six different hues.
    #[must_use]
    pub fn chosen(index: u32) -> Self {
        Self::Slot(u8::try_from(index % u32::from(Self::SLOTS)).unwrap_or(0))
    }

    /// The avatar fallback fill: `avatar-1` … `avatar-6`, or `avatar-self`.
    #[must_use]
    pub const fn fill(self, theme: &Theme) -> Hsla {
        let c = &theme.colors;
        match self {
            Self::Slot(0) => c.avatar_1,
            Self::Slot(1) => c.avatar_2,
            Self::Slot(2) => c.avatar_3,
            Self::Slot(3) => c.avatar_4,
            Self::Slot(4) => c.avatar_5,
            Self::Slot(_) => c.avatar_6,
            Self::You => c.avatar_self,
        }
    }

    /// The name colour, where names are coloured by person: `name-1` … `name-6`, or
    /// `name-self`.
    #[must_use]
    pub const fn name(self, theme: &Theme) -> Hsla {
        let c = &theme.colors;
        match self {
            Self::Slot(0) => c.name_1,
            Self::Slot(1) => c.name_2,
            Self::Slot(2) => c.name_3,
            Self::Slot(3) => c.name_4,
            Self::Slot(4) => c.name_5,
            Self::Slot(_) => c.name_6,
            Self::You => c.name_self,
        }
    }

    /// The fill's token name (`avatar-3`, `avatar-self`), as the contrast pairs write it.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Slot(0) => "avatar-1",
            Self::Slot(1) => "avatar-2",
            Self::Slot(2) => "avatar-3",
            Self::Slot(3) => "avatar-4",
            Self::Slot(4) => "avatar-5",
            Self::Slot(_) => "avatar-6",
            Self::You => "avatar-self",
        }
    }
}

/// Someone an avatar, a stack or a removable chip shows (or a workspace a tile shows: the same
/// parts). Plain data: the caller builds it when it learns of them and keeps it.
#[derive(Clone)]
pub struct Person {
    name: SharedString,
    /// The first and last words' initials (avatars from 28 px).
    initials: SharedString,
    /// The first word's initial (avatars below 28 px).
    initial: SharedString,
    hue: Hue,
    picture: Option<MediaSource>,
}

impl Person {
    /// Account `id` (it picks the hue) called `name` (their display name, as shown).
    #[must_use]
    pub fn new(id: &str, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        let (initial, initials) = initials(&name);
        Self {
            initial: initial.into(),
            initials: initials.into(),
            name,
            hue: Hue::of(id),
            picture: None,
        }
    }

    /// You: your own hue, the accent's.
    #[must_use]
    pub const fn you(mut self) -> Self {
        self.hue = Hue::You;
        self
    }

    /// Their picture: drawn through the app's picture cache ([`crate::media`]), so each
    /// avatar size decodes it at its own side, off the main thread. While it loads, the avatar
    /// shows the pulsing block in its shape; if it fails, their initials.
    #[must_use]
    pub fn picture(mut self, picture: MediaSource) -> Self {
        self.picture = Some(picture);
        self
    }

    /// In the colour chosen for it (a workspace's icon colour, [`Hue::chosen`]), whatever its
    /// ID hashes to.
    #[must_use]
    pub fn chosen_colour(mut self, index: u32) -> Self {
        self.hue = Hue::chosen(index);
        self
    }

    /// In `hue` whatever their account ID hashes to: the Gallery shows every hue with it.
    #[must_use]
    pub(crate) const fn in_hue(mut self, hue: Hue) -> Self {
        self.hue = hue;
        self
    }

    #[must_use]
    pub const fn name(&self) -> &SharedString {
        &self.name
    }

    #[must_use]
    pub const fn hue(&self) -> Hue {
        self.hue
    }

    #[must_use]
    pub const fn picture_source(&self) -> Option<&MediaSource> {
        self.picture.as_ref()
    }

    /// The initials an avatar `two` letters wide shows (one letter below 28 px).
    #[must_use]
    pub const fn initials(&self, two: bool) -> &SharedString {
        if two { &self.initials } else { &self.initial }
    }
}

impl std::fmt::Debug for Person {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Person")
            .field("name", &self.name)
            .field("initials", &self.initials)
            .field("hue", &self.hue)
            .field("picture", &self.picture.is_some())
            .finish()
    }
}

/// `(one, two)`: the first word's initial, and the first and last words' initials (one
/// initial for a one-word name), upper-cased. Empty for an empty name.
#[must_use]
pub fn initials(name: &str) -> (String, String) {
    let mut words = name.split_whitespace();
    let first = words.next().map(lead).unwrap_or_default();
    let last = words.next_back().map(lead).unwrap_or_default();
    let two = format!("{first}{last}");
    (first, two)
}

/// A word's first character, upper-cased (`ß` becomes `SS`, as Unicode says).
fn lead(word: &str) -> String {
    word.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contrast::{Kind, composite, layered, ratio};
    use crate::theme::hsla;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn initials_are_the_first_and_last_words() {
        assert_eq!(initials("Mei Chen"), ("M".into(), "MC".into()));
        assert_eq!(initials("  aiko  de la  cruz "), ("A".into(), "AC".into()));
        assert_eq!(initials("Mateo"), ("M".into(), "M".into()));
        assert_eq!(initials("陈美 林"), ("陈".into(), "陈林".into()));
        assert_eq!(initials(""), (String::new(), String::new()));
        assert_eq!(initials("élodie ßmith"), ("É".into(), "ÉSS".into()));
    }

    #[test]
    fn a_person_keeps_both_initials_and_their_hue() {
        let mei = Person::new("acc-42", "Mei Chen");
        assert_eq!(mei.initials(true).as_ref(), "MC");
        assert_eq!(mei.initials(false).as_ref(), "M");
        assert_eq!(mei.hue(), Hue::of("acc-42"));
        assert_eq!(mei.clone().you().hue(), Hue::You);
        assert!(mei.picture_source().is_none());
    }

    #[test]
    fn the_hue_is_stable_and_uses_every_slot() {
        // FNV-1a: pinned, so a person keeps their colour across builds.
        let empty = u8::try_from(0x811c_9dc5_u32 % 6).unwrap_or(u8::MAX);
        assert_eq!(Hue::of(""), Hue::Slot(empty));
        assert_eq!(Hue::of("acc-42"), Hue::of("acc-42"));
        let mut seen = [false; 6];
        for n in 0..200 {
            if let Hue::Slot(s) = Hue::of(&format!("account-{n}")) {
                seen[usize::from(s)] = true;
            }
        }
        assert!(seen.iter().all(|s| *s), "every slot is reached: {seen:?}");
    }

    #[test]
    fn initials_meet_text_contrast_on_every_person_hue() {
        for identity in Identity::ALL {
            let colors = &identity.tokens().colors;
            for variant in Variant::ALL {
                let theme = Theme::new(identity, variant, Density::Comfortable, 1.0);
                let minimum = Kind::Text.minimum(variant);
                let on = layered("text-on-avatar", colors, variant);
                for hue in Hue::ALL {
                    // The token the hue names is the colour it paints.
                    let fill = colors.get(hue.token()).map(|c| hsla(c[variant.index()]));
                    assert_eq!(fill, Some(hue.fill(&theme)), "{}", hue.token());
                    let (Some(on), Some(bg)) = (on, layered(hue.token(), colors, variant)) else {
                        panic!("{} is a colour token", hue.token());
                    };
                    let measured = ratio(composite(on, bg), bg);
                    assert!(
                        measured >= minimum,
                        "{} {}: initials on {} measure {measured:.2}:1, under {minimum}:1",
                        identity.name(),
                        variant.id(),
                        hue.token()
                    );
                }
            }
        }
    }
}
