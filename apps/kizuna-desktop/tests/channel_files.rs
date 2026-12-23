//! The Files panel (G46), live and headless: opened from the details in a channel with 5,000
//! files it asks for one page and the links of the previews in view, never an original;
//! scrolling through asks for the pages it nears and only the links where it stops; Enter
//! shows a file's message in the conversation, which takes focus; a file posted or deleted
//! changes it at once; closed, it is forgotten, and an answer that comes late does nothing.

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::media::{
    ChannelFile, ChannelFilesPage, FileKind, FilePreview, FileState, MediaFile,
};
use kizuna_client_core::backend::{MediaCommand, MediaReply, MessageGone, SessionStart};
use kizuna_client_view::channels::words::FILES_FAILED;
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Place;
use kizuna_feature_channels::ShowDetails;
use kizuna_feature_channels::names::FILES_VIEW;
use kizuna_session::{
    ApiError, AttachmentId, BackendError, ChatMessage, Command, CommandId, ErrorCode, Event,
    History, HistoryAnchor, MessageKind, MessagingCommand, MessagingReply, Push, RenderCounts,
    Reply, ServerInfo, Session,
};
use kizuna_ui_kit::focus;
use support::admin::press;
use support::steps::{answer, me, outline, outline_of, tab_to};
use support::world::{connected, id, region, shell, shell_window};
use support::{NOW_MS, TestServer, activate, baseline, find, poke, snapshot, wait};

/// The channel's files, newest first: 5,000 of them, 50 to a page.
const FILES: usize = 5_000;
const PAGE: usize = 50;

/// File `n`: a 9 MB photo with a small preview, sent in message `m{n}`.
fn photo(n: usize) -> ChannelFile {
    ChannelFile {
        file: MediaFile {
            // The order the server lists them in: the newest has the greatest id.
            id: id(&format!("f{:05}", FILES - n)),
            channel: Some(id("general")),
            state: FileState::Ready,
            filename: format!("photo-{n}.jpg"),
            content_type: "image/jpeg".into(),
            size_bytes: 9_000_000,
            width: 4000,
            height: 3000,
            duration_ms: 0,
            blurhash: String::new(),
            preview: Some(FilePreview {
                id: id(&format!("p{n}")),
                content_type: "image/jpeg".into(),
                width: 640,
                height: 480,
            }),
            preview_of: None,
            picture: None,
        },
        message: id(&format!("m{n}")),
        author: me(),
        sent_at_ms: NOW_MS - 3_600_000,
    }
}

/// Page `n` of `files`.
fn page(n: usize, files: usize) -> Reply {
    let from = n * PAGE;
    let to = (from + PAGE).min(files);
    let sent: Vec<ChannelFile> = (from..to).map(photo).collect();
    let next_before = (to < files).then(|| sent.last().unwrap().file.id);
    Reply::Media(MediaReply::ChannelFiles(ChannelFilesPage {
        files: sent,
        next_before,
    }))
}

const fn asks_page(c: &Command) -> bool {
    matches!(c, Command::Media(MediaCommand::FetchChannelFiles(_)))
}

/// Every file a link was asked for, in order.
fn linked(server: &TestServer) -> Vec<AttachmentId> {
    let is_ask = |c: &Command| matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { .. }));
    let mut all = Vec::new();
    for asked in server.all_sent(is_ask) {
        if let Some(Command::Media(MediaCommand::AuthorizeDownloads { files })) =
            server.command(asked)
        {
            all.extend(files);
        }
    }
    all
}

/// #general, wide, on its newest messages; its details open.
fn details_open(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1000.0)));
    let messages = vec![message("m0", 90), message("latest", 91)];
    let history = History {
        messages,
        more_before: true,
        last_seq: 91,
        ..History::default()
    };
    answer(
        &server,
        &session,
        |c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })),
        Reply::Messaging(MessagingReply::History(history)),
        cx,
    );
    cx.dispatch_action(ShowDetails);
    wait(Duration::from_secs(2), cx);
    (view, server, session, cx)
}

fn message(name: &str, seq: u64) -> ChatMessage {
    let kind = MessageKind::Text(kizuna_client_core::backend::Body::plain("Photos"));
    ChatMessage::new(id("general"), id(name), seq, me(), kind, NOW_MS - 60_000)
}

