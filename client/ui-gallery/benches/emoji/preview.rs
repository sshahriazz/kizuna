//! The picker's preview phase of `bench-emoji`: the picker open over the reaction rows, its
//! preview playing an emoji while nothing else changes, so each tick redraws the preview's part
//! (the footer, a cached view of its own) and the views above it, never the grid or the header.

use gpui::{AnyWindowHandle, Entity, HeadlessAppContext, Keystroke, point, px, size};
use kizuna_ui_kit::emoji::{EmojiPicker, Opener, clock};
use kizuna_ui_kit::overlay::{Kind, Side};

use crate::report::Preview;
use crate::{Host, MEASURED, frame, ticks};

/// Frames for the picker's entrance (it fades the whole panel in) before anything is measured.
const ENTRANCE: usize = 30;

/// Opens the picker, moves its selection between its first two cells (each move plays that
/// cell's emoji once in the preview), and times the frames its clock ticked into without a key
/// press. The two emoji's sheets are rasterised once; frames that land one are its warm-up.
pub fn run(cx: &mut HeadlessAppContext, window: AnyWindowHandle, host: &Entity<Host>) -> Preview {
    let trigger = gpui::Bounds::new(point(px(20.), px(20.)), size(px(40.), px(24.)));
    cx.update_window(window, |_, window, cx| {
        host.update(cx, |h, cx| {
            h.slot.open(
                Kind::Popover,
                |h: &mut Host| &mut h.slot,
                move |window, cx| {
                    EmojiPicker::new(Opener::Reaction, trigger, Side::Below, window, cx)
                },
                window,
                cx,
            );
        });
    })
    .expect("window");
    for _ in 0..ENTRANCE {
        frame(cx, window, |_| {});
    }
    // ↓ from the search field selects the grid's first cell; then → and ← in turn.
    let mut keys = ["down", "right", "left"]
        .into_iter()
        .chain(["right", "left"].into_iter().cycle());
    let mut preview = Preview::default();
    for _ in 0..MEASURED {
        let idle = cx
            .update_window(window, |_, window, cx| clock::playing(window, cx) == 0)
            .expect("window");
        if idle {
            let key = keys.next().unwrap_or("right");
            cx.update_window(window, |_, window, cx| {
                window.dispatch_keystroke(Keystroke::parse(key).expect("a key"), cx);
            })
            .expect("window");
            preview.presses += 1;
        }
        let before = ticks(cx, window);
        let f = frame(cx, window, |_| {});
        if f.sheets > 0 {
            preview.warm.push(f);
        } else if !idle && ticks(cx, window) != before {
            preview.ticks.push(f.whole);
        }
    }
    preview
}
