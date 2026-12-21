//! Profile → Picture (the sample's picture group; catalog `media.begin_picture`, 11.5): your
//! avatar at `size-avatar-96`, "Upload picture" (or "Change picture"), "Remove picture" while
//! you have one, and what it is now under them. A chosen file is made square and small on
//! this device, off the main thread, into the app's cache folder (the kit's [`make_square`]), then
//! uploaded and put to use (the engine's `SetPicture`): the avatar shows the new picture at
//! once, a bar says how far the upload is, and "Picture saved." is said once it is in. A
//! file that can't be a picture, or an upload given up on, says why beside the buttons, the
//! latter with Try again.
//!
//! Your colour (the initials' ground) is the app's, from your account, until the people
//! palette grows its 16 chosen hues (owner decision 15).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{Context, FocusHandle, PathPromptOptions, SharedString, Task};
use kizuna_client_core::backend::ProfilePatch;
use kizuna_client_core::backend::media::PictureFor;
use kizuna_client_engine::{IdentityIntent, MediaIntent};
use kizuna_client_view::settings::profile::{PictureUpload, ProfileModel};
use kizuna_client_view::settings::words;
use kizuna_session::{CommandId, Intent, Outcome};
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::media::{MediaSource, SquareError, make_square, pictures_folder};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{inline_error, live_line, progress_bar};
use kizuna_ui_kit::text::muted;

use super::profile::ProfilePage;

/// The picture's state on the page.
pub(crate) struct Picture {
    /// The picture made on this device this time, shown while (and after) it goes.
    made: Option<PathBuf>,
    /// Making one (the file chosen is read and scaled off the main thread).
    making: Option<Task<()>>,
    /// Why the last file couldn't be used.
    error: Option<SharedString>,
    /// "Remove picture" on its way.
    removing: Option<CommandId>,
    /// An upload was going at the last draw (its end is said).
    was_going: bool,
    upload: FocusHandle,
    remove: FocusHandle,
    retry: FocusHandle,
}

impl Picture {
    pub(crate) fn new(cx: &mut Context<ProfilePage>) -> Self {
        Self {
            made: None,
            making: None,
            error: None,
            removing: None,
            was_going: false,
            upload: cx.focus_handle().tab_stop(true),
            remove: cx.focus_handle().tab_stop(true),
            retry: cx.focus_handle().tab_stop(true),
        }
    }
}

/// Makes the picture at `from` square and small, in the app's cache folder: its path and size.
fn make(from: &Path) -> Result<(PathBuf, u64), &'static str> {
    make_square(from, &pictures_folder())
        .map(|made| (made.path, made.size_bytes))
        .map_err(|why| match why {
            SquareError::Unreadable => words::PICTURE_UNREADABLE,
            SquareError::TooSmall => words::PICTURE_TOO_SMALL,
            SquareError::NotWritten => words::PICTURE_NOT_MADE,
        })
}

impl ProfilePage {
    /// A picture being made, uploaded or removed: the buttons ignore presses meanwhile (the
    /// kit's loading state; never disabled, so they keep focus).
    fn picture_busy(&self) -> bool {
        self.picture.making.is_some()
            || self.picture.removing.is_some()
            || matches!(self.model().upload, Some(PictureUpload::Going { .. }))
    }