/// The panel open from a click on the details' Files button (reading the tree to find it would
/// turn accessibility on, which draws every view each frame); the request it made.
fn files_open(server: &TestServer, cx: &mut VisualTestContext) -> CommandId {
    let button = cx.debug_bounds("details-files-button").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    wait(Duration::from_secs(2), cx);
    server.sent(asks_page).expect("its first page is asked for")
}

fn focused(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| focus::focused_name(window, cx).map(|n| n.to_string()))
}

#[gpui::test]
fn opening_it_in_a_channel_of_5000_files_asks_for_one_page_and_the_previews_in_view(
    cx: &mut TestAppContext,
) {
    let (_view, server, session, cx) = details_open(cx);
    let before = server.all_sent(|_| true).len();
    files_open(&server, cx);
    let sent = server.all_sent(|_| true).len() - before;
    assert_eq!(sent, 1, "one page, and nothing else, until it answers");
    answer(&server, &session, asks_page, page(0, FILES), cx);

    let links = linked(&server);
    assert!(
        (1..=12).contains(&links.len()),
        "only the previews in view: {}",
        links.len()
    );
    let previews: Vec<AttachmentId> = (0..links.len()).map(|n| id(&format!("p{n}"))).collect();
    assert_eq!(links, previews, "the small previews, never an original");
    assert_eq!(server.all_sent(asks_page).len(), 1, "the next page waits");

    // Drawing again asks for nothing; a connection update doesn't draw it.
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    for _ in 0..5 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert_eq!(linked(&server).len(), links.len());
    let drawn = counts.snapshot();
    assert_eq!(drawn.get(FILES_VIEW), Some(&5), "{drawn:?}");
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn = support::regions(counts.since(&drawn));
    assert_eq!(redrawn, ["status-bar"]);

    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("channel-files", &outline_of("Complementary", "Files", cx));
}

#[gpui::test]
fn scrolling_through_loads_pages_as_they_near_and_links_only_where_it_stops(
    cx: &mut TestAppContext,
) {
    let (_view, server, session, cx) = details_open(cx);
    files_open(&server, cx);
    answer(&server, &session, asks_page, page(0, FILES), cx);
    let first = linked(&server).len();
    // To the end by keys: the next page, one at a time.
    tab_to("List", |l| l == "Files", cx);
    // (past the 200 rows the model builds at a time)
    for n in 1..8 {
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        assert_eq!(server.all_sent(asks_page).len(), n + 1, "page {n}, once");
        cx.simulate_keystrokes("home end");
        cx.run_until_parked();
        assert_eq!(server.all_sent(asks_page).len(), n + 1, "one on its way");
        answer(&server, &session, asks_page, page(n, FILES), cx);
    }
    // It went past 350 files and asked for few links; stopping asks for those in view.
    wait(Duration::from_millis(300), cx);
    let links = linked(&server);
    assert!(
        links.len() <= first + 8 * 12,
        "no link for the files flung past: {}",
        links.len()
    );
    assert!(links.contains(&id("p349")), "the ones where it stopped");
    let mut once = links.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), links.len(), "each once");
}

#[gpui::test]
fn enter_shows_the_files_message_and_the_conversation_takes_focus(cx: &mut TestAppContext) {
    let (view, server, session, cx) = details_open(cx);
    files_open(&server, cx);
    assert_eq!(focused(cx).as_deref(), Some("button:Close files"));
    answer(&server, &session, asks_page, page(0, 3), cx);
    let shell = shell(&view, cx);
    // Its first file's message is on screen already: shown there.
    tab_to("List", |l| l == "Files", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let screen = shell.read_with(cx, |s, cx| s.channel_screen(cx)).unwrap();
    assert_eq!(screen.read_with(cx, |s, _| s.landed()), Some(id("m0")));
    assert_eq!(region(&shell, cx), Some("main"));
    assert!(
        shell.read_with(cx, |s, _| s.sizes().right_open),
        "beside it, the panel stays"
    );

    // The last one's is far back: the page around it is asked for.
    tab_to("List", |l| l == "Files", cx);
    cx.simulate_keystrokes("end enter");
    cx.run_until_parked();
    let around = server.sent(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::FetchHistory { anchor: HistoryAnchor::AroundId(m), .. })
                if *m == id("m2")
        )
    });
    assert!(around.is_some(), "{}", outline(cx));
}

