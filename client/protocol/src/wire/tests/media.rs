//! Media in and out of the wire (C24): beginning, cancelling, download
//! links, a channel's files, the upload's answer, and pictures on
//! profiles and workspaces.

use kizuna_client_core::backend::media::{
    ChannelFilesQuery, FileKind, FileState, PictureFor, PictureKind, PictureSpec, PreviewDraft,
    download_path, upload_path,
};
use kizuna_client_core::backend::{
    DirectoryCommand, IdentityCommand, IdentityReply, MediaCommand, MediaReply, WorkspaceChange,
};
use kizuna_contract_envelope::Message as _;
use kizuna_contract_media as media;

use super::*;

const FILE: [u8; 16] = [0xf1; 16];
const CHANNEL: [u8; 16] = [0xc1; 16];
const TEAM: [u8; 16] = [0x7e; 16];

fn the_file() -> media::Attachment {
    media::Attachment {
        id: FILE.to_vec(),
        channel_id: CHANNEL.to_vec(),
        state: media::AttachmentState::Ready.into(),
        filename: "cat.png".into(),
        content_type: "image/png".into(),
        size_bytes: 2048,
        width: 64,
        height: 48,
        preview: Some(media::AttachmentPreview {
            id: [0xb1; 16].to_vec(),
            content_type: "image/webp".into(),
            width: 32,
            height: 24,
        }),
        ..media::Attachment::default()
    }
}

#[test]
fn commands_go_as_the_gateway_takes_them() {
    let begin = Command::Media(MediaCommand::BeginUpload {
        channel: id(&CHANNEL),
        filename: "cat.png".into(),
        size_bytes: 2048,
    });
    let got: media::BeginUpload = sent(&begin, media::BEGIN_UPLOAD);
    assert_eq!(
        (got.channel_id, got.filename.as_str(), got.size_bytes),
        (CHANNEL.to_vec(), "cat.png", 2048)
    );
    let preview = Command::Media(MediaCommand::BeginPreview(
        PreviewDraft {
            size_bytes: 900,
            width: 1920,
            height: 1080,
            duration_ms: 5000,
            blurhash: "LEHV6nWB2yk8pyo0adR*.7kCMdnj".into(),
        }
        .of(id(&FILE)),
    ));
    let got: media::BeginPreview = sent(&preview, media::BEGIN_PREVIEW);
    assert_eq!(
        (
            got.attachment_id,
            got.size_bytes,
            got.width,
            got.height,
            got.duration_ms
        ),
        (FILE.to_vec(), 900, 1920, 1080, 5000)
    );
    let icon = Command::Media(MediaCommand::BeginPicture(PictureSpec {
        of: PictureFor::Icon(id(&TEAM)),
        size_bytes: 10,
    }));
    let got: media::BeginPicture = sent(&icon, media::BEGIN_PICTURE);
    assert_eq!(
        (got.kind(), got.workspace_id, got.size_bytes),
        (media::PictureKind::Icon, TEAM.to_vec(), 10)
    );
    let avatar = Command::Media(MediaCommand::BeginPicture(PictureSpec {
        of: PictureFor::Avatar,
        size_bytes: 10,
    }));
    let got: media::BeginPicture = sent(&avatar, media::BEGIN_PICTURE);
    assert_eq!(
        (got.kind(), got.workspace_id),
        (media::PictureKind::Avatar, Vec::new())
    );
    let cancel = Command::Media(MediaCommand::CancelUpload { file: id(&FILE) });
    let got: media::CancelUpload = sent(&cancel, media::CANCEL_UPLOAD);
    assert_eq!(got.attachment_id, FILE);
    let links = Command::Media(MediaCommand::AuthorizeDownloads {
        files: vec![id(&FILE)],
    });
    let got: media::AuthorizeDownloads = sent(&links, media::AUTHORIZE_DOWNLOADS);
    assert_eq!(got.attachment_ids, [FILE.to_vec()]);
    let files = Command::Media(MediaCommand::FetchChannelFiles(ChannelFilesQuery {
        channel: id(&CHANNEL),
        before: Some(id(&FILE)),
        kind: FileKind::Images,
        limit: 20,
    }));
    let got: media::FetchChannelFiles = sent(&files, media::FETCH_CHANNEL_FILES);
    assert_eq!(
        (got.kind(), got.channel_id, got.before_id, got.limit),
        (media::FileKind::Images, CHANNEL.to_vec(), FILE.to_vec(), 20)
    );
}

#[test]
fn a_ticket_names_only_its_own_upload() {
    let begin = Command::Media(MediaCommand::BeginUpload {
        channel: id(&CHANNEL),
        filename: "cat.png".into(),
        size_bytes: 2048,
    });
    let path = upload_path(id(&FILE));
    let begun = |path: String, token: &str| media::UploadBegun {
        attachment_id: FILE.to_vec(),
        upload_path: path,
        upload_token: token.into(),
        expires_at_ms: 900_000,
    };
    let Ok(Reply::Media(MediaReply::UploadBegun(ticket))) = result(
        &begin,
        yes(media::UPLOAD_BEGUN_TYPE, &begun(path.clone(), "ab12")),
    ) else {
        panic!("begun")
    };
    assert_eq!(
        (ticket.file, ticket.path.as_str(), ticket.token.as_str()),
        (id(&FILE), path.as_str(), "ab12")
    );
    for bad in [
        begun("https://elsewhere.example/x".into(), "ab12"),
        begun(upload_path(id(&[2; 16])), "ab12"),
        begun(path.clone(), ""),
    ] {
        assert_eq!(
            result(&begin, yes(media::UPLOAD_BEGUN_TYPE, &bad)),
            Err(BackendError::NotUnderstood)
        );
    }
    // Another answer's type.
    assert_eq!(
        result(&begin, yes(media::ATTACHMENT_TYPE, &the_file())),
        Err(BackendError::NotUnderstood)
    );
}

