//! The DM models' rows, words and topics, and the picker's rules, on an
//! engine with a scripted backend.

use kizuna_client_core::backend::conversation::limits::{GROUP_DM_PEOPLE_MAX, TOO_MANY_PEOPLE};
use kizuna_client_core::backend::people::BAD_QUERY;
use kizuna_client_core::backend::{
    ApiError, BackendError, ChannelHead, CommandId, ConversationReply, Dm, DmPage, ErrorCode,
    Event, LastMessage, PersonId, Presence, PresenceState, Profile, Push, ReadState, ReadStatePush,
    Reply,
};
use kizuna_client_core::mock::ME_ID;
use kizuna_client_engine::retry::HOLD_MAX;
use kizuna_client_engine::{ConversationIntent, Engine, Intent, Outcome, Topic};

use super::*;
use crate::tests::{Script, engine, id, now, open};
use crate::{Memo, Refresh, ViewModel, Window};

fn profile(handle: &str, name: &str) -> Profile {
    Profile {
        id: id(handle),
        username: handle.into(),
        display_name: name.into(),
        pronouns: String::new(),
        title: String::new(),
        timezone: String::new(),
        picture_colour: None,
        status: None,
        avatar: None,
    }
}

fn dm(channel: &str, with: &[&str], activity_ms: i64) -> Dm {
    Dm {
        channel: id(channel),
        participants: with.iter().map(|p| id(p)).collect(),
        created_by: None,
        created_at_ms: 1,
        last_seq: 0,
        last_message: None,
        activity_ms,
        group: with.len() > 1,
        name: String::new(),
    }
}

fn said(mut dm: Dm, seq: u64, author: PersonId, text: &str) -> Dm {
    dm.last_seq = seq;
    dm.last_message = Some(LastMessage {
        id: id(&format!("m{seq}")),
        author,
        text: text.into(),
        created_at_ms: dm.activity_ms,
        unreadable: false,
    });
    dm
}

/// Asks for the DM list; the fetch's id.
fn ask(e: &mut Engine) -> CommandId {
    let Outcome::Sent(fetch) = e.handle(Intent::Conversation(ConversationIntent::FetchDms), now())
    else {
        panic!("sent")
    };
    e.poll(now());
    fetch
}

/// The list as `dms`, answered.
fn load(e: &mut Engine, s: &Script, dms: Vec<Dm>) {
    let fetch = ask(e);
    s.say(Event::Reply(
        fetch,
        Ok(Reply::Conversation(ConversationReply::Dms(DmPage {
            dms,
            more: false,
        }))),
    ));
    e.poll(now());
}

fn push(e: &mut Engine, s: &Script, push: Push) {
    s.say(Event::Pushed(push));
    e.poll(now());
}

fn presence(e: &mut Engine, s: &Script, who: &str, state: PresenceState) {
    let p = Presence {
        person: id(who),
        state,
        dnd_until_ms: None,
        invisible: false,
    };
    push(e, s, Push::PresenceChanged(p));
}

fn read(e: &mut Engine, s: &Script, channel: &str, seq: u64, mentions: u32) {
    let state = ReadState {
        channel: id(channel),
        workspace: None,
        last_read_seq: seq,
        last_read_message: None,
        mention_count: mentions,
        last_mention_seq: 0,
    };
    push(
        e,
        s,
        Push::ReadState(ReadStatePush::ReadStates(vec![state])),
    );
}

fn list(e: &Engine) -> DmListModel {
    DmListModel::build(
        e,
        &DmListArgs {
            window: Window::top(50),
            found: None,
            ..DmListArgs::default()
        },
    )
}

