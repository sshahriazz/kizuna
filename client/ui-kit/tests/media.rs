//! Pictures in a headless window (K22): decoded off the main thread at the size drawn, cached
//! by source and size within a bound, and freed from the atlas when they leave view. The memory
//! test scrolls 1,000 pictures past a window and checks that the cache and the atlas stay
//! bounded the whole way.

mod media_support;

use std::collections::HashSet;
use std::time::Duration;

use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px,
    size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::media::{self, Fetched, Fit, Limits, MediaSource};
use kizuna_ui_kit::message::reply_quote;
use media_support::{
    Item, Reads, change, counted, ids, init, items, node, on_atlas, open, png, redraw, sizes,
    snapshot, tree,
};

/// Pictures on screen at once, and how far each scroll moves.
const SHOWN: usize = 8;
const STEP: usize = 4;
/// Each picture's side: 32 logical pixels, 64 device pixels in the test window (scale 2).
const SIDE: f32 = 32.;
const BYTES_EACH: usize = 64 * 64 * 4;

#[gpui::test]
fn scrolling_a_thousand_pictures_keeps_the_cache_and_the_atlas_bounded(cx: &mut TestAppContext) {
    const COUNT: usize = 1_000;
    let reads = Reads::default();
    // Each picture's PNG is 128 pixels square: every decode is scaled down to 64.
    let pictures = items(COUNT, &png(128, 128), SIDE, &reads);
    let limits = Limits {
        bytes: BYTES_EACH * 3 * SHOWN,
        pictures: 4 * SHOWN,
        waiting: 2 * SHOWN,
        decodes: 2,
        emoji_bytes: 0,
        emoji_pictures: 0,
        // The test's frames take no time: held by frames only, the bound is the budget.
        hold: Some(Duration::ZERO),
    };
    cx.update(|cx| media::set_limits(limits, cx));
    let (view, cx) = open(cx, pictures, SHOWN);
    let mut seen = HashSet::new();
    let mut first = 0;
    loop {
        let now = snapshot(cx);
        let at = format!("showing {first}..{}", first + SHOWN);
        assert!(now.bytes <= limits.bytes, "{at}: {} bytes kept", now.bytes);
        let entries = now.ready + now.failed + now.waiting + now.decoding;
        assert!(entries <= limits.pictures, "{at}: {entries} entries");
        assert_eq!(
            (now.failed, now.waiting, now.decoding),
            (0, 0, 0),
            "{at}: all loaded"
        );
        assert!(
            now.images.iter().all(|(_, size)| *size == (64, 64)),
            "{at}: decoded at the size drawn"
        );
        seen.extend(ids(&now));
        assert_eq!(
            on_atlas(cx, &seen),
            SHOWN,
            "{at}: only what shows is on the atlas"
        );
        assert_eq!(
            reads.count(),
            first + SHOWN,
            "{at}: each picture decoded once"
        );
        if first + SHOWN >= COUNT {
            break;
        }
        first += STEP;
        change(&view, cx, |bench| bench.first = first);
    }
    assert_eq!(reads.count(), COUNT);
    assert_eq!(
        seen.len(),
        COUNT,
        "every picture was drawn, each its own image"
    );

    // Back one step: those pictures are still decoded, and only go back on the atlas.
    first -= STEP;
    change(&view, cx, |bench| bench.first = first);
    assert_eq!(reads.count(), COUNT, "nothing decoded again");
    assert_eq!(on_atlas(cx, &seen), SHOWN);
}

#[gpui::test]
fn a_picture_is_decoded_at_the_size_it_is_drawn(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let pictures = vec![
        Item {
            source: counted("wide".into(), &png(400, 300), &reads),
            size: size(px(30.), px(20.)),
            fit: Fit::Cover,
        },
        Item {
            source: counted("contained".into(), &png(400, 200), &reads),
            size: size(px(30.), px(30.)),
            fit: Fit::Contain,
        },
    ];
    let (_, cx) = open(cx, pictures, 2);
    let now = snapshot(cx);
    // Cover crops to the box's shape; contain keeps the picture's own (scale 2).
    assert_eq!(sizes(&now), vec![(60, 30), (60, 40)]);
    assert_eq!(now.bytes, (60 * 30 + 60 * 40) * 4);
    let source = MediaSource::fetch("wide", || Err("not read".to_owned()));
    let known = cx.update(|_, cx| media::source_size(&source, cx));
    assert_eq!(known, Some((400, 300)), "the size at its source is kept");
    assert_eq!(on_atlas(cx, &ids(&now)), 2);
}

#[gpui::test]
fn one_picture_drawn_twice_at_one_size_is_decoded_once(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let bytes = png(100, 100);
    let source = counted("twice".into(), &bytes, &reads);
    let item = Item {
        source,
        size: size(px(20.), px(20.)),
        fit: Fit::Cover,
    };
    let (view, cx) = open(cx, vec![item.clone(), item.clone()], 2);
    assert_eq!(reads.count(), 1);
    assert_eq!(snapshot(cx).ready, 1);
    // At a second size it is a second picture, decoded from the bytes already read.
    let larger = Item {
        size: size(px(40.), px(40.)),
        ..item
    };
    change(&view, cx, |bench| bench.pictures.push(larger));
    change(&view, cx, |bench| bench.shown = 3);
    assert_eq!(reads.count(), 1);
    assert_eq!(sizes(&snapshot(cx)), vec![(40, 40), (80, 80)]);
}

