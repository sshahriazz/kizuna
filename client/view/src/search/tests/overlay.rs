//! The search overlay: its state, its filters' pickers and chips, and its results.

use std::time::Duration;

use kizuna_client_core::backend::{Moment, PersonFound};

use super::*;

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
    assert_eq!(search.empty_line(), None, "nothing searched yet");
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
    assert_eq!(
        search.count_line().as_deref(),
        Some("2 results in 2 channels")
    );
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

/// What the typing asks for at `ms`.
fn typed(search: &mut Search, ms: u64) -> Option<SearchQuery> {
    let now = Moment::from_millis(ms);
    match search.typed(now) {
        Typed::Ask(query) => {
            search.went(now);
            Some(query)
        }
        Typed::Wait(_) | Typed::Nothing => None,
    }
}

#[test]
fn typing_searches_only_what_is_a_search_and_not_answered() {
    let mut search = Search::default();
    assert_eq!(typed(&mut search, 0), None, "an empty field");
    for unfinished in ["from:", "rail has:", "has:vid", "after:2026-1"] {
        search.set_text(unfinished);
        assert_eq!(typed(&mut search, 0), None, "{unfinished}");
        assert_eq!(search.at_once(), None, "{unfinished}");
        assert_eq!(search.problem(), None, "nothing is said while typing");
    }
    search.set_text("rail");
    let first = typed(&mut search, 0).expect("a search");
    assert_eq!(typed(&mut search, 5_000), None, "on its way already");
    // A filter picked doesn't wait for it, and takes its place.
    search.set_text("rail spacing");
    let second = search.at_once().expect("other words");
    assert_eq!(search.at_once(), None, "on its way already");
    assert!(!search.answered(&first, &[hit("m1", "design", "mei", "rail")], None));
    let page = [hit("m2", "design", "mei", "rail spacing")];
    assert!(search.answered(&second, &page, None));
    assert!(search.is_answered());
    // A space at the end is the same search.
    search.set_text("rail spacing ");
    assert_eq!(typed(&mut search, 6_000), None);
    // The next words' answer is on its way: what shows stays.
    search.set_text("rail space");
    let third = typed(&mut search, 6_000).expect("other words");
    assert_eq!(search.hits().len(), 1);
    // An emptied field lets go of the results, and of that search.
    search.set_text("");
    assert!(search.hits().is_empty() && !search.waiting());
    assert!(!search.answered(&third, &page, None));
    assert_eq!(search.searched(), None);
}

#[test]
fn typing_asks_one_at_a_time_and_at_most_one_a_second() {
    let mut search = Search::default();
    let at = Moment::from_millis;
    search.set_text("r");
    let first = typed(&mut search, 100).expect("the first goes at once");
    search.set_text("rai");
    assert_eq!(search.typed(at(400)), Typed::Nothing, "one on its way");
    // Answered, though the field moved on: it shows, and the field as it is now is next.
    let page = [hit("m1", "design", "mei", "rail")];
    assert!(search.answered(&first, &page, None));
    assert_eq!(search.hits().len(), 1);
    let rest = Duration::from_millis(600);
    assert_eq!(search.typed(at(500)), Typed::Wait(rest), "too soon");
    search.set_text("rail");
    assert_eq!(typed(&mut search, 1_100), Some(query("rail", "")));

    // It fails: said once, and the typing doesn't ask for the same words over and over.
    assert!(search.failed(&query("rail", ""), "Search is down for now."));
    assert_eq!(search.typed(at(9_000)), Typed::Nothing);
    assert_eq!(search.problem(), Some("Search is down for now."));
    assert!(search.submit().is_ok(), "Enter does");
    // Other words don't wait for a failure either.
    assert!(search.failed(&query("rail", ""), "Search is down for now."));
    search.set_text("rails");
    assert_eq!(typed(&mut search, 9_000), Some(query("rails", "")));
}

#[test]
fn only_so_many_results_are_kept() {
    let mut search = Search::default();
    search.set_text("rail");
    let mut asked = search.submit().expect("fine words");
    let page: Vec<MessageHit> = (0..50)
        .map(|n| hit(&format!("m{n}"), "design", "mei", "rail"))
        .collect();
    for _ in 0..RESULTS_MAX / 50 - 1 {
        assert!(search.answered(&asked, &page, Some("next".into())));
        assert_eq!(search.limit_line(), None);
        asked = search.more().expect("room for more");
    }
    assert!(search.answered(&asked, &page, Some("next".into())));
    assert_eq!(search.hits().len(), RESULTS_MAX);
    assert_eq!(search.more(), None);
    assert_eq!(search.limit_line(), Some(words::RESULTS_LIMIT));
}

#[test]
fn filters_alone_that_match_nothing_say_so() {
    let mut search = Search::default();
    search.set_text("has:pin");
    let asked = search.at_once().expect("a filter is a search");
    assert!(search.answered(&asked, &[], None));
    assert_eq!(
        search.empty_line().as_deref(),
        Some(words::NONE_MATCH_FILTERS)
    );
}

