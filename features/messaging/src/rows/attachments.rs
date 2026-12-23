//! A message's attachments (docs/04 §9.6 "Attachments"): the kit's attachments block (the
//! image grid, then the file cards) between the body and the link cards, from the model's
//! [`AttachmentView`]s. [`block`] draws any message's files, so threads, pins and search show
//! them the same way.
//!
//! - **Pictures.** One sent from this device is read from where it was sent, and from the
//!   server if it was moved or deleted since; one on the server is read off the UI thread by
//!   the session's [`FileReader`] once its link is known (the channel's sync step asks for the
//!   links as rows are built, never as they are drawn). A reader stops when its picture has
//!   gone from view. A BlurHash stands in while one loads; a GIF or WebP read whole plays.
//!   "Try again" on a picture that failed asks for a new link
//!   ([`MediaIntent::DownloadFailed`]) first.
//! - **Downloads.** Download saves the file ([`MediaIntent::SaveFile`]); its `x` stops it
//!   ([`MediaIntent::ForgetSave`]); once saved, the file opens with its app, and "Show in
//!   Finder" shows it in its folder. A kind that could run something (an app, an installer, a
//!   script, an archive) is shown in its folder instead of opened. Images and cards alike say
//!   where a file went, or why it failed, with Try again.
//! - **Preview** (where the system has a previewer: Quick Look on macOS) shows the file
//!   ([`preview`]); elsewhere nothing is drawn for it.
//! - **Video and audio** are cards with a disabled Play saying playing here is coming soon
//!   (owner D4: the server can't stream them yet); their Download works.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gpui::{AnyElement, App, ElementId, EntityId, IntoElement as _, SharedString, Window};
use kizuna_client_view::channel::attachments::words;
use kizuna_client_view::channel::{
    AttachmentPicture, AttachmentView, PictureFrom, PreviewView, SaveView,
};
use kizuna_session::{FileReader, Intent, MediaIntent, PreviewFile};
use kizuna_ui_kit::media::{
    Fetched, FileCard, FilePreview, GridImage, MediaSource, OnSave, PreviewLook, SaveAct, SaveLook,
    SaveWords, attachments, blurhash, file_card, read_capped,
};
use kizuna_ui_kit::message::OnPress;

use super::Acts;
use super::cache::PreparedMessage;

/// The attachments of message `m` (none: nothing drawn).
pub fn draw(
    m: &PreparedMessage,
    acts: &Acts,
    _window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    block(
        ElementId::Name("attachments".into()),
        &m.row.attachments,
        acts.screen(),
        cx,
    )
}

/// The kit's attachments block for `files` on `screen`, element `id` (none: nothing drawn).
pub fn block(
    id: ElementId,
    files: &[AttachmentView],
    screen: EntityId,
    cx: &App,
) -> Option<AnyElement> {
    if files.is_empty() {
        return None;
    }
    let images: Vec<GridImage> = files
        .iter()
        .filter(|a| a.in_grid())
        .filter_map(|a| grid_image(a, screen, cx))
        .collect();
    let cards: Vec<FileCard> = files
        .iter()
        .filter(|a| !a.in_grid())
        .enumerate()
        .map(|(i, a)| card(i, a, screen, cx))
        .collect();
    Some(attachments(id, images, cards).into_any_element())
}

/// `a`'s Preview; none without a server to fetch from, or somewhere to keep it (the kit draws
/// none either where the system has no previewer).
fn preview(a: &AttachmentView, screen: EntityId, cx: &App) -> Option<FilePreview> {
    kizuna_session::session(cx).filter(|s| s.read(cx).can_preview())?;
    let file = PreviewFile {
        file: a.file,
        name: a.name.clone(),
        filename: a.filename.clone(),
        size_bytes: a.size_bytes,
        screen,
    };
    Some(FilePreview {
        look: match a.preview {
            PreviewView::None => PreviewLook::Idle,
            PreviewView::Coming { permille } => PreviewLook::Fetching {
                fraction: f32::from(permille) / 1000.0,
            },
            PreviewView::Failed { why, retry } => PreviewLook::Failed {
                why: SharedString::new_static(why),
                retry,
            },
        },
        label: words::preview(&a.name).into(),
        stop: words::stop_preview(&a.name).into(),
        progress: words::previewing(&a.name).into(),
        on_preview: Rc::new(move |target, _, cx| {
            if let Some(session) = kizuna_session::session(cx) {
                session.update(cx, |s, cx| s.preview(file.clone(), target, cx));
            }
        }),
    })
}

