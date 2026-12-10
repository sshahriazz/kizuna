//! The stills phase of `bench-emoji`: a picker's worth of stills appearing at once, already
//! rasterised (as when the picker opens again: the picture cache holds them, this window's
//! atlas doesn't), so a draw uploads at most `STILLS_A_FRAME` (24) and the rest wait for the
//! next frames; then the same grid redrawn with nothing to upload. Each draw is timed by the
//! emoji's paint, where the uploads happen.
//!
//! The stills are rasterised first in a window of their own, which then closes: art landing
//! tells its view at once and headless GPUI draws then, one still a draw, where the app would
//! draw once a frame, so landing in the measured window they would never fill a draw.

use gpui::{
    AnyWindowHandle, AppContext as _, Context, Entity, HeadlessAppContext, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::emoji::{EmojiSize, emoji_still};
use kizuna_ui_kit::media;

use crate::report::Frame;
use crate::{GRID, HEIGHT, Host, PER_ROW, ROWS, STILL_FRAMES, WARM_UP, WIDTH, emoji, frame};

/// The stills, in the window that rasterises them.
struct Grid {
    texts: Vec<SharedString>,
}

impl Render for Grid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gap = cx.theme().space.s1;
        let mut grid = div().flex().flex_wrap().gap(gap);
        for text in &self.texts {
            grid = grid.child(emoji_still(text.clone(), EmojiSize::Picker, window, cx));
        }
        grid
    }
}

/// The frames that showed the grid of new stills, then those that redrew it.
pub fn run(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    host: &Entity<Host>,
) -> (Vec<Frame>, Vec<Frame>) {
    let texts = emoji(ROWS * PER_ROW, GRID, false);
    let other: AnyWindowHandle = cx
        .open_window(size(px(WIDTH), px(HEIGHT)), |_, cx| {
            cx.new(|_| Grid {
                texts: texts.clone(),
            })
        })
        .expect("headless window")
        .into();
    for _ in 0..WARM_UP {
        frame(cx, other, |_| {});
        let held = cx.update(|cx| media::snapshot(cx));
        if held.waiting + held.decoding == 0 {
            break;
        }
    }
    cx.update_window(other, |_, window, _| window.remove_window())
        .expect("window");
    cx.run_until_parked();

    cx.update(|cx| {
        host.update(cx, |h, cx| {
            h.grid = texts;
            cx.notify();
        });
    });
    let redraw = |cx: &mut gpui::App| host.update(cx, |_, cx| cx.notify());
    let shown = (0..STILL_FRAMES)
        .map(|_| frame(cx, window, redraw))
        .collect();
    let redrawn = (0..STILL_FRAMES)
        .map(|_| frame(cx, window, redraw))
        .collect();
    (shown, redrawn)
}
