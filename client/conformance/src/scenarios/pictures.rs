//! Media's commands (C24) about images made on the person's device: a
//! file's preview (11.2), and a new profile picture or workspace icon
//! (11.5), each begun and then uploaded like a file, checked to fit.

use kizuna_client_core::backend::media::{
    FileState, MediaErrorCode, PictureFor, PictureKind, PictureSpec, PreviewDraft,
};
use kizuna_client_core::backend::{
    AttachmentId, DirectoryCommand, DirectoryReply, ErrorCode, IdentityCommand, IdentityReply,
    MediaCommand, ProfilePatch, WorkspaceChange, WorkspaceKind,
};
use kizuna_contract_media as media;

use super::media::{begun, code, sent_up, uploaded};
use super::{create, general_of_a_team, joined_theirs};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "begin_preview",
        covers: &[media::BEGIN_PREVIEW],
        run: begin_preview,
    },
    Scenario {
        name: "begin_picture",
        covers: &[media::BEGIN_PICTURE],
        run: begin_picture,
    },
];

/// A PNG of `w` by `h` pixels, as far as its header says (what the server
/// reads of it), and some bytes after.
pub(super) fn png(w: u32, h: u32) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend(w.to_be_bytes());
    data.extend(h.to_be_bytes());
    data.extend(b"\x08\x02\0\0\0");
    data.extend((0..200_u8).map(|i| i.wrapping_mul(7)));
    data
}

fn preview(of: AttachmentId, size: usize) -> MediaCommand {
    MediaCommand::BeginPreview(
        PreviewDraft {
            size_bytes: u64::try_from(size).unwrap_or(u64::MAX),
            width: 0,
            height: 0,
            duration_ms: 0,
            blurhash: String::new(),
        }
        .of(of),
    )
}

fn begin_preview(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let photo = uploaded(w, general, "photo.png", &png(1280, 960))?;
    same!((photo.width, photo.height), (1280, 960), "the photo's size");
    let notes = uploaded(w, general, "notes.txt", b"plain words")?;
    let cannot = (ErrorCode::Forbidden, media::CANNOT_PREVIEW);
    w.me()
        .refused(preview(photo.id, 0), ErrorCode::Invalid, media::BAD_PREVIEW)?;
    w.me().refused(preview(notes.id, 100), cannot.0, cannot.1)?;
    w.me()
        .refused(preview(super::unknown(), 100), cannot.0, cannot.1)?;

    // One the wrong shape is refused as it streams (and fails); one that
    // fits is the photo's preview.
    let square = png(240, 240);
    let wrong = begun(w, preview(photo.id, square.len()))?;
    same!(
        code(w.upload(&wrong, &square)),
        Some(MediaErrorCode::NotAllowed),
        "a square preview of a 4:3 photo"
    );
    let small = png(320, 240);
    let fits = begun(w, preview(photo.id, small.len()))?;
    let shown = sent_up(w, &fits, &small)?;
    same!(
        (shown.id, shown.state, shown.preview_of),
        (fits.file, FileState::Ready, Some(photo.id)),
        "the preview uploaded"
    );
    same!(
        (shown.width, shown.height, shown.content_type.as_str()),
        (320, 240, "image/png"),
        "what it is"
    );
    // It has one now.
    w.me()
        .refused(preview(photo.id, small.len()), cannot.0, cannot.1)
}

fn begin_picture(w: &mut dyn World) -> Result<(), Failure> {
    let picture = |of, size: usize| {
        MediaCommand::BeginPicture(PictureSpec {
            of,
            size_bytes: u64::try_from(size).unwrap_or(u64::MAX),
        })
    };
    let bad = (ErrorCode::Invalid, media::BAD_PICTURE);
    w.me()
        .refused(picture(PictureFor::Avatar, 0), bad.0, bad.1)?;
    let too_big = usize::try_from(media::PICTURE_SIZE_MAX + 1).unwrap_or(usize::MAX);
    w.me()
        .refused(picture(PictureFor::Avatar, too_big), bad.0, bad.1)?;
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let icon_of_theirs = picture(PictureFor::Icon(theirs.id), 10);
    w.me()
        .refused(icon_of_theirs, ErrorCode::Forbidden, media::CANNOT_PICTURE)?;

    // A profile picture: uploaded, then put on the profile.
    let face = png(128, 128);
    let ticket = begun(w, picture(PictureFor::Avatar, face.len()))?;
    let avatar = sent_up(w, &ticket, &face)?;
    same!(
        (avatar.picture, avatar.channel, avatar.state),
        (Some(PictureKind::Avatar), None, FileState::Ready),
        "the picture uploaded"
    );
    let worn = w
        .me()
        .identity(IdentityCommand::UpdateProfile(ProfilePatch::picture(Some(
            avatar.id,
        ))))?;
    let me = want!(worn, IdentityReply::Profile(p) => p);
    same!(me.avatar, Some(avatar.id), "the profile's picture");

    // A workspace's icon, by its manager; one not square doesn't fit.
    let team = create(w, "Icons", WorkspaceKind::Team)?;
    let wide = png(128, 64);
    let ticket = begun(w, picture(PictureFor::Icon(team.id), wide.len()))?;
    same!(
        code(w.upload(&ticket, &wide)),
        Some(MediaErrorCode::NotAllowed),
        "a picture not square"
    );
    let ticket = begun(w, picture(PictureFor::Icon(team.id), face.len()))?;
    let icon = sent_up(w, &ticket, &face)?;
    let changed = w
        .me()
        .directory(DirectoryCommand::UpdateWorkspace(WorkspaceChange::icon(
            team.id,
            Some(icon.id),
        )))?;
    let team = want!(changed, DirectoryReply::WorkspaceUpdated(t) => t);
    same!(team.about.icon, Some(icon.id), "the workspace's icon");
    Ok(())
}
