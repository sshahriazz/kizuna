//! A message's attachments (docs/04 §9.6 "Attachments"): the image grid and the file cards,
//! between the body and the link cards, from the model's [`AttachmentView`]s.
//!
//! - **Pictures.** One sent from this device is read from where it was sent; one on the server
//!   is read off the UI thread by the session's [`FileReader`] (it waits for the file's
//!   download link), and the row tells the engine it shows those files
//!   ([`MediaIntent::ShowFiles`]) so the links are asked for. A BlurHash stands in while one
//!   loads; a GIF or WebP read whole plays. "Try again" on a picture that failed asks for a new
//!   link ([`MediaIntent::DownloadFailed`]) first.
//! - **Downloads.** Download saves the file to the Downloads folder
//!   ([`MediaIntent::SaveFile`]); its `x` stops it ([`MediaIntent::ForgetSave`]); once saved,
//!   the file opens with its app, and "Show in Finder" shows it in its folder.
//! - **Video and audio** are cards with a disabled Play saying playing here is coming soon
//!   (owner D4: the server can't stream them yet); their Download works.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, IntoElement as _, ParentElement as _, SharedString, Styled as _,
    Window, div,
};
use kizuna_client_view::channel::attachments::words;
use kizuna_client_view::channel::{AttachmentPicture, AttachmentView, PictureFrom, SaveView};
use kizuna_session::{AttachmentId, Intent, MediaIntent};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::media::{
    Fetched, GridImage, MediaSource, OnSave, SaveAct, SaveLook, SaveWords, blurhash, file_card,
    image_grid,
};
use kizuna_ui_kit::message::OnPress;

use super::Acts;
use super::cache::PreparedMessage;

/// The attachments of message `m` (none: nothing drawn).
pub fn draw(
    m: &PreparedMessage,
    _acts: &Acts,
    _window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let files = &m.row.attachments;
    if files.is_empty() {
        return None;
    }
    show_files(files, cx);
    let images: Vec<GridImage> = files
        .iter()
        .filter(|a| a.in_grid())
        .filter_map(|a| grid_image(a, cx))
        .collect();
    let cards = files
        .iter()
        .filter(|a| !a.in_grid())
        .enumerate()
        .map(|(i, a)| card(i, a, cx));
    let s = &cx.theme().space;
    let grid = (!images.is_empty())
        .then(|| image_grid(ElementId::Name("images".into()), images).into_any_element());
    Some(
        div()
            .flex()
            .flex_col()
            .gap(s.s2)
            .mt(s.s1_5)
            .min_w_0()
            .children(grid)
            .children(cards)
            .into_any_element(),
    )
}

/// The engine is told the row shows its files on the server, once this frame is done, so
/// their links are asked for (nothing when they are known).
fn show_files(files: &[AttachmentView], cx: &mut App) {
    let shown: Vec<AttachmentId> = files
        .iter()
        .filter_map(|a| match a.picture.as_ref().map(|p| &p.from) {
            Some(PictureFrom::Server { file, .. }) => Some(*file),
            _ => None,
        })
        .collect();
    if shown.is_empty() {
        return;
    }
    cx.defer(move |cx| tell(Intent::Media(MediaIntent::ShowFiles { files: shown }), cx));
}

/// Hands the engine `intent`, if there is a session.
fn tell(intent: Intent, cx: &mut App) {
    if let Some(session) = kizuna_session::session(cx) {
        session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }
}

/// Where `picture`'s bytes are, as the kit's picture cache reads them.
fn source(picture: &AttachmentPicture, cx: &App) -> MediaSource {
    let source = match &picture.from {
        PictureFrom::Local(path) => MediaSource::file(Arc::<Path>::from(Path::new(path))),
        PictureFrom::Server { file, max } => {
            let reader = kizuna_session::session(cx)
                .and_then(|session| session.read(cx).file_reader(*file, *max));
            MediaSource::fetch(format!("attachment:{file}:{max}"), move || {
                let reader = reader.as_ref().ok_or("no server to read the file from")?;
                reader
                    .read()
                    .map(Fetched::Encoded)
                    .map_err(|why| why.to_string())
            })
        }
    };
    if picture.animated {
        source.animated()
    } else {
        source
    }
}

