//! The composer inside a scrolling page (moved from v1's editor and Gallery tests): it grows to
//! its share of the window, then scrolls inside with the caret in view, and the wheel or a
//! swipe over it never scrolls the page.

mod editor_support;

use editor_support::{open_page, swipe, wheel};
use gpui::{TestAppContext, VisualTestContext, point, px};

#[gpui::test]
fn a_long_message_scrolls_inside_the_composer(cx: &mut TestAppContext) {
    let (page, view, cx) = open_page(cx, 600.0);
    for _ in 0..40 {
        cx.simulate_input("a line of a long message");
        cx.simulate_keystrokes("shift-enter");
    }
    cx.simulate_input("the end");
    cx.run_until_parked();
    let geometry = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| {
            let (top, visible, scrolled) = v.text_box().expect("laid out");
            (top, visible, v.text_height().expect("laid out"), scrolled)
        })
    };
    let (top, visible, height, scrolled) = geometry(cx);
    assert!(
        visible <= px(240.0),
        "at most the composer's share (40 %) of the window: {visible:?}"
    );
    assert!(height > visible * 2.0, "the text is taller than the box");
    assert!(scrolled > px(0.0), "scrolled to the caret");
    let end = view.read_with(cx, |v, _| v.editor().text().len() - 1);
    let caret = view
        .read_with(cx, |v, _| v.caret_bounds(end))
        .expect("caret");
    assert!(
        caret.top() >= top && caret.bottom() <= top + visible + px(1.0),
        "the caret is in view: {caret:?} in {top:?}+{visible:?}"
    );
    // The wheel scrolls the composer and never the page.
    let over = point(px(400.0), top + visible / 2.0);
    wheel(cx, over, 100.0);
    assert_eq!(geometry(cx).3, scrolled - px(100.0));
    assert_eq!(page.read_with(cx, |p, _| p.seen.get()), 0);
    wheel(cx, over, 5000.0);
    assert_eq!(geometry(cx).3, px(0.0));
    wheel(cx, over, 50.0);
    assert_eq!(
        page.read_with(cx, |p, _| p.seen.get()),
        0,
        "not even at the top: a swipe never carries on into the page"
    );
    // Typing brings the caret back.
    cx.simulate_input("!");
    cx.run_until_parked();
    assert!(geometry(cx).3 > px(0.0));
}

#[gpui::test]
fn swiping_over_the_composer_never_scrolls_the_page(cx: &mut TestAppContext) {
    let (page, view, cx) = open_page(cx, 1200.0);
    for _ in 0..30 {
        cx.simulate_input("a line of a long message");
        cx.simulate_keystrokes("shift-enter");
    }
    cx.run_until_parked();
    let page_y = |cx: &mut VisualTestContext| page.read_with(cx, |p, _| p.scroll.offset().y);
    let inner =
        |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.text_box().expect("laid out").2);
    let (top, visible, _) = view.read_with(cx, |v, _| v.text_box().expect("laid out"));
    let over = point(px(700.0), top + visible / 2.0);
    let p0 = page_y(cx);
    let i0 = inner(cx);
    assert!(i0 > px(0.0), "the composer opened scrolled to its caret");
    swipe(cx, over, 20.0, 3);
    assert!(inner(cx) < i0, "the composer scrolled");
    assert_eq!(
        page_y(cx),
        p0,
        "the page is still while the composer scrolls"
    );
    swipe(cx, over, 400.0, 20);
    assert_eq!(inner(cx), px(0.0), "the composer at its top");
    assert_eq!(page_y(cx), p0, "the page is still past the composer's top");
    // Below the composer the page scrolls as usual.
    swipe(cx, point(px(700.0), top + visible + px(200.0)), -40.0, 3);
    assert!(
        page.read_with(cx, |p, _| p.seen.get()) > 0,
        "the page hears the wheel outside it"
    );
}
