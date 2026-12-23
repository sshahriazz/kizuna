use kizuna_client_core::backend::media::{FilePreview, FileState, UploadTicket, upload_path};
use kizuna_client_core::backend::{Id, MediaReply, Moment, Reply};
use kizuna_client_store::UploadFor;

use super::*;

fn id<T>(n: u8) -> Id<T> {
    Id::from_bytes([n; 16])
}

fn file(n: u8, name: &str, content_type: &str, size: u64) -> MediaFile {
    MediaFile {
        id: id(n),
        channel: Some(id(1)),
        state: FileState::Ready,
        filename: name.into(),
        content_type: content_type.into(),
        size_bytes: size,
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    }
}

fn previewed(mut f: MediaFile, (w, h): (u32, u32)) -> MediaFile {
    f.preview = Some(FilePreview {
        id: id(99),
        content_type: "image/jpeg".into(),
        width: w,
        height: h,
    });
    f
}

/// `f` sent from `source` on this device this run.
fn sent_from(f: &MediaFile, source: &str) -> Uploads {
    let mut u = Uploads::default();
    let up = u.add(
        UploadFor::File(id(1)),
        source.into(),
        f.filename.clone(),
        f.size_bytes,
    );
    u.asked(up, 1);
    let ticket = UploadTicket {
        file: f.id,
        path: upload_path(f.id),
        token: "t".into(),
        expires_at_ms: 1,
    };
    let begun = Ok(Reply::Media(MediaReply::UploadBegun(ticket)));
    u.replied(1, &begun, Moment::from_millis(0));
    u.finished(up, Ok(f.clone()), Moment::from_millis(1));
    u.sent(&[f.id]);
    u
}

fn one(f: &MediaFile, uploads: &Uploads, saves: &FileSaves) -> AttachmentView {
    let downloads = Downloads::default();
    let stores = Stores {
        uploads,
        downloads: &downloads,
        saves,
    };
    views(std::slice::from_ref(f), stores).remove(0)
}

#[test]
fn kinds_come_from_the_sniffed_type_then_the_name() {
    assert_eq!(
        kind_of(&file(2, "a.bin", "image/png", 1)),
        AttachmentKind::Image
    );
    assert_eq!(
        kind_of(&file(2, "a.png", "video/mp4", 1)),
        AttachmentKind::Video
    );
    assert_eq!(
        kind_of(&file(2, "a", "audio/mpeg", 1)),
        AttachmentKind::Audio
    );
    assert_eq!(
        kind_of(&file(2, "a.pdf", "application/pdf", 1)),
        AttachmentKind::File
    );
    assert_eq!(kind_of(&file(2, "clip.MOV", "", 1)), AttachmentKind::Video);
    assert_eq!(kind_of(&file(2, "notes", "", 1)), AttachmentKind::File);
}

#[test]
fn an_image_shows_its_preview_at_its_upright_shape() {
    let mut photo = previewed(file(2, "cat.jpg", "image/jpeg", 20_000_000), (480, 640));
    (photo.width, photo.height) = (4032, 3024);
    let v = one(&photo, &Uploads::default(), &FileSaves::default());
    assert_eq!(v.kind, AttachmentKind::Image);
    assert!(v.in_grid());
    let p = v.picture.expect("a picture");
    assert_eq!((p.width, p.height), (480, 640), "the preview is upright");
    assert_eq!(
        p.from,
        PictureFrom::Server {
            file: id(99),
            max: limits::PREVIEW_SIZE_MAX
        }
    );
    assert!(!p.animated);
    assert_eq!(v.details, "JPG · 20.0 MB");
    assert_eq!(
        v.a11y_label, "Image cat.jpg, 3024 by 4032",
        "v1's words, upright"
    );
    assert_eq!(v.download_label, "Download cat.jpg");
}

