//! The picture cache's bookkeeping (size keys, the budget, eviction, which pictures left view,
//! the decode queue) and the decode (plans, scaling, failures), as plain Rust.

use std::collections::HashSet;
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use gpui::{SharedString, px, size};
use image::{ImageFormat, Rgba, RgbaImage};

use super::cache::{Cache, Lookup, Outcome};
use super::decode::{self, Plan, plan, scale};
use super::limits::Limits;
use super::source::{Fetched, Fit, MAX_SIDE, Origin, Pool, Want, want};

const COVER_10: Want = Want::new(10, 10, Fit::Cover);

fn key(name: &'static str) -> SharedString {
    SharedString::new_static(name)
}

fn limits(bytes: usize, pictures: usize, waiting: usize) -> Limits {
    Limits {
        bytes,
        pictures,
        waiting,
        decodes: 1,
        emoji_bytes: 0,
        emoji_pictures: 0,
        hold: None,
    }
}

/// These tests hold nothing by time unless they say so.
const NO_HOLD: Duration = Duration::ZERO;

/// Now, for a sweep.
fn now() -> Instant {
    Instant::now()
}

/// Files `name` at `want` and ends its load decoded as `value`, `bytes` big.
fn decoded(cache: &mut Cache<u32, u32>, name: &'static str, want: Want, value: u32, bytes: usize) {
    cache.insert(key(name), want, value);
    let outcome = Outcome::Ready {
        value,
        bytes,
        source: (100, 100),
    };
    let load = cache.resolve(&key(name), want, |&load| load == value, outcome);
    assert_eq!(load, Some(value), "{name} was loading");
}

/// Files `name` at `want` and ends its load failed.
fn failed(cache: &mut Cache<u32, u32>, name: &'static str, want: Want) {
    cache.insert(key(name), want, 0);
    let load = cache.resolve(&key(name), want, |_| true, Outcome::Failed);
    assert!(load.is_some(), "{name} was loading");
}

fn ready_value(lookup: Lookup<'_, u32, u32>) -> Option<u32> {
    match lookup {
        Lookup::Ready(value) => Some(value),
        _ => None,
    }
}

#[test]
fn each_size_of_a_source_is_its_own_entry() {
    let mut cache = Cache::new(Limits::default());
    let small = Want::new(20, 20, Fit::Cover);
    let large = Want::new(40, 40, Fit::Cover);
    decoded(&mut cache, "a", small, 1, 1600);
    decoded(&mut cache, "a", large, 2, 6400);
    assert_eq!(ready_value(cache.lookup(&key("a"), small)), Some(1));
    assert_eq!(ready_value(cache.lookup(&key("a"), large)), Some(2));
    let contained = Want::new(20, 20, Fit::Contain);
    assert!(matches!(
        cache.lookup(&key("a"), contained),
        Lookup::Missing
    ));
    assert!(matches!(cache.lookup(&key("b"), small), Lookup::Missing));
    let counts = cache.counts();
    assert_eq!((counts.ready, counts.bytes), (2, 8000));
    assert_eq!(cache.source_size(&key("a")), Some((100, 100)));
}

#[test]
fn while_a_size_loads_the_nearest_decoded_size_stands_in() {
    let mut cache = Cache::new(Limits::default());
    decoded(&mut cache, "a", Want::new(10, 10, Fit::Cover), 1, 1);
    decoded(&mut cache, "a", Want::new(40, 40, Fit::Cover), 2, 1);
    decoded(&mut cache, "a", Want::new(80, 80, Fit::Cover), 3, 1);
    decoded(&mut cache, "a", Want::new(100, 100, Fit::Contain), 4, 1);
    let nearest =
        |cache: &mut Cache<u32, u32>, w, h, fit| cache.nearest(&key("a"), Want::new(w, h, fit));
    assert_eq!(
        nearest(&mut cache, 30, 30, Fit::Cover),
        Some(2),
        "smallest that covers"
    );
    assert_eq!(
        nearest(&mut cache, 200, 200, Fit::Cover),
        Some(3),
        "else the largest"
    );
    assert_eq!(
        nearest(&mut cache, 50, 50, Fit::Contain),
        Some(4),
        "the same fit only"
    );
    assert_eq!(
        nearest(&mut cache, 40, 40, Fit::Cover),
        Some(3),
        "never itself"
    );
    assert_eq!(cache.nearest(&key("b"), COVER_10), None);
}

