//! The app's people book (G39; docs/04 §9.7 "Avatar"): what the host knows of the people avatars
//! show beyond what each screen says, added as an avatar draws, so the colour someone chose and
//! their uploaded picture show wherever their avatar is (a message, a member row, a card, a
//! stack, a chip, a table cell, a menu row, the account strip) without each screen asking.
//!
//! The host gives the book once ([`set_people_book`]); a screen builds a [`Person`] from the id
//! and name it has, and the avatar asks the book for the rest by that id each time it draws.
//! The book answers from what the host already holds (no fetch, no allocation of text): a
//! person it doesn't know is drawn as the screen built them. A face the screen set itself (its
//! picture, a given hue, [`Person::as_is`]) is never changed. Without a book (the Gallery, a
//! screen tested alone) every avatar is drawn as built.

use std::rc::Rc;

use gpui::{App, Global};

use super::Person;
use crate::media::MediaSource;

/// What the host knows of a person ([`PeopleBook::known`]).
#[derive(Clone, Default)]
pub struct Known {
    /// It is the person signed in: your own hue, unless you chose a colour.
    pub you: bool,
    /// The colour they chose (`picture_colour`, 0 to 15), if any.
    pub colour: Option<u32>,
    /// Their uploaded picture, as the host reads it (one source per picture, read once it can
    /// be: `MediaSource::once_ready`).
    pub picture: Option<MediaSource>,
}

/// The host's people book: what it knows of the person with account `id`, from what it holds
/// now. Called each time an avatar of a person built without a picture draws, so cheap.
pub trait PeopleBook: 'static {
    /// What the host knows of account `id`; `None` if nothing beyond the screen's.
    fn known(&self, id: &str, cx: &App) -> Option<Known>;
}

struct Book(Rc<dyn PeopleBook>);

impl Global for Book {}

/// The app's people book from now on (once, as the app starts its session).
pub fn set_people_book(book: impl PeopleBook, cx: &mut App) {
    cx.set_global(Book(Rc::new(book)));
}

/// `person` as their avatar draws them now: with what the people book knows of them added,
/// unless the screen set their face itself; `None` if nothing changes.
#[must_use]
pub fn dressed(person: &Person, cx: &App) -> Option<Person> {
    if !person.dress {
        return None;
    }
    let book = Rc::clone(&cx.try_global::<Book>()?.0);
    let known = book.known(person.id(), cx)?;
    Some(person.clone().known(known.you, known.colour, known.picture))
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::avatar::Hue;

    /// Knows "acc-1", who chose colour 12 and has a picture, and "me", who is you.
    struct Fake;

    impl PeopleBook for Fake {
        fn known(&self, id: &str, _: &App) -> Option<Known> {
            match id {
                "acc-1" => Some(Known {
                    you: false,
                    colour: Some(12),
                    picture: Some(MediaSource::bytes("p1", [0_u8; 0])),
                }),
                "me" => Some(Known {
                    you: true,
                    ..Known::default()
                }),
                _ => None,
            }
        }
    }

    #[gpui::test]
    fn the_book_adds_what_the_screen_did_not_say(cx: &mut TestAppContext) {
        let plain = Person::new("acc-1", "Mei Chen");
        assert!(cx.update(|cx| dressed(&plain, cx)).is_none(), "no book yet");
        cx.update(|cx| set_people_book(Fake, cx));
        let mei = cx.update(|cx| dressed(&plain, cx)).expect("known");
        assert_eq!(mei.hue(), Hue::Slot(12));
        assert_eq!(mei.picture_source().map(|s| s.key().as_ref()), Some("p1"));
        let me = cx.update(|cx| dressed(&Person::new("me", "Ada"), cx));
        assert_eq!(me.map(|p| p.hue()), Some(Hue::You));
        // Not known: drawn as built.
        assert!(
            cx.update(|cx| dressed(&Person::new("acc-2", "Ren"), cx))
                .is_none()
        );
        // A face the screen set itself is never changed.
        let edited = Person::new("acc-1", "Mei").coloured(Some(2)).as_is();
        assert!(cx.update(|cx| dressed(&edited, cx)).is_none());
        let pictured = Person::new("acc-1", "Mei").picture(MediaSource::bytes("mine", [0_u8; 0]));
        assert!(cx.update(|cx| dressed(&pictured, cx)).is_none());
        let workspace = Person::workspace("acc-1", "Acme", None);
        assert!(cx.update(|cx| dressed(&workspace, cx)).is_none());
    }
}
