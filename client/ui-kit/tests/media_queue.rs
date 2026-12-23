//! The picture cache's queue of waiting loads, with views reused from their cache (as the
//! message list's rows and the emoji picker's parts are): a load dropped from a full queue
//! belongs to a view that didn't draw this frame, which may still show it. Its view is told to
//! ask again once the queue has room, never at once, so two such views can't keep each other
//! drawing while no decode runs (in a test window, which draws as soon as a view is told, that
//! was an endless loop; in the app, a redraw every frame until the decodes caught up).

mod media_support;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StyleRefinement, Styled as _, TestAppContext, Window, div, px,
};
use kizuna_ui_kit::media::{self, Limits, picture};
use media_support::{Item, Reads, init, items, png, snapshot};

/// Pictures on each side, and their side in logical pixels.
const EACH: usize = 4;
const SIDE: f32 = 32.;
/// Draws past which a side stops asking for its pictures: a regression then fails the test
/// instead of spinning forever.
const GUARD: usize = 50;

/// One side: its pictures once shown, and how often it drew.
struct Half {
    pictures: Vec<Item>,
    shown: bool,
    renders: Rc<Cell<usize>>,
}

impl Render for Half {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let asks = self.shown && self.renders.get() < GUARD;
        let pictures = self
            .pictures
            .iter()
            .enumerate()
            .filter(|_| asks)
            .map(|(i, item)| picture(("picture", i), &item.source, item.size));
        div().flex().children(pictures)
    }
}

/// Two halves, each a cached view of its own.
struct Pair {
    halves: [Entity<Half>; 2],
}

impl Render for Pair {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let cached = |half: &Entity<Half>| {
            let style = StyleRefinement::default().w(px(SIDE * 8.)).h(px(SIDE * 2.));
            AnyView::from(half.clone()).cached(style)
        };
        div()
            .flex()
            .flex_col()
            .children(self.halves.iter().map(cached))
    }
}

#[gpui::test]
fn two_cached_views_over_a_full_queue_never_redraw_each_other(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let pictures = items(2 * EACH, &png(64, 64), SIDE, &reads);
    init(cx);
    let limits = Limits {
        waiting: 2,
        decodes: 1,
        ..Limits::default()
    };
    cx.update(|cx| media::set_limits(limits, cx));
    let renders: [Rc<Cell<usize>>; 2] = [Rc::default(), Rc::default()];
    let (pair, cx) = cx.add_window_view(|_, cx| Pair {
        halves: std::array::from_fn(|i| {
            let pictures = pictures[i * EACH..(i + 1) * EACH].to_vec();
            let renders = Rc::clone(&renders[i]);
            cx.new(|_| Half {
                pictures,
                shown: false,
                renders,
            })
        }),
    });
    cx.run_until_parked();
    let halves = pair.read_with(cx, |p, _| p.halves.clone());
    let before = renders.each_ref().map(|r| r.get());

    // The top half asks for its four, then the bottom half for its four, before any decode
    // ends: the queue holds two, so the top half's waiting loads are dropped, and the top half
    // (reused from its cache) didn't draw this frame.
    for half in &halves {
        half.update(cx, |h, cx| {
            h.shown = true;
            cx.notify();
        });
    }
    let drawn = renders.each_ref().map(|r| r.get());
    assert!(
        drawn[0] - before[0] <= 2 && drawn[1] - before[1] <= 2,
        "each half drew once for its change, not in turn: {before:?} -> {drawn:?}"
    );

    // As the decodes drain the queue, the top half is told to ask again, and everything loads.
    cx.run_until_parked();
    let now = snapshot(cx);
    assert_eq!(
        (now.ready, now.waiting, now.decoding),
        (2 * EACH, 0, 0),
        "all loaded"
    );
    assert_eq!(reads.count(), 2 * EACH, "each picture decoded once");
    let after = renders.each_ref().map(|r| r.get());
    assert!(
        after.iter().all(|&r| r < GUARD / 2),
        "a handful of draws each, not a draw per frame: {after:?}"
    );
}