fn picker(filter: Filter, text: &str, query: &str) -> PickerArgs {
    PickerArgs {
        filter,
        text: text.into(),
        query: query.into(),
        workspace: Some(ws()),
        found: Vec::new(),
        waiting: false,
    }
}

fn offered(model: &PickerModel) -> Vec<(&str, &str)> {
    model
        .options
        .iter()
        .map(|o| (o.label.as_str(), o.said.as_str()))
        .collect()
}

#[test]
fn the_from_picker_offers_who_is_known_then_who_the_server_found() {
    let (mut e, s) = engine();
    push(&mut e, &s, Push::ProfileUpdated(profile("mei", "Mei Chen")));
    push(&mut e, &s, Push::ProfileUpdated(profile("zoe", "Zoë Park")));
    let model = PickerModel::build(&e, &picker(Filter::From, "rail", ""));
    let all = offered(&model);
    assert_eq!(all[0], (words::ANYONE, ""));
    assert!(model.options[0].chosen, "nobody picked");
    assert!(all.contains(&("Mei Chen", "from:@mei")), "{all:?}");

    let mut asked = picker(Filter::From, "from:@Mei", "mei");
    asked.found = vec![
        PersonFound {
            profile: profile("mei", "Mei Chen"),
            member: true,
            invited: false,
        },
        PersonFound {
            profile: profile("meilin", "Mei Lin"),
            member: true,
            invited: false,
        },
        // No username: no word finds them.
        PersonFound {
            profile: Profile {
                username: String::new(),
                ..profile("meg", "Mei Gone")
            },
            member: true,
            invited: false,
        },
    ];
    let model = PickerModel::build(&e, &asked);
    assert_eq!(
        offered(&model),
        [("Mei Chen", "from:@mei"), ("Mei Lin", "from:@meilin")]
    );
    assert!(model.options[0].chosen && !model.options[1].chosen);
    let mut nobody = picker(Filter::From, "", "qqq");
    nobody.waiting = true;
    assert_eq!(PickerModel::build(&e, &nobody).empty, None);
    nobody.waiting = false;
    assert_eq!(
        PickerModel::build(&e, &nobody).empty,
        Some(words::NO_PERSON)
    );
}

#[test]
fn the_in_picker_offers_your_channels_and_conversations() {
    let (mut e, s) = engine();
    team(&mut e, &s, &["design", "random"]);
    push(&mut e, &s, Push::ProfileUpdated(profile("mei", "Mei Chen")));
    dms(&mut e, &s, vec![dm("d-mei", &["mei"])]);
    let text = "in:#Design";
    let model = PickerModel::build(&e, &picker(Filter::In, text, ""));
    assert_eq!(
        offered(&model),
        [
            (words::ANY_CHANNEL, ""),
            ("design", "in:#design"),
            ("random", "in:#random"),
            ("Mei Chen", "in:@mei"),
        ]
    );
    let chosen: Vec<bool> = model.options.iter().map(|o| o.chosen).collect();
    assert_eq!(chosen, [false, true, false, false]);
    let model = PickerModel::build(&e, &picker(Filter::In, text, "#des"));
    assert_eq!(offered(&model), [("design", "in:#design")]);
}

#[test]
fn a_picker_shows_only_so_many() {
    let (mut e, s) = engine();
    let names: Vec<String> = (0..PICK_MAX + 5).map(|i| format!("dev-{i:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    team(&mut e, &s, &names);
    let model = PickerModel::build(&e, &picker(Filter::In, "", "dev"));
    assert_eq!(model.options.len(), PICK_MAX);
}

#[test]
fn the_chips_show_what_the_field_says() {
    let (mut e, s) = engine();
    push(&mut e, &s, Push::ProfileUpdated(profile("mei", "Mei Chen")));
    let chips = |text: &str| -> Vec<(Filter, bool, Option<String>)> {
        let args = ChipsArgs {
            text: text.into(),
            now: Minute::of_unix_ms(1_797_975_000_000),
            calendar: Arc::new(Calendar::default()),
        };
        ChipsModel::build(&e, &args)
            .chips
            .into_iter()
            .map(|c| (c.filter, c.on, c.value))
            .collect()
    };
    assert!(chips("rail").iter().all(|(_, on, v)| !on && v.is_none()));
    let on = chips("from:@MEI in:#design has:link after:2026-12-21");
    let value = |v: &str| Some(v.to_owned());
    assert_eq!(on[0], (Filter::From, true, value("Mei Chen")));
    assert_eq!(on[1], (Filter::In, true, value("#design")));
    assert_eq!(on[2], (Filter::Date, true, value(words::TODAY)));
    assert_eq!(on[3], (Filter::HasLink, true, None));
    assert_eq!(on[4], (Filter::HasFile, false, None));
    assert_eq!(on[6], (Filter::MentionsMe, false, None));
    assert_eq!(chips("from:me")[0].2, value(words::ME));
    assert_eq!(chips("from:@nobody")[0].2, value("@nobody"));
    assert_eq!(chips("from:@a from:@b")[0].2, value("2 people"));
    assert_eq!(chips("in:@mei")[1].2, value("Mei Chen"));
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
    assert!(first.a11y_label.starts_with("#design, 3 results, "));
    assert_eq!(first.count, 3);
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
