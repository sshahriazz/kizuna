//! The quick switcher's groups and ranking, the search overlay's state
//! and its rows, on an engine with a scripted backend.

use std::sync::Arc;

use kizuna_client_core::backend::{
    ChannelRef, ChatMessage, ConversationReply, Dm, DmPage, Event, Member, MessageHit, MessageKind,
    Profile, Push, Reply, SearchQuery, Workspace, WorkspaceAbout, WorkspaceKind,
    WorkspaceVisibility,
};
use kizuna_client_engine::{ConversationIntent, Engine, Intent, Outcome, Topic};

use super::*;
use crate::ViewModel;
use crate::channel::{Calendar, Minute};
use crate::tests::{Script, channel, engine, id, list, load, now, open, ws};

fn workspace(name: &str) -> Workspace {
    Workspace {
        id: id(name),
        slug: name.into(),
        name: name.into(),
        kind: WorkspaceKind::Team,
        owner_id: id("owner"),
        default_channel: Some(ChannelRef {
            id: id("general"),
            name: "general".into(),
        }),
        member_count: 3,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
        about: WorkspaceAbout::default(),
    }
}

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

fn member(handle: &str, name: &str) -> Member {
    Member {
        person: id(handle),
        username: handle.into(),
        display_name: name.into(),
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

fn dm(channel: &str, with: &[&str]) -> Dm {
    Dm {
        channel: id(channel),
        participants: with.iter().map(|p| id(p)).collect(),
        created_by: None,
        created_at_ms: 1,
        last_seq: 0,
        last_message: None,
        activity_ms: 1,
        group: with.len() > 1,
        name: String::new(),
    }
}

fn push(e: &mut Engine, s: &Script, push: Push) {
    s.say(Event::Pushed(push));
    e.poll(now());
}

/// [`ws`] ("team") listed with channels `names` (in that order).
fn team(e: &mut Engine, s: &Script, names: &[&str]) {
    push(e, s, Push::WorkspaceCreated(workspace("team")));
    let channels = names
        .iter()
        .zip(0..)
        .map(|(n, at)| channel(n, None, at))
        .collect();
    load(e, s, list(Vec::new(), channels));
}

/// The DM list as `dms`, answered.
fn dms(e: &mut Engine, s: &Script, dms: Vec<Dm>) {
    let Outcome::Sent(fetch) = e.handle(Intent::Conversation(ConversationIntent::FetchDms), now())
    else {
        panic!("sent")
    };
    e.poll(now());
    s.say(Event::Reply(
        fetch,
        Ok(Reply::Conversation(ConversationReply::Dms(DmPage {
            dms,
            more: false,
        }))),
    ));
    e.poll(now());
}

fn args(query: &str) -> SwitcherArgs {
    SwitcherArgs {
        query: query.into(),
        workspace: Some(ws()),
        ..SwitcherArgs::default()
    }
}

fn labels(model: &SwitcherModel) -> Vec<&str> {
    model.rows().map(|r| r.label.as_str()).collect()
}

#[test]
fn the_switcher_ranks_names_that_start_with_the_words_first() {
    let (mut e, s) = engine();
    team(&mut e, &s, &["web-design", "random", "design", "desk"]);
    let model = SwitcherModel::build(&e, &args("#Des"));
    assert_eq!(model.groups.len(), 1);
    assert_eq!(model.groups[0].heading, words::CHANNELS);
    // Prefix (shortest first), then a word of the name.
    assert_eq!(labels(&model), ["desk", "design", "web-design"]);
    let first = model.row(0).expect("a row");
    assert_eq!(first.detail, "team");
    assert_eq!(first.a11y_label, "desk, team");
    assert_eq!(
        first.open,
        Destination::Channel {
            workspace: ws(),
            channel: id("desk"),
            joined: true,
        }
    );
    assert_eq!(model.empty, None);
}

#[test]
fn channels_the_server_found_join_the_loaded_ones_not_joined() {
    let (mut e, s) = engine();
    team(&mut e, &s, &["design"]);
    let mut crit = channel("design-crit", None, 9);
    crit.joined = false;
    let mut found = args("design");
    // The server's copy of a loaded channel doesn't show twice.
    found.found.channels = vec![crit, channel("design", None, 0)];
    let model = SwitcherModel::build(&e, &found);
    assert_eq!(labels(&model), ["design", "design-crit"]);
    let row = model.row(1).expect("the server's");
    assert_eq!(row.detail, "team · Not joined");
    assert!(matches!(
        row.open,
        Destination::Channel { joined: false, .. }
    ));
    assert!(!row.unread);
}

#[test]
fn people_are_found_as_their_dm_or_as_someone_to_write_to() {
    let (mut e, s) = engine();
    push(&mut e, &s, Push::ProfileUpdated(profile("mei", "Mei Chen")));
    push(
        &mut e,
        &s,
        Push::ProfileUpdated(profile("meiko", "Meiko Abe")),
    );
    dms(&mut e, &s, vec![dm("d-mei", &["mei"])]);
    let mut asked = args("mei");
    // A member the server found, no DM with them yet.
    asked.found.people = vec![member("meilin", "Mei Lin"), member("mei", "Mei Chen")];
    let model = SwitcherModel::build(&e, &asked);
    assert_eq!(model.groups.len(), 1);
    assert_eq!(model.groups[0].heading, words::PEOPLE);
    // The DM first; then those with none, Mei not twice.
    assert_eq!(labels(&model), ["Mei Chen", "Mei Lin", "Meiko Abe"]);
    assert_eq!(
        model.row(0).map(|r| r.open),
        Some(Destination::Dm {
            channel: id("d-mei")
        })
    );
    let lin = model.row(1).expect("Mei Lin");
    assert_eq!(
        lin.open,
        Destination::Person {
            person: id("meilin")
        }
    );
    assert_eq!(lin.detail, "@meilin");
    assert_eq!(lin.a11y_label, "Mei Lin, @meilin");
}

#[test]
fn usernames_match_as_a_channels_topic_does() {
    let (mut e, s) = engine();
    push(&mut e, &s, Push::ProfileUpdated(profile("zoe", "Zoë Park")));
    let model = SwitcherModel::build(&e, &args("zoe"));
    assert_eq!(labels(&model), ["Zoë Park"]);
}

#[test]
fn nothing_typed_shows_the_recently_opened_but_the_open_one() {
    let (mut e, s) = engine();
    team(&mut e, &s, &["design", "random", "ops"]);
    open(&mut e, "design");
    open(&mut e, "random");
    let model = SwitcherModel::build(&e, &args("  "));
    assert_eq!(model.groups.len(), 1);
    assert_eq!(model.groups[0].heading, words::RECENT);
    let names = labels(&model);
    assert!(names.contains(&"design"), "{names:?}");
    assert!(!names.contains(&"random"), "the open one: {names:?}");
    assert!(!names.contains(&"ops"), "never opened: {names:?}");
}

#[test]
fn nothing_matching_says_so_once_nothing_is_on_its_way() {
    let (mut e, s) = engine();
    team(&mut e, &s, &["design"]);
    let mut asked = args("qqq");
    asked.waiting = true;
    let model = SwitcherModel::build(&e, &asked);
    assert!(model.is_empty());
    assert_eq!(model.empty, None);
    asked.waiting = false;
    let model = SwitcherModel::build(&e, &asked);
    assert_eq!(model.empty.as_deref(), Some(words::NOTHING_MATCHES));
}

#[test]
fn the_switcher_reads_each_channel_rows_head() {
    let (mut e, s) = engine();
    team(&mut e, &s, &["design", "random"]);
    let topics = SwitcherModel::topics(&e, &args("design"));
    assert!(topics.contains(&Topic::Channels(ws())));
    assert!(topics.contains(&Topic::Head(id("design"))));
    assert!(!topics.contains(&Topic::Head(id("random"))));
    assert!(topics.contains(&Topic::People));
}

#[test]
fn a_group_shows_at_most_ten() {
    let (mut e, s) = engine();
    let names: Vec<String> = (0..14).map(|i| format!("dev-{i:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    team(&mut e, &s, &names);
    let model = SwitcherModel::build(&e, &args("dev"));
    assert_eq!(model.len(), GROUP_MAX);
}

// The search overlay's state.

fn query(words: &str, cursor: &str) -> SearchQuery {
    SearchQuery {
        query: words.into(),
        cursor: cursor.into(),
        ..SearchQuery::default()
    }
}

fn hit(message: &str, channel: &str, author: &str, snippet: &str) -> MessageHit {
    MessageHit {
        message: ChatMessage::new(
            id(channel),
            id(message),
            1,
            id(author),
            MessageKind::Text(snippet.into()),
            1_000,
        ),
        snippet: snippet.into(),
        highlights: vec![(0, 4)],
        channel: id(channel),
    }
}

#[test]
fn enter_searches_the_words_and_only_the_latest_answer_shows() {
    let mut search = Search::default();
    assert_eq!(search.empty_line().as_deref(), Some(words::SEARCH_HINT));
    assert!(search.set_text("  rail"));
    assert!(!search.set_text("  rail"));
    let first = search.submit().expect("fine words");
    assert_eq!(first, query("rail", ""));
    assert!(search.waiting());
    assert_eq!(search.empty_line(), None);
    // Searched again before the answer: the first answer is dropped.
    search.set_text("rail spacing");
    let second = search.submit().expect("fine words");
    assert!(!search.answered(&first, &[hit("m1", "design", "mei", "rail")], None));
    assert!(search.hits().is_empty());
    let page = [hit("m2", "design", "mei", "rail spacing")];
    assert!(search.answered(&second, &page, Some("next".into())));
    assert!(!search.waiting());
    assert_eq!(search.hits().len(), 1);
    assert_eq!(search.searched(), Some("rail spacing"));
    assert_eq!(search.count_line().as_deref(), Some("1 result so far"));
    // The next page adds to them.
    let more = search.more().expect("a next page");
    assert_eq!(more, query("rail spacing", "next"));
    assert_eq!(search.more(), None, "one page at a time");
    assert!(search.answered(&more, &[hit("m3", "random", "zoe", "rail")], None));
    assert_eq!(search.hits().len(), 2);
    assert!(!search.has_more());
    assert_eq!(search.count_line().as_deref(), Some("2 results"));
    // A new search starts the results over.
    let third = search.submit().expect("fine words");
    assert!(search.answered(&third, &[], None));
    assert!(search.hits().is_empty());
    assert_eq!(search.empty_line(), Some(words::no_results("rail spacing")));
}

#[test]
fn words_that_break_the_syntax_are_said_and_nothing_goes() {
    let mut search = Search::default();
    search.set_text("   ");
    let rule = search.submit().expect_err("nothing to find");
    assert_eq!(search.problem(), Some(rule.as_str()));
    assert!(!search.waiting());
    assert_eq!(search.empty_line(), None);
    // Typing takes the rule away.
    search.set_text("rail");
    assert_eq!(search.problem(), None);
    let asked = search.submit().expect("fine words");
    assert!(search.failed(&asked, "Search is down for now."));
    assert_eq!(search.problem(), Some("Search is down for now."));
    assert!(!search.failed(&asked, "again"), "not on its way any more");
}

#[test]
fn a_filter_chip_adds_and_takes_away_its_word() {
    let mut search = Search::default();
    assert!(!search.is_on(Filter::HasFile));
    search.set_text(&search.toggle(Filter::HasFile));
    assert_eq!(search.text(), "has:file");
    assert!(search.is_on(Filter::HasFile));
    search.set_text("rail has:file");
    search.set_text(&search.toggle(Filter::From));
    assert_eq!(search.text(), "rail has:file from:");
    assert!(search.is_on(Filter::From));
    search.set_text("rail from:@mei has:file");
    search.set_text(&search.toggle(Filter::From));
    assert_eq!(search.text(), "rail has:file");
    search.set_text("rail before:2026-12-01");
    assert!(search.is_on(Filter::Date));
    assert_eq!(search.toggle(Filter::Date), "rail");
    // Coming soon: the field stays as it is.
    assert_eq!(search.toggle(Filter::MentionsMe), "rail before:2026-12-01");
    assert_eq!(
        Filter::MentionsMe.coming_soon(),
        Some(words::MENTIONS_ME_SOON)
    );
    assert!(
        Filter::ALL
            .iter()
            .filter(|f| f.coming_soon().is_none())
            .count()
            == 4
    );
}

#[test]
fn a_thread_reply_keeps_its_thread() {
    let mut reply = hit("m1", "design", "mei", "rail");
    reply.message.channel_id = id("thread");
    let kept = Hit::of(&reply);
    assert_eq!(kept.channel, id("design"));
    assert_eq!(kept.thread, Some(id("thread")));
    assert_eq!(Hit::of(&hit("m2", "design", "mei", "x")).thread, None);
}

#[test]
fn highlights_become_byte_ranges_in_order_and_apart() {
    // "café" is five bytes: the characters after it move by one.
    assert_eq!(byte_ranges("café rail", &[(5, 9)]), vec![6..10]);
    assert_eq!(
        byte_ranges("rail spacing", &[(5, 12), (0, 4)]),
        [0..4, 5..12]
    );
    // Overlapping and touching ones merge; empty, backwards and past the
    // end ones go or are cut.
    assert_eq!(byte_ranges("abcdef", &[(0, 3), (2, 4), (4, 5)]), vec![0..5]);
    assert_eq!(byte_ranges("abc", &[(2, 2), (3, 1)]), []);
    assert_eq!(byte_ranges("abc", &[(1, 99)]), vec![1..3]);
}

#[test]
fn results_are_grouped_under_their_channel() {
    let (mut e, s) = engine();
    team(&mut e, &s, &["design", "random"]);
    push(&mut e, &s, Push::ProfileUpdated(profile("mei", "Mei Chen")));
    let mut threaded = hit("m3", "design", "mei", "rail");
    threaded.message.channel_id = id("thread");
    let hits: Vec<Hit> = [
        hit("m1", "design", "mei", "rail spacing"),
        hit("m2", "design", "zoe", "rail"),
        hit("m4", "random", "mei", "rail"),
        threaded,
        hit("m5", "elsewhere", "mei", "rail"),
    ]
    .iter()
    .map(Hit::of)
    .collect();
    let args = SearchArgs {
        hits,
        now: Minute::of_unix_ms(1_000),
        calendar: Arc::new(Calendar::default()),
    };
    let model = SearchModel::build(&e, &args);
    let shape: Vec<&str> = model
        .rows
        .iter()
        .map(|r| match r {
            SearchRow::Heading(h) => h.label.as_str(),
            SearchRow::Result(_) => "-",
        })
        .collect();
    assert_eq!(
        shape,
        [
            "design",
            "-",
            "-",
            "-",
            "random",
            "-",
            words::SOME_CHANNEL,
            "-"
        ],
        "one heading a channel, in the order their first results came"
    );
    let SearchRow::Heading(first) = &model.rows[0] else {
        panic!("a heading first")
    };
    assert!(first.a11y_label.starts_with("#design, "));
    let result = model.result(0).expect("a result");
    assert_eq!(result.author.name, "Mei Chen");
    assert_eq!(result.marks, vec![0..4]);
    assert_eq!(
        result.open,
        Jump {
            workspace: Some(ws()),
            channel: id("design"),
            thread: None,
            message: id("m1"),
        }
    );
    assert!(result.a11y_label.starts_with("Mei Chen, "));
    assert!(result.a11y_label.ends_with(": rail spacing"));
    // The keyboard's place counts through the groups' order: the thread's
    // reply joins the first "design" group.
    let in_thread = model.result(2).expect("the thread's");
    assert_eq!(in_thread.open.thread, Some(id("thread")));
    let lost = model.result(4).expect("an unknown channel's");
    assert_eq!(lost.open.workspace, None);
    assert_eq!(model.results().count(), 5);
}
