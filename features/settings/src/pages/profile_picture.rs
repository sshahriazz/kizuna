//! Profile → Picture (the sample's picture group; catalog `media.begin_picture`, 11.5): your
//! avatar at `size-avatar-96` (its initials follow the display name as you type), "Upload
//! picture" (or "Change picture"), "Remove picture" while you have one, the initials' colour
//! (v1's "Your initials on teal"; saved with Save), and what it is now under them.
//!
//! A chosen file is made square and small on this device, off the main thread, into the app's
//! cache folder (the kit's [`make_square`]), then uploaded and put to use (the engine's
//! `SetPicture`): the avatar shows the file made here while it goes, a bar says how far, and
//! "Picture saved." is said once your profile has it. Otherwise the avatar is the server's
//! copy, read like any file (`Session::file_reader`) once its link is known, and read again
//! after a failure once a new link comes or the connection is back. A file that can't be a picture, an upload
//! given up on, or one your profile wouldn't take, says why under the buttons; the last two
//! with Try again. Busy buttons keep focus and ignore presses (the kit's loading state).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{AppContext as _, Context, FocusHandle, PathPromptOptions, SharedString, Task};
use kizuna_client_core::backend::media::{PictureFor, limits};
use kizuna_client_core::backend::{AttachmentId, ProfilePatch};
use kizuna_client_engine::{IdentityIntent, MediaIntent};
use kizuna_client_view::settings::profile::{PictureUpload, ProfileModel};
use kizuna_client_view::settings::words;
use kizuna_session::{CommandId, Intent, Outcome};
use kizuna_ui_kit::avatar::{AvatarSize, Hue, Person, avatar};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::form::form_field;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::media::{Fetched, MediaSource, SquareError, make_square, pictures_folder};
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{inline_error, live_line, progress_bar};
use kizuna_ui_kit::text::muted;

use super::profile::ProfilePage;

/// The picture's state on the page.
pub(crate) struct Picture {
    /// The picture made on this device this time, shown until your profile has it.
    made: Option<PathBuf>,
    /// Making one (the file chosen is read and scaled off the main thread).
    making: Option<Task<()>>,
    /// Why the last file couldn't be used.
    error: Option<SharedString>,
    /// "Remove picture" on its way.
    removing: Option<CommandId>,
    /// A new picture is on its way to your profile, which had this one before.
    awaiting: Option<Option<AttachmentId>>,
    /// The file this device's upload made, as it is put on your profile: "Picture saved." is
    /// said for it alone (not for a picture another device set meanwhile).
    expected: Option<AttachmentId>,
    /// The server's picture last asked to be shown (its link is asked for once).
    shown: Option<AttachmentId>,
    upload: FocusHandle,
    remove: FocusHandle,
    retry: FocusHandle,
    colour: FocusHandle,
}

impl Picture {
    pub(crate) fn new(cx: &mut Context<ProfilePage>) -> Self {
        Self {
            made: None,
            making: None,
            error: None,
            removing: None,
            awaiting: None,
            expected: None,
            shown: None,
            upload: cx.focus_handle().tab_stop(true),
            remove: cx.focus_handle().tab_stop(true),
            retry: cx.focus_handle().tab_stop(true),
            colour: cx.focus_handle().tab_stop(true),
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

/// "The picture didn't upload. <why>"
fn with(lead: &str, why: &str) -> SharedString {
    if why.is_empty() {
        lead.to_owned().into()
    } else {
        format!("{lead} {why}").into()
    }
}

impl ProfilePage {
    /// A picture being made, uploaded or removed: the buttons ignore presses meanwhile (the
    /// kit's loading state; never disabled, so they keep focus).
    fn picture_busy(&self) -> bool {
        self.picture.making.is_some()
            || self.picture.removing.is_some()
            || matches!(self.model().upload, Some(PictureUpload::Going { .. }))
    }

    fn tell(&self, intent: Intent, cx: &mut Context<Self>) -> Outcome {
        self.session.update(cx, |s, cx| s.handle(intent, cx))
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
            let from = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            let Some(from) = from else {
                // Cancelled, or nothing chosen.
                let _ = page.update(cx, |page, cx| {
                    page.picture.making = None;
                    cx.notify();
                });
                return;
            };
            let made = cx.background_spawn(async move { make(&from) }).await;
            let _ = page.update(cx, |page, cx| page.picture_made(made, cx));
        }));
        cx.notify();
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
        match self.tell(Intent::Media(intent), cx) {
            Outcome::Refused(why) => self.picture.error = Some(why.message().to_owned().into()),
            _ => {
                self.picture.error = None;
                self.picture.made = Some(path);
                self.picture.awaiting = Some(self.model().avatar);
            }
        }
        cx.notify();
    }

