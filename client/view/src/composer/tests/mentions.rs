//! Who the `@` picker offers, and where.

use kizuna_client_core::backend::{
    AccessReply, Channel, ConversationReply, Dm, DmPage, Moment, PersonId, Profile, Push, Reply,
    Role, Roles,
};
use kizuna_client_engine::{AccessIntent, ConversationIntent, Intent, Outcome};

use super::super::members::MemberSearch;
use super::super::mentions::{FOUND_MAX, Found, Who, find, nothing};
use super::super::words;
use super::members::{member, page};
use super::{Desk, NOW_MS, ada, mei, msg};
use crate::tests::{channel, id, list, ws};

fn found(desk: &Desk, members: &MemberSearch, query: &str) -> Vec<Found> {
    find(
        &desk.engine,
        desk.args.workspace,
        desk.args.channel,
        query,
        members,
    )
}

fn names(desk: &Desk, members: &MemberSearch, query: &str) -> Vec<String> {
    let name = |f: Found| match f.who {
        Who::Here => "@here".to_owned(),
        Who::Everyone => "@channel".to_owned(),
        Who::Person(_) | Who::Role(_) => f.name,
    };
    found(desk, members, query).into_iter().map(name).collect()
}

fn knows(desk: &mut Desk, username: &str, name: &str) {
    desk.say(Push::ProfileUpdated(Profile::new(
        id(username),
        username,
        name,
    )));
}

/// The server's answer to `query` in the workspace: `people`, of `total`.
fn answer(members: &mut MemberSearch, query: &str, people: &[(&str, &str)], total: u32) {
    assert!(members.typed(ws(), query, Moment::ZERO).is_some());
    members.sent(1, query, Moment::ZERO);
    let people = people.iter().map(|(u, n)| member(u, n)).collect();
    assert!(members.answered(1, &Ok(page(people, total)), Moment::ZERO));
}

/// #general, where you may mention everyone or not.
fn may_mention_everyone(desk: &mut Desk, may: bool) {
    let mut listed: Channel = channel("general", None, 0);
    listed.can_mention_everyone = may;
    let Outcome::Sent(asked) = desk.handle(Intent::FetchChannels { workspace: ws() }) else {
        panic!("asked")
    };
    let channels = ConversationReply::Channels(list(vec![], vec![listed]));
    desk.reply(asked, Ok(Reply::Conversation(channels)));
}

fn role(name: &str, is_base: bool, mentionable: bool, member_count: u32) -> Role {
    Role {
        id: id(name),
        workspace: ws(),
        name: name.into(),
        colour: None,
        position: 1,
        is_base,
        hoist: false,
        mentionable,
        member_count,
    }
}

fn with_roles(desk: &mut Desk) {
    let fetch = AccessIntent::FetchRoles { workspace: ws() };
    let Outcome::Sent(asked) = desk.handle(Intent::Access(fetch)) else {
        panic!("asked")
    };
    let roles = Roles {
        workspace: ws(),
        roles: vec![
            role("Member", true, true, 40),
            role("Designers", false, true, 12),
            role("Admins", false, false, 1),
        ],
        grants: vec![],
        my_position: 0,
    };
    desk.reply(asked, Ok(Reply::Access(AccessReply::Roles(roles))));
}

#[test]
fn a_member_never_seen_here_is_found_by_the_server() {
    let desk = Desk::new(vec![]);
    let mut members = MemberSearch::default();
    assert!(names(&desk, &members, "zoe").is_empty(), "nobody known");
    answer(&mut members, "zoe", &[("zoe", "Zoe Baker")], 1);
    let rows = found(&desk, &members, "zoe");
    assert_eq!(rows.len(), 1);
    let first = rows.first().expect("Zoe");
    assert_eq!(first.who, Who::Person(id("zoe")));
    assert_eq!(
        (first.name.as_str(), first.detail.as_str()),
        ("Zoe Baker", "@zoe")
    );
}

#[test]
fn until_the_server_answers_the_people_known_here_stand_in_and_never_you() {
    let mut desk = Desk::new(vec![]);
    knows(&mut desk, "mia", "Amelia Mi");
    knows(&mut desk, "sam", "Sam Okafor");
    knows(&mut desk, "tomi", "Tom Mime");
    let members = MemberSearch::default();

    // From three letters, those with its letters in order too, last: so does the server.
    assert_eq!(names(&desk, &members, "mei"), ["Mei Chen", "Amelia Mi"]);
    // The username, a word of the name; anywhere in it last.
    assert_eq!(names(&desk, &members, "mi"), ["Amelia Mi", "Tom Mime"]);
    assert_eq!(names(&desk, &members, "am"), ["Amelia Mi", "Sam Okafor"]);
    assert_eq!(names(&desk, &members, "fo"), ["Sam Okafor"]);
    assert_eq!(names(&desk, &members, "MI"), names(&desk, &members, "mi"));
    assert!(names(&desk, &members, "ada").is_empty(), "you aren't");
}

#[test]
fn the_servers_whole_answer_leaves_out_people_of_other_workspaces() {
    let mut desk = Desk::new(vec![]);
    knows(&mut desk, "sam", "Sam Okafor");
    let mut members = MemberSearch::default();
    answer(&mut members, "", &[("mei", "Mei Chen"), ("ada", "Ada")], 2);
    assert_eq!(names(&desk, &members, ""), ["Mei Chen"]);
    assert!(names(&desk, &members, "sam").is_empty(), "not a member");
}

