use std::time::Duration;

use super::*;

fn id(n: u128) -> AttachmentId {
    Id::from_u128(n)
}

#[test]
fn an_upload_is_checked_name_first_then_size() {
    assert_eq!(upload_name(" deck.pdf ", 10), Ok("deck.pdf".to_owned()));
    assert_eq!(
        upload_name("", limits::SIZE_MAX + 1),
        Err(limits::BAD_FILENAME)
    );
    assert_eq!(
        upload_name("a.mov", limits::SIZE_MAX + 1),
        Err(limits::TOO_LARGE)
    );
    assert_eq!(
        upload_name("a.mov", limits::SIZE_MAX),
        Ok("a.mov".to_owned())
    );
    // An empty file is a file.
    assert_eq!(upload_name("empty.txt", 0), Ok("empty.txt".to_owned()));
}

#[test]
fn a_preview_is_checked_as_the_server_does() {
    let ok = PreviewDraft {
        size_bytes: 2048,
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: String::new(),
    };
    assert_eq!(ok.clone().of(id(1)).check(), Ok(()));
    let with = |f: fn(&mut PreviewDraft)| {
        let mut p = ok.clone();
        f(&mut p);
        p.check()
    };
    assert_eq!(
        with(|p| {
            p.width = 1920;
            p.height = 1080;
            p.duration_ms = 61_000;
            p.blurhash = "LEHV6nWB2yk8pyo0adR*.7kCMdnj".into();
        }),
        Ok(())
    );
    for bad in [
        with(|p| p.size_bytes = 0),
        with(|p| p.size_bytes = limits::PREVIEW_SIZE_MAX + 1),
        with(|p| p.duration_ms = limits::DURATION_MAX_MS + 1),
        with(|p| p.blurhash = "nope".into()),
        with(|p| p.width = 10),
        with(|p| p.height = 10),
    ] {
        assert_eq!(bad, Err(limits::BAD_PREVIEW));
    }
    assert!(may_preview("image/png") && may_preview("video/mp4"));
    assert!(!may_preview("audio/mpeg") && !may_preview("application/pdf"));
}

#[test]
fn a_picture_is_checked_by_its_size() {
    let team = Id::from_u128(7);
    let p = |size_bytes| PictureSpec {
        of: PictureFor::Icon(team),
        size_bytes,
    };
    assert_eq!(p(1).check(), Ok(()));
    assert_eq!(p(limits::PICTURE_SIZE_MAX).check(), Ok(()));
    assert_eq!(p(0).check(), Err(limits::BAD_PICTURE));
    assert_eq!(
        p(limits::PICTURE_SIZE_MAX + 1).check(),
        Err(limits::BAD_PICTURE)
    );
    assert_eq!(p(1).workspace(), Some(team));
    let avatar = PictureSpec {
        of: PictureFor::Avatar,
        size_bytes: 1,
    };
    assert_eq!(avatar.workspace(), None);
}

#[test]
fn downloads_go_once_each_and_not_too_many() {
    assert_eq!(downloads(&[id(2), id(1), id(2)]), Ok(vec![id(2), id(1)]));
    let many: Vec<AttachmentId> = (1..=limits::DOWNLOADS_MAX as u128 + 1).map(id).collect();
    assert_eq!(downloads(&many), Err(limits::TOO_MANY_DOWNLOADS));
    assert_eq!(
        downloads(&many[1..]).map(|v| v.len()),
        Ok(limits::DOWNLOADS_MAX)
    );
}

#[test]
fn paths_name_the_file_as_the_server_does() {
    let file = id(0x0192_e0a0_0000_7000_8000_0000_0000_000f);
    assert_eq!(
        upload_path(file),
        "/v1/media/uploads/0192e0a0-0000-7000-8000-00000000000f"
    );
    assert_eq!(
        download_path(file),
        "/v1/media/files/0192e0a0-0000-7000-8000-00000000000f"
    );
}

#[test]
fn a_failure_says_what_to_do_next() {
    let e = |code, message: &str| MediaError {
        code,
        message: message.into(),
    };
    let busy = TransferFailure::from_status(
        429,
        Some(e(MediaErrorCode::Busy, limits::CANT_UPLOAD_NOW)),
        Some(Duration::from_secs(2)),
    );
    assert_eq!(busy.next(), Next::Again(Duration::from_secs(2)));
    assert_eq!(busy.message, limits::CANT_UPLOAD_NOW);
    let expired = TransferFailure::from_status(
        410,
        Some(e(MediaErrorCode::Expired, limits::UPLOAD_EXPIRED)),
        None,
    );
    assert_eq!(expired.next(), Next::BeginAgain);
    assert_eq!(TransferFailure::unreachable().next(), Next::BeginAgain);
    assert_eq!(TransferFailure::unreadable().next(), Next::GiveUp);
    let program = TransferFailure::from_status(
        415,
        Some(e(MediaErrorCode::NotAllowed, limits::NOT_ALLOWED)),
        None,
    );
    assert_eq!(program.next(), Next::GiveUp);
    // No body: the status says which.
    assert_eq!(
        TransferFailure::from_status(503, None, None).next(),
        Next::Again(Duration::from_secs(2))
    );
    assert_eq!(
        TransferFailure::from_status(413, None, None).code,
        Some(MediaErrorCode::TooLarge)
    );
    assert_eq!(TransferFailure::from_status(500, None, None).code, None);
}

#[test]
fn tickets_and_links_hide_their_tokens() {
    let ticket = UploadTicket {
        file: id(1),
        path: upload_path(id(1)),
        token: "s3cret".into(),
        expires_at_ms: 9,
    };
    assert!(!format!("{ticket:?}").contains("s3cret"));
    let link = DownloadLink {
        file: id(1),
        path: format!("{}?token=s3cret", download_path(id(1))),
        expires_at_ms: 9,
    };
    assert!(!format!("{link:?}").contains("s3cret"));
}

#[test]
fn a_picture_goes_on_the_profile_or_the_workspace() {
    let on = crate::backend::ProfilePatch::picture(Some(id(7)));
    assert_eq!(on.check(), Ok(()));
    assert_eq!(on.0.avatar_id, id(7).to_wire());
    let off = crate::backend::ProfilePatch::picture(None);
    assert_eq!(off.check(), Ok(()));
    assert!(off.0.clear_avatar && off.0.avatar_id.is_empty());
    let team = Id::from_u128(9);
    let icon = crate::backend::WorkspaceChange::icon(team, Some(id(7)));
    assert_eq!((icon.workspace, icon.icon), (team, Some(Some(id(7)))));
    assert_eq!(icon.check(), Ok(()));
    assert_eq!(
        crate::backend::WorkspaceChange::icon(team, None).icon,
        Some(None)
    );
}
