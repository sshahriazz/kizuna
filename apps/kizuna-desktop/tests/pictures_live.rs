//! Pictures read through the session from the server's download endpoint (a loopback stand-in,
//! `support::files`), headless:
//!
//! - a workspace's picture on the rail (G125): nothing is read until its link comes, then the
//!   tile shows it;
//! - a picture set on another device shows in Overview's preview (G70), named "a picture";
//! - a GIF playing in the list (batch 1b's redraw guard): each frame draws its row again and
//!   nothing else, and asks the session for nothing (no `ShowFiles`, no link).

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::media::{FileState, MediaFile, PictureFor, UploadTicket};
use kizuna_client_core::backend::{
    AccessCommand, AccessReply, Body, EffectivePermissions, MediaCommand, MediaReply, Roles,
    Subject, WorkspaceGrant,
};
use kizuna_desktop::app_view::AppView;
use kizuna_feature_admin::Page;
use kizuna_feature_messaging::names::ROW_VIEW;
use kizuna_session::{
    AttachmentId, BackendError, ChatMessage, Command, DirectoryCommand, DirectoryReply, Event,
    History, Intent, MediaIntent, MessageKind, MessagingCommand, MessagingReply, Push,
    RenderCounts, Reply, Session, Status,
};
use kizuna_ui_kit::media;
use support::admin::{answer, fetch_roles, outline, role, settings};
use support::files::{Files, gif, give_links};
use support::world::{answer_channels, connected, id, shell, workspace};
use support::{TestServer, kit, poke, stage, window};

/// A signed-in window whose files come from `files`, "acme" open at #general (its picture
/// `icon`).
fn files_window<'a>(
    files: &Files,
    icon: Option<AttachmentId>,
    cx: &'a mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &'a mut VisualTestContext,
) {
    kit(cx);
    let server = TestServer::default();
    let backend = Box::new(server.clone());
    let session = cx.update(|cx| kizuna_session::init_as_server_at(backend, &files.base, cx));
    let (view, cx) = window(&session, cx);
    cx.update(|window, _| window.set_window_title("Kizuna"));
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    let mut acme = workspace("acme");
    acme.about.icon = icon;
    server.say(Event::Pushed(Push::WorkspaceCreated(acme)));
    poke(&session, cx);
    answer_channels(&server, &session, "acme", cx);
    (view, server, session, cx)
}

/// What the picture cache holds.
fn cache(cx: &mut VisualTestContext) -> media::Snapshot {
    cx.update(|_, cx| media::snapshot(cx))
}

/// Gives the links asked for and lets the pictures load (read off the UI thread, decoded,
/// drawn), until `ready` are.
fn load(ready: usize, server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let mut answered = Vec::new();
    for _ in 0..40 {
        give_links(server, session, &mut answered, cx);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        if cache(cx).ready >= ready {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
        cx.executor().advance_clock(Duration::from_millis(1_100));
        cx.run_until_parked();
    }
    panic!("the pictures didn't load: {:?}", cache(cx).ready);
}

/// A link ask for `file`.
fn asked_link(server: &TestServer, file: AttachmentId) -> bool {
    server
        .sent(|c| {
            matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { files })
                if files.contains(&file))
        })
        .is_some()
}

#[gpui::test]
fn a_workspace_picture_shows_on_the_rail_once_its_link_comes(cx: &mut TestAppContext) {
    let files = Files::serve(gif(32, 1), "image/gif");
    let icon = id("acme-icon");
    let (_view, server, session, cx) = files_window(&files, Some(icon), cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(asked_link(&server, icon), "the rail asked for its link");
    assert_eq!(files.served(), 0, "nothing is read before the link");
    assert_eq!(cache(cx).ready, 0, "the initials show meanwhile");

    load(1, &server, &session, cx);
    assert_eq!(files.served(), 1, "read once");
    let now = cache(cx);
    assert_eq!(now.failed, 0);
    assert!(
        now.images.iter().any(|(_, (w, h))| w == h),
        "the tile's square picture: {:?}",
        now.images
    );
    // Drawn again, it reads nothing more and asks for nothing more.
    let asks = server
        .all_sent(|c| matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { .. })))
        .len();
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert_eq!(files.served(), 1);
    assert_eq!(
        server
            .all_sent(|c| matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { .. })))
            .len(),
        asks
    );
}

/// Workspace settings open at Overview, the person owning "acme".
fn open_overview(
    view: &Entity<AppView>,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    settings(view, Page::Overview, cx);
    let fetch_permissions = |c: &Command| {
        matches!(
            c,
            Command::Access(AccessCommand::FetchEffectivePermissions { .. })
        )
    };
    if server.sent(fetch_permissions).is_some() {
        let mine = Reply::Access(AccessReply::Permissions(EffectivePermissions {
            workspace: id("acme"),
            owner: true,
            my_position: i32::MAX,
            capabilities: vec!["manage_workspace".into()],
            denied: Vec::new(),
            channels: Vec::new(),
        }));
        answer(server, session, fetch_permissions, mine, cx);
    }
    if server.sent(fetch_roles).is_some() {
        let roles = Reply::Access(AccessReply::Roles(Roles {
            workspace: id("acme"),
            roles: vec![role("Admin", 2), role("Member", 0)],
            grants: vec![WorkspaceGrant {
                workspace: id("acme"),
                capability: "manage_workspace".into(),
                to: Subject::Role(id("Admin")),
                until_ms: None,
            }],
            my_position: 2,
        }));
        answer(server, session, fetch_roles, roles, cx);
    }
}

