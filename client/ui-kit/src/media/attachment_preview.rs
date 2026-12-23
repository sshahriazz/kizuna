//! The Gallery pages of a message's attachments: the file card in each of its download states
//! (and a video's, with its poster and the Play coming soon), and the image grid with one, two,
//! three and four pictures.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use super::attachment::{FileCard, OnSave, SaveLook, SaveWords, file_card};
use super::gallery::{Attachments, GridImage, ImageGrid, attachments, image_grid};
use super::preview::{COAST, DUSK, MEADOW, SNOW, captioned, drawn};
use super::preview_file::{FilePreview, PreviewLook};
use crate::ActiveTheme as _;
use crate::button::preview::row;
use crate::registry::{Component, Scope, Status};

/// Controls that do nothing (the Gallery).
fn inert() -> OnSave {
    Rc::new(|_, _, _| {})
}

/// The words of `name`'s controls.
fn words(name: &str) -> SaveWords {
    SaveWords {
        download: format!("Download {name}").into(),
        stop: format!("Stop downloading {name}").into(),
        progress: format!("Downloading {name}").into(),
        open: format!("Open {name}").into(),
        reveal: "Show in Finder".into(),
        try_again: "Try again".into(),
    }
}

/// The file of the report cards.
const REPORT: &str = "quarterly-report-final-v2.pdf";

/// The Preview of the file `name` as `look` (macOS's Quick Look).
fn previewed(name: &str, look: PreviewLook) -> Option<FilePreview> {
    Some(FilePreview {
        look,
        label: format!("Preview {name}").into(),
        progress: format!("Getting a preview of {name}").into(),
        stop: format!("Stop getting a preview of {name}").into(),
        on_preview: Rc::new(|_, _, _| {}),
    })
}

/// The report's card as `look`.
fn report(id: &'static str, look: SaveLook) -> FileCard {
    file_card(id, "quarterly-report-final-v2.pdf", "PDF · 4.8 MB").save(
        look,
        words("quarterly-report-final-v2.pdf"),
        inert(),
    )
}

impl Component for FileCard {
    const NAME: &'static str = "File card";
    const SCOPE: Scope = Scope::Messages;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A message's file that isn't drawn as a picture \
        (docs/04 §9.6 \"Attachments\"): its name, kind and size, and Download; while it comes \
        down, how far with a bar and a stop; saved, Open and Show in Finder; failed, why and \
        Try again. The same height in every state.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let saving = SaveLook::Saving {
            fraction: 0.25,
            detail: "1.2 of 4.8 MB".into(),
        };
        let saved = SaveLook::Saved {
            detail: "Saved to Downloads".into(),
        };
        let failed = SaveLook::Failed {
            why: "Couldn't download.".into(),
            retry: true,
        };
        let poster = drawn("gallery:poster", 240, 240, &DUSK);
        let video = file_card("video", "launch-teaser.mp4", "MP4 · 12.4 MB · 1:23")
            .poster(poster, None, false)
            .save(SaveLook::Idle, words("launch-teaser.mp4"), inert())
            .play_soon("Play", "Playing videos in the app is coming soon.");
        let column = |cards: Vec<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .gap(theme.space.s2)
                .w(theme.size.attachment_max)
                .children(cards)
        };
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "Download states",
                [captioned(
                    column(vec![
                        report("idle", SaveLook::Idle).into_any_element(),
                        report("saving", saving).into_any_element(),
                        report("saved", saved).into_any_element(),
                        report("failed", failed).into_any_element(),
                    ]),
                    "Download, coming down, saved, failed",
                    &theme,
                )],
                &theme,
            ))
            .child(row(
                "Preview (macOS)",
                [captioned(
                    column(vec![
                        report("preview-idle", SaveLook::Idle)
                            .preview(previewed(REPORT, PreviewLook::Idle))
                            .into_any_element(),
                        report("preview-coming", SaveLook::Idle)
                            .preview(previewed(REPORT, PreviewLook::Fetching { fraction: 0.4 }))
                            .into_any_element(),
                        report("preview-failed", SaveLook::Idle)
                            .preview(previewed(
                                REPORT,
                                PreviewLook::Failed {
                                    why: "Couldn't get a preview.".into(),
                                    retry: true,
                                },
                            ))
                            .into_any_element(),
                    ]),
                    "Preview and Space; its file coming; failed, with Try again",
                    &theme,
                )],
                &theme,
            ))
            .child(row(
                "Video and audio",
                [captioned(
                    column(vec![video.into_any_element()]),
                    "A poster, its length; playing here is coming soon",
                    &theme,
                )],
                &theme,
            ))
            .into_any_element()
    }
}

