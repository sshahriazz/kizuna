//! The crate docs' rules, proved on the example model: plain `Send`
//! data, no GPUI or kit, built per topic, rebuilt only when a revision it
//! names moves, and redrawn only when the window's rows change.

use kizuna_client_core::backend::{Event, Push, Status};
use kizuna_client_engine::Topic;

use super::*;
use crate::channel_list::{ChannelListRow, ListState};
use crate::{
    ChannelListArgs, ChannelListModel, Glyph, Memo, Refresh, Rows, Stamp, Tone, ViewModel, Window,
};

fn plain<T: Send + 'static>() {}

#[test]
fn view_models_and_their_parts_are_plain_send_data() {
    plain::<ChannelListModel>();
    plain::<ChannelListArgs>();
    plain::<ChannelListRow>();
    plain::<Rows<ChannelListRow>>();
    plain::<Memo<ChannelListModel>>();
    plain::<Stamp>();
    plain::<Window>();
    plain::<Tone>();
    plain::<Glyph>();
    // And it really goes: built here, read on another thread.
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![], vec![channel("general", None, 0)]));
    let model = ChannelListModel::build(
        &e,
        &ChannelListArgs {
            workspace: ws(),
            window: Window::top(20),
            now: crate::channel::Minute::default(),
        },
    );
    let total = std::thread::spawn(move || model.rows.total).join().unwrap();
    assert_eq!(total, 1);
}

/// The `[dependencies]` keys of the crate's manifest.
fn dependencies() -> Vec<String> {
    let manifest = include_str!("../../Cargo.toml");
    let mut keys = Vec::new();
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[dependencies]";
        } else if inside && !line.is_empty() && !line.starts_with('#') {
            let key = line.split(['=', '.']).next().unwrap().trim();
            keys.push(key.to_owned());
        }
    }
    keys
}

#[test]
fn the_crate_reaches_no_gpui_kit_or_host() {
    // check-boundaries refuses GPUI, sockets and the keychain anywhere
    // below a portable crate; this keeps the kit (theme values) and the
    // hosts out too: a view model can't name a colour it can't import.
    // The store is portable too (its types: what the engine hands out),
    // and so is the rich-text document the composer's model reads and
    // writes (S5).
    let deps = dependencies();
    assert_eq!(
        deps,
        [
            "kizuna-client-core",
            "kizuna-client-engine",
            "kizuna-client-store",
            "kizuna-rich-text"
        ]
    );
    assert!(include_str!("../../Cargo.toml").contains("\nportable = true\n"));
}

fn args(window: Window) -> ChannelListArgs {
    ChannelListArgs {
        workspace: ws(),
        window,
        now: crate::channel::Minute::default(),
    }
}

/// `n` uncategorised channels `c000`, `c001`, ….
fn channels(n: usize) -> Vec<Channel> {
    (0..n)
        .map(|i| channel(&format!("c{i:03}"), None, i32::try_from(i).unwrap()))
        .collect()
}

#[test]
fn the_stamp_names_exactly_the_topics_the_model_reads() {
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![], channels(3)));
    let memo = Memo::<ChannelListModel>::new(&e, args(Window::top(20)));
    assert_eq!(
        memo.stamp().topics().collect::<Vec<_>>(),
        [
            Topic::Channels(ws()),
            Topic::Subscriptions,
            // Each listed channel's head (its unread mark), then the read states (mentions)
            // and the mutes.
            Topic::Head(id("c000")),
            Topic::Head(id("c001")),
            Topic::Head(id("c002")),
            Topic::Layout,
            Topic::ReadStates,
            Topic::NotificationPrefs,
        ]
    );
    assert!(memo.stamp().covers(Topic::Subscriptions));
    assert!(!memo.stamp().covers(Topic::Connection));
    assert!(!memo.stamp().covers(Topic::Channels(id("other"))));
}

#[test]
fn a_model_is_rebuilt_only_when_a_topic_it_names_moves() {
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![], channels(3)));
    let a = args(Window::top(20));
    let mut memo = Memo::<ChannelListModel>::new(&e, a);
    assert_eq!(memo.builds(), 1);
    assert_eq!(memo.refresh(&e, &a), Refresh::Current, "nothing moved");

    // Topics it doesn't read: the connection, another workspace's list,
    // the outbox (each fetch is unanswered for a while).
    let connection = e.revision(Topic::Connection);
    s.say(Event::Status(Status::Offline));
    e.poll(now());
    assert!(e.revision(Topic::Connection) > connection, "it moved");
    let other = list_in(id("other"), vec![], vec![]);
    load(&mut e, &s, other);
    assert_eq!(memo.refresh(&e, &a), Refresh::Current);
    assert_eq!(memo.builds(), 1, "none of those rebuilt it");

    // Its own: the list (a refetch on its way shows as refreshing) …
    ask(&mut e, ws());
    assert_eq!(memo.refresh(&e, &a), Refresh::Changed);
    assert!(memo.model().refreshing);
    assert_eq!(memo.builds(), 2);
    // … a channel someone made …
    s.say(Event::Pushed(Push::ChannelCreated(channel("new", None, 9))));
    e.poll(now());
    assert_eq!(memo.refresh(&e, &a), Refresh::Changed);
    assert_eq!(memo.model().rows.total, 4);
    // … and which channel is open.
    open(&mut e, "c001");
    assert_eq!(memo.refresh(&e, &a), Refresh::Changed);
    assert_eq!(memo.builds(), 4);
    assert_eq!(memo.refresh(&e, &a), Refresh::Current, "once per move");
}

#[test]
fn a_change_outside_the_window_rebuilds_but_redraws_nothing() {
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![], channels(50)));
    let a = args(Window::top(10));
    let mut memo = Memo::<ChannelListModel>::new(&e, a);
    // Selecting row 40 changes a row nobody sees.
    open(&mut e, "c040");
    let refresh = memo.refresh(&e, &a);
    assert_eq!(refresh, Refresh::Same);
    assert!(!refresh.redraw());
    assert_eq!(memo.builds(), 2, "rebuilt: its topic moved");
    // Row 3, in view, redraws.
    open(&mut e, "c003");
    assert!(memo.refresh(&e, &a).redraw());
    let Some(ChannelListRow::Channel(row)) = memo.model().rows.get(3) else {
        panic!("row 3 is a channel")
    };
    assert!(row.selected);
}

#[test]
fn new_arguments_rebuild_it() {
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![], channels(50)));
    let mut memo = Memo::<ChannelListModel>::new(&e, args(Window::top(10)));
    // Scrolling moves the window.
    let scrolled = args(Window::new(20, 10));
    assert_eq!(memo.refresh(&e, &scrolled), Refresh::Changed);
    assert_eq!(memo.model().rows.start, 20);
    assert_eq!(memo.args(), &scrolled);
    assert_eq!(memo.refresh(&e, &scrolled), Refresh::Current);
    // Another workspace: its own topics, nothing loaded yet.
    let elsewhere = ChannelListArgs {
        workspace: id("other"),
        window: Window::top(10),
        now: crate::channel::Minute::default(),
    };
    assert_eq!(memo.refresh(&e, &elsewhere), Refresh::Changed);
    assert_eq!(memo.model().state, ListState::NotAsked);
    assert!(memo.stamp().covers(Topic::Channels(id("other"))));
    assert!(!memo.stamp().covers(Topic::Channels(ws())));
}

#[test]
fn building_is_pure() {
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![category("talk", 0)], channels(5)));
    open(&mut e, "c002");
    let a = args(Window::top(20));
    assert_eq!(
        ChannelListModel::build(&e, &a),
        ChannelListModel::build(&e, &a)
    );
}