#[gpui::test]
fn two_cached_views_with_decoding_pictures_never_redraw_each_other(cx: &mut TestAppContext) {
    // A decode running while its view (reused from its cache) draws nothing: its view is told
    // to draw again, to tell whether it still shows it. Each such view told at most once in a
    // while: two of them, each drawing only when told, would otherwise take turns, frame
    // after frame (an endless loop in a test window, as Noto's emoji did in the message list
    // and the picker).
    let reads = Reads::default();
    let pictures = items(2, &png(64, 64), SIDE, &reads);
    init(cx);
    let limits = Limits {
        decodes: 2,
        ..Limits::default()
    };
    cx.update(|cx| media::set_limits(limits, cx));
    let renders: [Rc<Cell<usize>>; 2] = [Rc::default(), Rc::default()];
    let (pair, cx) = cx.add_window_view(|_, cx| Pair {
        halves: std::array::from_fn(|i| {
            let pictures = pictures[i..=i].to_vec();
            let renders = Rc::clone(&renders[i]);
            cx.new(|_| Half {
                pictures,
                shown: false,
                renders,
            })
        }),
    });
    cx.run_until_parked();
    let halves = pair.read_with(cx, |p, _| p.halves.clone());
    let before = renders.each_ref().map(|r| r.get());

    // Each half starts its decode in turn, before either ends.
    for half in &halves {
        half.update(cx, |h, cx| {
            h.shown = true;
            cx.notify();
        });
    }
    let drawn = renders.each_ref().map(|r| r.get());
    assert!(
        drawn[0] - before[0] <= 3 && drawn[1] - before[1] <= 3,
        "each half drew for its change and once when told, not in turn: {before:?} -> {drawn:?}"
    );
    cx.run_until_parked();
    let now = snapshot(cx);
    assert_eq!((now.ready, now.decoding), (2, 0), "both loaded");
}

/// Three sizes of a picture whose server accepts the ask and never answers hold one decode, not
/// all three: another picture drawn after them starts at once.
#[gpui::test]
fn a_stalled_picture_at_many_sizes_never_holds_up_the_others(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let [stalled, other] = <[Item; 2]>::try_from(items(2, &png(64, 64), SIDE, &reads))
        .unwrap_or_else(|_| panic!("two"));
    let at = |side: f32| Item {
        size: gpui::size(px(side), px(side)),
        ..stalled.clone()
    };
    let pictures = vec![at(16.), at(24.), at(40.), other];
    init(cx);
    let (half, cx) = cx.add_window_view(|_, _| Half {
        pictures,
        shown: false,
        renders: Rc::default(),
    });
    // Drawn; no decode has run a step yet, as with a server that doesn't answer.
    let now = cx.update(|window, cx| {
        half.update(cx, |half, cx| {
            half.shown = true;
            cx.notify();
        });
        window.draw(cx).clear(cx);
        media::snapshot(cx)
    });
    assert_eq!(cx.update(|_, cx| media::limits(cx).decodes), 3);
    assert_eq!((now.decoding, now.waiting), (2, 2), "one each");
    // Answered: every size shows, from one read.
    cx.run_until_parked();
    let now = snapshot(cx);
    assert_eq!((now.ready, now.decoding, now.waiting), (4, 0, 0));
    assert_eq!(reads.count(), 2, "one read a picture");
}

/// Signed out: no picture stays, decoded or read.
#[gpui::test]
fn cleared_pictures_are_gone_and_read_again(cx: &mut TestAppContext) {
    let reads = Reads::default();
    let pictures = items(2, &png(64, 64), SIDE, &reads);
    init(cx);
    let (half, cx) = cx.add_window_view(|_, _| Half {
        pictures,
        shown: true,
        renders: Rc::default(),
    });
    cx.run_until_parked();
    assert_eq!((snapshot(cx).ready, reads.count()), (2, 2));
    half.update(cx, |half, cx| {
        half.shown = false;
        cx.notify();
    });
    cx.update(|_, cx| media::clear(cx));
    cx.run_until_parked();
    assert_eq!((snapshot(cx).ready, snapshot(cx).bytes), (0, 0));
    half.update(cx, |half, cx| {
        half.shown = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!((snapshot(cx).ready, reads.count()), (2, 4));
}