/// One image whose download stands as `look`.
fn looked(id: &'static str, look: SaveLook) -> ImageGrid {
    let mut one = images(1);
    if let Some(image) = one.first_mut() {
        image.look = look;
    }
    image_grid(id.into(), one)
}

/// One image with its Preview as `look`, a tall narrow one if `narrow` (its buttons stand one
/// above the other).
fn with_preview(id: &'static str, look: PreviewLook, narrow: bool) -> ImageGrid {
    let mut one = images(1);
    if let Some(image) = one.first_mut() {
        image.preview = previewed("photo.jpg", look);
        if narrow {
            image.source = drawn("gallery:attach-narrow", 100, 800, &COAST);
            (image.width, image.height) = (100, 800);
            image.label = "Image photo.jpg, 100 by 800".into();
        }
    }
    image_grid(id.into(), one)
}

fn saved() -> SaveLook {
    SaveLook::Saved {
        detail: "Saved to Downloads".into(),
    }
}

fn failed() -> SaveLook {
    SaveLook::Failed {
        why: "Couldn't download.".into(),
        retry: true,
    }
}

/// `count` drawn pictures as a grid's images.
fn images(count: usize) -> Vec<GridImage> {
    let scenes = [
        ("gallery:attach-1", 1440, 960, &MEADOW),
        ("gallery:attach-2", 960, 720, &DUSK),
        ("gallery:attach-3", 720, 960, &COAST),
        ("gallery:attach-4", 720, 720, &SNOW),
    ];
    scenes
        .into_iter()
        .take(count)
        .map(|(key, width, height, palette)| GridImage {
            source: drawn(key, width, height, palette),
            stand_in: None,
            waiting: false,
            width,
            height,
            name: "photo.jpg".into(),
            label: format!("Image photo.jpg, {width} by {height}").into(),
            look: SaveLook::Idle,
            words: words("photo.jpg"),
            on_save: inert(),
            on_retry: None,
            preview: None,
        })
        .collect()
}

impl Component for ImageGrid {
    const NAME: &'static str = "Image grid";
    const SCOPE: Scope = Scope::Messages;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A message's pictures (docs/04 §9.6 \"Attachments\"): \
        one at its own shape within size-attachment-max, several in two columns with only the \
        outer corners rounded; each box sized before it loads, its Download on hover.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let grid = |id: &'static str, count| image_grid(id.into(), images(count));
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "One, and two",
                [
                    captioned(grid("one", 1), "Its own shape", &theme),
                    captioned(grid("two", 2), "Two square cells", &theme),
                ],
                &theme,
            ))
            .child(row(
                "Three, and four",
                [
                    captioned(grid("three", 3), "The last spans both columns", &theme),
                    captioned(grid("four", 4), "Outer corners only", &theme),
                ],
                &theme,
            ))
            .child(row(
                "Saved, and failed",
                [
                    captioned(looked("saved", saved()), "Where it went", &theme),
                    captioned(looked("failed", failed()), "Why, and Try again", &theme),
                ],
                &theme,
            ))
            .child(row(
                "Preview (macOS)",
                [
                    captioned(
                        with_preview("previewed", PreviewLook::Idle, false),
                        "Preview before Download, on hover",
                        &theme,
                    ),
                    captioned(
                        with_preview("coming", PreviewLook::Fetching { fraction: 0.4 }, false),
                        "Its file coming: x stops it",
                        &theme,
                    ),
                    captioned(
                        with_preview("narrow", PreviewLook::Fetching { fraction: 0.4 }, true),
                        "Narrow: one above the other",
                        &theme,
                    ),
                ],
                &theme,
            ))
            .into_any_element()
    }
}

impl Component for Attachments {
    const NAME: &'static str = "Attachments";
    const SCOPE: Scope = Scope::Messages;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A message's files after its body (docs/04 §9.6 \
        \"Attachments\"): its images in a grid, then a card for each other file, space-2 apart. \
        Threads, pins and search draw a message's files with it too.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let block = attachments(
            "attachments".into(),
            images(2),
            vec![report("block-report", SaveLook::Idle)],
        );
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "Images, then files",
                [captioned(block, "The grid, then the cards", &theme)],
                &theme,
            ))
            .into_any_element()
    }
}