#[gpui::test]
fn overview_draws_the_servers_picture_after_leaving_and_coming_back(cx: &mut TestAppContext) {
    // The owner's repro: a picture saved (on this device or another), settings left and opened
    // again: Overview has no picture made here, so it reads the workspace's from the server.
    let files = Files::serve(gif(32, 1), "image/gif");
    let icon = id("acme-icon");
    let (view, server, session, cx) = files_window(&files, Some(icon), cx);
    open_overview(&view, &server, &session, cx);
    load(1, &server, &session, cx);
    let shown = outline(cx);
    assert!(
        shown.contains("Workspace icon: a picture"),
        "the server's picture:\n{shown}"
    );
    assert!(shown.contains("Remove picture"), "{shown}");

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    open_overview(&view, &server, &session, cx);
    load(1, &server, &session, cx);
    let shown = outline(cx);
    assert!(
        shown.contains("Workspace icon: a picture"),
        "still drawn, opened again:\n{shown}"
    );
    assert_eq!(cache(cx).failed, 0);
}

#[gpui::test]
fn a_picture_set_on_another_device_shows_on_overview(cx: &mut TestAppContext) {
    let files = Files::serve(gif(32, 1), "image/gif");
    let (view, server, session, cx) = files_window(&files, None, cx);
    open_overview(&view, &server, &session, cx);
    let shown = outline(cx);
    assert!(
        shown.contains("Workspace icon: ") && !shown.contains("Workspace icon: a picture"),
        "its initials first:\n{shown}"
    );

    // Another device sets a picture.
    let icon = id("new-icon");
    let mut acme = workspace("acme");
    acme.about.icon = Some(icon);
    server.say(Event::Pushed(Push::WorkspaceUpdated(acme)));
    poke(&session, cx);
    assert!(asked_link(&server, icon), "its link was asked for");
    load(1, &server, &session, cx);
    let shown = outline(cx);
    assert!(
        shown.contains("Workspace icon: a picture"),
        "the server's picture shows:\n{shown}"
    );
    // Read for each size it is drawn at (the rail's tile, Overview's preview), no more.
    assert!(files.served() <= 2, "{}", files.served());
    assert_eq!(cache(cx).failed, 0);
}

/// Aiko's message with a GIF of `bytes` bytes.
fn gif_history(bytes: usize) -> History {
    let file = MediaFile {
        id: id("party"),
        channel: Some(id("general")),
        state: FileState::Ready,
        filename: "party.gif".into(),
        content_type: "image/gif".into(),
        size_bytes: u64::try_from(bytes).unwrap(),
        width: 32,
        height: 32,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    };
    let mut m = ChatMessage::new(
        id("general"),
        id("m1"),
        1,
        id("aiko"),
        MessageKind::Text(Body::plain("Party")),
        support::NOW_MS - 60_000,
    );
    m.attachments = vec![file];
    History {
        messages: vec![m],
        more_before: false,
        more_after: false,
        last_seq: 1,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
    }
}

#[gpui::test]
fn a_playing_gif_redraws_its_row_alone_and_asks_nothing(cx: &mut TestAppContext) {
    let bytes = gif(32, 3);
    let size = bytes.len();
    let files = Files::serve(bytes, "image/gif");
    let (_view, server, session, cx) = files_window(&files, None, cx);
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })))
        .expect("the open channel asked for its history");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(gif_history(size)))),
    ));
    poke(&session, cx);
    assert!(
        asked_link(&server, id("party")),
        "asked as the row was built"
    );
    load(1, &server, &session, cx);
    assert_eq!(cache(cx).failed, 0);

    // It plays: the window is active and motion isn't reduced.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(cx.update(|window, _| window.is_window_active()));
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    // The frame the refresh asked for (every view draws in it).
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();

    let shown = session.read_with(cx, |s, _| s.files_shown_asks());
    let links = server
        .all_sent(|c| matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { .. })))
        .len();
    let before = counts.snapshot();
    let mut asked_frames = 0;
    for _ in 0..10 {
        cx.executor().advance_clock(Duration::from_millis(100));
        asked_frames += cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
    assert_eq!(asked_frames, 10, "the GIF asks for every frame, once");
    assert_eq!(
        session.read_with(cx, |s, _| s.files_shown_asks()),
        shown,
        "a frame says nothing to the session"
    );
    assert_eq!(
        server
            .all_sent(|c| matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { .. })))
            .len(),
        links,
        "nor asks for a link"
    );
    assert_eq!(files.served(), 1, "nor reads the file again");
    let drawn = counts.since(&before);
    assert!(drawn.get(ROW_VIEW).copied().unwrap_or(0) >= 10, "{drawn:?}");
    assert_eq!(support::regions(drawn), [ROW_VIEW], "its row alone");
}