/// Aiko (online, unread, a mention), Mateo (away), a group with Mei and
/// Priya, and Lars (offline): the sample's sidebar, with names known.
fn sample() -> (Engine, Script) {
    let (mut e, s) = engine();
    load(
        &mut e,
        &s,
        vec![
            said(
                dm("aiko", &["aiko"], 40),
                3,
                id("aiko"),
                "See you there\nand more",
            ),
            said(dm("mateo", &["mateo"], 30), 2, ME_ID, "Sent the notes"),
            said(dm("plans", &["mei", "priya"], 20), 5, id("mei"), "Friday?"),
            dm("lars", &["lars"], 10),
        ],
    );
    for (handle, name) in [
        ("aiko", "Aiko Tanaka"),
        ("mateo", "Mateo Ruiz"),
        ("mei", "Mei Chen"),
        ("priya", "Priya Nair"),
        ("lars", "Lars Eriksen"),
    ] {
        push(&mut e, &s, Push::ProfileUpdated(profile(handle, name)));
    }
    presence(&mut e, &s, "aiko", PresenceState::Online);
    presence(&mut e, &s, "mateo", PresenceState::Idle);
    read(&mut e, &s, "aiko", 2, 1);
    read(&mut e, &s, "mateo", 2, 0);
    read(&mut e, &s, "plans", 4, 0);
    (e, s)
}

#[test]
fn rows_name_each_dm_with_its_faces_presence_and_newest_message() {
    let (mut e, _s) = sample();
    open(&mut e, "mateo");
    let m = list(&e);
    assert_eq!((m.state, m.note.as_ref()), (DmListState::Ready, None));
    assert_eq!(m.a11y_summary, "4 direct messages");
    let rows = m.rows.as_slice();
    let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Aiko Tanaka",
            "Mateo Ruiz",
            "Mei Chen, Priya Nair",
            "Lars Eriksen"
        ]
    );
    let aiko = &rows[0];
    assert_eq!(aiko.presence, Some(DmPresence::Online));
    assert_eq!(aiko.preview, "See you there", "its first line");
    assert!(aiko.unread && !aiko.selected && !aiko.dimmed);
    assert_eq!(aiko.mentions, 1);
    assert_eq!(aiko.a11y_label, "Aiko Tanaka, online, 1 mention");
    assert_eq!(
        aiko.a11y_line,
        "Aiko Tanaka, online, See you there, 1 mention"
    );
    let mateo = &rows[1];
    assert_eq!(mateo.preview, "You: Sent the notes");
    assert!(mateo.selected && !mateo.unread);
    assert_eq!(mateo.a11y_label, "Mateo Ruiz, away");
    let group = &rows[2];
    assert!(group.group && group.presence.is_none());
    assert_eq!(group.faces.len(), 2);
    assert_eq!(group.preview, "Mei Chen: Friday?");
    assert_eq!(group.a11y_label, "Mei Chen, Priya Nair, unread");
    let lars = &rows[3];
    assert!(lars.dimmed && lars.preview.is_empty());
    assert_eq!(lars.a11y_line, "Lars Eriksen, offline");
}

#[test]
fn a_group_is_named_by_its_name_else_its_people() {
    assert_eq!(group_title(" Plans ", &["Mei".into()]), "Plans");
    assert_eq!(
        group_title("", &["Mei".into(), "Priya".into()]),
        "Mei, Priya"
    );
    assert_eq!(group_title("", &[]), YOU, "everyone else left");
    let (mut e, s) = sample();
    let mut named = said(dm("plans", &["mei", "priya"], 20), 5, id("mei"), "Friday?");
    named.name = "Weekend".into();
    push(&mut e, &s, Push::DmUpdated(named));
    assert_eq!(list(&e).rows.as_slice()[2].label, "Weekend");
}

#[test]
fn only_the_window_s_rows_are_built() {
    let (e, _s) = sample();
    let m = DmListModel::build(
        &e,
        &DmListArgs {
            window: Window::new(1, 2),
            found: None,
            ..DmListArgs::default()
        },
    );
    assert_eq!((m.rows.start, m.rows.total, m.rows.rows.len()), (1, 4, 2));
    assert_eq!(m.rows.as_slice()[0].label, "Mateo Ruiz");
}