/// How `save` is drawn.
fn look(save: &SaveView) -> SaveLook {
    match save {
        SaveView::None => SaveLook::Idle,
        SaveView::Saving {
            permille, detail, ..
        } => SaveLook::Saving {
            fraction: f32::from(*permille) / 1000.0,
            detail: detail.clone().into(),
        },
        SaveView::Saved { .. } => SaveLook::Saved {
            detail: SharedString::new_static(words::SAVED),
        },
        SaveView::Failed { why, retry } => SaveLook::Failed {
            why: why.clone().into(),
            retry: *retry,
        },
    }
}

/// The words of `a`'s controls.
fn save_words(a: &AttachmentView) -> SaveWords {
    SaveWords {
        download: a.download_label.clone().into(),
        stop: words::stop(&a.name).into(),
        progress: match &a.save {
            SaveView::Saving { label, .. } => label.clone().into(),
            _ => words::downloading(&a.name).into(),
        },
        open: a.open_label.clone().into(),
        reveal: SharedString::new_static(words::REVEAL),
        try_again: SharedString::new_static(words::TRY_AGAIN),
    }
}

/// What `a`'s controls do.
fn on_save(a: &AttachmentView) -> OnSave {
    let (file, filename, size_bytes) = (a.file, a.filename.clone(), a.size_bytes);
    let saved = match &a.save {
        SaveView::Saved { path } => Some(path.clone()),
        _ => None,
    };
    Rc::new(move |act, _window, cx| match act {
        SaveAct::Download => tell(
            Intent::Media(MediaIntent::SaveFile {
                file,
                filename: filename.clone(),
                size_bytes,
            }),
            cx,
        ),
        SaveAct::Stop => tell(Intent::Media(MediaIntent::ForgetSave { file }), cx),
        SaveAct::Open => {
            if let Some(path) = &saved {
                cx.open_with_system(Path::new(path));
            }
        }
        SaveAct::Reveal => {
            if let Some(path) = &saved {
                cx.reveal_path(Path::new(path));
            }
        }
    })
}

/// `a` as an image in the grid.
fn grid_image(a: &AttachmentView, cx: &App) -> Option<GridImage> {
    let picture = a.picture.as_ref()?;
    let file = match &picture.from {
        PictureFrom::Server { file, .. } => Some(*file),
        PictureFrom::Local(_) => None,
    };
    let on_retry = file.map(|file| -> OnPress {
        Rc::new(move |_, cx| {
            tell(Intent::Media(MediaIntent::DownloadFailed { file }), cx);
            tell(
                Intent::Media(MediaIntent::ShowFiles { files: vec![file] }),
                cx,
            );
        })
    });
    Some(GridImage {
        source: source(picture, cx),
        stand_in: blurhash::stand_in(&picture.blurhash),
        waiting: !picture.ready,
        width: picture.width,
        height: picture.height,
        label: a.a11y_label.clone().into(),
        look: look(&a.save),
        words: save_words(a),
        on_save: on_save(a),
        on_retry,
    })
}

/// `a` as a file card, the `i`th.
fn card(i: usize, a: &AttachmentView, cx: &App) -> AnyElement {
    let id = ElementId::NamedInteger("file".into(), i as u64);
    let mut card = file_card(id, a.name.clone(), a.details.clone())
        .save(look(&a.save), save_words(a), on_save(a))
        .a11y_label(a.a11y_label.clone());
    if let Some(picture) = &a.picture {
        card = card.poster(
            source(picture, cx),
            blurhash::stand_in(&picture.blurhash),
            !picture.ready,
        );
    }
    if let Some(reason) = a.playback_soon {
        card = card.play_soon(words::PLAY, reason);
    }
    card.into_any_element()
}