#[test]
fn small_animated_images_are_read_whole_and_big_ones_need_a_preview() {
    let mut gif = file(2, "party.gif", "image/gif", 2_000_000);
    (gif.width, gif.height) = (320, 240);
    let p = one(&gif, &Uploads::default(), &FileSaves::default())
        .picture
        .expect("whole");
    assert_eq!(
        p.from,
        PictureFrom::Server {
            file: id(2),
            max: 2_000_000
        }
    );
    assert!(p.animated);
    let huge = file(3, "huge.png", "image/png", WHOLE_MAX + 1);
    let v = one(&huge, &Uploads::default(), &FileSaves::default());
    assert!(v.picture.is_none() && !v.in_grid(), "a card instead");
    let heic = file(4, "a.heic", "image/heic", 10);
    assert!(
        one(&heic, &Uploads::default(), &FileSaves::default())
            .picture
            .is_none(),
        "not a kind the app decodes"
    );
}

#[test]
fn your_own_files_show_from_this_device() {
    let photo = file(2, "cat.png", "image/png", 2_000);
    let uploads = sent_from(&photo, "/Users/me/cat.png");
    let p = one(&photo, &uploads, &FileSaves::default())
        .picture
        .expect("local");
    assert_eq!(p.from, PictureFrom::Local("/Users/me/cat.png".into()));
    assert_eq!(
        p.fallback,
        Some(PictureFrom::Server {
            file: id(2),
            max: 2_000
        }),
        "moved or deleted since: read from the server"
    );
    assert_eq!(
        (p.width, p.height),
        (1, 1),
        "a square while its shape is unknown"
    );
}

#[test]
fn videos_and_audio_are_cards_with_their_length_and_playing_coming_soon() {
    let mut clip = previewed(file(2, "clip.mp4", "video/mp4", 12_400_000), (640, 360));
    clip.duration_ms = 83_000;
    let v = one(&clip, &Uploads::default(), &FileSaves::default());
    assert!(!v.in_grid());
    assert_eq!(v.details, "MP4 · 12.4 MB · 1:23");
    assert_eq!(v.playback_soon, Some(words::VIDEO_SOON));
    assert!(v.picture.is_some(), "its poster");
    let mut song = file(3, "", "audio/mpeg", 4_000_000);
    song.duration_ms = 3_723_000;
    let v = one(&song, &Uploads::default(), &FileSaves::default());
    assert_eq!(v.name, words::NAMELESS);
    assert_eq!(v.details, "4.0 MB · 1:02:03");
    assert_eq!(v.playback_soon, Some(words::AUDIO_SOON));
    assert!(v.picture.is_none());
}

#[test]
fn a_preview_shows_how_it_stands() {
    let pdf = file(2, "report.pdf", "application/pdf", 4_800_000);
    let mut saves = FileSaves::default();
    let mut at = |step| {
        saves.set_preview(pdf.id, step);
        one(&pdf, &Uploads::default(), &saves).preview
    };
    assert_eq!(at(None), PreviewView::None);
    assert_eq!(
        at(Some(PreviewStep::Coming { got: 1_200_000 })),
        PreviewView::Coming { permille: 250 }
    );
    assert_eq!(
        at(Some(PreviewStep::Failed(SaveFailure::Unreachable))),
        PreviewView::Failed {
            why: "Couldn't get a preview.",
            retry: true
        }
    );
    assert_eq!(
        at(Some(PreviewStep::Failed(SaveFailure::Unavailable))),
        PreviewView::Failed {
            why: words::UNAVAILABLE,
            retry: false
        }
    );
}

#[test]
fn a_download_shows_how_it_stands() {
    let pdf = file(2, "report.pdf", "application/pdf", 4_800_000);
    let mut saves = FileSaves::default();
    let none = || FileSaves::default();
    assert_eq!(one(&pdf, &Uploads::default(), &none()).save, SaveView::None);
    saves.add(pdf.id, pdf.filename.clone(), pdf.size_bytes);
    saves.started(pdf.id);
    saves.progress(pdf.id, 1_200_000);
    let v = one(&pdf, &Uploads::default(), &saves);
    assert_eq!(
        v.save,
        SaveView::Saving {
            permille: 250,
            detail: "1.2 of 4.8 MB".into(),
            label: "Downloading report.pdf".into()
        }
    );
    assert_eq!(
        v.a11y_label,
        "File report.pdf, PDF · 4.8 MB, downloading, 1.2 of 4.8 MB"
    );
    saves.finished(pdf.id, Ok("/Users/me/Downloads/report.pdf".into()));
    let v = one(&pdf, &Uploads::default(), &saves);
    assert_eq!(
        v.save,
        SaveView::Saved {
            path: "/Users/me/Downloads/report.pdf".into(),
            place: "Saved to Downloads".into(),
            reveal_only: false,
        }
    );
    assert!(v.a11y_label.ends_with(", saved to downloads"));
    // No Downloads folder: it went to the home folder, and says so.
    saves.add(pdf.id, pdf.filename.clone(), pdf.size_bytes);
    saves.started(pdf.id);
    saves.finished(pdf.id, Ok("/Users/me/report.pdf".into()));
    let v = one(&pdf, &Uploads::default(), &saves);
    assert!(matches!(v.save, SaveView::Saved { ref place, .. } if place == "Saved to me"));
    saves.add(pdf.id, pdf.filename.clone(), pdf.size_bytes);
    saves.refused(pdf.id);
    assert_eq!(
        one(&pdf, &Uploads::default(), &saves).save,
        SaveView::Failed {
            why: words::UNAVAILABLE.into(),
            retry: false
        }
    );
}

