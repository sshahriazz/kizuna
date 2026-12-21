//! The shell's models (S2): the rail's workspaces, the channel header, and
//! the status bar and banner, each rebuilt only by the topics it names.

use kizuna_client_core::backend::{
    ApiError, ChannelRef, ErrorCode, Push, Workspace, WorkspaceAbout, WorkspaceKind,
    WorkspaceVisibility,
};
use kizuna_client_engine::Topic;

use super::*;
use crate::shell::{ChannelHeaderArgs, Link, LinkBanner, RailArgs, members_label};
use crate::{
    BannerModel, ChannelHeaderModel, Glyph, Memo, RailModel, Refresh, StatusBarModel, Tone,
};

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

fn joined(engine: &mut Engine, script: &Script, name: &str) {
    script.say(Event::Pushed(Push::WorkspaceCreated(workspace(name))));
    engine.poll(now());
}

/// The connection says `status`.
fn link(engine: &mut Engine, script: &Script, status: Status) {
    script.0.borrow_mut().status = status;
    script.say(Event::Status(status));
    engine.poll(now());
}

fn connected(ms: u64) -> Status {
    Status::Connected {
        rtt: Duration::from_millis(ms),
    }
}

#[test]
fn the_rail_lists_workspaces_in_order_with_the_open_one_selected() {
    let (mut engine, script) = engine();
    joined(&mut engine, &script, "team");
    joined(&mut engine, &script, "studio");
    let args = RailArgs {
        open: Some(id("studio")),
        ..RailArgs::default()
    };
    let mut memo = Memo::<RailModel>::new(&engine, args);
    let model = memo.model().clone();
    let names: Vec<_> = model
        .workspaces
        .as_slice()
        .iter()
        .map(|w| w.name.as_str())
        .collect();
    assert_eq!(names, ["team", "studio"]);
    assert_eq!(model.selected().map(|w| w.id), Some(id("studio")));
    assert_eq!(model.first().map(|w| w.id), Some(id("team")));
    assert_eq!(
        model.get(id("team")).and_then(|w| w.default_channel),
        Some(id("general"))
    );
    assert_eq!(model.a11y_label, "Workspaces");
    assert!(memo.stamp().covers(Topic::Workspaces));
    // Another workspace opened: only the arguments moved.
    let other = RailArgs {
        open: Some(id("team")),
        ..RailArgs::default()
    };
    assert_eq!(memo.refresh(&engine, &other), Refresh::Changed);
    assert_eq!(memo.model().selected().map(|w| w.id), Some(id("team")));
    // A topic the rail doesn't read changes nothing.
    link(&mut engine, &script, connected(30));
    assert_eq!(memo.refresh(&engine, &other), Refresh::Current);
}

#[test]
fn a_tile_shows_its_workspaces_unread_and_mentions_and_a_mute_hides_its_unread() {
    use crate::channel::Minute;
    use crate::channel_list::marks_tests::{AT_MS, muted, reads};
    let (mut engine, script) = engine();
    joined(&mut engine, &script, "team");
    joined(&mut engine, &script, "studio");
    let at = |ms: i64| RailArgs {
        open: Some(id("studio")),
        now: Minute::of_unix_ms(ms),
    };
    let mut memo = Memo::<RailModel>::new(&engine, at(AT_MS));
    reads(
        &mut engine,
        &script,
        &[("general", 1, 2, 5), ("design", 4, 0, 4)],
    );
    assert!(memo.stamp().covers(Topic::ReadStates));
    assert!(memo.stamp().covers(Topic::NotificationPrefs));
    assert_eq!(memo.refresh(&engine, &at(AT_MS)), Refresh::Changed);
    assert!(
        memo.stamp().covers(Topic::Head(id("general"))),
        "each head read"
    );
    let team = memo.model().get(id("team")).cloned().unwrap();
    assert!(team.unread && team.mentions == 2, "{team:?}");
    let studio = memo.model().get(id("studio")).cloned().unwrap();
    assert!(!studio.unread && studio.mentions == 0, "{studio:?}");
    // #general muted for a minute: the team's pill goes until the mute ends.
    let until = AT_MS + 60_000;
    muted(&mut engine, &script, &[("general", until)]);
    assert_eq!(memo.refresh(&engine, &at(AT_MS)), Refresh::Changed);
    let model = memo.model();
    assert!(!model.get(id("team")).unwrap().unread, "muted");
    assert_eq!(model.get(id("team")).unwrap().mentions, 2, "mentions stay");
    assert_eq!(model.mute_ends_ms, Some(until));
    assert_eq!(memo.refresh(&engine, &at(until + 60_000)), Refresh::Changed);
    assert!(
        memo.model().get(id("team")).unwrap().unread,
        "the mute ended"
    );
    assert_eq!(memo.model().mute_ends_ms, None);
}

