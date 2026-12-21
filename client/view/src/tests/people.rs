//! The people models (S11): the account strip, a profile and the member list, each rebuilt
//! only by the topics it names, with their words.

use std::sync::Arc;

use kizuna_client_core::backend::{
    ApiError, CustomStatus, DirectoryReply, ErrorCode, Member, MemberGroup, MemberPage, Presence,
    PresenceState, Profile, Push,
};
use kizuna_client_core::mock::ME_ID;
use kizuna_client_engine::IdentityIntent;

use super::*;
use crate::channel::Calendar;
use crate::people::{
    AccountArgs, AccountModel, Answer, Chosen, ListState, MemberListArgs, MemberListModel,
    MemberPages, MemberRow, ProfileArgs, ProfileModel, ProfileState,
};
use crate::{Memo, Refresh, Window};

/// 2026-12-08 12:00 UTC.
const NOON: i64 = 1_796_731_200_000;
const HOUR: i64 = 3_600_000;

fn told(engine: &mut Engine, script: &Script, push: Push) {
    script.say(Event::Pushed(push));
    engine.poll(now());
}

fn profile(name: &str, display: &str) -> Profile {
    Profile::new(id(name), name, display)
}

fn presence(person: kizuna_client_core::backend::PersonId, state: PresenceState) -> Presence {
    Presence {
        person,
        state,
        dnd_until_ms: None,
        invisible: false,
    }
}

fn account_args() -> AccountArgs {
    AccountArgs {
        now_ms: NOON,
        calendar: Arc::new(Calendar::default()),
    }
}

#[test]
fn the_strip_shows_your_status_else_your_presence_and_what_you_chose() {
    let (mut engine, script) = engine();
    let mut me = Profile::new(ME_ID, "ada", "Ada Okafor");
    told(&mut engine, &script, Push::ProfileUpdated(me.clone()));
    let mut memo = Memo::<AccountModel>::new(&engine, account_args());
    let m = memo.model();
    assert_eq!((m.me, m.name.as_str()), (Some(ME_ID), "Ada Okafor"));
    // Your presence not known yet: offline, nothing chosen.
    assert_eq!((m.shown, m.chosen), (PresenceState::Offline, None));
    assert_eq!(m.line, "Offline");

    let mut dnd = presence(ME_ID, PresenceState::Dnd);
    dnd.dnd_until_ms = Some(NOON + 2 * HOUR);
    told(&mut engine, &script, Push::PresenceChanged(dnd));
    assert_eq!(memo.refresh(&engine, &account_args()), Refresh::Changed);
    let m = memo.model();
    assert_eq!((m.shown, m.chosen), (PresenceState::Dnd, Some(Chosen::Dnd)));
    assert_eq!(m.line, "Do not disturb");
    assert_eq!(m.dnd_detail, "Until 14:00");
    assert_eq!(m.button_label(), "You: Ada Okafor");

    // A status shows in its place until it clears; the strip wakes for the sooner end.
    me.status = Some(CustomStatus {
        emoji: "🎧".into(),
        text: "Heads down".into(),
        expires_at_ms: Some(NOON + HOUR),
    });
    told(&mut engine, &script, Push::ProfileUpdated(me));
    memo.refresh(&engine, &account_args());
    let m = memo.model();
    assert_eq!(m.line, "🎧 Heads down");
    assert_eq!(m.wake_at_ms, Some(NOON + HOUR));
    let later = AccountArgs {
        now_ms: NOON + HOUR,
        ..account_args()
    };
    memo.refresh(&engine, &later);
    assert_eq!(memo.model().status, None, "cleared at its time");

    // Appearing offline: chosen, and others see you offline.
    let mut hidden = presence(ME_ID, PresenceState::Online);
    hidden.invisible = true;
    told(&mut engine, &script, Push::PresenceChanged(hidden));
    memo.refresh(&engine, &later);
    let m = memo.model();
    assert_eq!(
        (m.shown, m.chosen),
        (PresenceState::Offline, Some(Chosen::AppearOffline))
    );

    // A topic the strip doesn't read: not rebuilt.
    engine.handle(
        Intent::OpenChannel {
            channel: id("general"),
        },
        now(),
    );
    engine.poll(now());
    assert_eq!(memo.refresh(&engine, &later), Refresh::Current);
}

fn profile_args(person: &str) -> ProfileArgs {
    ProfileArgs {
        person: id(person),
        workspace: None,
        now_ms: NOON,
        calendar: Arc::new(Calendar::default()),
        zone: None,
        roles: Answer::Waiting,
        common: Answer::Waiting,
    }
}

