//! Who an avatar shows (docs/04 §9.7 "Avatar", §2.2 people hues): a name, its initials, a
//! person hue ([`Hue`]: the colour they chose, else one picked by a stable hash of the account
//! ID; your own hue is the accent's, reserved for you), and maybe a picture. Built once by the
//! caller when the person is known, and cloned into each avatar (every part is shared), so
//! drawing an avatar in a long list works out nothing and allocates no text. What the caller
//! doesn't know (the colour they chose, their uploaded picture, that it is you) the app's
//! people book adds as the avatar draws ([`super::book`]), unless the caller said it all.

use gpui::SharedString;

use super::Hue;
use crate::media::MediaSource;

/// Someone an avatar, a stack or a removable chip shows (or a workspace a tile shows: the same
/// parts). Plain data: the caller builds it when it learns of them and keeps it.
#[derive(Clone)]
pub struct Person {
    /// Their account ID, as the caller gave it (the people book knows them by it).
    id: SharedString,
    /// The people book may add what the caller didn't say ([`super::book`]): not for a
    /// workspace, a face in a given hue, or one whose picture or look the caller set.
    pub(crate) dress: bool,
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
            id: SharedString::from(id.to_owned()),
            dress: true,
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
        self.dress = false;
        self
    }

    /// Drawn exactly as built: the people book adds nothing (a face being edited, whose colour
    /// and picture aren't saved yet).
    #[must_use]
    pub const fn as_is(mut self) -> Self {
        self.dress = false;
        self
    }

    /// In their chosen picture colour (`colour`, 0 to 15, see [`Hue::person_colour`]); `None`,
    /// or one past the palette, keeps the hue they have (their account ID's, or yours).
    #[must_use]
    pub fn coloured(mut self, colour: Option<u32>) -> Self {
        if let Some(hue) = colour.and_then(Hue::person_colour) {
            self.hue = hue;
        }
        self
    }

    /// A workspace `id` called `name`, in its chosen icon colour (`colour`, see
    /// [`Hue::of_workspace`]): its rail tile's and its settings' face.
    #[must_use]
    pub fn workspace(id: &str, name: impl Into<SharedString>, colour: Option<u32>) -> Self {
        Self::new(id, name).in_hue(Hue::of_workspace(id, colour))
    }

    /// In `hue` whatever their account ID hashes to: the Gallery shows every hue with it.
    #[must_use]
    pub(crate) const fn in_hue(mut self, hue: Hue) -> Self {
        self.hue = hue;
        self.dress = false;
        self
    }

    /// Their account ID, as the caller gave it.
    #[must_use]
    pub const fn id(&self) -> &SharedString {
        &self.id
    }

    /// As the people book knows them: `you`, in `colour` if they chose one (it beats yours),
    /// with `picture` if they have one.
    pub(crate) fn known(
        mut self,
        you: bool,
        colour: Option<u32>,
        picture: Option<MediaSource>,
    ) -> Self {
        if you {
            self.hue = Hue::You;
        }
        self = self.coloured(colour);
        self.picture = picture.or(self.picture);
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
}