#[test]
fn the_header_names_the_channel_once_its_list_has_it() {
    let (mut engine, script) = engine();
    let args = ChannelHeaderArgs {
        workspace: ws(),
        channel: id("design"),
    };
    let mut memo = Memo::<ChannelHeaderModel>::new(&engine, args);
    assert_eq!(memo.model().channel, None, "not loaded yet");
    let mut design = channel("design", None, 0);
    design.topic = "Everything about the identities".into();
    design.is_private = true;
    design.member_count = 12;
    let mut forum = channel("ideas", None, 1);
    forum.kind = ChannelKind::Forum;
    load(&mut engine, &script, list(vec![], vec![design, forum]));
    assert_eq!(memo.refresh(&engine, &args), Refresh::Changed);
    let shown = memo.model().channel.clone().expect("in the list");
    assert_eq!(shown.name, "design");
    assert_eq!(shown.glyph, Glyph::PrivateChannel);
    assert!(shown.private);
    assert_eq!(shown.topic, "Everything about the identities");
    assert_eq!(shown.members_label, "Members, 12");
    assert_eq!(members_label(1), "Members, 1");
    let ideas = ChannelHeaderArgs {
        channel: id("ideas"),
        ..args
    };
    memo.refresh(&engine, &ideas);
    assert_eq!(
        memo.model().channel.as_ref().map(|c| c.glyph),
        Some(Glyph::ForumChannel)
    );
    assert_eq!(
        Memo::<ChannelHeaderModel>::new(&engine, args)
            .stamp()
            .topics()
            .collect::<Vec<_>>(),
        [
            Topic::Workspaces,
            Topic::Channels(ws()),
            Topic::Head(args.channel)
        ]
    );
}

#[test]
fn the_members_button_shows_faces_only_where_the_workspaces_first_members_see_the_channel() {
    let (mut engine, script) = engine();
    let mut private = channel("design", None, 0);
    private.is_private = true;
    load(
        &mut engine,
        &script,
        list(vec![], vec![channel("general", None, 1), private]),
    );
    let faces = |engine: &Engine, name: &str| {
        let args = ChannelHeaderArgs {
            workspace: ws(),
            channel: id(name),
        };
        Memo::<ChannelHeaderModel>::new(engine, args)
            .model()
            .channel
            .as_ref()
            .map(|c| c.faces)
    };
    // A Team (or a workspace not known yet): its channels have their own members (G160).
    assert_eq!(faces(&engine, "general"), Some(false));
    let mut community = workspace("acme");
    community.id = ws();
    community.kind = WorkspaceKind::Community;
    script.say(Event::Pushed(Push::WorkspaceCreated(community)));
    engine.poll(now());
    assert_eq!(faces(&engine, "general"), Some(true), "a public channel");
    assert_eq!(faces(&engine, "design"), Some(false), "a private one");
}

