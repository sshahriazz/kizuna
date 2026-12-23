//! A thread's panel: its header (where it is, how many replies, whether you follow it) and its
//! root over the replies, with the reply count from the best that is known.

use super::*;

#[test]
fn the_panel_shows_its_place_count_and_root() {
    let mut w = World::new();
    // Not loaded anywhere: only where it is (no count is better than a
    // wrong "0 replies"), and the root is asked for on its own.
    let model = PanelModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(model.place_line, "#general");
    assert_eq!(model.also_send.as_deref(), Some("Also send to #general"));
    assert_eq!(model.title, "Thread");
    assert_eq!(model.following, None, "not known: no toggle yet");
    let unknown = RootModel::build(&w.engine, &panel_args("plan"));
    assert!(unknown.root.is_none());
    assert_eq!(unknown.replies, None);
    assert_eq!(unknown.fetch, Some((general(), root_id("plan"))));

    // From the inbox: its root and count.
    w.inbox(vec![row("plan", "The plan", 12, 3, true)], false);
    let mut panel = Memo::<PanelModel>::new(&w.engine, panel_args("plan"));
    let mut root = Memo::<RootModel>::new(&w.engine, panel_args("plan"));
    assert_eq!(panel.model().place_line, "#general · 12 replies");
    assert_eq!(
        panel.model().following,
        Some(true),
        "the inbox lists followed threads"
    );
    assert_eq!(root.model().replies.as_deref(), Some("12 replies"));
    assert_eq!(root.model().fetch, None, "the inbox has it");
    let Some(ChannelRow::Message(row)) = &root.model().root else {
        panic!("the root, from the inbox")
    };
    assert_eq!(row.author.name, "Mei Chen");
    assert!(row.first_in_group && row.thread.is_none());
    assert!(matches!(row.content, Content::Form(_)));

    // #general loaded with the root and its summary: those win.
    w.handle(Intent::OpenChannel { channel: general() });
    let page = w
        .script
        .last(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })));
    let mut first = ChatMessage::new(
        general(),
        root_id("plan"),
        1,
        mei(),
        MessageKind::Text("The plan, edited".into()),
        NOW_MS - 60 * MINUTE,
    );
    first.thread = Some(id("plan"));
    let summary = ThreadSummary {
        thread: id("plan"),
        channel: general(),
        root: root_id("plan"),
        reply_count: 13,
        last_reply_at_ms: NOW_MS,
        recent_authors: vec![mei()],
        last_message_seq: 13,
    };
    let history = History {
        last_seq: 1,
        messages: vec![first],
        more_before: false,
        more_after: false,
        quoted: Vec::new(),
        threads: vec![summary],
        saved: Vec::new(),
        followed: Vec::new(),
    };
    w.reply(page, Reply::Messaging(MessagingReply::History(history)));
    assert_eq!(
        panel.refresh(&w.engine, &panel_args("plan")),
        Refresh::Changed
    );
    assert_eq!(panel.model().place_line, "#general · 13 replies");
    assert_eq!(
        root.refresh(&w.engine, &panel_args("plan")),
        Refresh::Changed
    );
    let Some(ChannelRow::Message(row)) = &root.model().root else {
        panic!("the root, from the channel")
    };
    assert!(row.thread.is_none(), "the panel is the thread");
    assert!(row.a11y_label.contains("The plan, edited"));
    assert!(!row.a11y_label.contains("replies"));
    assert_eq!(root.model().replies.as_deref(), Some("13 replies"));
}

#[test]
fn with_no_summary_the_loaded_replies_are_the_count() {
    let mut w = World::new();
    w.handle(Intent::OpenChannel {
        channel: id("plan"),
    });
    let page = w
        .script
        .last(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })));
    let reply = |name: &str, seq: u64, kind: MessageKind| {
        ChatMessage::new(id("plan"), id(name), seq, mei(), kind, NOW_MS - MINUTE)
    };
    let history = History {
        last_seq: 3,
        messages: vec![
            reply("r1", 1, MessageKind::Text("One".into())),
            reply("r2", 2, MessageKind::Deleted),
            reply("r3", 3, MessageKind::Text("Three".into())),
        ],
        more_before: false,
        more_after: false,
        quoted: Vec::new(),
        threads: Vec::new(),
        ..History::default()
    };
    w.reply(page, Reply::Messaging(MessagingReply::History(history)));
    let panel = PanelModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(
        panel.place_line, "#general · 2 replies",
        "the deleted one aside"
    );
    let root = RootModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(root.replies.as_deref(), Some("2 replies"));
}

