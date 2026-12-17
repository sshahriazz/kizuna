//! Who the `@` picker offers.

use kizuna_client_core::backend::{Profile, Push};

use super::super::mentions::{FOUND_MAX, find};
use super::{Desk, mei};
use crate::tests::id;

fn names(desk: &Desk, query: &str) -> Vec<String> {
    find(&desk.engine, query)
        .into_iter()
        .map(|f| f.name)
        .collect()
}

#[test]
fn it_finds_by_name_then_word_then_anywhere_and_never_you() {
    let mut desk = Desk::new(vec![]);
    desk.say(Push::ProfileUpdated(Profile::new(
        id("mia"),
        "mia",
        "Amelia Mi",
    )));
    desk.say(Push::ProfileUpdated(Profile::new(
        id("sam"),
        "sam",
        "Sam Okafor",
    )));
    desk.say(Push::ProfileUpdated(Profile::new(
        id("tom"),
        "tomi",
        "Tom Mime",
    )));

    assert_eq!(names(&desk, "mei"), ["Mei Chen"]);
    // A word of the name; anywhere in it.
    assert_eq!(names(&desk, "mi"), ["Amelia Mi", "Tom Mime"]);
    assert_eq!(names(&desk, "am"), ["Amelia Mi", "Sam Okafor"]);
    assert_eq!(names(&desk, "fo"), ["Sam Okafor"]);
    assert_eq!(names(&desk, "MI"), names(&desk, "mi"));
    // Everyone known but you, by name.
    assert_eq!(
        names(&desk, ""),
        ["Amelia Mi", "Mei Chen", "Sam Okafor", "Tom Mime"]
    );
    assert!(names(&desk, "ada").is_empty(), "you aren't offered");
    assert!(names(&desk, "zz").is_empty());
}

#[test]
fn a_person_reads_with_their_username() {
    let desk = Desk::new(vec![]);
    let found = find(&desk.engine, "me");
    let first = found.first().expect("Mei");
    assert_eq!(
        (first.id, first.name.as_str(), first.username.as_str()),
        (mei(), "Mei Chen", "@mei")
    );
}

#[test]
fn it_lists_at_most_a_menu() {
    let mut desk = Desk::new(vec![]);
    for n in 0..12 {
        let name = format!("p{n}");
        desk.say(Push::ProfileUpdated(Profile::new(
            id(&name),
            &name,
            format!("Person {n:02}"),
        )));
    }
    assert_eq!(find(&desk.engine, "person").len(), FOUND_MAX);
}