#[test]
fn words_for_lengths_and_counts() {
    assert_eq!(words::duration(42_000), "0:42");
    assert_eq!(words::duration(725_000), "12:05");
    assert_eq!(words::duration(3_723_000), "1:02:03");
    assert_eq!(words::count_spoken(1, 0), "1 image");
    assert_eq!(words::count_spoken(2, 1), "2 images, 1 file");
    assert_eq!(words::count_spoken(0, 3), "3 files");
    assert_eq!(words::count_spoken(0, 0), "");
    let files = views(
        &[
            previewed(file(2, "a.jpg", "image/jpeg", 9_000_000), (64, 64)),
            file(3, "b.pdf", "application/pdf", 1),
        ],
        Stores {
            uploads: &Uploads::default(),
            downloads: &Downloads::default(),
            saves: &FileSaves::default(),
        },
    );
    assert_eq!(spoken(&files), "1 image, 1 file");
}

#[test]
fn a_server_picture_waits_for_its_link_a_local_one_does_not() {
    use kizuna_client_core::backend::media::{DownloadLink, DownloadLinks};
    let photo = previewed(file(2, "a.jpg", "image/jpeg", 9_000_000), (64, 48));
    let saves = FileSaves::default();
    let waiting = one(&photo, &Uploads::default(), &saves);
    assert!(!waiting.picture.as_ref().is_some_and(|p| p.ready));
    let mut downloads = Downloads::default();
    downloads.asked(7, vec![id(99)], Moment::from_millis(0));
    let links = DownloadLinks {
        links: vec![DownloadLink {
            file: id(99),
            path: "/v1/media/files/p?token=t".into(),
            expires_at_ms: 1,
        }],
        refused: Vec::new(),
    };
    downloads.replied(7, &Ok(Reply::Media(MediaReply::DownloadLinks(links))));
    let stores = Stores {
        uploads: &Uploads::default(),
        downloads: &downloads,
        saves: &saves,
    };
    let linked = views(std::slice::from_ref(&photo), stores).remove(0);
    assert!(linked.picture.is_some_and(|p| p.ready));
    // The signature follows the link.
    let sig = |stores: Stores<'_>| {
        let mut h = std::hash::DefaultHasher::new();
        sign(std::slice::from_ref(&photo), stores, &mut h);
        h.finish()
    };
    let before = Downloads::default();
    let unlinked = Stores {
        downloads: &before,
        ..stores
    };
    assert_ne!(sig(stores), sig(unlinked));
    let mine = file(3, "b.png", "image/png", 10);
    let local = one(&mine, &sent_from(&mine, "/tmp/b.png"), &saves);
    assert!(local.picture.is_some_and(|p| p.ready));
}

#[test]
fn only_server_pictures_without_a_link_are_asked_for() {
    let waiting = previewed(file(2, "a.jpg", "image/jpeg", 9_000_000), (64, 48));
    let pdf = file(3, "b.pdf", "application/pdf", 1);
    let mine = file(4, "c.png", "image/png", 10);
    let uploads = sent_from(&mine, "/tmp/c.png");
    let files = views(
        &[waiting, pdf, mine],
        Stores {
            uploads: &uploads,
            downloads: &Downloads::default(),
            saves: &FileSaves::default(),
        },
    );
    assert_eq!(to_link(&files), vec![id(99)], "the preview, nothing else");
}