    /// Upload (or Change) picture: the system's open panel, then the picture made and sent.
    fn choose_picture(&mut self, cx: &mut Context<Self>) {
        if self.picture_busy() {
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(words::UPLOAD_PICTURE.into()),
        });
        self.picture.making = Some(cx.spawn(async move |page, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                let _ = page.update(cx, |page, _| page.picture.making = None);
                return;
            };
            let Some(from) = paths.into_iter().next() else {
                return;
            };
            let made = cx.background_spawn(async move { make(&from) }).await;
            let _ = page.update(cx, |page, cx| page.picture_made(made, cx));
        }));
    }

    fn picture_made(&mut self, made: Result<(PathBuf, u64), &'static str>, cx: &mut Context<Self>) {
        self.picture.making = None;
        let (path, size_bytes) = match made {
            Ok(made) => made,
            Err(why) => {
                self.picture.error = Some(why.into());
                cx.notify();
                return;
            }
        };
        let intent = MediaIntent::SetPicture {
            of: PictureFor::Avatar,
            source: path.to_string_lossy().into_owned(),
            size_bytes,
        };
        match self
            .session
            .update(cx, |s, cx| s.handle(Intent::Media(intent), cx))
        {
            Outcome::Refused(why) => self.picture.error = Some(why.message().to_owned().into()),
            _ => {
                self.picture.error = None;
                self.picture.made = Some(path);
            }
        }
        cx.notify();
    }

    fn remove_picture(&mut self, cx: &mut Context<Self>) {
        if self.picture_busy() {
            return;
        }
        self.picture.error = None;
        let intent = IdentityIntent::UpdateProfile {
            patch: ProfilePatch::picture(None),
        };
        match self
            .session
            .update(cx, |s, cx| s.handle(Intent::Identity(intent), cx))
        {
            Outcome::Sent(id) => self.picture.removing = Some(id),
            Outcome::Refused(why) => self.picture.error = Some(why.message().to_owned().into()),
            _ => {}
        }
        cx.notify();
    }

    /// Try again: the upload given up on begins again.
    fn retry_picture(&mut self, cx: &mut Context<Self>) {
        let Some(PictureUpload::Failed { upload, .. }) = self.model().upload.clone() else {
            return;
        };
        let intent = MediaIntent::RetryUpload { upload };
        self.session
            .update(cx, |s, cx| s.handle(Intent::Media(intent), cx));
    }

    /// The server answered command `id` (Remove picture's, maybe).
    pub(super) fn picture_answered(
        &mut self,
        id: CommandId,
        error: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if self.picture.removing != Some(id) {
            return;
        }
        self.picture.removing = None;
        match error {
            None => {
                self.picture.made = None;
                self.session
                    .update(cx, |s, cx| s.announce(words::PICTURE_REMOVED, false, cx));
            }
            Some(why) => self.picture.error = Some(why.to_owned().into()),
        }
        cx.notify();
    }

    /// Says "Picture saved." once an upload that was going is in.
    pub(super) fn follow_upload(&mut self, model: &ProfileModel, cx: &mut Context<Self>) {
        let going = matches!(model.upload, Some(PictureUpload::Going { .. }));
        if self.picture.was_going && model.upload.is_none() {
            let session = self.session.clone();
            cx.defer(move |cx| {
                session.update(cx, |s, cx| s.announce(words::PICTURE_SAVED, false, cx));
            });
        }
        self.picture.was_going = going;
    }

    pub(super) fn picture_section(
        &self,
        model: &ProfileModel,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = if model.display_name.is_empty() {
            model.username.clone()
        } else {
            model.display_name.clone()
        };
        let me = model.me.map(|p| p.to_string()).unwrap_or_default();
        let mut person = Person::new(&me, name).you();
        if let Some(made) = &self.picture.made {
            person = person.picture(MediaSource::file(Arc::<Path>::from(made.as_path())));
        }
        let has = model.has_picture || self.picture.made.is_some();
        let going = matches!(model.upload, Some(PictureUpload::Going { .. }));
        let upload = button(
            "profile-upload-picture",
            if has {
                words::CHANGE_PICTURE
            } else {
                words::UPLOAD_PICTURE
            },
        )
        .variant(ButtonStyle::Secondary)
        .focusable(&self.picture.upload)
        .loading(self.picture.making.is_some() || going)
        .on_click(cx.listener(|page, _, _, cx| page.choose_picture(cx)));
        let remove = has.then(|| {
            button("profile-remove-picture", words::REMOVE_PICTURE)
                .variant(ButtonStyle::Ghost)
                .focusable(&self.picture.remove)
                .loading(self.picture.removing.is_some())
                .on_click(cx.listener(|page, _, _, cx| page.remove_picture(cx)))
        });
        let now = if has {
            words::PICTURE_SET
        } else {
            words::PICTURE_INITIALS
        };
        let state: Option<AnyElement> = match &model.upload {
            Some(PictureUpload::Going { permille }) => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(cx.theme().space.s1)
                    .child(live_line(
                        "profile-uploading",
                        Tone::Info,
                        words::PICTURE_UPLOADING,
                    ))
                    .child(progress_bar(
                        "profile-upload-progress",
                        words::PICTURE_UPLOADING,
                        f32::from(*permille) / 1000.0,
                    ))
                    .into_any_element(),
            ),
            Some(PictureUpload::Failed { why, .. }) => Some(
                inline_error("profile-upload-failed", why.clone())
                    .focusable(&self.picture.retry)
                    .on_retry(cx.listener(|page, _, _, cx| page.retry_picture(cx)))
                    .into_any_element(),
            ),
            None => None,
        };
        let error = self
            .picture
            .error
            .clone()
            .map(|why| inline_error("profile-picture-error", why));
        let space = cx.theme().space;
        section("profile-picture", words::PICTURE)
            .about(words::PICTURE_ABOUT)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(space.s4)
                    .child(avatar("profile-avatar", &person).avatar_size(AvatarSize::S96))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(space.s2)
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(space.s2)
                                    .child(upload)
                                    .children(remove),
                            )
                            .child(muted(now).readable("profile-picture-now"))
                            .child(muted(words::PICTURE_HINT).readable("profile-picture-hint")),
                    ),
            )
            .children(state)
            .children(error)
            .into_any_element()
    }
}