#[test]
fn past_the_byte_budget_the_least_recently_drawn_go_first() {
    let mut cache = Cache::new(limits(300, 100, 100));
    decoded(&mut cache, "a", COVER_10, 1, 100);
    cache.sweep(now(), NO_HOLD);
    decoded(&mut cache, "b", COVER_10, 2, 100);
    cache.sweep(now(), NO_HOLD);
    decoded(&mut cache, "c", COVER_10, 3, 100);
    decoded(&mut cache, "d", COVER_10, 4, 100);
    let swept = cache.sweep(now(), NO_HOLD);
    assert_eq!(swept.evicted, vec![1], "a, drawn longest ago");
    assert_eq!(cache.counts().bytes, 300);
    assert!(matches!(cache.lookup(&key("a"), COVER_10), Lookup::Missing));
    assert_eq!(ready_value(cache.lookup(&key("b"), COVER_10)), Some(2));
}

#[test]
fn filling_the_emoji_share_never_evicts_another_picture() {
    let mut cache = Cache::new(Limits {
        emoji_bytes: 40,
        emoji_pictures: 4,
        ..limits(100, 10, 10)
    });
    decoded(&mut cache, "chat", COVER_10, 1, 50);
    cache.sweep(now(), NO_HOLD);
    // Browsing the picker: emoji well past their share, all drawn after the chat picture.
    for (i, name) in ["e1", "e2", "e3", "e4", "e5", "e6"].into_iter().enumerate() {
        cache.insert_in(key(name), COVER_10, Pool::Emoji, 10 + i as u32);
        let outcome = Outcome::Ready {
            value: 10 + i as u32,
            bytes: 10,
            source: (10, 10),
        };
        cache.resolve(&key(name), COVER_10, |_| true, outcome);
        cache.sweep(now(), NO_HOLD);
    }
    assert!(
        ready_value(cache.lookup(&key("chat"), COVER_10)).is_some(),
        "the chat's picture stays, though least recently drawn"
    );
    assert!(
        cache.counts().bytes <= 50 + 40,
        "the emoji kept within their share"
    );
    assert!(
        ready_value(cache.lookup(&key("e1"), COVER_10)).is_none(),
        "the oldest emoji went"
    );
}

#[test]
fn nothing_drawn_in_the_frame_is_evicted() {
    let mut cache = Cache::new(limits(100, 100, 100));
    decoded(&mut cache, "a", COVER_10, 1, 100);
    decoded(&mut cache, "b", COVER_10, 2, 100);
    decoded(&mut cache, "c", COVER_10, 3, 100);
    let swept = cache.sweep(now(), NO_HOLD);
    assert!(swept.evicted.is_empty(), "all three are in this frame");
    assert_eq!(
        cache.counts().bytes,
        300,
        "over the budget by what one frame draws"
    );
    let swept = cache.sweep(now(), NO_HOLD);
    assert_eq!(swept.evicted, vec![1, 2], "oldest first, until within it");
    assert_eq!(cache.counts().bytes, 100);
}

#[test]
fn a_picture_drawn_within_the_hold_is_kept_however_often_frames_sweep() {
    // Two of the emoji clock's periods at 30 fps.
    let hold = Limits::default().hold_at(30.0);
    assert_eq!(hold.as_millis(), 66);
    let mut cache = Cache::new(limits(100, 100, 100));
    // A frame of a 120 Hz display: four of them to one of the emoji clock's 30 fps.
    let frame = Duration::from_millis(8);
    let t0 = Instant::now();
    decoded(&mut cache, "sheet", COVER_10, 1, 100);
    decoded(&mut cache, "other", COVER_10, 2, 100);
    let _ = cache.lookup(&key("sheet"), COVER_10);
    assert!(cache.sweep(t0, hold).evicted.is_empty());
    // Frames that draw only the other picture, over the budget: eight of them in the hold.
    for n in 1..=8 {
        let _ = cache.lookup(&key("other"), COVER_10);
        let swept = cache.sweep(t0 + frame * n, hold);
        assert!(swept.evicted.is_empty(), "drawn {} ms ago: held", 8 * n);
        assert!(swept.left.is_empty(), "and still on the atlas");
    }
    let _ = cache.lookup(&key("other"), COVER_10);
    let swept = cache.sweep(t0 + hold + frame, hold);
    assert_eq!(
        swept.left,
        vec![1],
        "not drawn within the hold: off the atlas"
    );
    assert_eq!(swept.evicted, vec![1], "and evicted");
}

