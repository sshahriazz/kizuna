//! The channel models (S14): the sidebar's sections and collapsed
//! categories, the create checks, the browser, a channel's menu, the
//! details panel, each on an engine with a scripted backend (the pins
//! panel and the Saved screen: `tests_keeping`).

use std::sync::Arc;

use kizuna_client_core::backend::{
    ChannelDetails, ChannelKind, ChannelList, Event, LayoutPatch, LayoutState, Push, Reply,
    SectionEdit, WorkspaceKind,
};
use kizuna_client_engine::{Engine, Intent, Outcome};

use super::*;
use crate::channel::Calendar;
use crate::channel_list::{ChannelListArgs, ChannelListModel, ChannelListRow, Group};
use crate::people::Answer;
use crate::tests::workspaces::workspace;
use crate::tests::{Script, category, channel, engine, id, list, load, now, ws};
use crate::{ViewModel, Window};

/// 2026-12-08 12:00 UTC.
pub(super) const NOON: i64 = 1_796_731_200_000;
pub(super) const HOUR: i64 = 3_600_000;

fn pushed(engine: &mut Engine, script: &Script, push: Push) {
    script.say(Event::Pushed(push));
    engine.poll(now());
}

/// Sends `intent`, answered with `reply`.
pub(super) fn answered(engine: &mut Engine, script: &Script, intent: Intent, reply: Reply) {
    let Outcome::Sent(asked) = engine.handle(intent, now()) else {
        panic!("sent")
    };
    engine.poll(now());
    script.say(Event::Reply(asked, Ok(reply)));
    engine.poll(now());
}

/// The person's layout with `edits` made to their sections, as pushed.
fn sections(engine: &mut Engine, script: &Script, edits: &[SectionEdit], collapse: &[&str]) {
    let mut layout = engine.layout().layout().clone();
    let _ = layout.apply(&LayoutPatch::sections(edits));
    let ids: Vec<_> = collapse.iter().map(|c| id(c)).collect();
    let _ = layout.apply(&LayoutPatch::categories(&ids, &[]));
    layout.0.version += 1;
    pushed(engine, script, Push::LayoutUpdated(LayoutState(layout.0)));
}

fn sketch(engine: &Engine) -> Vec<String> {
    let args = ChannelListArgs {
        workspace: ws(),
        window: Window::top(50),
        now: crate::channel::Minute::default(),
    };
    ChannelListModel::build(engine, &args)
        .rows
        .as_slice()
        .iter()
        .map(|row| match row {
            ChannelListRow::Category(c) => format!(
                "# {}{}",
                c.label,
                if c.collapsed { " (collapsed)" } else { "" }
            ),
            ChannelListRow::Channel(c) => {
                format!("{}{}", if c.indented { "  " } else { "" }, c.label)
            }
        })
        .collect()
}

pub(super) fn calendar() -> Arc<Calendar> {
    Arc::new(Calendar::default())
}

#[test]
fn sections_come_first_hidden_channels_go_and_collapsed_categories_fold() {
    let (mut e, s) = engine();
    let mut quiet = channel("quiet", None, 2);
    quiet.hidden = true;
    load(
        &mut e,
        &s,
        list(
            vec![category("talk", 0)],
            vec![
                channel("general", None, 0),
                channel("design", None, 1),
                quiet,
                channel("memes", Some("talk"), 0),
            ],
        ),
    );
    assert_eq!(
        sketch(&e),
        ["general", "design", "# talk", "  memes"],
        "no sections: as before, the hidden channel left out"
    );
    let mine = id("mine");
    let edits = [
        SectionEdit::Star {
            workspace: ws(),
            channel: id("design"),
            on: true,
        },
        SectionEdit::Add {
            id: mine,
            workspace: ws(),
            name: "Projects".into(),
        },
    ];
    sections(&mut e, &s, &edits, &["talk"]);
    assert_eq!(
        sketch(&e),
        [
            "# Starred",
            "  design",
            "# Projects",
            "# Channels",
            "  general",
            "# talk (collapsed)",
        ],
        "Starred and the person's sections first, then Channels; talk folded"
    );
    let rows = ChannelListModel::build(
        &e,
        &ChannelListArgs {
            workspace: ws(),
            window: Window::top(50),
            now: crate::channel::Minute::default(),
        },
    )
    .rows;
    let Some(ChannelListRow::Category(projects)) = rows.get(2) else {
        panic!("a header")
    };
    assert_eq!(projects.group, Group::Section(mine));
    assert_eq!(projects.a11y_label, "Projects, section, 0 channels");
    let Some(ChannelListRow::Category(talk)) = rows.get(5) else {
        panic!("a header")
    };
    assert_eq!(talk.a11y_label, "talk, category, 1 channel, collapsed");
}