#[test]
fn loading_failing_empty_and_a_search_say_so() {
    let (mut e, s) = engine();
    assert_eq!(list(&e).state, DmListState::NotAsked);
    let fetch = ask(&mut e);
    let m = list(&e);
    assert_eq!(m.state, DmListState::Loading);
    assert_eq!(m.note.map(|n| n.text), Some(LOADING.to_owned()));
    let down: BackendError = ApiError::new(ErrorCode::Unavailable, "down")
        .with_retry_after(HOLD_MAX.saturating_mul(2))
        .into();
    s.say(Event::Reply(fetch, Err(down)));
    e.poll(now());
    let m = list(&e);
    assert_eq!(m.state, DmListState::Failed);
    let note = m.note.expect("a note");
    assert_eq!((note.text.as_str(), note.retry), (LOAD_FAILED, true));
    assert_eq!(note.detail.as_deref(), Some("down"));
    load(&mut e, &s, Vec::new());
    assert_eq!(list(&e).note.map(|n| n.text), Some(EMPTY.to_owned()));
    let found = DmListModel::build(
        &e,
        &DmListArgs {
            window: Window::top(10),
            found: Some(Vec::new()),
            ..DmListArgs::default()
        },
    );
    assert!(found.searching);
    assert_eq!(found.note.map(|n| n.text), Some(NONE_FOUND.to_owned()));
}

#[test]
fn what_it_reads_rebuilds_it_and_nothing_else_does() {
    let (mut e, s) = sample();
    let args = DmListArgs {
        window: Window::top(50),
        found: None,
        ..DmListArgs::default()
    };
    let mut memo = Memo::<DmListModel>::new(&e, args.clone());
    for topic in [
        Topic::Dms,
        Topic::NotificationPrefs,
        Topic::People,
        Topic::Presence,
        Topic::ReadStates,
    ] {
        assert!(memo.stamp().covers(topic), "{topic:?}");
    }
    // A channel's head isn't read.
    push(
        &mut e,
        &s,
        Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: Some(id("team")),
            channel_id: id("general"),
            last_seq: 1,
            last_message_seq: 1,
            last_message_id: None,
            last_message_at_ms: 1,
            pin_count: 0,
        }),
    );
    assert_eq!(memo.refresh(&e, &args), Refresh::Current);
    presence(&mut e, &s, "lars", PresenceState::Online);
    assert_eq!(memo.refresh(&e, &args), Refresh::Changed);
    assert!(!memo.model().rows.as_slice()[3].dimmed);
    read(&mut e, &s, "aiko", 3, 0);
    assert_eq!(memo.refresh(&e, &args), Refresh::Changed);
    assert!(!memo.model().rows.as_slice()[0].unread);
}

#[test]
fn the_rail_counts_dms_with_messages_not_read() {
    use crate::channel::Minute;
    use crate::channel_list::marks_tests::{AT_MS, muted};
    let (mut e, s) = sample();
    let now = Minute::of_unix_ms(AT_MS);
    let mut memo = Memo::<DmBadgeModel>::new(&e, now);
    assert_eq!(memo.model().unread, 2, "Aiko's and the group's");
    presence(&mut e, &s, "lars", PresenceState::Online);
    assert_eq!(memo.refresh(&e, &now), Refresh::Current, "no presence read");
    // The group muted for a while: not counted until its mute stops counting.
    muted(&mut e, &s, &[("plans", AT_MS + 90_000)]);
    assert_eq!(memo.refresh(&e, &now), Refresh::Changed);
    assert_eq!(memo.model().unread, 1, "Aiko's alone");
    let later = Minute::of_unix_ms(AT_MS + 120_000);
    assert_eq!(memo.refresh(&e, &later), Refresh::Changed);
    assert_eq!(memo.model().unread, 2, "the mute ended");
    read(&mut e, &s, "plans", 5, 0);
    assert_eq!(memo.refresh(&e, &later), Refresh::Changed);
    assert_eq!(memo.model().unread, 1);
}