#[test]
fn the_hold_follows_the_emoji_clock() {
    let default = Limits::default();
    assert_eq!(default.hold_at(60.0).as_millis(), 33, "two periods");
    assert_eq!(default.hold_at(0.0), Duration::ZERO, "nothing plays");
    let set = Limits {
        hold: Some(Duration::from_millis(5)),
        ..default
    };
    assert_eq!(set.hold_at(30.0), Duration::from_millis(5), "unless set");
}

#[test]
fn the_emoji_share_is_at_most_half_of_each_budget() {
    let small = Limits {
        bytes: 16 << 20,
        pictures: 100,
        ..Limits::default()
    }
    .clamped();
    assert_eq!(small.emoji_bytes, 8 << 20, "the other pictures keep half");
    assert_eq!(small.emoji_pictures, 50);
    let default = Limits::default();
    assert_eq!(default.clamped(), default, "the defaults are within it");
}

#[test]
fn the_picture_count_bounds_failures_too() {
    let mut cache = Cache::new(limits(usize::MAX, 2, 100));
    failed(&mut cache, "a", COVER_10);
    failed(&mut cache, "b", COVER_10);
    failed(&mut cache, "c", COVER_10);
    cache.sweep(now(), NO_HOLD);
    assert!(matches!(cache.lookup(&key("a"), COVER_10), Lookup::Failed));
    cache.sweep(now(), NO_HOLD);
    let counts = cache.counts();
    assert_eq!(counts.failed, 2);
    assert!(
        matches!(cache.lookup(&key("b"), COVER_10), Lookup::Missing),
        "b was oldest"
    );
}

#[test]
fn a_picture_leaves_view_once_and_again_after_it_is_drawn_again() {
    let mut cache = Cache::new(Limits::default());
    decoded(&mut cache, "a", COVER_10, 1, 100);
    assert_eq!(cache.counts().shown, 0, "decoded, not drawn yet");
    assert!(
        cache.sweep(now(), NO_HOLD).left.is_empty(),
        "never drawn: not on the atlas"
    );
    assert_eq!(ready_value(cache.lookup(&key("a"), COVER_10)), Some(1));
    assert_eq!(cache.counts().shown, 1);
    assert!(
        cache.sweep(now(), NO_HOLD).left.is_empty(),
        "drawn in this frame"
    );
    assert_eq!(
        cache.sweep(now(), NO_HOLD).left,
        vec![1],
        "not drawn in the next"
    );
    assert!(cache.sweep(now(), NO_HOLD).left.is_empty(), "released once");
    assert_eq!(
        ready_value(cache.lookup(&key("a"), COVER_10)),
        Some(1),
        "still decoded"
    );
    assert!(cache.sweep(now(), NO_HOLD).left.is_empty());
    assert_eq!(cache.sweep(now(), NO_HOLD).left, vec![1], "left again");
}

