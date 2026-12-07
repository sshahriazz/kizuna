//! Pictures (slice 11.5) against a real PostgreSQL and SpiceDB, with the
//! files tests' team (an in-memory KEK and bucket).

use kizuna_contract_directory as directory;
use kizuna_contract_identity::profiles;
use kizuna_contract_media::{self as media, MediaErrorCode, PictureKind};
use kizuna_module_media::State;
use uuid::Uuid;

use super::super::Error;
use super::super::files::tests::{Team, signed_in};

/// A PNG's header saying `w` × `h`, and some bytes.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend(w.to_be_bytes());
    data.extend(h.to_be_bytes());
    data.extend(b"\x08\x02\0\0\0");
    data.extend((0..2000).map(|i| (i % 251) as u8));
    data
}

impl Team {
    /// `who`'s picture of `kind` (an icon: of the team), begun and
    /// uploaded.
    async fn picture(
        &self,
        who: Uuid,
        kind: PictureKind,
        data: &[u8],
    ) -> Result<media::Attachment, media::MediaError> {
        let begun = self
            .w
            .begin_picture(who, &ask(kind, self, data.len() as u64))
            .await
            .unwrap();
        self.put(&begun, data, 700).await
    }

    async fn avatar(&self, who: Uuid, id: &[u8], clear: bool) -> Result<profiles::Profile, Error> {
        self.w
            .update_profile(
                who,
                &profiles::UpdateProfile {
                    avatar_id: id.to_vec(),
                    clear_avatar: clear,
                    ..profiles::UpdateProfile::default()
                },
            )
            .await
    }

    async fn icon(&self, who: Uuid, id: &[u8], clear: bool) -> Result<directory::Workspace, Error> {
        self.w
            .update_workspace(
                who,
                &directory::UpdateWorkspace {
                    workspace_id: self.workspace.clone(),
                    icon_id: id.to_vec(),
                    clear_icon: clear,
                    ..directory::UpdateWorkspace::default()
                },
            )
            .await
            .map(|u| u.workspace)
    }

    async fn state(&self, id: &[u8]) -> State {
        let id = Uuid::from_slice(id).unwrap();
        self.w.media.get(&[id]).await.unwrap()[0].state
    }
}

fn ask(kind: PictureKind, t: &Team, size: u64) -> media::BeginPicture {
    media::BeginPicture {
        kind: kind.into(),
        workspace_id: if kind == PictureKind::Icon {
            t.workspace.clone()
        } else {
            Vec::new()
        },
        size_bytes: size,
    }
}

/// Ada's app uploads a square picture (a misfit is refused); only she can
/// read it until it is her profile's, then those who share a workspace
/// with her can, and no one else. Another replaces it (the old one is
/// deleted), and removing it deletes that too. Bo can't use hers.
#[tokio::test]
async fn a_profile_picture_goes_up_and_on() {
    let Some(t) = Team::new(4).await else {
        return;
    };
    let stranger = signed_in(&t.w, "cy").await;
    let wide = t.picture(t.ada, PictureKind::Avatar, &png(256, 128)).await;
    assert_eq!(wide.unwrap_err().code, MediaErrorCode::NotAllowed);
    let large = t
        .picture(t.ada, PictureKind::Avatar, &png(1024, 1024))
        .await;
    assert_eq!(large.unwrap_err().code, MediaErrorCode::NotAllowed);

    let first = t
        .picture(t.ada, PictureKind::Avatar, &png(256, 256))
        .await
        .unwrap();
    assert_eq!(
        (first.picture(), first.channel_id.is_empty(), first.width),
        (PictureKind::Avatar, true, 256)
    );
    assert!(t.read(t.ada, &first.id).await.is_ok(), "her own");
    assert!(t.read(t.bo, &first.id).await.is_err(), "not used yet");

    assert_eq!(
        t.avatar(t.bo, &first.id, false).await,
        Err(Error::Invalid(profiles::BAD_AVATAR.into())),
        "not Bo's"
    );
    let shown = t.avatar(t.ada, &first.id, false).await.unwrap();
    assert_eq!(shown.avatar_id, first.id);
    assert!(t.read(t.bo, &first.id).await.is_ok(), "shares the team");
    assert!(t.read(stranger, &first.id).await.is_err(), "shares nothing");
    let seen =
        t.w.fetch_profiles(t.bo, &[t.ada.as_bytes().to_vec()])
            .await
            .unwrap();
    assert_eq!(seen.profiles[0].avatar_id, first.id);

    // Replaced: the old one goes; removed: so does the new one.
    let second = t
        .picture(t.ada, PictureKind::Avatar, &png(128, 128))
        .await
        .unwrap();
    assert_eq!(
        t.avatar(t.ada, &second.id, false).await.unwrap().avatar_id,
        second.id
    );
    assert_eq!(t.state(&first.id).await, State::Deleted);
    assert!(t.read(t.bo, &first.id).await.is_err());
    assert!(
        t.avatar(t.ada, &[], true)
            .await
            .unwrap()
            .avatar_id
            .is_empty()
    );
    assert_eq!(t.state(&second.id).await, State::Deleted);
    assert_eq!(
        t.avatar(t.ada, &second.id, true).await,
        Err(Error::Invalid(profiles::BAD_AVATAR.into()))
    );
}

/// Only those who manage the workspace begin its icon; Ada's goes on, its
/// members read it, a stranger doesn't; a profile picture can't be an
/// icon; clearing it deletes it.
#[tokio::test]
async fn a_workspace_icon_goes_up_and_on() {
    let Some(t) = Team::new(4).await else {
        return;
    };
    let stranger = signed_in(&t.w, "cy").await;
    assert_eq!(
        t.w.begin_picture(t.bo, &ask(PictureKind::Icon, &t, 2000))
            .await,
        Err(Error::Forbidden(media::CANNOT_PICTURE))
    );
    assert_eq!(
        t.w.begin_picture(stranger, &ask(PictureKind::Icon, &t, 2000))
            .await,
        Err(Error::Forbidden(media::CANNOT_PICTURE))
    );
    let mut odd = ask(PictureKind::Avatar, &t, 2000);
    odd.workspace_id = t.workspace.clone();
    assert_eq!(
        t.w.begin_picture(t.ada, &odd).await,
        Err(Error::Forbidden(media::CANNOT_PICTURE))
    );
    assert!(matches!(
        t.w.begin_picture(
            t.ada,
            &ask(PictureKind::Avatar, &t, media::PICTURE_SIZE_MAX + 1)
        )
        .await,
        Err(Error::Invalid(_))
    ));

    let avatar = t
        .picture(t.ada, PictureKind::Avatar, &png(64, 64))
        .await
        .unwrap();
    assert_eq!(
        t.icon(t.ada, &avatar.id, false).await,
        Err(Error::Invalid(directory::BAD_ICON.into()))
    );
    let icon = t
        .picture(t.ada, PictureKind::Icon, &png(512, 512))
        .await
        .unwrap();
    assert_eq!(
        t.icon(t.bo, &icon.id, false).await,
        Err(Error::Forbidden(directory::NO_MANAGE))
    );
    assert_eq!(
        t.icon(t.ada, &icon.id, false).await.unwrap().icon_id,
        icon.id
    );
    assert!(t.read(t.bo, &icon.id).await.is_ok(), "a member");
    assert!(t.read(stranger, &icon.id).await.is_err(), "not a member");
    assert!(t.icon(t.ada, &[], true).await.unwrap().icon_id.is_empty());
    assert_eq!(t.state(&icon.id).await, State::Deleted);
}