#[test]
fn a_profile_loads_shows_its_facts_and_local_time() {
    let (mut engine, script) = engine();
    // Nobody said who mei is, and nothing is on its way.
    let memo = Memo::<ProfileModel>::new(&engine, profile_args("mei"));
    assert_eq!(memo.model().state, ProfileState::Denied);
    engine.handle(
        Intent::Identity(IdentityIntent::FetchProfiles {
            people: vec![id("mei")],
            again: true,
        }),
        now(),
    );
    engine.poll(now());
    let mut memo = Memo::<ProfileModel>::new(&engine, profile_args("mei"));
    assert_eq!(memo.model().state, ProfileState::Loading);

    let mut mei = profile("mei", "Mei Chen");
    mei.username = "mei.chen".into();
    mei.pronouns = "she/her".into();
    mei.title = "Product designer".into();
    mei.timezone = "Asia/Taipei".into();
    mei.status = Some(CustomStatus {
        emoji: "🎨".into(),
        text: "Sketching".into(),
        expires_at_ms: None,
    });
    told(&mut engine, &script, Push::ProfileUpdated(mei));
    told(
        &mut engine,
        &script,
        Push::PresenceChanged(presence(id("mei"), PresenceState::Online)),
    );
    let mut args = profile_args("mei");
    memo.refresh(&engine, &args);
    let m = memo.model();
    assert_eq!(m.state, ProfileState::Ready);
    assert_eq!(m.label, "Mei Chen's profile");
    assert_eq!(m.handle_line, "@mei.chen · she/her");
    assert_eq!(
        (m.presence_word, m.status.as_str()),
        ("Online", "🎨 Sketching")
    );
    assert_eq!(m.title, "Product designer");
    assert_eq!(m.timezone, "Asia/Taipei");
    assert!(m.local_time_line.is_empty(), "the zone not read yet");
    assert!(!m.is_me);

    args.zone = Some(("Asia/Taipei".into(), Some(8 * 3600)));
    memo.refresh(&engine, &args);
    assert_eq!(
        memo.model().local_time_line,
        "20:00 local time, 8 hours ahead of you"
    );
    assert_eq!(memo.model().local_time_fact, "20:00, 8 hours ahead of you");
}

#[test]
fn a_profile_that_failed_to_load_says_so_and_asks_again() {
    let (mut engine, script) = engine();
    let ask = |engine: &mut Engine| {
        engine.handle(
            Intent::Identity(IdentityIntent::FetchProfiles {
                people: vec![id("mei")],
                again: true,
            }),
            now(),
        );
        engine.poll(now());
    };
    ask(&mut engine);
    let asked = script.last_id();
    // A failure given up on at once (one an Unavailable's retries end in too).
    script.say(Event::Reply(
        asked,
        Err(kizuna_client_core::backend::BackendError::NotUnderstood),
    ));
    engine.poll(now());
    let mut memo = Memo::<ProfileModel>::new(&engine, profile_args("mei"));
    assert_eq!(
        memo.model().state,
        ProfileState::Failed,
        "a failure, not someone you can't see"
    );
    // Try again: on its way, then loaded.
    ask(&mut engine);
    memo.refresh(&engine, &profile_args("mei"));
    assert_eq!(memo.model().state, ProfileState::Loading);
}

fn member(name: &str, display: &str) -> Member {
    Member {
        person: id(name),
        username: name.into(),
        display_name: display.into(),
        nickname: String::new(),
        joined_at_ms: 1,
        roles: Vec::new(),
        role_until_ms: Some(Vec::new()),
        group: None,
        timed_out_until_ms: None,
        awaiting_rules: false,
        rules_agreed_at_ms: None,
    }
}

fn page(
    members: Vec<Member>,
    total: u32,
) -> Result<Reply, kizuna_client_core::backend::BackendError> {
    Ok(Reply::Directory(DirectoryReply::Members(MemberPage {
        members,
        total,
        groups: vec![MemberGroup { role: None, total }],
    })))
}

fn list_args(pages: &MemberPages) -> MemberListArgs {
    MemberListArgs {
        pages: Arc::new(pages.clone()),
        window: Window::top(Window::MAX_ROWS),
        now_ms: NOON,
    }
}