#[test]
fn the_header_names_the_person_or_the_group() {
    let (e, _s) = sample();
    let header = |channel: &str| {
        DmHeaderModel::build(
            &e,
            &DmHeaderArgs {
                channel: id(channel),
            },
        )
        .dm
        .expect("listed")
    };
    let mateo = header("mateo");
    assert_eq!(
        (mateo.title.as_str(), mateo.subtitle.as_str()),
        ("Mateo Ruiz", "Away")
    );
    assert_eq!(mateo.a11y_label, "Mateo Ruiz, away");
    let group = header("plans");
    assert_eq!(group.subtitle, "3 people");
    assert_eq!(group.a11y_label, "Mei Chen, Priya Nair, 3 people");
    let both: Vec<PersonId> = vec![id("mei"), id("priya")];
    assert_eq!(group.people, both);
    let gone = DmHeaderModel::build(
        &e,
        &DmHeaderArgs {
            channel: id("nobody"),
        },
    );
    assert!(gone.dm.is_none());
}

fn person(handle: &str) -> Picked {
    Picked {
        id: id(handle),
        name: handle.into(),
    }
}

#[test]
fn the_picker_chooses_by_keyboard_and_drops_the_last_with_backspace() {
    let mut p = Picker::new(PickerMode::New, Some(ME_ID));
    assert_eq!((p.title(), p.submit_label()), (NEW_MESSAGE, picker::GO));
    assert!(!p.ready());
    assert_eq!(p.set_query("m"), None, "too short");
    assert_eq!(p.status().as_deref(), Some(BAD_QUERY));
    assert_eq!(p.set_query(" mei "), Some("mei".to_owned()));
    assert_eq!(p.status().as_deref(), Some(picker::SEARCHING));
    assert!(!p.searched("me", vec![person("me")]), "an older query's");
    let me = Picked {
        id: ME_ID,
        name: "Me".into(),
    };
    assert!(p.searched("mei", vec![me, person("mei"), person("meiko")]));
    assert_eq!(p.found().len(), 2, "never you");
    assert_eq!(p.current(), Some(0));
    assert!(p.move_by(1));
    assert!(!p.move_by(1), "stops at the end");
    assert_eq!(p.toggle_current(), Ok(true));
    let meiko: PersonId = id("meiko");
    assert_eq!(p.chosen_ids(), [meiko]);
    assert!(p.move_by(-5));
    assert_eq!(p.toggle_current(), Ok(true));
    assert_eq!(p.chosen().len(), 2);
    // Enter again on a chosen one drops it.
    assert_eq!(p.toggle(0), Ok(true));
    assert_eq!(p.chosen().len(), 1);
    assert!(p.remove_last());
    assert!(!p.remove_last());
    assert_eq!(p.set_query("zz"), Some("zz".to_owned()));
    p.searched("zz", Vec::new());
    assert_eq!(p.status().as_deref(), Some(picker::NOBODY_FOUND));
    assert!(!p.search_failed("zz", "down"), "answered already");
}

#[test]
fn a_group_holds_no_more_than_its_most() {
    let already: Vec<PersonId> = (0..7).map(|n| id(&format!("p{n}"))).collect();
    let mut p = Picker::new(
        PickerMode::AddTo {
            channel: id("plans"),
            already: already.clone(),
        },
        Some(ME_ID),
    );
    assert_eq!(
        (p.title(), p.submit_label()),
        (picker::ADD_PEOPLE, picker::ADD)
    );
    assert_eq!(p.room(), GROUP_DM_PEOPLE_MAX - 1 - 7);
    p.set_query("pp");
    let found: Vec<Picked> = ["p0", "x1", "x2", "x3"].map(person).to_vec();
    p.searched("pp", found);
    assert_eq!(p.found().len(), 3, "those in it aren't offered");
    assert_eq!(p.toggle(0), Ok(true));
    assert_eq!(p.toggle(1), Ok(true));
    assert_eq!(p.toggle(2), Err(TOO_MANY_PEOPLE));
    let started = Picker::new(PickerMode::New, Some(ME_ID)).with_chosen(vec![person("aiko")]);
    let aiko: PersonId = id("aiko");
    assert_eq!(started.chosen_ids(), [aiko]);
}