/// #general's page with the root of "plan" and its summary (`count` replies, the last at seq
/// `last`), and whether you follow it (G107).
fn general_page(w: &mut World, count: u32, last: u64, followed: bool) {
    w.handle(Intent::OpenChannel { channel: general() });
    let page = w.script.last(|c| {
        matches!(c, Command::Messaging(MessagingCommand::FetchHistory { channel, .. }) if *channel == general())
    });
    let mut first = ChatMessage::new(
        general(),
        root_id("plan"),
        1,
        mei(),
        MessageKind::Text("The plan".into()),
        NOW_MS - 60 * MINUTE,
    );
    first.thread = Some(id("plan"));
    let summary = ThreadSummary {
        thread: id("plan"),
        channel: general(),
        root: root_id("plan"),
        reply_count: count,
        last_reply_at_ms: NOW_MS,
        recent_authors: vec![mei()],
        last_message_seq: last,
    };
    let history = History {
        last_seq: 1,
        messages: vec![first],
        threads: vec![summary],
        followed: if followed {
            vec![root_id("plan")]
        } else {
            Vec::new()
        },
        ..History::default()
    };
    w.reply(page, Reply::Messaging(MessagingReply::History(history)));
}

/// The replies of "plan", all loaded: two, the last at seq 2.
fn replies_loaded(w: &mut World) {
    w.handle(Intent::OpenChannel {
        channel: id("plan"),
    });
    let page = w.script.last(|c| {
        matches!(c, Command::Messaging(MessagingCommand::FetchHistory { channel, .. }) if *channel == id("plan"))
    });
    let reply = |name: &str, seq: u64| {
        ChatMessage::new(
            id("plan"),
            id(name),
            seq,
            mei(),
            MessageKind::Text("Yes".into()),
            NOW_MS,
        )
    };
    let history = History {
        last_seq: 2,
        messages: vec![reply("r1", 1), reply("r2", 2)],
        ..History::default()
    };
    w.reply(page, Reply::Messaging(MessagingReply::History(history)));
}

#[test]
fn a_summary_newer_than_the_loaded_replies_is_the_count() {
    let mut w = World::new();
    // The summary is no newer than the loaded replies: they count.
    general_page(&mut w, 9, 2, true);
    replies_loaded(&mut w);
    let panel = PanelModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(panel.place_line, "#general · 2 replies");
    // A newer one (replies came while these weren't caught up, as a window kept from before a
    // relaunch): the summary counts.
    w.say(Push::ThreadUpdated(ThreadSummary {
        thread: id("plan"),
        channel: general(),
        root: root_id("plan"),
        reply_count: 5,
        last_reply_at_ms: NOW_MS,
        recent_authors: vec![mei()],
        last_message_seq: 5,
    }));
    let panel = PanelModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(panel.place_line, "#general · 5 replies");
}

#[test]
fn a_page_says_whether_you_follow_its_threads() {
    let mut w = World::new();
    general_page(&mut w, 2, 2, false);
    let mut panel = Memo::<PanelModel>::new(&w.engine, panel_args("plan"));
    assert_eq!(
        panel.model().following,
        Some(false),
        "its summary's root not listed: not followed, and the toggle shows"
    );
    w.handle(Intent::Conversation(
        ConversationIntent::SetThreadFollowing {
            thread: id("plan"),
            following: true,
        },
    ));
    let asked = w.script.last(|c| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::SetThreadFollowing { .. })
        )
    });
    w.reply(
        asked,
        Reply::Conversation(ConversationReply::ThreadFollowing(
            kizuna_client_core::backend::ThreadFollowing {
                thread: id("plan"),
                following: true,
            },
        )),
    );
    assert_eq!(
        panel.refresh(&w.engine, &panel_args("plan")),
        Refresh::Changed
    );
    assert_eq!(panel.model().following, Some(true), "followed");
}

#[test]
fn a_root_that_failed_offers_try_again_and_a_gone_one_is_not_asked_again() {
    use kizuna_client_core::backend::{ApiError, ErrorCode, HistoryAnchor, messages};
    let mut w = World::new();
    let fetch = |w: &mut World| {
        let (channel, message) = RootModel::build(&w.engine, &panel_args("plan"))
            .fetch
            .expect("asked for");
        w.handle(Intent::FetchMessage { channel, message });
        w.script.last(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory {
                    anchor: HistoryAnchor::AroundId(_),
                    ..
                })
            )
        })
    };
    let fail = |w: &mut World, asked: CommandId, code: ErrorCode| {
        w.script.0.borrow_mut().events.push_back(Event::Reply(
            asked,
            Err(ApiError::new(code, messages::CANNOT_READ).into()),
        ));
        w.poll();
    };
    let asked = fetch(&mut w);
    let model = RootModel::build(&w.engine, &panel_args("plan"));
    assert_eq!((model.fetch, model.failed), (None, None), "on its way");
    fail(&mut w, asked, ErrorCode::Unspecified);
    let model = RootModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(model.fetch, None, "not asked again by itself");
    assert_eq!(
        model.failed,
        Some((general(), root_id("plan"))),
        "Try again"
    );

    // Try again; the server says it isn't there: gone, nothing offered.
    let (channel, message) = model.failed.unwrap();
    w.handle(Intent::FetchMessage { channel, message });
    let asked = w.script.last(|c| matches!(c, Command::Messaging(_)));
    fail(&mut w, asked, ErrorCode::NotFound);
    let model = RootModel::build(&w.engine, &panel_args("plan"));
    assert_eq!(
        (model.root.is_none(), model.fetch, model.failed),
        (true, None, None)
    );
}
