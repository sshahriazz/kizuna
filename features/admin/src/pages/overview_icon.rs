//! Overview's icon (the sample's: its initials on a colour, 64 px, with "Change"; slice 11.5's
//! picture): a preview of the icon as everyone will see it, the icon colour (a select of the
//! eight, named in the identity's words, and Default, the colour picked for it), and its
//! picture: Upload picture opens the file picker, the picture is made square on this device
//! (the kit's [`make_square`], off the main thread, into the app's cache folder) and uploaded,
//! its share shown as it goes, then put to use. "Picture set." is said once the workspace has
//! it; if the upload fails, or the server won't put it on the workspace, why, with Try again.
//! Remove picture takes it off, and focus goes to Upload picture. Busy buttons keep focus and
//! ignore presses (the kit's loading state); they are never disabled for it.
//!
//! The colour is saved with the other details (Save); the picture goes at once, as the engine
//! puts an uploaded picture to use.

use std::path::Path;

use gpui::{Context, PathPromptOptions, Window};
use kizuna_client_core::backend::WorkspaceChange;
use kizuna_client_core::backend::media::PictureFor;
use kizuna_client_engine::{DirectoryIntent, MediaIntent};
use kizuna_client_view::admin::overview::{OverviewModel, PictureUpload};
use kizuna_client_view::admin::overview_draft::OverviewDraft;
use kizuna_client_view::admin::words as w;
use kizuna_session::{Intent, Outcome};
use kizuna_ui_kit::avatar::{AvatarSize, Hue, Person};
use kizuna_ui_kit::badge::{TileSize, monogram};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::media::{MediaSource, SquareError, make_square, picture, pictures_folder};
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{inline_error, live_line, progress_bar};
use kizuna_ui_kit::theme::Tone;

use super::overview::{OverviewPage, Said};

/// Where the picture's changes say what failed: under the icon.
const ICON_PLACE: &str = "overview-icon";

/// The words for why a picture couldn't be made.
const fn square_words(why: &SquareError) -> &'static str {
    match why {
        SquareError::Unreadable => w::PICTURE_UNREADABLE,
        SquareError::TooSmall => w::PICTURE_TOO_SMALL,
        SquareError::NotWritten => w::PICTURE_NOT_MADE,
    }
}

