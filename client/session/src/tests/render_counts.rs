//! The render-count harness (C2.4), proved on fixture regions before v2's
//! screens exist (`regions`): cached sibling views in a headless window,
//! each fed a small view model by topic ([`Feed`]), counting renders with
//! [`rendered`]. A profile arriving, or the round trip moving, never
//! redraws the message pane; a message does, and only it.

use gpui::AnyView;

use super::regions::{NameModel, PaneModel, Region, Root, StatusModel, renders};
use super::*;

/// The regions, in a window: the message pane (#general's messages), the
/// author's card (Noah, who writes in it), a bystander's card (Mei, who
/// doesn't) and the status bar.
struct Screen {
    session: Entity<Session>,
    inject: Shared<Event>,
    general: ChannelId,
    counts: RenderCounts,
    pane: Entity<Region<PaneModel>>,
    bystander: Entity<Region<NameModel>>,
    author: Entity<Region<NameModel>>,
}

fn noah() -> PersonId {
    kizuna_client_core::mock::person_id("noah")
}

fn screen(cx: &mut TestAppContext) -> Screen {
    let (session, inject) = signed_in(cx);
    let (_, general) = team_with_general(&session, cx);
    session.update(cx, |s, cx| s.open_channel(general, cx));
    settle(cx);
    let counts = cx.update(RenderCounts::install);
    let pane = cx.new(|cx| Region::<PaneModel>::new("pane", &session, general, cx));
    let author = cx.new(|cx| Region::<NameModel>::new("author", &session, noah(), cx));
    let mei = kizuna_client_core::mock::person_id("mei");
    let bystander = cx.new(|cx| Region::<NameModel>::new("bystander", &session, mei, cx));
    let status = cx.new(|cx| Region::<StatusModel>::new("status", &session, (), cx));
    let regions: Vec<AnyView> = vec![
        pane.clone().into(),
        author.clone().into(),
        bystander.clone().into(),
        status.into(),
    ];
    let _window = cx.add_window(move |_, _| Root { regions });
    cx.run_until_parked();
    for view in ["root", "pane", "author", "bystander", "status"] {
        assert!(counts.of(view) > 0, "{view} drew");
    }
    Screen {
        session,
        inject,
        general,
        counts,
        pane,
        bystander,
        author,
    }
}

impl Screen {
    /// Message `id`, posted live to #general by `author` next in line (no
    /// gap: a gap would load a page, which redraws the pane later).
    fn post(&self, id: u128, author: &str, cx: &mut TestAppContext) {
        let seq = self.session.read_with(cx, |s, _| {
            s.messages().get(self.general).last().map_or(0, |m| m.seq) + 1
        });
        let message = posted(self.general, id, seq, author, "hello");
        self.inject.borrow_mut().push(message);
        poll(&self.session, cx);
    }

    /// Whether a view still holds `topic`'s watch.
    fn watched(&self, topic: Topic, cx: &mut TestAppContext) -> bool {
        self.session
            .read_with(cx, |s, _| s.watches.get(topic).is_some())
    }
}

/// A message arrives in #general: the pane redraws (with its thin parent),
/// and nothing else. Then the author's profile arrives: their card
/// redraws; the pane doesn't, and neither does the bystander's card,
/// rebuilt (it reads the same topic) but unchanged.
#[gpui::test]
fn a_profile_arriving_redraws_only_who_shows_it(cx: &mut TestAppContext) {
    let s = screen(cx);

    let before = s.counts.snapshot();
    s.post(7, "noah", cx);
    assert_eq!(
        s.counts.since(&before),
        renders(&[("pane", 1), ("root", 1)]),
        "the message shows, and only there"
    );
    assert!(
        s.pane
            .read_with(cx, |r, _| r.feed.model().0.contains(&Id::from_u128(7)))
    );

    // Noah's name was asked for; the mock answers a round trip later.
    let name = |r: &Entity<Region<NameModel>>, cx: &mut TestAppContext| {
        r.read_with(cx, |r, _| r.feed.model().0.clone())
    };
    assert_eq!(name(&s.author, cx), SOMEONE, "not known yet");
    let bystander_builds = s.bystander.read_with(cx, |r, _| r.feed.memo().builds());
    let before = s.counts.snapshot();
    wait(cx, 20);
    assert!(name(&s.author, cx).contains("Noah"), "the profile arrived");
    assert_eq!(
        s.counts.since(&before),
        renders(&[("author", 1), ("root", 1)]),
        "only the card showing it redraws"
    );
    assert!(
        s.bystander.read_with(cx, |r, _| r.feed.memo().builds()) > bystander_builds,
        "the bystander's card was rebuilt, and came out the same"
    );
}

/// The round trip moves: the status bar redraws, and nothing else.
#[gpui::test]
fn a_round_trip_update_redraws_only_the_status_bar(cx: &mut TestAppContext) {
    let s = screen(cx);
    let before = s.counts.snapshot();
    s.inject.borrow_mut().push(Event::Status(Status::Connected {
        rtt: Duration::from_millis(40),
    }));
    poll(&s.session, cx);
    assert_eq!(
        s.counts.since(&before),
        renders(&[("root", 1), ("status", 1)])
    );
}

/// A feed follows its arguments: pointed at another channel, the pane
/// observes that channel's messages instead, lets go of #general's watch
/// (nobody else held it), and #general's messages no longer redraw it.
#[gpui::test]
fn a_feed_follows_its_arguments(cx: &mut TestAppContext) {
    let s = screen(cx);
    let general = Topic::Messages(s.general);
    assert!(s.watched(general, cx));
    let elsewhere: ChannelId = Id::from_u128(0xe15e);
    s.pane
        .update(cx, |r, cx| r.feed.set_args(elsewhere, Region::feed, cx));
    cx.run_until_parked();
    assert_eq!(
        s.pane
            .read_with(cx, |r, _| r.feed.topics().collect::<Vec<_>>()),
        [Topic::Messages(elsewhere)]
    );
    assert!(!s.watched(general, cx), "#general's watch went");
    assert!(s.watched(Topic::Messages(elsewhere), cx));

    let before = s.counts.snapshot();
    s.post(8, "noah", cx);
    assert_eq!(s.counts.since(&before).get("pane"), None);
}

/// A view dropped takes its watches with it: a pane on its own (no other
/// view reads #general) is dropped, and #general's watch goes.
#[gpui::test]
fn a_dropped_view_lets_go_of_its_watches(cx: &mut TestAppContext) {
    let (session, _) = signed_in(cx);
    let (_, general) = team_with_general(&session, cx);
    let topic = Topic::Messages(general);
    let pane = cx.new(|cx| Region::<PaneModel>::new("pane", &session, general, cx));
    let held =
        |cx: &mut TestAppContext| session.read_with(cx, |s, _| s.watches.get(topic).is_some());
    assert!(held(cx));
    drop(pane);
    // GPUI releases dropped entities when it next flushes its effects.
    cx.update(|_| {});
    cx.run_until_parked();
    assert!(!held(cx), "the watch went with the view");
}