#[gpui::test]
fn a_failure_is_kept_until_it_is_retried(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let broken: std::sync::Arc<[u8]> = b"not a picture".as_slice().into();
    let source = counted("broken".into(), &broken, &reads);
    let item = Item {
        source: source.clone(),
        size: size(px(240.), px(160.)),
        fit: Fit::Cover,
    };
    let (_, cx) = open(cx, vec![item], 1);
    assert_eq!(reads.count(), 1);
    assert_eq!(snapshot(cx).failed, 1);
    redraw(cx);
    assert_eq!(reads.count(), 1, "not tried again every frame");

    // Heard as the notice, with its button.
    let heard = tree(cx);
    node(&heard, "Group", "Couldn't load the image.");
    node(&heard, "Button", "Try again");

    let retried = cx.update(|_, cx| media::retry(&source, cx));
    assert!(retried);
    redraw(cx);
    assert_eq!(reads.count(), 2, "tried again once");
    assert_eq!(snapshot(cx).failed, 1, "and failed again");
}

#[gpui::test]
fn a_failure_loads_again_once_its_revival_count_moves_on(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let broken: std::sync::Arc<[u8]> = b"not a picture".as_slice().into();
    let revived = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let source =
        counted("revived".into(), &broken, &reads).retry_when(std::sync::Arc::clone(&revived));
    let item = Item {
        source,
        size: size(px(240.), px(160.)),
        fit: Fit::Cover,
    };
    let (_, cx) = open(cx, vec![item], 1);
    assert_eq!((reads.count(), snapshot(cx).failed), (1, 1));
    redraw(cx);
    assert_eq!(reads.count(), 1, "the count unmoved: not tried again");

    // The host moves it on (a link arrived, the connection came back) and draws again.
    revived.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    redraw(cx);
    assert_eq!(reads.count(), 2, "tried again once");
    redraw(cx);
    assert_eq!(
        reads.count(),
        2,
        "and not again until it moves on once more"
    );
}

#[gpui::test]
fn a_picture_that_leaves_view_leaves_the_atlas_but_stays_decoded(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let pictures = items(2, &png(64, 64), SIDE, &reads);
    let (view, cx) = open(cx, pictures, 1);
    let first = ids(&snapshot(cx));
    assert_eq!(on_atlas(cx, &first), 1);

    change(&view, cx, |bench| bench.first = 1);
    let both = snapshot(cx);
    assert_eq!(
        (both.ready, both.shown),
        (2, 1),
        "the first stays decoded, not shown"
    );
    assert_eq!(on_atlas(cx, &first), 0, "the first left the atlas");

    change(&view, cx, |bench| bench.first = 0);
    assert_eq!(reads.count(), 2, "coming back decodes nothing");
    assert_eq!(on_atlas(cx, &first), 1, "it is uploaded again");
}

#[gpui::test]
fn gpui_img_can_draw_from_the_cache(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let (view, cx) = open(cx, Vec::new(), 0);
    let item = Item {
        source: counted("raw".into(), &png(300, 300), &reads),
        size: size(px(16.), px(16.)),
        fit: Fit::Cover,
    };
    change(&view, cx, |bench| bench.raw = Some(item));
    // The view is told when the decode ends, and draws it.
    redraw(cx);
    let now = snapshot(cx);
    assert_eq!(sizes(&now), vec![(32, 32)]);
    assert_eq!(on_atlas(cx, &ids(&now)), 1);
    assert_eq!(reads.count(), 1);
}

#[gpui::test]
fn pixels_handed_over_directly_are_scaled_like_encoded_ones(cx: &mut TestAppContext) {
    let source = MediaSource::fetch("pixels", || {
        Ok(Fetched::Pixels {
            width: 200,
            height: 100,
            pixels: vec![255; 200 * 100 * 4],
        })
    });
    let item = Item {
        source,
        size: size(px(10.), px(10.)),
        fit: Fit::Contain,
    };
    let (_, cx) = open(cx, vec![item], 1);
    assert_eq!(sizes(&snapshot(cx)), vec![(20, 10)]);
}

/// One person's avatar at two sizes.
struct Faces(Person);

impl Render for Faces {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .child(avatar("small", &self.0).avatar_size(AvatarSize::S44))
            .child(avatar("large", &self.0).avatar_size(AvatarSize::S96))
    }
}

#[gpui::test]
fn each_avatar_size_decodes_the_picture_at_its_own_side(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let face = counted("face".into(), &png(256, 256), &reads);
    let person = Person::new("acc-1", "Mei Chen").picture(face);
    init(cx);
    let (_, cx) = cx.add_window_view(|_, _| Faces(person));
    cx.run_until_parked();
    let device = |size: AvatarSize, cx: &mut gpui::VisualTestContext| {
        let side = cx.update(|_, cx| size.of(cx.theme()));
        let side = (f32::from(side) * 2.).ceil() as u32;
        (side, side)
    };
    let (small, large) = (device(AvatarSize::S44, cx), device(AvatarSize::S96, cx));
    assert_eq!(sizes(&snapshot(cx)), vec![small, large]);
    assert_eq!(reads.count(), 1, "one read for both");
}

/// A reply quote over its author, as v1 drew it: their face at `size-avatar-16`; none once the
/// original is gone.
struct Quote(Person, bool);

impl Render for Quote {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        reply_quote(
            "reply",
            self.0.clone(),
            "The deploy is green",
            "Reply to Mei",
        )
        .gone(self.1)
    }
}

#[gpui::test]
fn a_reply_quote_draws_its_authors_face(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let face = counted("quoted".into(), &png(64, 64), &reads);
    let person = Person::new("acc-1", "Mei Chen").picture(face);
    init(cx);
    let (view, cx) = cx.add_window_view(|_, _| Quote(person, true));
    cx.run_until_parked();
    assert_eq!(reads.count(), 0, "gone: nobody's face");
    view.update(cx, |quote, cx| {
        quote.1 = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(sizes(&snapshot(cx)), vec![(32, 32)]);
}