#[test]
fn the_create_checks_say_each_rule_and_the_name_taken() {
    let (mut e, s) = engine();
    load(
        &mut e,
        &s,
        list(vec![category("talk", 0)], vec![channel("general", None, 0)]),
    );
    let l = e.channels().get(ws());
    let ok = create::check_channel("plans-2027", l);
    assert_eq!(ok.name.as_deref(), Some("plans-2027"));
    assert!(ok.rules.iter().all(|(_, met)| *met));
    let taken = create::check_channel("general", l);
    assert_eq!(
        taken.error.as_deref(),
        Some("#general already exists. Choose another name.")
    );
    assert_eq!(taken.rules[2], (words::RULE_FREE, false));
    let spaced = create::check_channel("Big Plans", l);
    assert!(!spaced.rules[0].1);
    assert_eq!(spaced.name, None);
    assert_eq!(
        create::check_category("talk", l),
        Err("There is already a talk category.".to_owned())
    );
    assert_eq!(create::check_category(" Work ", l), Ok("Work".to_owned()));
    let choices: Vec<String> = create::category_choices(l)
        .into_iter()
        .map(|c| c.label)
        .collect();
    assert_eq!(choices, ["No category", "talk"]);
    let kinds = create::kinds().map(|k| (k.kind, k.soon));
    assert_eq!(
        kinds,
        [
            (ChannelKind::Text, None),
            (ChannelKind::Forum, None),
            (
                ChannelKind::Announcement,
                Some("Only text and forum channels can be created for now.")
            ),
        ],
        "text and forum are offered; announcement is coming soon"
    );
    let [channels, categories] = create::may_create(l);
    assert_eq!(channels, (true, None));
    assert!(!categories.0);
    assert!(categories.1.is_some(), "why not, in the server's words");
}

/// A team "team" with #general (its default) and #design joined.
pub(super) fn team(e: &mut Engine, s: &Script) {
    pushed(
        e,
        s,
        Push::WorkspaceCreated(workspace("team", WorkspaceKind::Team)),
    );
    let mut l = list(
        vec![],
        vec![channel("general", None, 0), channel("design", None, 1)],
    );
    l.channel_list = ChannelList::Joined;
    load(e, s, l);
}