#[gpui::test]
fn a_picture_changed_here_shows_after_leaving_settings_and_on_the_rail(cx: &mut TestAppContext) {
    // The owner's path: Overview, Change picture, a photo, saved; settings left and opened
    // again; the rail.
    let bytes = gif(32, 1);
    let files = Files::serve(bytes.clone(), "image/gif");
    let (view, server, session, cx) = files_window(&files, None, cx);
    open_overview(&view, &server, &session, cx);
    let folder = std::env::temp_dir().join(format!("kizuna-icon-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("square.gif");
    std::fs::write(&path, &bytes).unwrap();
    let size = u64::try_from(bytes.len()).unwrap();
    let screen = shell(&view, cx)
        .read_with(cx, |s, _| s.admin_screen())
        .expect("settings are open");
    let used = screen.update(cx, |s, cx| s.use_picture_file(path.clone(), size, cx));
    assert!(used, "Overview is open");
    cx.run_until_parked();

    // Begun: where its bytes go; the host's stream is said to have ended with the file.
    let begin = |c: &Command| matches!(c, Command::Media(MediaCommand::BeginPicture(_)));
    let icon = id("new-icon");
    let ticket = UploadTicket {
        file: icon,
        path: format!("/v1/media/uploads/{icon}"),
        token: "t".into(),
        expires_at_ms: support::NOW_MS + 600_000,
    };
    answer(
        &server,
        &session,
        begin,
        Reply::Media(MediaReply::UploadBegun(ticket)),
        cx,
    );
    let upload = session
        .read_with(cx, |s, _| {
            s.uploads()
                .picture(PictureFor::Icon(id("acme")))
                .map(|u| u.id)
        })
        .expect("the picture is uploading");
    let file = MediaFile {
        id: icon,
        channel: None,
        state: FileState::Ready,
        filename: "square.gif".into(),
        content_type: "image/gif".into(),
        size_bytes: size,
        width: 32,
        height: 32,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    };
    session.update(cx, |s, cx| {
        let result = Ok(file);
        s.handle(
            Intent::Media(MediaIntent::UploadFinished { upload, result }),
            cx,
        );
    });
    cx.run_until_parked();
    // Put to use: the workspace has it.
    let update =
        |c: &Command| matches!(c, Command::Directory(DirectoryCommand::UpdateWorkspace(_)));
    let mut acme = workspace("acme");
    acme.about.icon = Some(icon);
    answer(
        &server,
        &session,
        update,
        Reply::Directory(DirectoryReply::WorkspaceUpdated(acme)),
        cx,
    );
    let shown = outline(cx);
    assert!(shown.contains("Picture set."), "{shown}");
    assert!(
        shown.contains("Workspace icon: a picture"),
        "the photo made here:\n{shown}"
    );

    // Settings left and opened again: no picture made here now; the server's is read.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    open_overview(&view, &server, &session, cx);
    load(1, &server, &session, cx);
    let shown = outline(cx);
    assert!(
        shown.contains("Workspace icon: a picture"),
        "the stored picture, opened again:\n{shown}"
    );
    assert!(files.served() >= 1, "read from the server");
    // The rail draws it too: its square, 1 x 1 or more, decoded with no failure.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    load(1, &server, &session, cx);
    let now = cache(cx);
    assert_eq!(now.failed, 0);
    assert!(
        now.images.iter().any(|(_, (w, h))| w == h),
        "the rail's square picture: {:?}",
        now.images
    );
    let _ = std::fs::remove_dir_all(&folder);
}

#[gpui::test]
fn an_icon_whose_link_failed_is_asked_again_once_the_connection_returns(cx: &mut TestAppContext) {
    let files = Files::serve(gif(32, 1), "image/gif");
    let icon = id("acme-icon");
    let (_view, server, session, cx) = files_window(&files, Some(icon), cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let asks = |server: &TestServer| {
        server.all_sent(|c| {
            matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { files })
                if files.contains(&icon))
        })
    };
    let first = *asks(&server).last().expect("the rail asked for its link");
    // The ask fails (the connection dropped): no link.
    server.say(Event::Reply(first, Err(BackendError::NotUnderstood)));
    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(
        asks(&server).len(),
        1,
        "not again while offline, nor in a loop"
    );
    assert_eq!(cache(cx).ready, 0, "its initials");

    // Back: asked again, and drawn.
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(asks(&server).len(), 2, "asked again on reconnecting");
    load(1, &server, &session, cx);
    assert_eq!(cache(cx).failed, 0);
    assert!(files.served() >= 1);
}
