//! The channel rows' marks (docs/04 §9.5 "Channel row states", G21): unread,
//! mentions and muted, from the read states, the heads and the mutes, and
//! what screen readers hear of them.

use kizuna_client_core::backend::{
    ChannelDelta, ChannelDeltas, ChannelHead, Event, MessagingReply, NotificationPref,
    NotificationPrefs, PrefScope, ReadState, ReadStateReply, Reply,
};
use kizuna_client_engine::{Intent, Outcome, ReadStateIntent};

use super::*;
use crate::tests::{Script, channel, engine, id, list, load, now, ws};

/// Ten in the morning, some day (Unix ms).
pub(crate) const AT_MS: i64 = 1_800_000_000_000;

fn model(e: &Engine, at_ms: i64) -> ChannelListModel {
    ChannelListModel::build(
        e,
        &ChannelListArgs {
            workspace: ws(),
            window: Window::top(20),
            now: Minute::of_unix_ms(at_ms),
        },
    )
}

fn row<'a>(m: &'a ChannelListModel, name: &str) -> &'a ChannelRow {
    m.rows
        .as_slice()
        .iter()
        .find_map(|r| match r {
            ChannelListRow::Channel(c) if c.label == name => Some(c),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no row {name}"))
}

/// The read states (`channel`, read to, mentions, newest message), then
/// the heads the engine asks for.
pub(crate) fn reads(e: &mut Engine, s: &Script, states: &[(&str, u64, u32, u64)]) {
    let Outcome::Sent(asked) = e.handle(Intent::ReadState(ReadStateIntent::FetchReadStates), now())
    else {
        panic!("sent")
    };
    let read = states
        .iter()
        .map(|&(name, seq, mentions, _)| ReadState {
            channel: id(name),
            workspace: Some(ws()),
            last_read_seq: seq,
            last_read_message: None,
            mention_count: mentions,
            last_mention_seq: 0,
        })
        .collect();
    s.say(Event::Reply(
        asked,
        Ok(Reply::ReadState(ReadStateReply::ReadStates(read))),
    ));
    e.poll(now());
    let channels = states
        .iter()
        .map(|&(name, _, _, newest)| ChannelDelta {
            head: ChannelHead {
                workspace_id: Some(ws()),
                channel_id: id(name),
                last_seq: newest,
                last_message_seq: newest,
                last_message_id: None,
                last_message_at_ms: 1,
                pin_count: 0,
            },
            messages: Vec::new(),
            reload: false,
            quoted: Vec::new(),
            updated: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        })
        .collect();
    let heads = ChannelDeltas {
        channels,
        refused: Vec::new(),
        saved: Vec::new(),
    };
    s.say(Event::Reply(
        s.last_id(),
        Ok(Reply::Messaging(MessagingReply::Deltas(heads))),
    ));
    e.poll(now());
}

/// The person's mutes: `channel` muted until `until_ms` (0: until unmuted).
pub(crate) fn muted(e: &mut Engine, s: &Script, mutes: &[(&str, i64)]) {
    let intent = Intent::ReadState(ReadStateIntent::FetchNotificationPrefs);
    let Outcome::Sent(asked) = e.handle(intent, now()) else {
        panic!("sent")
    };
    let prefs = NotificationPrefs {
        mutes: mutes
            .iter()
            .map(|&(name, until)| NotificationPref {
                scope: PrefScope::Channel(id(name)),
                muted: true,
                muted_until_ms: until,
            })
            .collect(),
        ..NotificationPrefs::default()
    };
    s.say(Event::Reply(
        asked,
        Ok(Reply::ReadState(ReadStateReply::NotificationPrefs(prefs))),
    ));
    e.poll(now());
}

#[test]
fn rows_say_unread_mentions_and_muted_as_the_sidebar_shows_them() {
    let (mut e, s) = engine();
    load(
        &mut e,
        &s,
        list(
            vec![],
            vec![
                channel("general", None, 0),
                channel("design", None, 1),
                channel("random", None, 2),
                channel("deploys", None, 3),
                channel("quiet", None, 4),
            ],
        ),
    );
    reads(
        &mut e,
        &s,
        &[
            ("general", 4, 0, 6),
            ("design", 2, 2, 9),
            ("random", 5, 0, 5),
            ("deploys", 1, 0, 3),
            ("quiet", 1, 1, 3),
        ],
    );
    muted(&mut e, &s, &[("deploys", 0), ("quiet", AT_MS + 3_600_000)]);
    let m = model(&e, AT_MS);

    let general = row(&m, "general");
    assert!(general.unread && general.mentions == 0 && !general.muted);
    assert_eq!(general.a11y_label, "general, text channel, unread");
    let design = row(&m, "design");
    assert_eq!((design.unread, design.mentions), (true, 2));
    assert_eq!(design.a11y_label, "design, text channel, 2 mentions");
    let random = row(&m, "random");
    assert!(!random.unread && !random.muted, "read to its newest");
    assert_eq!(random.a11y_label, "random, text channel");
    let deploys = row(&m, "deploys");
    assert!(deploys.muted && deploys.unread);
    assert_eq!(deploys.a11y_label, "deploys, text channel, muted");
    let quiet = row(&m, "quiet");
    assert!(quiet.muted);
    assert_eq!(
        quiet.a11y_label, "quiet, text channel, 1 mention, muted",
        "a muted row keeps its badge when you were mentioned"
    );
    assert_eq!(
        m.mute_ends_ms,
        Some(AT_MS + 3_600_000),
        "the timed mute's end"
    );

    // An hour on, the timed mute has ended.
    let later = model(&e, AT_MS + 3_600_000);
    assert!(!row(&later, "quiet").muted);
    assert!(row(&later, "deploys").muted, "until unmuted");
    assert_eq!(later.mute_ends_ms, None);
}

#[test]
fn a_channel_not_joined_shows_no_unread_or_mentions() {
    let (mut e, s) = engine();
    let mut lurk = channel("lurk", None, 0);
    lurk.joined = false;
    load(&mut e, &s, list(vec![], vec![lurk]));
    reads(&mut e, &s, &[("lurk", 1, 3, 8)]);
    let m = model(&e, AT_MS);
    let lurk = row(&m, "lurk");
    assert!(!lurk.unread && lurk.mentions == 0);
}

#[test]
fn it_watches_the_read_states_the_mutes_and_each_listed_head() {
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![], vec![channel("general", None, 0)]));
    let args = ChannelListArgs {
        workspace: ws(),
        window: Window::top(20),
        now: Minute::of_unix_ms(AT_MS),
    };
    let topics = ChannelListModel::topics(&e, &args);
    for wanted in [
        Topic::ReadStates,
        Topic::NotificationPrefs,
        Topic::Head(id("general")),
    ] {
        assert!(topics.contains(&wanted), "{wanted:?} in {topics:?}");
    }
}