#[test]
fn the_browser_offers_join_leave_and_says_why_the_default_stays() {
    let (mut e, s) = engine();
    team(&mut e, &s);
    let mut ops = channel("ops", None, 2);
    ops.joined = false;
    ops.topic = "Deploys".into();
    let args = BrowseArgs {
        workspace: Some(ws()),
        query: String::new(),
        found: Some(vec![
            channel("general", None, 0),
            channel("design", None, 1),
            ops,
        ]),
        failed: None,
        busy: vec![id("design")],
        window: Window::top(50),
    };
    let m = BrowseModel::build(&e, &args);
    assert_eq!(m.note, None);
    assert_eq!(m.a11y_summary, "3 channels");
    let shown: Vec<_> = m
        .rows
        .as_slice()
        .iter()
        .map(|r| {
            (
                r.name.as_str(),
                r.action,
                r.action_choice.enabled,
                r.busy,
                r.opens,
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("general", Some(RowAction::Leave), false, false, true),
            ("design", Some(RowAction::Leave), true, true, true),
            ("ops", Some(RowAction::Join), true, false, false),
        ]
    );
    assert_eq!(
        m.rows.as_slice()[0].action_choice.reason,
        Some("Everyone stays in the workspace's default channel.")
    );
    assert_eq!(
        m.rows.as_slice()[2].a11y_label,
        "ops, public channel, 3 members: Deploys"
    );
    let waiting = BrowseModel::build(
        &e,
        &BrowseArgs {
            found: None,
            ..args.clone()
        },
    );
    assert_eq!(waiting.state, BrowseState::Loading);
    let none = BrowseModel::build(
        &e,
        &BrowseArgs {
            query: "zzz".into(),
            found: Some(vec![]),
            ..args
        },
    );
    assert_eq!(none.note, Some(words::BROWSE_NO_MATCH));
}

#[test]
fn a_community_s_public_channels_hide_and_private_ones_leave() {
    let (mut e, s) = engine();
    pushed(
        &mut e,
        &s,
        Push::WorkspaceCreated(workspace("team", WorkspaceKind::Community)),
    );
    // As the server sends a community's list: `joined` is set only in a
    // team's, so it is false on every channel here.
    let mut mods = channel("mods", None, 2);
    mods.is_private = true;
    let mut quiet = channel("quiet", None, 3);
    quiet.hidden = true;
    let mut general = channel("general", None, 0);
    for c in [&mut general, &mut mods, &mut quiet] {
        c.joined = false;
    }
    load(
        &mut e,
        &s,
        list(vec![], vec![general.clone(), mods.clone(), quiet]),
    );
    let menu = |name: &str| channel_menu(&e, ws(), id(name)).map(|m| m.membership);
    assert_eq!(menu("general").and_then(|m| m.hidden), Some(false));
    assert_eq!(
        menu("general").and_then(|m| m.leave),
        None,
        "a public one hides"
    );
    assert_eq!(
        menu("general").map(|m| m.hide),
        Some(Choice::no(words::DEFAULT_SHOWN)),
        "not the default channel"
    );
    assert_eq!(menu("quiet").and_then(|m| m.hidden), Some(true));
    assert_eq!(menu("quiet").map(|m| m.hide), Some(Choice::YES));
    let mods_menu = menu("mods").expect("listed");
    assert!(mods_menu.joined, "a private channel in the list is yours");
    assert_eq!(mods_menu.leave, Some(Choice::YES));
    assert_eq!(mods_menu.hidden, None);

    // The browser offers the same.
    let args = BrowseArgs {
        workspace: Some(ws()),
        query: String::new(),
        found: Some(vec![general, mods]),
        failed: None,
        busy: vec![],
        window: Window::top(50),
    };
    let m = BrowseModel::build(&e, &args);
    let rows = m.rows.as_slice();
    assert_eq!(rows[0].action, Some(RowAction::Hide));
    assert_eq!(rows[0].action_choice, Choice::no(words::DEFAULT_SHOWN));
    assert_eq!(rows[1].action, Some(RowAction::Leave));
    assert!(rows[1].action_choice.enabled);
    assert_eq!(rows[1].status, Some(words::JOINED));
}

#[test]
fn a_channel_s_menu_knows_its_star_and_section() {
    let (mut e, s) = engine();
    team(&mut e, &s);
    let mine = id("mine");
    let edits = [
        SectionEdit::Add {
            id: mine,
            workspace: ws(),
            name: "Projects".into(),
        },
        SectionEdit::Place {
            workspace: ws(),
            channel: id("design"),
            section: Some(mine),
        },
        SectionEdit::Star {
            workspace: ws(),
            channel: id("general"),
            on: true,
        },
    ];
    sections(&mut e, &s, &edits, &[]);
    let general = channel_menu(&e, ws(), id("general")).expect("listed");
    assert!(general.starred && !general.in_section);
    let design = channel_menu(&e, ws(), id("design")).expect("listed");
    assert!(!design.starred && design.in_section);
    assert_eq!(
        design.sections,
        [SectionChoice {
            id: mine,
            name: "Projects".into(),
            current: true
        }]
    );
    assert_eq!(channel_menu(&e, ws(), id("nope")), None);
}

fn details(name: &str, can_manage: bool) -> ChannelDetails {
    let mut c = channel(name, None, 0);
    c.topic = "Plans".into();
    c.created_at_ms = NOON;
    ChannelDetails {
        channel: c,
        created_by_name: "Ada Okafor".into(),
        can_manage,
        everyone: true,
        members: vec![],
        next_post_at_ms: None,
    }
}

#[test]
fn the_details_panel_says_what_the_channel_is_and_what_you_may_do() {
    let (mut e, s) = engine();
    team(&mut e, &s);
    let mut args = DetailsArgs {
        workspace: ws(),
        channel: id("design"),
        details: Answer::Waiting,
        calendar: calendar(),
    };
    let m = DetailsModel::build(&e, &args);
    assert_eq!(m.name.as_deref(), Some("design"));
    assert_eq!(
        (m.kind_line, m.topic.as_str()),
        (words::PUBLIC_CHANNEL, words::NO_TOPIC)
    );
    assert_eq!(m.members, "3 members");
    assert_eq!(m.note, Some(words::DETAILS_LOADING));
    assert!(!m.edit.enabled && m.edit.reason.is_none(), "not known yet");
    args.details = Answer::Got(details("design", true));
    let m = DetailsModel::build(&e, &args);
    assert_eq!(
        m.created.as_deref(),
        Some("Created by Ada Okafor on 8 December 2026")
    );
    assert!(m.edit.enabled && m.archive.enabled);
    assert_eq!(m.membership.and_then(|m| m.leave), Some(Choice::YES));
    args.channel = id("general");
    args.details = Answer::Got(details("general", true));
    let m = DetailsModel::build(&e, &args);
    assert!(!m.archive.enabled, "the default channel stays");
    assert_eq!(
        m.archive.reason,
        Some("The workspace's default channel can't be archived.")
    );
    args.details = Answer::Got(details("general", false));
    let m = DetailsModel::build(&e, &args);
    assert_eq!(
        m.edit.reason,
        Some("Only the channel's managers can change it.")
    );
}