    /// Remove picture: the one your profile has goes, and an upload given up on is dropped
    /// (Try again can't bring it back).
    fn remove_picture(&mut self, cx: &mut Context<Self>) {
        if self.picture_busy() {
            return;
        }
        self.picture.error = None;
        match self.model().upload.clone() {
            Some(PictureUpload::Failed { upload, .. }) => {
                self.tell(Intent::Media(MediaIntent::RemoveUpload { upload }), cx);
            }
            Some(PictureUpload::NotUsed { .. }) => {
                let of = PictureFor::Avatar;
                self.tell(Intent::Media(MediaIntent::ForgetUnusedPicture { of }), cx);
            }
            _ => {}
        }
        self.picture.made = None;
        self.picture.awaiting = None;
        self.picture.expected = None;
        if self.model().avatar.is_some() {
            let intent = IdentityIntent::UpdateProfile {
                patch: ProfilePatch::picture(None),
            };
            match self.tell(Intent::Identity(intent), cx) {
                Outcome::Sent(id) => self.picture.removing = Some(id),
                Outcome::Refused(why) => {
                    self.picture.error = Some(why.message().to_owned().into());
                }
                _ => {}
            }
        }
        cx.notify();
    }

    /// Try again: the upload given up on begins again, or the picture your profile wouldn't
    /// take is put to use again.
    fn retry_picture(&mut self, cx: &mut Context<Self>) {
        let intent = match self.model().upload.clone() {
            Some(PictureUpload::Failed { upload, .. }) => MediaIntent::RetryUpload { upload },
            Some(PictureUpload::NotUsed { .. }) => MediaIntent::UsePictureAgain {
                of: PictureFor::Avatar,
            },
            _ => return,
        };
        if self.picture.awaiting.is_none() {
            self.picture.awaiting = Some(self.model().avatar);
        }
        self.tell(Intent::Media(intent), cx);
        cx.notify();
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
                self.session
                    .update(cx, |s, cx| s.announce(words::PICTURE_REMOVED, false, cx));
            }
            Some(why) => self.picture.error = Some(why.to_owned().into()),
        }
        cx.notify();
    }

    /// Says "Picture saved." once your profile has the new picture (not when the upload ends),
    /// and asks for the server's picture's link whenever it changes.
    pub(super) fn follow_picture(&mut self, model: &ProfileModel, cx: &mut Context<Self>) {
        if self.picture.awaiting.is_some()
            && let Some(file) = model.putting
        {
            self.picture.expected = Some(file);
        }
        if let Some(before) = self.picture.awaiting
            && model.avatar.is_some()
            && model.avatar != before
            && model.avatar == self.picture.expected
        {
            self.picture.awaiting = None;
            self.picture.expected = None;
            let session = self.session.clone();
            cx.defer(move |cx| {
                session.update(cx, |s, cx| s.announce(words::PICTURE_SAVED, false, cx));
            });
        }
        // The server's copy can be read now: the one made here has done its part.
        if self.picture.awaiting.is_none() && model.avatar_ready {
            self.picture.made = None;
        }
        if model.avatar != self.picture.shown {
            self.picture.shown = model.avatar;
            if let Some(file) = model.avatar {
                let session = self.session.clone();
                cx.defer(move |cx| {
                    session.update(cx, |s, cx| {
                        s.handle(
                            Intent::Media(MediaIntent::ShowFiles { files: vec![file] }),
                            cx,
                        );
                    });
                });
            }
        }
    }

    /// Where the avatar's picture is: the file made here until your profile has it, else the
    /// server's copy.
    fn picture_source(&self, model: &ProfileModel, cx: &App) -> Option<MediaSource> {
        // The file made here while it goes, and until the server's copy can be read.
        if let Some(made) = self
            .picture
            .made
            .as_ref()
            .filter(|_| self.picture.awaiting.is_some() || !model.avatar_ready)
        {
            return Some(MediaSource::file(Arc::<Path>::from(made.as_path())));
        }
        // Read once its link is known (never waiting for one); failed, again once a new link
        // comes or the connection is back.
        let file = model.avatar.filter(|_| model.avatar_ready)?;
        let reader = self
            .session
            .read(cx)
            .file_reader(file, limits::PICTURE_SIZE_MAX)?;
        let revival = reader.revival();
        let source = MediaSource::fetch_stoppable(format!("avatar:{file}"), move |stop| {
            reader
                .read(stop)
                .map(Fetched::Encoded)
                .map_err(|why| why.to_string())
        });
        Some(source.retry_when(revival))
    }

    /// The picture the avatar draws now, if it draws one (tests).
    pub(crate) fn picture_now(&self, cx: &App) -> Option<MediaSource> {
        self.picture_source(self.model(), cx)
    }

    /// You, as the avatar shows you now: the name typed, the colour chosen, the picture.
    fn face(&self, model: &ProfileModel, cx: &Context<Self>) -> Person {
        let typed = self.typed_name(cx);
        let name = match typed.trim() {
            "" => model.username.clone(),
            name => name.to_owned(),
        };
        let me = model.me.map(|p| p.to_string()).unwrap_or_default();
        let person = Person::new(&me, name).you().coloured(self.colour_now());
        match self.picture_source(model, cx) {
            Some(source) => person.picture(source),
            None => person,
        }
    }

    /// The colour select: the app's own, then today's people hues.
    fn colour_select(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mut options = vec![option(words::default_colour(Hue::You.colour_name(&theme)))];
        options.extend(
            (0..Hue::PERSON_COLOURS)
                .filter_map(Hue::person_colour)
                .map(|h| option(h.colour_name(&theme))),
        );
        // A colour set on another device beyond today's hues (G39 widens them) shows as
        // Custom, and choosing it keeps it.
        let now = self.colour_now();
        let custom = now.filter(|c| *c >= Hue::PERSON_COLOURS);
        if custom.is_some() {
            options.push(option(words::CUSTOM_COLOUR));
        }
        let hues = Hue::PERSON_COLOURS as usize;
        let at = now.map_or(0, |c| (c as usize).min(hues) + 1);
        let me = cx.weak_entity();
        let choose = select("profile-colour", words::COLOUR, options)
            .value(Some(at))
            .focusable(&self.picture.colour)
            .on_change(move |i, _, cx| {
                let colour = match i.checked_sub(1) {
                    Some(c) if c >= hues => custom,
                    c => c.and_then(|c| u32::try_from(c).ok()),
                };
                let _ = me.update(cx, |page, cx| page.choose_colour(colour, cx));
            });
        form_field("profile-colour-field", words::COLOUR)
            .control(choose)
            .into_any_element()
    }

    /// The upload's state, or why the last file couldn't be used.
    fn picture_state(&self, model: &ProfileModel, cx: &mut Context<Self>) -> Option<AnyElement> {
        let retry = |id: &'static str, words: SharedString, cx: &mut Context<Self>| {
            inline_error(id, words)
                .focusable(&self.picture.retry)
                .on_retry(cx.listener(|page, _, _, cx| page.retry_picture(cx)))
                .into_any_element()
        };
        match &model.upload {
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
            Some(PictureUpload::Failed { why, .. }) => Some(retry(
                "profile-upload-failed",
                with(words::PICTURE_FAILED, why),
                cx,
            )),
            Some(PictureUpload::NotUsed { why }) => Some(retry(
                "profile-picture-not-used",
                with(words::PICTURE_NOT_USED, why),
                cx,
            )),
            None => self
                .picture
                .error
                .clone()
                .map(|why| inline_error("profile-picture-error", why).into_any_element()),
        }
    }

    pub(super) fn picture_section(
        &self,
        model: &ProfileModel,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let face = self.face(model, cx);
        let has = model.avatar.is_some() || self.picture.made.is_some();
        let going = matches!(model.upload, Some(PictureUpload::Going { .. }));
        let busy = self.picture_busy();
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
                .loading(busy)
                .on_click(cx.listener(|page, _, _, cx| page.remove_picture(cx)))
        });
        let now: SharedString = if has {
            words::PICTURE_SET.into()
        } else if self.colour_now().is_some_and(|c| c >= Hue::PERSON_COLOURS) {
            words::initials_on(words::A_CUSTOM_COLOUR).into()
        } else {
            words::initials_on(face.hue().colour_name(cx.theme())).into()
        };
        let colour = self.colour_select(cx);
        let state = self.picture_state(model, cx);
        let space = cx.theme().space;
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap(space.s2)
            .child(upload)
            .children(remove);
        section("profile-picture", words::PICTURE)
            .about(words::PICTURE_ABOUT)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(space.s4)
                    .child(avatar("profile-avatar", &face).avatar_size(AvatarSize::S96))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(space.s2)
                            .min_w_0()
                            .child(buttons)
                            .child(muted(now).readable("profile-picture-now"))
                            .child(muted(words::PICTURE_HINT).readable("profile-picture-hint")),
                    ),
            )
            .child(colour)
            .children(state)
            .into_any_element()
    }
}