#[test]
fn the_most_recently_drawn_load_starts_first_and_the_oldest_waiting_are_dropped() {
    let none = &HashSet::new();
    let mut cache: Cache<u32, u32> = Cache::new(limits(usize::MAX, 100, 100));
    for (i, name) in ["a", "b", "c", "d"].into_iter().enumerate() {
        cache.insert(key(name), COVER_10, i as u32);
        if name != "d" {
            cache.sweep(now(), NO_HOLD);
        }
    }
    let started = cache.start_next(none).map(|(k, _, load)| (k, *load));
    assert_eq!(started, Some((key("d"), 3)), "drawn this frame");
    // `a` is drawn again: it goes before `b` and `c`.
    assert!(matches!(
        cache.lookup(&key("a"), COVER_10),
        Lookup::Pending(_)
    ));
    cache.set_limits(limits(usize::MAX, 100, 1));
    let swept = cache.sweep(now(), NO_HOLD);
    assert_eq!(swept.cancelled, vec![1, 2], "b and c, past one waiting");
    let counts = cache.counts();
    assert_eq!(
        (counts.waiting, counts.decoding),
        (1, 1),
        "a waits, d decodes"
    );
    let started = cache.start_next(none).map(|(k, _, load)| (k, *load));
    assert_eq!(started, Some((key("a"), 0)));
    assert!(cache.start_next(none).is_none());
}

#[test]
fn a_result_is_filed_only_for_the_load_it_belongs_to() {
    let mut cache: Cache<u32, u32> = Cache::new(Limits::default());
    cache.insert(key("a"), COVER_10, 7);
    let stale = Outcome::Ready {
        value: 1,
        bytes: 100,
        source: (1, 1),
    };
    assert_eq!(
        cache.resolve(&key("a"), COVER_10, |&load| load == 8, stale),
        None
    );
    assert!(matches!(
        cache.lookup(&key("a"), COVER_10),
        Lookup::Pending(_)
    ));
    let fresh = Outcome::Ready {
        value: 2,
        bytes: 100,
        source: (1, 1),
    };
    assert_eq!(
        cache.resolve(&key("a"), COVER_10, |&load| load == 7, fresh),
        Some(7)
    );
    assert_eq!(cache.counts().bytes, 100);
    cache.insert(key("a"), COVER_10, 9);
    assert_eq!(cache.counts().bytes, 0, "filed again: its pixels are gone");
    assert_eq!(cache.counts().waiting, 1);
}

#[test]
fn forgetting_a_failure_lets_the_picture_load_again() {
    let mut cache: Cache<u32, u32> = Cache::new(Limits::default());
    failed(&mut cache, "a", COVER_10);
    decoded(&mut cache, "a", Want::new(20, 20, Fit::Cover), 1, 1);
    assert_eq!(cache.forget_failed(&key("a")), 1);
    assert!(matches!(cache.lookup(&key("a"), COVER_10), Lookup::Missing));
    assert_eq!(cache.counts().ready, 1, "its decoded sizes stay");
    assert_eq!(cache.forget_failed(&key("a")), 0);
}

#[test]
fn decodes_run_at_least_one_at_a_time() {
    let none = Limits {
        decodes: 0,
        ..Limits::default()
    };
    assert_eq!(Cache::<u32, u32>::new(none).limits().decodes, 1);
}

#[test]
fn a_box_is_decoded_at_its_size_in_device_pixels() {
    let w = want(size(px(180.), px(120.)), 2.0, Fit::Cover);
    assert_eq!((w.width, w.height), (360, 240));
    let w = want(size(px(10.5), px(0.2)), 1.5, Fit::Contain);
    assert_eq!(
        (w.width, w.height, w.fit),
        (16, 1, Fit::Contain),
        "rounded up, at least 1"
    );
    let w = want(size(px(100_000.), px(f32::NAN)), 2.0, Fit::Cover);
    assert_eq!((w.width, w.height), (MAX_SIDE, 1));
}

#[test]
fn cover_crops_the_middle_to_the_box_and_scales_it_down() {
    let p = plan((4000, 3000), Want::new(720, 450, Fit::Cover));
    assert_eq!(
        p,
        Plan {
            crop: (0, 250, 4000, 2500),
            out: (720, 450)
        }
    );
    let p = plan((3000, 1000), Want::new(100, 100, Fit::Cover));
    assert_eq!(p.crop, (1000, 0, 1000, 1000));
    assert_eq!(p.out, (100, 100));
    // Smaller than the box: cropped to its shape, never scaled up (GPUI scales it when drawn).
    let p = plan((100, 100), Want::new(200, 100, Fit::Cover));
    assert_eq!((p.crop, p.out), ((0, 25, 100, 50), (100, 50)));
}