#[test]
fn a_mute_ending_inside_a_minute_holds_for_that_minute_and_the_wake_is_the_next() {
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![], vec![channel("quiet", None, 0)]));
    reads(&mut e, &s, &[("quiet", 1, 0, 3)]);
    // Ends at AT_MS + 1 min 30 s.
    muted(&mut e, &s, &[("quiet", AT_MS + 90_000)]);
    let m = model(&e, AT_MS);
    assert!(row(&m, "quiet").muted);
    assert_eq!(
        m.mute_ends_ms,
        Some(AT_MS + 120_000),
        "the start of the first minute that sees it ended, not the end itself"
    );
    // Built for the minute the end falls in (the clock a second past the end reads it), the
    // mute still holds and the wake stays the same: woken there, a view would not spin.
    let inside = model(&e, AT_MS + 91_000);
    assert!(row(&inside, "quiet").muted);
    assert_eq!(inside.mute_ends_ms, Some(AT_MS + 120_000));
    let after = model(&e, AT_MS + 120_000);
    assert!(!row(&after, "quiet").muted && row(&after, "quiet").unread);
    assert_eq!(after.mute_ends_ms, None);
}

#[test]
fn the_minute_at_or_after_a_time_is_that_minute_only_on_its_first_millisecond() {
    assert_eq!(Minute::at_or_after(AT_MS).unix_ms(), AT_MS);
    assert_eq!(Minute::at_or_after(AT_MS + 1).unix_ms(), AT_MS + 60_000);
    assert_eq!(
        Minute::at_or_after(AT_MS + 59_999).unix_ms(),
        AT_MS + 60_000
    );
    assert_eq!(Minute::at_or_after(-1).unix_ms(), 0);
}