#[test]
fn names_that_hide_or_run_something_are_shown_safely() {
    let tricky = file(2, "invoice\u{202E}fdp.exe", "application/octet-stream", 10);
    let v = one(&tricky, &Uploads::default(), &FileSaves::default());
    assert_eq!(v.name, "invoicefdp.exe");
    assert!(v.open_label.starts_with("Show invoicefdp.exe in "));
    let mut saves = FileSaves::default();
    saves.add(tricky.id, tricky.filename.clone(), tricky.size_bytes);
    saves.started(tricky.id);
    saves.finished(tricky.id, Ok("/Users/me/Downloads/invoicefdp.exe".into()));
    let v = one(&tricky, &Uploads::default(), &saves);
    assert!(matches!(
        v.save,
        SaveView::Saved {
            reveal_only: true,
            ..
        }
    ));
    let pdf = file(3, "report.pdf", "application/pdf", 10);
    let v = one(&pdf, &Uploads::default(), &FileSaves::default());
    assert_eq!(v.open_label, "Open report.pdf");
    // Saved under a risky name (the host changed it): its saved path decides too.
    let mut saves = FileSaves::default();
    saves.add(pdf.id, pdf.filename.clone(), pdf.size_bytes);
    saves.started(pdf.id);
    saves.finished(pdf.id, Ok("/Users/me/Downloads/report.command".into()));
    let v = one(&pdf, &Uploads::default(), &saves);
    assert!(matches!(
        v.save,
        SaveView::Saved {
            reveal_only: true,
            ..
        }
    ));
    assert!(v.open_label.starts_with("Show report.pdf in "));
}

#[test]
fn a_preview_s_step_moves_the_row_s_signature() {
    let pdf = [file(3, "report.pdf", "application/pdf", 10)];
    let sig = |saves: &FileSaves| {
        let mut h = std::hash::DefaultHasher::new();
        let stores = Stores {
            uploads: &Uploads::default(),
            downloads: &Downloads::default(),
            saves,
        };
        sign(&pdf, stores, &mut h);
        std::hash::Hasher::finish(&h)
    };
    let mut saves = FileSaves::default();
    let rest = sig(&saves);
    saves.set_preview(pdf[0].id, Some(PreviewStep::Coming { got: 0 }));
    let begun = sig(&saves);
    saves.set_preview(pdf[0].id, Some(PreviewStep::Coming { got: 5 }));
    let half = sig(&saves);
    assert!(rest != begun && begun != half);
    saves.set_preview(pdf[0].id, None);
    assert_eq!(sig(&saves), rest);
}

#[test]
fn a_file_listed_shows_its_small_preview_and_never_its_original() {
    let (none, saves) = (Uploads::default(), FileSaves::default());
    let downloads = Downloads::default();
    let listed_with = |f: &MediaFile, uploads: &Uploads| {
        let stores = Stores {
            uploads,
            downloads: &downloads,
            saves: &saves,
        };
        listed(f, stores)
    };
    let plain = file(2, "a.png", "image/png", 900_000);
    let shown = listed_with(&plain, &none);
    assert!(one(&plain, &none, &saves).in_grid(), "its message shows it");
    assert_eq!(
        shown.picture, None,
        "no preview: a plain card, not the original"
    );
    assert_eq!(shown.a11y_label, "Image a.png, 1 by 1");
    // A small GIF plays in its message; listed, its still preview.
    let gif = previewed(file(2, "party.gif", "image/gif", 900_000), (64, 64));
    let picture = listed_with(&gif, &none).picture.expect("its preview");
    assert!(!picture.animated);
    let preview = PictureFrom::Server {
        file: id(99),
        max: limits::PREVIEW_SIZE_MAX,
    };
    assert_eq!(picture.from, preview);
    // Sent from here: read from this device if small, with no original to fall back to.
    let local = listed_with(&plain, &sent_from(&plain, "/a.png"))
        .picture
        .expect("local");
    assert_eq!(local.from, PictureFrom::Local("/a.png".into()));
    assert_eq!(local.fallback, None);
    let big = file(2, "big.png", "image/png", WHOLE_MAX + 1);
    assert_eq!(
        listed_with(&big, &sent_from(&big, "/big.png")).picture,
        None
    );
}