#[gpui::test]
fn over_the_conversation_it_closes_before_the_message_shows(cx: &mut TestAppContext) {
    let (view, server, session, cx) = details_open(cx);
    cx.simulate_resize(gpui::size(gpui::px(700.0), gpui::px(900.0)));
    wait(Duration::from_secs(2), cx);
    let shell = shell(&view, cx);
    if !shell.read_with(cx, |s, _| s.sizes().right_open) {
        cx.dispatch_action(ShowDetails);
        wait(Duration::from_secs(2), cx);
    }
    files_open(&server, cx);
    answer(&server, &session, asks_page, page(0, 3), cx);
    tab_to("List", |l| l == "Files", cx);
    cx.simulate_keystrokes("enter");
    wait(Duration::from_secs(2), cx);
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    let screen = shell.read_with(cx, |s, cx| s.channel_screen(cx)).unwrap();
    assert_eq!(screen.read_with(cx, |s, _| s.landed()), Some(id("m0")));
    assert_eq!(region(&shell, cx), Some("main"));
}

#[gpui::test]
fn a_file_posted_shows_and_a_message_deleted_takes_its_files(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = details_open(cx);
    files_open(&server, cx);
    answer(&server, &session, asks_page, page(0, 3), cx);
    let heading = |name: &'static str, cx: &mut VisualTestContext| {
        find(&snapshot(cx), "Heading", |l| l == name).is_some()
    };
    assert!(heading("Files, 3", cx), "{}", outline(cx));

    let mut posted = message("new", 92);
    posted.attachments = vec![MediaFile {
        id: id("z-newest"),
        filename: "agenda.pdf".into(),
        content_type: "application/pdf".into(),
        preview: None,
        ..photo(0).file
    }];
    server.say(Event::Pushed(Push::MessagePosted(Box::new(posted), None)));
    poke(&session, cx);
    assert!(heading("Files, 4", cx), "{}", outline(cx));
    assert!(outline(cx).contains("agenda.pdf"));

    for gone in ["new", "m1"] {
        server.say(Event::Pushed(Push::MessageDeleted(MessageGone {
            channel: id("general"),
            message: id(gone),
        })));
    }
    poke(&session, cx);
    assert!(heading("Files, 2", cx), "{}", outline(cx));
    let all = outline_of("Complementary", "Files", cx);
    assert!(
        !all.contains("agenda.pdf") && !all.contains("photo-1.jpg"),
        "{all}"
    );
    assert_eq!(server.all_sent(asks_page).len(), 1, "no page asked again");
}

#[gpui::test]
fn with_every_file_shown_deleted_the_older_ones_come(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = details_open(cx);
    files_open(&server, cx);
    answer(&server, &session, asks_page, page(0, 51), cx);
    let before = server.all_sent(asks_page).len();
    for n in 0..PAGE {
        server.say(Event::Pushed(Push::MessageDeleted(MessageGone {
            channel: id("general"),
            message: id(&format!("m{n}")),
        })));
    }
    poke(&session, cx);
    assert_eq!(server.all_sent(asks_page).len(), before + 1, "once");
    answer(&server, &session, asks_page, page(1, 51), cx);
    assert!(outline(cx).contains("photo-50.jpg"), "{}", outline(cx));
}

#[gpui::test]
fn another_kind_starts_over_and_an_older_answer_is_dropped(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = details_open(cx);
    let any = files_open(&server, cx);
    tab_to("ComboBox", |l| l.starts_with("Show"), cx);
    activate(cx, "down");
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    activate(cx, "enter");
    let images = server.sent(|c| {
        matches!(c, Command::Media(MediaCommand::FetchChannelFiles(q)) if q.kind == FileKind::Images)
    });
    assert!(images.is_some_and(|i| i != any), "{}", outline(cx));
    // The first answer, late: not shown.
    server.say(Event::Reply(any, Ok(page(0, 3))));
    poke(&session, cx);
    assert!(!outline(cx).contains("photo-0.jpg"), "{}", outline(cx));
    server.say(Event::Reply(images.unwrap(), Ok(page(0, 2))));
    poke(&session, cx);
    assert!(outline(cx).contains("Files, 2"), "{}", outline(cx));
}

