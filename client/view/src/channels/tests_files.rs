//! The Files panel and a DM's details (C24, G46, G151), on an engine with a scripted backend.

use kizuna_client_core::backend::media::{
    ChannelFile, ChannelFilesPage, FileKind, FilePreview, FileState, MediaFile,
};
use kizuna_client_core::backend::{
    ApiError, BackendError, ConversationReply, Dm, DmPage, ErrorCode, Event, MediaReply, Reply,
};
use kizuna_client_engine::{ConversationIntent, Engine, Intent, MediaIntent, Outcome};

use super::tests::{HOUR, NOON, answered, calendar};
use super::*;
use crate::tests::{Script, engine, id, now};
use crate::{ViewModel, Window};

/// File `n` sent in "design", an image with a preview.
fn sent(n: usize) -> ChannelFile {
    ChannelFile {
        file: MediaFile {
            id: id(&format!("f{n}")),
            channel: Some(id("design")),
            state: FileState::Ready,
            filename: format!("photo-{n}.png"),
            content_type: "image/png".into(),
            size_bytes: 5_000_000,
            width: 1200,
            height: 800,
            duration_ms: 0,
            blurhash: String::new(),
            preview: Some(FilePreview {
                id: id(&format!("p{n}")),
                content_type: "image/jpeg".into(),
                width: 600,
                height: 400,
            }),
            preview_of: None,
            picture: None,
        },
        message: id(&format!("m{n}")),
        author: id("ada"),
        sent_at_ms: NOON - HOUR,
    }
}

fn args(window: Window) -> FilesArgs {
    FilesArgs {
        channel: id("design"),
        window,
        calendar: calendar(),
        now_ms: NOON,
    }
}

fn show(kind: FileKind) -> Intent {
    Intent::Media(MediaIntent::FetchChannelFiles {
        channel: id("design"),
        kind,
    })
}

fn page(count: usize, more: bool) -> Reply {
    Reply::Media(MediaReply::ChannelFiles(ChannelFilesPage {
        files: (0..count).map(sent).collect(),
        next_before: more.then(|| id("f-last")),
    }))
}

/// `intent`, refused by the server in `why`.
fn failed(e: &mut Engine, s: &Script, intent: Intent, why: &str) {
    let Outcome::Sent(asked) = e.handle(intent, now()) else {
        panic!("sent")
    };
    let error = BackendError::Api(ApiError::new(ErrorCode::Forbidden, why));
    s.say(Event::Reply(asked, Err(error)));
    e.poll(now());
}

#[test]
fn the_files_panel_builds_the_rows_in_view_and_links_only_their_previews() {
    let (mut e, s) = engine();
    let top = args(Window::top(20));
    assert_eq!(FilesModel::build(&e, &top).state, FilesState::Loading);
    answered(&mut e, &s, show(FileKind::Any), page(50, true));
    let m = FilesModel::build(&e, &top);
    assert_eq!((m.state.clone(), m.more), (FilesState::Ready, true));
    assert_eq!(m.heading, "Files", "how many there are isn't known yet");
    assert_eq!((m.rows.total, m.rows.as_slice().len()), (50, 20));
    let row = &m.rows.as_slice()[0];
    assert_eq!(row.time, "11:00");
    assert!(
        row.a11y_label
            .starts_with("Image photo-0.png, 1200 by 800, from "),
        "{}",
        row.a11y_label
    );
    let links = m.to_link(0..6);
    let previews: Vec<_> = (0..6).map(|n| id(&format!("p{n}"))).collect();
    assert_eq!(links, previews, "six in view: six previews, no original");
    answered(&mut e, &s, show(FileKind::Any), page(3, false));
    let m = FilesModel::build(&e, &top);
    assert_eq!((m.heading.as_str(), m.more), ("Files, 3", false));
}

#[test]
fn the_files_panel_says_when_it_is_empty_or_failed() {
    let (mut e, s) = engine();
    let top = args(Window::top(20));
    failed(&mut e, &s, show(FileKind::Any), "Try later.");
    assert_eq!(
        FilesModel::build(&e, &top).state,
        FilesState::Failed("Try later.".into())
    );
    answered(&mut e, &s, show(FileKind::Any), page(0, false));
    let empty = FilesState::Empty(words::FILES_EMPTY, words::FILES_HOW);
    assert_eq!(FilesModel::build(&e, &top).state, empty);
    answered(&mut e, &s, show(FileKind::Audio), page(0, false));
    let m = FilesModel::build(&e, &top);
    let none = FilesState::Empty(words::FILES_NONE_OF_KIND, words::FILES_NONE_OF_KIND_HOW);
    assert_eq!((m.kind, m.state), (FileKind::Audio, none));
    // The next page failed: the files stay, and nothing asks again by itself.
    answered(&mut e, &s, show(FileKind::Any), page(5, true));
    let more = Intent::Media(MediaIntent::FetchMoreChannelFiles {
        channel: id("design"),
    });
    failed(&mut e, &s, more, "Try later.");
    let m = FilesModel::build(&e, &top);
    assert_eq!((m.state.clone(), m.more), (FilesState::Ready, false));
    assert_eq!(m.more_failed.as_deref(), Some("Try later."));
}

fn dm(name: &str, group: bool, with: &[&str]) -> Dm {
    Dm {
        channel: id(name),
        participants: with.iter().map(|p| id(p)).collect(),
        created_by: None,
        created_at_ms: 1,
        name: String::new(),
        group,
        activity_ms: 1,
        last_seq: 0,
        last_message: None,
    }
}

#[test]
fn a_dm_s_details_name_the_person_and_a_group_s_everyone_in_it() {
    let (mut e, s) = engine();
    let of = |channel: &str| DmDetailsArgs {
        channel: id(channel),
        now_ms: NOON,
    };
    assert!(!DmDetailsModel::build(&e, &of("dm")).known, "not here yet");
    let fetch = Intent::Conversation(ConversationIntent::FetchDms);
    let page = DmPage {
        dms: vec![
            dm("dm", false, &["mei"]),
            dm("trio", true, &["mei", "aiko"]),
        ],
        more: false,
    };
    let reply = Reply::Conversation(ConversationReply::Dms(page));
    answered(&mut e, &s, fetch, reply);
    let one = DmDetailsModel::build(&e, &of("dm"));
    assert!(one.known && !one.group);
    assert_eq!(one.people.len(), 1);
    assert_eq!(one.title, one.people[0].name);
    assert!(one.people[0].a11y_label.ends_with(", offline"));
    let trio = DmDetailsModel::build(&e, &of("trio"));
    assert!(trio.group);
    assert_eq!((trio.people.len(), trio.count.as_str()), (2, "3 people"));
}
