//! The shared people picker for a private channel (owner D8): who is offered, how many at once,
//! and what is left after the server took some and refused others.

use kizuna_client_core::mock::ME_ID;

use super::picker::{
    ADD_AT_ONCE_MAX, ADD_PEOPLE, PEOPLE, Picked, Picker, PickerMode, TOO_MANY_AT_ONCE,
};
use crate::tests::{id, ws};

fn person(handle: &str) -> Picked {
    Picked {
        id: id(handle),
        name: handle.into(),
    }
}

fn to_channel(already: &[&str]) -> Picker {
    let mode = PickerMode::ToChannel {
        workspace: ws(),
        channel: id("mods"),
        already: already.iter().map(|p| id(p)).collect(),
    };
    Picker::new(mode, Some(ME_ID))
}

#[test]
fn a_channel_s_picker_searches_its_workspace_and_leaves_out_those_in_it() {
    let mut p = to_channel(&["mei"]);
    assert_eq!((p.title(), p.label()), (ADD_PEOPLE, PEOPLE));
    assert_eq!(p.workspace(), Some(ws()));
    p.set_query("m");
    p.set_query("me");
    let me = Picked {
        id: ME_ID,
        name: "Me".into(),
    };
    p.searched("me", vec![me, person("mei"), person("meiko")]);
    let found: Vec<&str> = p.found().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(found, ["meiko"]);
    assert_eq!(Picker::new(PickerMode::New, None).workspace(), None);
}

#[test]
fn a_new_search_keeps_the_people_found_until_its_answer_and_chooses_none_of_them() {
    let mut p = to_channel(&[]);
    p.set_query("me");
    p.searched("me", vec![person("mei")]);
    assert_eq!(p.current(), Some(0));
    assert_eq!(p.set_query("ai").as_deref(), Some("ai"));
    assert_eq!(p.found().len(), 1, "still there");
    assert_eq!(
        p.current(),
        None,
        "Enter chooses nobody the new words don't name"
    );
    assert!(!p.searched("me", vec![person("late")]), "an older answer");
    assert_eq!(p.found()[0].name, "mei");
    assert!(p.searched("ai", vec![person("aiko")]));
    assert_eq!((p.found()[0].name.as_str(), p.current()), ("aiko", Some(0)));
}

#[test]
fn those_added_go_and_those_refused_stay_with_why() {
    let mut p = to_channel(&[]);
    p.set_query("pp");
    p.searched("pp", vec![person("mei"), person("aiko")]);
    assert_eq!(p.toggle(0), Ok(true));
    assert_eq!(p.toggle(1), Ok(true));
    p.added(id("mei"));
    p.refused(id("aiko"), "Not a member.");
    assert_eq!(p.chosen(), [person("aiko")]);
    assert_eq!(p.problems(), ["aiko: Not a member."]);
    assert!(p.found().iter().all(|f| f.name != "mei"));
    p.set_query("me");
    p.searched("me", vec![person("mei")]);
    assert!(p.found().is_empty(), "in it now: not offered again");
    p.try_again();
    assert!(p.problems().is_empty() && p.ready());
    p.refused(id("aiko"), "Not a member.");
    assert!(p.remove(id("aiko")), "or dropped, its reason with them");
    assert!(p.problems().is_empty() && !p.ready());
}

#[test]
fn a_channel_takes_twenty_at_a_time() {
    let mut p = to_channel(&[]);
    p.set_query("pp");
    let many: Vec<Picked> = (0..=ADD_AT_ONCE_MAX)
        .map(|n| person(&format!("p{n}")))
        .collect();
    p.searched("pp", many);
    for n in 0..ADD_AT_ONCE_MAX {
        assert_eq!(p.toggle(n), Ok(true));
    }
    assert_eq!(p.toggle(ADD_AT_ONCE_MAX), Err(TOO_MANY_AT_ONCE));
}