#[test]
fn contain_keeps_the_whole_picture_within_the_box() {
    let p = plan((1000, 500), Want::new(300, 300, Fit::Contain));
    assert_eq!((p.crop, p.out), ((0, 0, 1000, 500), (300, 150)));
    let p = plan((500, 1000), Want::new(300, 300, Fit::Contain));
    assert_eq!(p.out, (150, 300));
    let p = plan((100, 50), Want::new(300, 300, Fit::Contain));
    assert_eq!(p.out, (100, 50), "never scaled up");
}

fn png(width: u32, height: u32, pixel: [u8; 4]) -> Vec<u8> {
    let image = RgbaImage::from_pixel(width, height, Rgba(pixel));
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("a PNG encodes");
    bytes.into_inner()
}

/// A decode nobody stops.
fn run(origin: &Origin, want: Want) -> Result<decode::Decoded, String> {
    decode::run(origin, want, &AtomicBool::new(false))
}

#[test]
fn a_decode_is_scaled_to_the_box_and_swapped_to_bgra() {
    let origin = Origin::Bytes(png(400, 200, [200, 100, 50, 255]).into());
    let decoded = run(&origin, Want::new(40, 40, Fit::Cover)).expect("it decodes");
    assert_eq!(decoded.source, (400, 200));
    let size = decoded.image.size(0);
    assert_eq!((u32::from(size.width), u32::from(size.height)), (40, 40));
    assert_eq!(decoded.bytes, 40 * 40 * 4);
    let bytes = decoded.image.as_bytes(0).expect("one frame");
    assert_eq!(&bytes[..4], &[50, 100, 200, 255], "blue, green, red, alpha");
}

#[test]
fn bad_bytes_and_bad_pixels_fail() {
    let garbage = Origin::Bytes(Arc::from(&b"not a picture"[..]));
    assert!(run(&garbage, COVER_10).is_err());
    let short = Origin::Fetch(Arc::new(|_: &AtomicBool| -> Result<Fetched, String> {
        Ok(Fetched::Pixels {
            width: 2,
            height: 2,
            pixels: vec![0; 3],
        })
    }));
    assert!(run(&short, COVER_10).is_err());
    let empty = Origin::Fetch(Arc::new(|_: &AtomicBool| -> Result<Fetched, String> {
        Ok(Fetched::Pixels {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        })
    }));
    assert!(run(&empty, COVER_10).is_err());
    let refused = Origin::Fetch(Arc::new(|_: &AtomicBool| -> Result<Fetched, String> {
        Err("offline".to_owned())
    }));
    assert_eq!(run(&refused, COVER_10).err().as_deref(), Some("offline"));
    let missing = Origin::File(std::path::Path::new("/nonexistent/kizuna/picture.png").into());
    assert!(run(&missing, COVER_10).is_err());
}

#[test]
fn clear_pixels_do_not_darken_the_edges_they_border() {
    let mut image = RgbaImage::new(2, 1);
    image.put_pixel(0, 0, Rgba([255, 255, 255, 255]));
    image.put_pixel(1, 0, Rgba([0, 0, 0, 0]));
    let scaled = scale(image, Want::new(1, 1, Fit::Contain));
    assert_eq!(scaled.dimensions(), (1, 1));
    let Rgba([r, g, b, a]) = *scaled.get_pixel(0, 0);
    assert!(r >= 250 && g >= 250 && b >= 250, "still white: {r} {g} {b}");
    assert!((120..=136).contains(&a), "half covered: {a}");
}

#[test]
fn an_opaque_picture_the_size_of_its_box_is_kept_as_it_is() {
    let image = RgbaImage::from_pixel(30, 20, Rgba([1, 2, 3, 255]));
    let kept = scale(image.clone(), Want::new(30, 20, Fit::Cover));
    assert_eq!(kept, image);
    let cropped = scale(image, Want::new(40, 40, Fit::Cover));
    assert_eq!(
        cropped.dimensions(),
        (20, 20),
        "cropped to the box's shape, not scaled up"
    );
}

#[path = "stop_tests.rs"]
mod stop;
