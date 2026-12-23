//! Finding members on the server: how many requests typing makes.

use std::time::Duration;

use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, Member, MemberPage, Moment, Reply,
};

use super::super::members::{ANSWERS, FRESH, MemberSearch, PAGE};
use crate::tests::{id, ws};

pub(super) fn member(username: &str, name: &str) -> Member {
    Member {
        person: id(username),
        username: username.into(),
        display_name: name.into(),
        nickname: String::new(),
        joined_at_ms: 0,
        roles: vec![],
        role_until_ms: None,
        group: None,
        timed_out_until_ms: None,
        awaiting_rules: false,
        rules_agreed_at_ms: None,
    }
}

pub(super) fn page(members: Vec<Member>, total: u32) -> Reply {
    Reply::Directory(DirectoryReply::Members(MemberPage {
        members,
        total,
        groups: vec![],
    }))
}

/// A server of 50,000 people that answers when told to, counting what it
/// was asked.
#[derive(Default)]
struct Server {
    asked: Vec<String>,
    last: CommandId,
}

impl Server {
    fn typed(&mut self, search: &mut MemberSearch, query: &str) {
        if let Some(ask) = search.typed(ws(), query, Moment::ZERO) {
            assert_eq!((ask.limit, ask.offset), (PAGE, 0), "never them all");
            self.last += 1;
            search.sent(self.last, &ask.query);
            self.asked.push(ask.query);
        }
    }

    /// Answers the one on its way with a page of many.
    fn answers(&mut self, search: &mut MemberSearch) {
        let people = (0..PAGE)
            .map(|n| member(&format!("p{n}"), &format!("Mei {n}")))
            .collect();
        assert!(search.answered(self.last, &Ok(page(people, 50_000)), Moment::ZERO));
        if let Some(next) = search.take_next() {
            self.typed(search, &next);
        }
    }
}

#[test]
fn typing_fast_asks_for_the_first_letters_then_only_what_is_there_now() {
    let (mut server, mut search) = (Server::default(), MemberSearch::default());
    for typed in ["", "m", "me", "mei", "mei ", "mei c", "mei ch", "mei chen"] {
        server.typed(&mut search, typed);
    }
    assert_eq!(server.asked, [""], "one at a time");
    server.answers(&mut search);
    assert_eq!(server.asked, ["", "mei chen"]);
    server.answers(&mut search);
    assert_eq!(server.asked.len(), 2, "nothing left to ask");
    // Deleting back to what was asked already asks nothing.
    server.typed(&mut search, "mei chen");
    server.typed(&mut search, "");
    assert_eq!(server.asked.len(), 2);
}

#[test]
fn an_answer_with_everyone_in_it_answers_all_further_typing() {
    let mut search = MemberSearch::default();
    assert!(search.typed(ws(), "", Moment::ZERO).is_some());
    search.sent(1, "");
    let people = vec![member("mei", "Mei Chen"), member("sam", "Sam Okafor")];
    search.answered(1, &Ok(page(people, 2)), Moment::ZERO);
    for typed in ["m", "me", "s", "zz"] {
        assert!(search.typed(ws(), typed, Moment::ZERO).is_none(), "{typed}");
    }
    assert!(search.found("s").1);
}

#[test]
fn an_answer_goes_stale_and_only_the_last_few_are_kept() {
    let mut search = MemberSearch::default();
    for n in 0..=ANSWERS {
        let query = format!("q{n}");
        assert!(search.typed(ws(), &query, Moment::ZERO).is_some());
        let id = n as u64;
        search.sent(id, &query);
        search.answered(id, &Ok(page(vec![], 9)), Moment::ZERO);
    }
    assert!(!search.answered_for("q0"), "the oldest went");
    assert!(search.answered_for("q1"));
    let later = Moment::ZERO + FRESH + Duration::from_secs(1);
    assert!(search.typed(ws(), "q1", later).is_some(), "asked again");
}

#[test]
fn one_that_failed_isnt_asked_again_until_something_else_is_typed() {
    let mut search = MemberSearch::default();
    assert!(search.typed(ws(), "mei", Moment::ZERO).is_some());
    search.sent(1, "mei");
    search.answered(1, &Err(BackendError::NotUnderstood), Moment::ZERO);
    assert!(search.failed("mei"));
    assert!(search.typed(ws(), "mei", Moment::ZERO).is_none(), "no loop");
    assert!(search.typed(ws(), "mei c", Moment::ZERO).is_some());
}

#[test]
fn an_answer_that_never_comes_or_comes_late_is_dropped() {
    let mut search = MemberSearch::default();
    assert!(search.typed(ws(), "mei", Moment::ZERO).is_some());
    search.sent(1, "mei");
    search.reconnected();
    assert!(search.typed(ws(), "mei", Moment::ZERO).is_some(), "again");
    search.sent(2, "mei");
    assert!(!search.answered(1, &Ok(page(vec![], 0)), Moment::ZERO));
    // Another workspace: the first one's answer isn't its people.
    assert!(search.typed(id("other"), "mei", Moment::ZERO).is_some());
    assert!(!search.answered(2, &Ok(page(vec![], 0)), Moment::ZERO));
}