#[test]
fn files_links_and_pages_come_back_as_the_app_keeps_them() {
    let cancel = Command::Media(MediaCommand::CancelUpload { file: id(&FILE) });
    let gone = media::Attachment {
        state: media::AttachmentState::Deleted.into(),
        ..the_file()
    };
    let Ok(Reply::Media(MediaReply::Cancelled(file))) =
        result(&cancel, yes(media::ATTACHMENT_TYPE, &gone))
    else {
        panic!("cancelled")
    };
    assert_eq!(
        (file.state, file.channel, file.width, file.picture),
        (FileState::Deleted, Some(id(&CHANNEL)), 64, None)
    );
    assert_eq!(file.preview.map(|p| p.id), Some(id(&[0xb1; 16])));
    let unknown = media::Attachment {
        state: media::AttachmentState::Unspecified.into(),
        ..the_file()
    };
    assert_eq!(
        result(&cancel, yes(media::ATTACHMENT_TYPE, &unknown)),
        Err(BackendError::NotUnderstood)
    );

    let ask = Command::Media(MediaCommand::AuthorizeDownloads {
        files: vec![id(&FILE), id(&[3; 16])],
    });
    let good = format!("{}?token=cd34", download_path(id(&FILE)));
    let links = |path: &str| media::DownloadLinks {
        links: vec![media::DownloadLink {
            attachment_id: FILE.to_vec(),
            path: path.into(),
            expires_at_ms: 600_000,
        }],
        refused: vec![vec![3; 16]],
    };
    let Ok(Reply::Media(MediaReply::DownloadLinks(got))) =
        result(&ask, yes(media::DOWNLOAD_LINKS_TYPE, &links(&good)))
    else {
        panic!("links")
    };
    assert_eq!(got.refused, [id(&[3; 16])]);
    assert_eq!(
        got.links
            .iter()
            .map(|l| l.path.as_str())
            .collect::<Vec<_>>(),
        [good.as_str()]
    );
    for bad in [
        download_path(id(&FILE)),
        format!("{}?token=", download_path(id(&FILE))),
        format!("{}?token=cd34", download_path(id(&[3; 16]))),
    ] {
        assert_eq!(
            result(&ask, yes(media::DOWNLOAD_LINKS_TYPE, &links(&bad))),
            Err(BackendError::NotUnderstood),
            "{bad}"
        );
    }

    let fetch = Command::Media(MediaCommand::FetchChannelFiles(ChannelFilesQuery::first(
        id(&CHANNEL),
        FileKind::Any,
    )));
    let page = media::ChannelFiles {
        files: vec![media::ChannelFile {
            file: Some(the_file()),
            message_id: [0x3e; 16].to_vec(),
            author_id: [0xad; 16].to_vec(),
            sent_at_ms: 42,
        }],
        next_before_id: FILE.to_vec(),
    };
    let Ok(Reply::Media(MediaReply::ChannelFiles(got))) =
        result(&fetch, yes(media::CHANNEL_FILES_TYPE, &page))
    else {
        panic!("a page")
    };
    assert_eq!(got.next_before, Some(id(&FILE)));
    let [f] = got.files.as_slice() else {
        panic!("one file")
    };
    assert_eq!(
        (f.message, f.author, f.sent_at_ms, f.file.filename.as_str()),
        (id(&[0x3e; 16]), id(&[0xad; 16]), 42, "cat.png")
    );
}

#[test]
fn the_upload_answers_with_the_file() {
    let picture = media::Attachment {
        channel_id: Vec::new(),
        picture: media::PictureKind::Avatar.into(),
        preview: None,
        ..the_file()
    };
    let file = super::super::uploaded_file(&picture.encode_to_vec()).unwrap();
    assert_eq!(
        (file.id, file.channel, file.picture, file.state),
        (id(&FILE), None, Some(PictureKind::Avatar), FileState::Ready)
    );
    assert_eq!(
        super::super::uploaded_file(b"\xff\xff"),
        Err(BackendError::NotUnderstood)
    );
}

#[test]
fn pictures_go_on_profiles_and_workspaces() {
    use kizuna_contract_directory as directory;
    use kizuna_contract_identity::profiles;

    let fetch = Command::Identity(IdentityCommand::FetchProfiles { ids: Vec::new() });
    let found = profiles::Profiles {
        profiles: vec![profiles::Profile {
            principal_id: vec![9; 16],
            avatar_id: FILE.to_vec(),
            ..Default::default()
        }],
    };
    let Ok(Reply::Identity(IdentityReply::Profiles(people))) =
        result(&fetch, yes(profiles::PROFILES_TYPE, &found))
    else {
        panic!("profiles")
    };
    assert_eq!(people[0].avatar, Some(id(&FILE)));

    let mut change = WorkspaceChange::of(id(&TEAM));
    change.icon = Some(Some(id(&FILE)));
    let update = Command::Directory(DirectoryCommand::UpdateWorkspace(change.clone()));
    let got: directory::UpdateWorkspace = sent(&update, directory::UPDATE_WORKSPACE);
    assert_eq!((got.icon_id, got.clear_icon), (FILE.to_vec(), false));
    change.icon = Some(None);
    let update = Command::Directory(DirectoryCommand::UpdateWorkspace(change));
    let got: directory::UpdateWorkspace = sent(&update, directory::UPDATE_WORKSPACE);
    assert_eq!((got.icon_id, got.clear_icon), (Vec::new(), true));
}