#[test]
fn who_writes_here_comes_before_the_other_members() {
    let desk = Desk::new(vec![msg(1, mei(), "hi"), msg(2, ada(), "hello")]);
    let mut members = MemberSearch::default();
    let people = [("mel", "Mel Adams"), ("mei", "Mei Chen")];
    answer(&mut members, "me", &people, 2);
    assert_eq!(names(&desk, &members, "me"), ["Mei Chen", "Mel Adams"]);
}

#[test]
fn here_channel_and_roles_are_offered_to_those_who_may_use_them() {
    let mut desk = Desk::new(vec![]);
    with_roles(&mut desk);
    let mut members = MemberSearch::default();
    answer(&mut members, "", &[("mei", "Mei Chen")], 1);

    // Not allowed: only a role anyone may mention.
    assert_eq!(names(&desk, &members, ""), ["Mei Chen", "Designers"]);
    assert!(names(&desk, &members, "here").is_empty());
    assert!(names(&desk, &members, "admins").is_empty());

    may_mention_everyone(&mut desk, true);
    assert_eq!(
        names(&desk, &members, ""),
        ["Mei Chen", "Admins", "Designers", "@here", "@channel"],
        "never the base role: @channel is everyone"
    );
    assert_eq!(names(&desk, &members, "he"), ["@here", "Mei Chen"]);
    assert_eq!(names(&desk, &members, "everyone"), ["@channel"]);
    let details: Vec<_> = found(&desk, &members, "a")
        .into_iter()
        .map(|f| f.detail)
        .collect();
    assert_eq!(details, ["1 member", words::EVERYONE_DETAIL]);
}

/// A DM's page with one group: you, `with`.
fn dms(desk: &mut Desk, with: &[PersonId]) {
    let Outcome::Sent(asked) = desk.handle(Intent::Conversation(ConversationIntent::FetchDms))
    else {
        panic!("asked")
    };
    let dm = Dm {
        channel: id("dm"),
        participants: with.to_vec(),
        created_by: None,
        created_at_ms: NOW_MS,
        last_seq: 0,
        last_message: None,
        activity_ms: NOW_MS,
        group: with.len() > 1,
        name: String::new(),
    };
    let page = DmPage {
        dms: vec![dm],
        more: false,
    };
    desk.reply(asked, Ok(Reply::Conversation(ConversationReply::Dms(page))));
}

#[test]
fn a_dm_offers_the_people_in_it_and_nobody_else() {
    let mut desk = Desk::new(vec![]);
    may_mention_everyone(&mut desk, true);
    knows(&mut desk, "sam", "Sam Okafor");
    dms(&mut desk, &[mei()]);
    desk.args.workspace = None;
    desk.args.channel = id("dm");
    let members = MemberSearch::default();
    assert_eq!(names(&desk, &members, ""), ["Mei Chen"]);
    assert!(names(&desk, &members, "sam").is_empty());
    assert!(names(&desk, &members, "here").is_empty());
    assert_eq!(
        nothing(&desk.engine, None, "sam", &members, Moment::ZERO),
        None,
        "nobody is searched for"
    );
}

#[test]
fn it_lists_at_most_a_menu_and_keeps_room_for_here_and_channel() {
    let mut desk = Desk::new(vec![]);
    may_mention_everyone(&mut desk, true);
    let people: Vec<(String, String)> = (0..12)
        .map(|n| (format!("p{n:02}"), format!("Person {n:02}")))
        .collect();
    let people: Vec<(&str, &str)> = people
        .iter()
        .map(|(u, n)| (u.as_str(), n.as_str()))
        .collect();
    let mut members = MemberSearch::default();
    answer(&mut members, "", &people, 50_000);
    let rows = names(&desk, &members, "");
    assert_eq!(rows.len(), FOUND_MAX);
    assert_eq!(rows.last().map(String::as_str), Some("@channel"));
    assert_eq!(names(&desk, &members, "person").len(), FOUND_MAX);
}

/// Whoever the server finds is offered: by their own name under a nickname,
/// and by its letters in order.
#[test]
fn who_the_server_finds_is_offered_whatever_name_matched() {
    let desk = Desk::new(vec![]);
    let mut members = MemberSearch::default();
    let nicknamed = kizuna_client_core::backend::Member {
        nickname: "Boss".into(),
        ..member("mei", "Mei Chen")
    };
    for (query, id) in [("chen", 1), ("mchn", 2)] {
        members.typed(ws(), query, Moment::ZERO).expect("asked");
        members.sent(id, query, Moment::ZERO);
        let found = Ok(page(vec![nicknamed.clone()], 1));
        assert!(members.answered(id, &found, Moment::ZERO));
        assert_eq!(names(&desk, &members, query), ["Boss"], "{query}");
    }
    assert_eq!(names(&desk, &members, "bos"), ["Boss"]);
}

#[test]
fn nothing_found_says_whether_the_server_was_asked() {
    use kizuna_client_core::backend::{BackendError, Status};
    let mut desk = Desk::new(vec![]);
    let mut members = MemberSearch::default();
    let says =
        |desk: &Desk, m: &MemberSearch| nothing(&desk.engine, Some(ws()), "zz", m, Moment::ZERO);
    members.typed(ws(), "zz", Moment::ZERO).expect("asked");
    members.sent(3, "zz", Moment::ZERO);
    assert_eq!(says(&desk, &members), Some(words::MEMBERS_SEARCHING));
    members.answered(3, &Err(BackendError::NotUnderstood), Moment::ZERO);
    assert_eq!(says(&desk, &members), Some(words::MEMBERS_FAILED));
    desk.status(Status::Offline);
    assert_eq!(says(&desk, &members), Some(words::MEMBERS_OFFLINE));
    let mut answered = MemberSearch::default();
    answer(&mut answered, "zz", &[], 0);
    assert_eq!(says(&desk, &answered), None, "nobody has that name");
}