/// Hands the engine `intent`, if there is a session.
fn tell(intent: Intent, cx: &mut App) {
    if let Some(session) = kizuna_session::session(cx) {
        session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }
}

/// A reader of the server's copy `from`, if it is one and there is a server.
fn reader(from: Option<&PictureFrom>, cx: &App) -> Option<FileReader> {
    let Some(PictureFrom::Server { file, max }) = from else {
        return None;
    };
    kizuna_session::session(cx).and_then(|session| session.read(cx).file_reader(*file, *max))
}

/// Where `picture`'s bytes are, as the kit's picture cache reads them.
fn source(picture: &AttachmentPicture, cx: &App) -> MediaSource {
    let (source, revival) = match &picture.from {
        PictureFrom::Local(path) => {
            let path = Arc::<Path>::from(Path::new(path));
            // Moved or deleted since it was sent: the server's copy.
            let server = reader(picture.fallback.as_ref(), cx);
            let revival = server.as_ref().map(FileReader::revival);
            let key = format!("file:{}", path.to_string_lossy());
            let source = MediaSource::fetch_stoppable(key, move |stop| match read_capped(&path) {
                Ok(bytes) => Ok(Fetched::Encoded(bytes)),
                Err(gone) => read(server.as_ref(), stop).map_err(|_| gone),
            });
            (source, revival)
        }
        PictureFrom::Server { file, max } => {
            let server = reader(Some(&picture.from), cx);
            let revival = server.as_ref().map(FileReader::revival);
            let source =
                MediaSource::fetch_stoppable(format!("attachment:{file}:{max}"), move |stop| {
                    read(server.as_ref(), stop)
                });
            (source, revival)
        }
    };
    // Failed, it loads again once a new link comes or the connection is back.
    let source = match revival {
        Some(revival) => source.retry_when(revival),
        None => source,
    };
    if picture.animated {
        source.animated()
    } else {
        source
    }
}

/// The bytes `reader` reads (blocking, off the UI thread), until `stop`.
fn read(reader: Option<&FileReader>, stop: &AtomicBool) -> Result<Fetched, String> {
    let reader = reader.ok_or("no server to read the file from")?;
    reader
        .read(stop)
        .map(Fetched::Encoded)
        .map_err(|why| why.to_string())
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
        SaveView::Saved { place, .. } => SaveLook::Saved {
            detail: place.clone().into(),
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
        SaveView::Saved {
            path, reveal_only, ..
        } => Some((path.clone(), *reveal_only)),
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
        // A kind that could run something is shown in its folder, never run from here.
        SaveAct::Open => match &saved {
            Some((path, true)) => cx.reveal_path(Path::new(path)),
            Some((path, false)) => cx.open_with_system(Path::new(path)),
            None => {}
        },
        SaveAct::Reveal => {
            if let Some((path, _)) = &saved {
                cx.reveal_path(Path::new(path));
            }
        }
    })
}

/// "Try again" on `picture`: a server copy's link is asked for anew first.
fn on_retry(picture: &AttachmentPicture) -> Option<OnPress> {
    let file = match (&picture.from, &picture.fallback) {
        (PictureFrom::Server { file, .. }, _) | (_, Some(PictureFrom::Server { file, .. })) => {
            *file
        }
        _ => return None,
    };
    Some(Rc::new(move |_, cx| {
        tell(Intent::Media(MediaIntent::DownloadFailed { file }), cx);
        tell(
            Intent::Media(MediaIntent::ShowFiles { files: vec![file] }),
            cx,
        );
    }))
}

/// `a` as an image in the grid.
fn grid_image(a: &AttachmentView, screen: EntityId, cx: &App) -> Option<GridImage> {
    let picture = a.picture.as_ref()?;
    Some(GridImage {
        source: source(picture, cx),
        stand_in: blurhash::stand_in(&picture.blurhash),
        waiting: !picture.ready,
        width: picture.width,
        height: picture.height,
        name: a.name.clone().into(),
        label: a.a11y_label.clone().into(),
        look: look(&a.save),
        words: save_words(a),
        on_save: on_save(a),
        on_retry: on_retry(picture),
        preview: preview(a, screen, cx),
    })
}

/// `a` as a file card, the `i`th.
fn card(i: usize, a: &AttachmentView, screen: EntityId, cx: &App) -> FileCard {
    let id = ElementId::NamedInteger("file".into(), i as u64);
    let mut card = file_card(id, a.name.clone(), a.details.clone())
        .save(look(&a.save), save_words(a), on_save(a))
        .preview(preview(a, screen, cx))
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
    card
}
