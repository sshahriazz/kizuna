//! The shared people picker for a private channel (owner D8): who is offered, how many at once,
//! and what is left after the server took some and refused others.

use kizuna_client_core::backend::Member;
use kizuna_client_core::backend::directory::limits::MEMBERS_PAGE_MAX;
use kizuna_client_core::backend::people::PEOPLE_MAX;
use kizuna_client_core::mock::ME_ID;
use kizuna_client_engine::{DirectoryIntent, Intent};

use super::picker::{
    ADD_AT_ONCE_MAX, ADD_PEOPLE, NOBODY_FOUND, PEOPLE, Picked, Picker, PickerMode,
    TOO_MANY_AT_ONCE, TYPE_MORE,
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
    let asks = |p: &Picker| match p.search("me".into()) {
        Intent::Directory(DirectoryIntent::FetchMembers { query }) => {
            assert_eq!((query.workspace, query.query.as_str()), (ws(), "me"));
            Some(query.limit)
        }
        _ => None,
    };
    assert_eq!(asks(&p), Some(PEOPLE_MAX + 2), "room for you and Mei");
    let full: Vec<String> = (0..300).map(|n| format!("p{n}")).collect();
    let full: Vec<&str> = full.iter().map(String::as_str).collect();
    assert_eq!(asks(&to_channel(&full)), Some(MEMBERS_PAGE_MAX));
    let first = PickerMode::FirstIn { workspace: ws() };
    assert_eq!(asks(&Picker::new(first, Some(ME_ID))), Some(PEOPLE_MAX + 1));
    p.set_query("m");
    p.set_query("me");
    let me = Picked {
        id: ME_ID,
        name: "Me".into(),
    };
    p.searched("me", vec![me, person("mei"), person("meiko")]);
    let found: Vec<&str> = p.found().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(found, ["meiko"]);
    assert_eq!(asks(&Picker::new(PickerMode::New, None)), None, "everyone");
}

fn member(handle: &str, nickname: &str) -> Member {
    Member {
        person: id(handle),
        username: handle.into(),
        display_name: String::new(),
        nickname: nickname.into(),
        joined_at_ms: 1,
        roles: Vec::new(),
        role_until_ms: None,
        group: None,
        timed_out_until_ms: None,
        awaiting_rules: false,
        rules_agreed_at_ms: None,
    }
}

#[test]
fn members_found_are_called_as_here_and_everyone_in_it_already_is_said() {
    let mut p = to_channel(&["mei"]);
    p.set_query("me");
    let found = [member("mei", ""), member("meg", "Meg (Design)")];
    assert!(p.members_found("me", &found, 2));
    let names: Vec<&str> = p.found().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Meg (Design)"]);
    assert_eq!(p.status(), None);
    // All those answered with are in it, and more have the name: not "No one found".
    p.set_query("mei");
    assert!(p.members_found("mei", &found[..1], 140));
    assert_eq!(p.status().as_deref(), Some(TYPE_MORE));
    p.set_query("meix");
    assert!(p.members_found("meix", &[], 0));
    assert_eq!(p.status().as_deref(), Some(NOBODY_FOUND));
    // However many come, as many are offered as a search for anyone offers.
    p.set_query("m");
    p.set_query("me");
    let many: Vec<Member> = (0..60).map(|n| member(&format!("m{n}"), "")).collect();
    assert!(p.members_found("me", &many, 60));
    assert_eq!(p.found().len(), PEOPLE_MAX as usize);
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