#[gpui::test]
fn it_says_what_failed_and_try_again_asks_again(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = details_open(cx);
    let refused = || BackendError::Api(ApiError::new(ErrorCode::Forbidden, "Not yours."));
    let first = files_open(&server, cx);
    server.say(Event::Reply(first, Err(refused())));
    poke(&session, cx);
    assert!(outline(cx).contains(FILES_FAILED), "{}", outline(cx));
    assert_eq!(server.all_sent(asks_page).len(), 1, "not again by itself");
    press("Try again", cx);
    assert_eq!(server.all_sent(asks_page).len(), 2);
    // A later page fails, every time: the files stay, one request for each Try again.
    answer(&server, &session, asks_page, page(0, FILES), cx);
    tab_to("List", |l| l == "Files", cx);
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    for asked in 3..6 {
        assert_eq!(server.all_sent(asks_page).len(), asked);
        let more = server.sent(asks_page).unwrap();
        server.say(Event::Reply(more, Err(refused())));
        poke(&session, cx);
        wait(Duration::from_secs(5), cx);
        assert_eq!(server.all_sent(asks_page).len(), asked, "no loop");
        assert!(outline(cx).contains("photo-49.jpg"), "{}", outline(cx));
        press("Try again", cx);
    }
}

#[gpui::test]
fn links_that_failed_wait_for_a_reconnect(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = details_open(cx);
    files_open(&server, cx);
    answer(&server, &session, asks_page, page(0, 3), cx);
    let asks = |c: &Command| matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { .. }));
    assert_eq!(server.all_sent(asks).len(), 1);
    let refused = || BackendError::Api(ApiError::new(ErrorCode::Forbidden, "Not now."));
    let failed = |server: &TestServer, cx: &mut VisualTestContext| {
        server.say(Event::Reply(server.sent(asks).unwrap(), Err(refused())));
        poke(&session, cx);
    };
    failed(&server, cx);
    // Redrawn with something changed (files posted), and scrolled there and back.
    for n in 0..5 {
        let mut posted = message(&format!("new{n}"), 92 + n);
        posted.attachments = vec![MediaFile {
            id: id(&format!("z{n}")),
            preview: None,
            ..photo(0).file
        }];
        server.say(Event::Pushed(Push::MessagePosted(Box::new(posted), None)));
        poke(&session, cx);
        wait(Duration::from_secs(1), cx);
    }
    assert_eq!(server.all_sent(asks).len(), 1, "drawing asks nothing again");
    // The next connection may do better: once.
    server.say(Event::Status(kizuna_session::Status::Offline));
    poke(&session, cx);
    server.say(Event::Status(connected(10)));
    server.say(Event::Welcome(ServerInfo {
        server_version: "test".into(),
        protocol: 1,
        min_client_version: "0.0.0".into(),
        heartbeat_interval: Duration::from_secs(30),
        session_id: "test-session".into(),
        principal_id: Some(me()),
        start: SessionStart::Resumed,
        presence_kept: true,
    }));
    poke(&session, cx);
    assert_eq!(server.all_sent(asks).len(), 2);
}

#[gpui::test]
fn closed_or_left_it_is_forgotten_and_a_late_answer_does_nothing(cx: &mut TestAppContext) {
    let (view, server, session, cx) = details_open(cx);
    let asked = files_open(&server, cx);
    let kept = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            s.engine().channel_files().kind(id("general")).is_some()
        })
    };
    assert!(kept(cx));
    press("Close files", cx);
    wait(Duration::from_secs(2), cx);
    assert!(!kept(cx), "closed: forgotten");
    let before = server.all_sent(|_| true).len();
    server.say(Event::Reply(asked, Ok(page(0, FILES))));
    poke(&session, cx);
    assert!(!kept(cx), "a late answer keeps nothing");
    assert_eq!(server.all_sent(|_| true).len(), before, "and asks nothing");

    // Opened again, it follows the open channel; the one left is forgotten.
    cx.dispatch_action(kizuna_ui_kit::shell::ToggleRightPanel);
    wait(Duration::from_secs(2), cx);
    assert!(kept(cx), "⌘. shows the files again");
    let shell = shell(&view, cx);
    shell.update(cx, |s, cx| {
        s.nav()
            .update(cx, |n, cx| n.open(Place::Channel(id("design")), cx));
    });
    cx.run_until_parked();
    assert!(!kept(cx), "another channel: its files, not these");
    let design = server.sent(|c| {
        matches!(c, Command::Media(MediaCommand::FetchChannelFiles(q)) if q.channel == id("design"))
    });
    assert!(design.is_some());
}