#[test]
fn members_come_a_page_at_a_time_grouped_online_first() {
    let (mut engine, script) = engine();
    let mut pages = MemberPages::new(ws(), "  ");
    let first = pages.next().expect("the first page");
    assert_eq!((first.offset, first.limit, first.by_group), (0, 100, true));
    assert!(first.capability.is_empty(), "everyone");
    let managers = MemberPages::new(ws(), "mei").holding("manage_workspace");
    let asked = managers.next().expect("the first page");
    assert_eq!(
        (asked.query.as_str(), asked.capability.as_str()),
        ("mei", "manage_workspace"),
        "Transfer ownership's finder: only those who may manage it"
    );
    let mut memo = Memo::<MemberListModel>::new(&engine, list_args(&pages));
    assert_eq!(memo.model().state, ListState::Loading);
    pages.asked(7);
    assert!(pages.next().is_none(), "one page at a time");
    assert!(!pages.replied(8, &page(Vec::new(), 0)), "not this list's");
    let mut ada = member("ada", "Ada Okafor");
    ada.person = ME_ID;
    assert!(pages.replied(7, &page(vec![member("zoe", "Zoe"), ada.clone()], 3)));
    assert_eq!(pages.next().map(|q| q.offset), Some(2));

    let mut zoe = profile("zoe", "Zoe");
    zoe.status = Some(CustomStatus {
        emoji: "🎧".into(),
        text: "Heads down".into(),
        expires_at_ms: None,
    });
    told(&mut engine, &script, Push::ProfileUpdated(zoe));
    told(
        &mut engine,
        &script,
        Push::PresenceChanged(presence(id("zoe"), PresenceState::Online)),
    );
    memo.refresh(&engine, &list_args(&pages));
    let m = memo.model();
    assert_eq!(
        (m.state, m.title.as_str()),
        (ListState::Ready, "Members, 3")
    );
    let [
        MemberRow::Heading { label, .. },
        MemberRow::Member(z),
        MemberRow::Member(a),
        MemberRow::More,
    ] = m.rows.as_slice()
    else {
        panic!("a heading, two members and more: {:?}", m.rows)
    };
    assert_eq!(label, "Members, 3");
    assert_eq!(z.a11y, "Zoe, online, 🎧 Heads down");
    assert_eq!(a.a11y, "Ada Okafor, offline, you");
    assert!(a.dimmed && !z.dimmed && a.you);
    assert_eq!(m.people, [id("zoe"), ME_ID]);

    // The next page: someone already here keeps their place; all came, no more row.
    pages.asked(9);
    pages.replied(9, &page(vec![ada, member("bo", "Bo")], 3));
    memo.refresh(&engine, &list_args(&pages));
    let m = memo.model();
    assert_eq!(m.rows.total, 4);
    assert!(!m.rows.as_slice().contains(&MemberRow::More));

    // A failed page: said under the list; the list stays.
    let mut more = MemberPages::new(ws(), "");
    more.asked(1);
    more.replied(1, &page(vec![member("bo", "Bo")], 5));
    more.asked(2);
    more.replied(
        2,
        &Err(ApiError::new(ErrorCode::Unavailable, "down").into()),
    );
    memo.refresh(&engine, &list_args(&more));
    assert!(memo.model().more_failed);
    assert_eq!(memo.model().state, ListState::Ready);
    assert!(more.next().is_some(), "Try again asks again");
}

/// The member list's minute (the panel's clock moves it): a status runs out, and a do not
/// disturb that ended no longer shows.
#[test]
fn the_member_list_follows_the_minute() {
    let (mut engine, script) = engine();
    let mut pages = MemberPages::new(ws(), "");
    pages.asked(1);
    pages.replied(1, &page(vec![member("zoe", "Zoe"), member("bo", "Bo")], 2));
    let mut zoe = profile("zoe", "Zoe");
    zoe.status = Some(CustomStatus {
        emoji: "🎧".into(),
        text: "Heads down".into(),
        expires_at_ms: Some(NOON + HOUR),
    });
    told(&mut engine, &script, Push::ProfileUpdated(zoe));
    told(
        &mut engine,
        &script,
        Push::PresenceChanged(presence(id("zoe"), PresenceState::Online)),
    );
    let mut bo = presence(id("bo"), PresenceState::Dnd);
    bo.dnd_until_ms = Some(NOON + HOUR);
    told(&mut engine, &script, Push::PresenceChanged(bo));
    let a11y = |m: &MemberListModel| -> Vec<String> {
        m.rows
            .as_slice()
            .iter()
            .filter_map(|r| match r {
                MemberRow::Member(m) => Some(m.a11y.clone()),
                _ => None,
            })
            .collect()
    };
    let mut args = list_args(&pages);
    let mut memo = Memo::<MemberListModel>::new(&engine, args.clone());
    let before = a11y(memo.model());
    assert!(
        before.iter().any(|l| l.contains("Heads down")),
        "{before:?}"
    );
    args.now_ms = NOON + 2 * HOUR;
    memo.refresh(&engine, &args);
    let after = a11y(memo.model());
    assert!(
        !after.iter().any(|l| l.contains("Heads down")),
        "the status ran out: {after:?}"
    );
    let bo_before = before.iter().find(|l| l.starts_with("Bo")).cloned();
    let bo_after = after.iter().find(|l| l.starts_with("Bo")).cloned();
    assert_ne!(bo_before, bo_after, "do not disturb ended");
}