#[test]
fn a_muted_dm_says_so_and_loses_its_unread_until_its_mute_ends() {
    use crate::channel::Minute;
    use crate::channel_list::marks_tests::{AT_MS, muted};
    let (mut e, s) = sample();
    muted(&mut e, &s, &[("plans", AT_MS + 90_000), ("lars", 0)]);
    let at = |e: &Engine, ms: i64| {
        DmListModel::build(
            e,
            &DmListArgs {
                window: Window::top(50),
                now: Minute::of_unix_ms(ms),
                ..DmListArgs::default()
            },
        )
    };
    let row = |m: &DmListModel, label: &str| {
        m.rows
            .as_slice()
            .iter()
            .find(|r| r.label == label)
            .cloned()
            .unwrap_or_else(|| panic!("no row {label}"))
    };
    let m = at(&e, AT_MS);
    let plans = row(&m, "Mei Chen, Priya Nair");
    assert!(plans.muted && plans.unread, "{plans:?}");
    assert!(
        !plans.a11y_label.contains("unread") && plans.a11y_label.ends_with(", muted"),
        "{}",
        plans.a11y_label
    );
    assert!(row(&m, "Lars Eriksen").muted, "muted for good");
    assert!(!row(&m, "Aiko Tanaka").muted);
    assert_eq!(m.mute_ends_ms, Some(AT_MS + 120_000), "the view wakes then");
    // Built for the minute its end falls in, it still holds.
    assert!(row(&at(&e, AT_MS + 60_000), "Mei Chen, Priya Nair").muted);

    // The timed mute has ended: unread again.
    let later = at(&e, AT_MS + 120_000);
    let plans = row(&later, "Mei Chen, Priya Nair");
    assert!(!plans.muted);
    assert!(
        plans.a11y_label.ends_with(", unread"),
        "{}",
        plans.a11y_label
    );
    assert!(row(&later, "Lars Eriksen").muted);
    assert_eq!(later.mute_ends_ms, None);
}

#[test]
fn an_empty_dm_says_whose_conversation_it_starts() {
    use std::sync::Arc;

    use crate::channel::{
        Calendar, ChannelArgs, EmptyKind, Minute, empty_words, words as said_words,
    };

    let (e, _s) = sample();
    let args = |channel: &str, workspace| ChannelArgs {
        channel: id(channel),
        workspace,
        window: Window::top(50),
        now: Minute::of_unix_ms(0),
        calendar: Arc::new(Calendar::default()),
    };
    let one = empty_words(&e, &args("aiko", None));
    assert_eq!(one.kind, EmptyKind::Dm);
    assert_eq!(one.headline, said_words::EMPTY);
    assert_eq!(
        one.sentence.as_deref(),
        Some("This is the start of your conversation with Aiko Tanaka.")
    );
    let group = empty_words(&e, &args("plans", None));
    assert_eq!(group.kind, EmptyKind::Group);
    assert_eq!(
        group.sentence.as_deref(),
        Some("This is the start of Mei Chen, Priya Nair.")
    );
    // A channel, or a DM not listed yet: a channel's words.
    for channel in [args("general", Some(id("ws"))), args("unknown", None)] {
        let words = empty_words(&e, &channel);
        assert_eq!((words.kind, words.sentence), (EmptyKind::Channel, None));
    }
}