#[test]
fn the_round_trip_redraws_the_status_bar_and_never_the_banner() {
    let (mut engine, script) = engine();
    let mut bar = Memo::<StatusBarModel>::new(&engine, now());
    let mut banner = Memo::<BannerModel>::new(&engine, ());
    assert_eq!(bar.model().link, Link::Connected);
    assert_eq!(bar.model().link_label, "Connected");
    assert_eq!(bar.model().round_trip.as_deref(), Some("10 ms"));
    assert!(!bar.model().syncing && !bar.model().slow_down);
    assert_eq!(bar.model().a11y_label, "Connected");
    assert_eq!(banner.model().banner, None);

    link(&mut engine, &script, connected(42));
    assert_eq!(bar.refresh(&engine, &now()), Refresh::Changed);
    assert_eq!(bar.model().round_trip.as_deref(), Some("42 ms"));
    assert_eq!(
        banner.refresh(&engine, &()),
        Refresh::Same,
        "rebuilt (its topic moved), the same: no redraw"
    );
}

#[test]
fn going_down_shows_the_banner_and_coming_back_reconnects() {
    let (mut engine, script) = engine();
    let mut bar = Memo::<StatusBarModel>::new(&engine, now());
    let mut banner = Memo::<BannerModel>::new(&engine, ());
    link(&mut engine, &script, Status::Offline);
    bar.refresh(&engine, &now());
    banner.refresh(&engine, &());
    assert_eq!(bar.model().link, Link::Offline);
    assert_eq!(bar.model().round_trip, None);
    assert_eq!(bar.model().link.tone(), Tone::Danger);
    assert_eq!(banner.model().banner, Some(LinkBanner::Offline));
    // Connecting again after being down is reconnecting.
    link(&mut engine, &script, Status::Connecting);
    bar.refresh(&engine, &now());
    banner.refresh(&engine, &());
    assert_eq!(bar.model().link_label, "Reconnecting…");
    assert_eq!(banner.model().banner, Some(LinkBanner::Reconnecting));
    link(&mut engine, &script, connected(12));
    banner.refresh(&engine, &());
    assert_eq!(banner.model().banner, None);
    // Connecting at start is no banner and says so.
    assert_eq!(Link::of(Status::Connecting, false), Link::Connecting);
    assert_eq!(Link::Connecting.label(), "Connecting…");
    assert_eq!(Link::Connecting.tone(), Tone::Warning);
}

#[test]
fn what_waits_to_be_answered_is_syncing() {
    let (mut engine, script) = engine();
    let mut bar = Memo::<StatusBarModel>::new(&engine, now());
    let fetch = ask(&mut engine, ws());
    assert_eq!(bar.refresh(&engine, &now()), Refresh::Changed);
    assert!(bar.model().syncing, "a fetch on its way");
    script.say(Event::Reply(
        fetch,
        Ok(Reply::Conversation(ConversationReply::Channels(list(
            vec![],
            vec![],
        )))),
    ));
    engine.poll(now());
    bar.refresh(&engine, &now());
    assert!(!bar.model().syncing, "answered");
}

#[test]
fn a_slow_down_is_in_what_screen_readers_hear() {
    let (mut engine, script) = engine();
    let mut bar = Memo::<StatusBarModel>::new(&engine, now());
    let send = Intent::SendMessage {
        workspace: ws(),
        channel: id("general"),
        text: "hi".into(),
        written_at_ms: 1,
    };
    let outcome = engine.handle(send, now());
    assert!(matches!(outcome, Outcome::Posted(_)), "{outcome:?}");
    engine.poll(now());
    let sent = script.0.borrow().last_id;
    let mut refused = ApiError::new(ErrorCode::RateLimited, "Slow down.");
    refused.retry_after = Some(Duration::from_secs(2));
    script.say(Event::Reply(sent, Err(refused.into())));
    engine.poll(now());
    assert_eq!(bar.refresh(&engine, &now()), Refresh::Changed);
    assert!(bar.model().slow_down);
    assert_eq!(bar.model().a11y_label, "Connected, slow down");
}