impl OverviewPage {
    /// The icon's setting row: the preview, then the colour and the picture's buttons.
    pub(super) fn icon(
        &mut self,
        model: &OverviewModel,
        draft: &OverviewDraft,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.picture_landed(model);
        let locked = !model.may_edit.yes;
        let why = model.may_edit.why.unwrap_or(w::NOT_ALLOWED);
        let theme = cx.theme().clone();
        let id = self.workspace().to_string();
        let colour = self.chosen.colour.unwrap_or(model.icon_colour);
        let name = match draft.name.trim() {
            "" => model.name.clone(),
            typed => typed.to_owned(),
        };
        let face = Person::workspace(&id, name, colour);
        let hue = face.hue();
        let side = AvatarSize::S64.of(&theme);
        let shown = self.icon_picture(model, cx);
        let label = w::icon_label(
            face.initials(true),
            hue.colour_name(&theme),
            shown.is_some(),
        );
        let preview = match &shown {
            Some(source) => picture("overview-icon-preview", source, gpui::size(side, side))
                .rounded(theme.radius.md)
                .label(label)
                .into_any_element(),
            None => monogram(&face)
                .tile_size(TileSize::Avatar(AvatarSize::S64))
                .label("overview-icon-preview", label)
                .into_any_element(),
        };
        let mut colours = vec![option(w::DEFAULT_COLOUR).detail(Hue::of(&id).colour_name(&theme))];
        colours.extend(
            (0..Hue::ICON_COLOURS)
                .filter_map(Hue::icon_colour)
                .map(|h| option(h.colour_name(&theme))),
        );
        let me = cx.weak_entity();
        let choose = select("overview-icon-colour", w::ICON_COLOUR, colours)
            .value(Some(colour.map_or(0, |c| c as usize + 1)))
            .focusable(&self.focus.colour)
            .on_change(move |i, _, cx| {
                let _ = me.update(cx, |p, cx| {
                    p.chosen.colour = Some(i.checked_sub(1).and_then(|c| u32::try_from(c).ok()));
                    p.edited(cx);
                });
            })
            .disabled(locked);
        let going = matches!(model.picture, PictureUpload::Going { .. });
        let upload_label = if model.has_picture {
            w::CHANGE_PICTURE
        } else {
            w::UPLOAD_PICTURE
        };
        let upload = button("overview-upload-picture", upload_label)
            .icon(Icon::Photo)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.focus.upload)
            .loading(going)
            .disabled(locked)
            .on_click(cx.listener(|p, _, _, cx| p.pick_picture(cx)));
        let upload = if locked { upload.reason(why) } else { upload };
        let remove = model.has_picture.then(|| {
            let remove = button("overview-remove-picture", w::REMOVE_PICTURE)
                .variant(ButtonStyle::Secondary)
                .focusable(&self.focus.remove)
                .disabled(locked)
                .on_click(cx.listener(|p, _, window, cx| p.remove_picture(window, cx)));
            if locked { remove.reason(why) } else { remove }
        });
        let status = self.picture_status(model, cx);
        let controls = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(theme.space.s2)
            .child(choose)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(theme.space.s2)
                    .child(upload)
                    .children(remove),
            )
            .children(status);
        setting_row("overview-icon", w::ICON)
            .about(w::ICON_ABOUT)
            .group(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(theme.space.s4)
                    .child(div().flex_none().child(preview))
                    .child(div().flex_1().min_w_0().child(controls)),
            )
            .into_any_element()
    }

    /// The icon's picture: the square made on this device while it is the workspace's, else
    /// the workspace's own as the server has it (set on another device: G70); `None` without
    /// one. The initials show while it loads or if it can't be read (the kit's fallback).
    fn icon_picture(
        &mut self,
        model: &OverviewModel,
        cx: &mut Context<Self>,
    ) -> Option<MediaSource> {
        if !model.has_picture {
            self.icons.keep([]);
            return None;
        }
        // Made here: shown while it goes, and once in, while it is still the workspace's.
        let mine =
            self.setting_from.is_some() || (self.made_for.is_some() && self.made_for == model.icon);
        if let Some(path) = self.made.as_ref().filter(|_| mine) {
            return Some(MediaSource::file(path.as_path()));
        }
        let icon = model.icon?;
        self.icons.keep([icon]);
        self.icons.get(icon, &self.session, cx)
    }

    /// "Picture set." once the workspace has the picture sent (not before); nothing to wait
    /// for once it failed.
    fn picture_landed(&mut self, model: &OverviewModel) {
        let Some(before) = self.setting_from else {
            return;
        };
        match &model.picture {
            PictureUpload::Idle if model.icon.is_some() && model.icon != before => {
                self.setting_from = None;
                self.made_for = model.icon;
                self.said = Some(Said::Done(w::PICTURE_SET.into()));
            }
            PictureUpload::Failed { .. } | PictureUpload::NotUsed { .. } => {
                self.setting_from = None;
            }
            _ => {}
        }
    }

    /// What the picture's part says: how much is uploaded, why it failed or wasn't used (with
    /// Try again), or what was done ("Picture set.").
    fn picture_status(&self, model: &OverviewModel, cx: &mut Context<Self>) -> Option<AnyElement> {
        let retry = |id: &'static str, words: String, intent: Intent, cx: &mut Context<Self>| {
            inline_error(id, words)
                .focusable(&self.focus.retry_picture)
                .on_retry(cx.listener(move |p, _, _, cx| {
                    let intent = intent.clone();
                    let _ = p.session.update(cx, |s, cx| s.handle(intent, cx));
                }))
                .into_any_element()
        };
        let with = |lead: &str, why: &str| {
            if why.is_empty() {
                lead.to_owned()
            } else {
                format!("{lead} {why}")
            }
        };
        match &model.picture {
            PictureUpload::Going { percent, .. } => Some(
                progress_bar(
                    "overview-picture-going",
                    w::PICTURE_UPLOADING,
                    f32::from(*percent) / 100.0,
                )
                .into_any_element(),
            ),
            PictureUpload::Failed { upload, why } => Some(retry(
                "overview-picture-failed",
                with(w::PICTURE_FAILED, why),
                Intent::Media(MediaIntent::RetryUpload { upload: *upload }),
                cx,
            )),
            PictureUpload::NotUsed { why } => Some(retry(
                "overview-picture-not-used",
                with(w::PICTURE_NOT_USED, why),
                Intent::Media(MediaIntent::UsePictureAgain {
                    of: PictureFor::Icon(self.workspace()),
                }),
                cx,
            )),
            PictureUpload::Idle => match self.said.clone() {
                Some(Said::Done(words)) if self.pending.is_none() => Some(
                    live_line("overview-picture-said", Tone::Success, words).into_any_element(),
                ),
                Some(Said::Wrong(words)) => {
                    Some(inline_error("overview-picture-wrong", words).into_any_element())
                }
                _ => self.changes.error_at(ICON_PLACE, "overview-icon-failed"),
            },
        }
    }

    /// Upload picture: the file picker, then the picture made square and uploaded.
    fn pick_picture(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(w::CHOOSE_PICTURE.into()),
        });
        cx.spawn(async move |page, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(from) = paths.into_iter().next() else {
                return;
            };
            let made = cx
                .background_executor()
                .spawn(async move { make_square(&from, &pictures_folder()) })
                .await;
            let _ = page.update(cx, |page, cx| page.use_picture(made, cx));
        })
        .detach();
    }

    /// The square picture made (or why not): uploaded, to be put to use once in.
    pub(super) fn use_picture(
        &mut self,
        made: Result<kizuna_ui_kit::media::Square, SquareError>,
        cx: &mut Context<Self>,
    ) {
        self.said = None;
        let square = match made {
            Ok(square) => square,
            Err(why) => {
                self.said = Some(Said::Wrong(square_words(&why).into()));
                cx.notify();
                return;
            }
        };
        let intent = Intent::Media(MediaIntent::SetPicture {
            of: PictureFor::Icon(self.workspace()),
            source: square.path.to_string_lossy().into_owned(),
            size_bytes: square.size_bytes,
        });
        match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            Outcome::Refused(why) => {
                self.said = Some(Said::Wrong(why.message().to_owned().into()));
                forget(&square.path);
            }
            _ => {
                if let Some(before) = self.made.replace(square.path) {
                    forget(&before);
                }
                // Said once the workspace has it.
                self.setting_from = Some(self.feed.model().icon);
            }
        }
        cx.notify();
    }

    /// Remove picture: the icon goes back to its initials on its colour (a picture still on
    /// its way stops), and focus goes to Upload picture, as Remove goes.
    fn remove_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let PictureUpload::Going { upload, .. } | PictureUpload::Failed { upload, .. } =
            self.feed.model().picture
        {
            let intent = Intent::Media(MediaIntent::RemoveUpload { upload });
            let _ = self.session.update(cx, |s, cx| s.handle(intent, cx));
        }
        self.setting_from = None;
        self.focus.upload.focus(window, cx);
        let change = WorkspaceChange::icon(self.workspace(), None);
        let intent = Intent::Directory(DirectoryIntent::UpdateWorkspace { change });
        if let Some(before) = self.made.take() {
            forget(&before);
        }
        self.send_part(ICON_PLACE, intent, w::PICTURE_REMOVED.into(), cx);
    }
}

/// Deletes a picture made here that is no longer needed (one an upload still streams from is
/// left to the cache folder's sweep).
pub(super) fn forget(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::media::limits;
    use kizuna_ui_kit::media::{PICTURE_SIDE_MAX, PICTURE_SIDE_MIN, PICTURE_SIZE_MAX};

    #[test]
    fn the_kits_picture_limits_are_the_contracts() {
        assert_eq!(PICTURE_SIDE_MAX, limits::PICTURE_SIDE_MAX);
        assert_eq!(PICTURE_SIDE_MIN, limits::PICTURE_SIDE_MIN);
        assert_eq!(PICTURE_SIZE_MAX, limits::PICTURE_SIZE_MAX);
    }
}
