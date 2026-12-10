//! A reaction chip with motion and a tooltip in a headless window (docs/04 §8.8.5, §9.6, §7.3
//! rows 56 and 61): the pointer resting on it both loops its emoji and opens its tooltip naming
//! who reacted, through the element's one hover listener; the pointer leaving ends both;
//! keyboard focus reaching it plays its emoji once, and staying doesn't replay; at 0 it fades
//! out and then takes no space, so the chips after it close up.

mod panels_support;

use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use kizuna_ui_kit::chip::reaction_chip;
use kizuna_ui_kit::emoji::{self, EmojiArt, ReactionMotion, TestArt, clock};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::theme::Preferences;
use panels_support::{bounds, frame, hover, hover_nothing, ms, settle, tooltip};

struct Bench {
    motion: ReactionMotion,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().p(px(40.)).child(
            reaction_chip("chip", "😀", "grinning face", 2)
                .motion(&self.motion)
                .tooltip("Aiko and Mei reacted with :grinning:"),
        )
    }
}

fn playing(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| clock::playing(window, cx))
}

/// Past `delay-tooltip`, then a frame for the tooltip to draw.
fn wait_for_tooltip(cx: &mut VisualTestContext) {
    let delay = cx.update(|_, cx| cx.theme().motion.delay.tooltip);
    frame(cx, ms(delay));
    frame(cx, 16);
}

#[gpui::test]
fn the_pointer_resting_on_a_chip_loops_its_emoji_and_opens_its_tooltip(cx: &mut TestAppContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        let art: Arc<dyn EmojiArt> = Arc::new(TestArt::new(8));
        emoji::set_art(Some(art), cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| Bench {
        motion: ReactionMotion::settled(),
    });
    cx.simulate_resize(size(px(1000.), px(600.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert_eq!(playing(cx), 0, "at rest");

    hover(cx, "chip");
    wait_for_tooltip(cx);
    assert!(tooltip(cx).is_some(), "its tooltip opens");
    assert_eq!(playing(cx), 1, "and its emoji loops");

    hover_nothing(cx);
    settle(cx);
    assert!(
        tooltip(cx).is_none(),
        "the pointer leaving hides the tooltip"
    );
    assert_eq!(playing(cx), 0, "and its emoji ends its cycle at rest");
}

/// The emoji clock's ticks, `n` of them.
fn ticks(cx: &mut VisualTestContext, n: usize) {
    let fps = cx.update(|_, cx| cx.theme().motion.emoji.fps);
    for _ in 0..n {
        frame(cx, (1000.0 / fps) as u64 + 1);
    }
}

/// A row of two chips, the first focusable, each with its count and motion.
struct Row {
    root: FocusHandle,
    first: FocusHandle,
    counts: [u32; 2],
    motion: [ReactionMotion; 2],
}

impl Render for Row {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let chip = |i: usize, id: &'static str| {
            reaction_chip(id, "\u{1f600}", "grinning face", self.counts[i]).motion(&self.motion[i])
        };
        let row = div()
            .flex()
            .gap(px(4.))
            .p(px(40.))
            .child(chip(0, "first").focusable(&self.first))
            .child(chip(1, "second"));
        focus::window_keys(row.track_focus(&self.root).size_full())
    }
}

fn row(cx: &mut TestAppContext) -> (Entity<Row>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        let art: Arc<dyn EmojiArt> = Arc::new(TestArt::new(8));
        emoji::set_art(Some(art), cx);
    });
    let (row, cx) = cx.add_window_view(|window, cx| {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        Row {
            root,
            first: cx.focus_handle().tab_stop(true),
            counts: [1, 2],
            motion: [ReactionMotion::settled(), ReactionMotion::settled()],
        }
    });
    cx.simulate_resize(size(px(1000.), px(600.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (row, cx)
}

#[gpui::test]
fn keyboard_focus_on_a_chip_plays_its_emoji_once(cx: &mut TestAppContext) {
    let (_, cx) = row(cx);
    assert_eq!(playing(cx), 0, "at rest");
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    ticks(cx, 1);
    assert_eq!(playing(cx), 1, "focus from the keyboard plays it");
    ticks(cx, 12);
    assert_eq!(playing(cx), 0, "once");
    ticks(cx, 12);
    assert_eq!(playing(cx), 0, "staying focused doesn't replay");
}

#[gpui::test]
fn a_chip_at_zero_fades_out_and_the_row_closes_up(cx: &mut TestAppContext) {
    let (row, cx) = row(cx);
    let first = bounds(cx, "first").expect("drawn");
    row.update(cx, |r, cx| {
        r.counts[0] = 0;
        cx.notify();
    });
    cx.run_until_parked();
    let fading = bounds(cx, "second").expect("drawn");
    assert!(
        fading.left() > first.left(),
        "while it fades, it keeps its place"
    );
    settle(cx);
    let gone = row.read_with(cx, |r, _| r.motion[0].is_gone());
    assert!(gone, "faded out: its owner may drop it");
    let closed = bounds(cx, "second").expect("drawn");
    assert_eq!(
        closed.left(),
        first.left(),
        "the chip after it takes its place, with no gap left"
    );
    row.update(cx, |r, cx| {
        r.counts[0] = 1;
        cx.notify();
    });
    settle(cx);
    let back = row.read_with(cx, |r, _| r.motion[0].is_gone());
    assert!(!back, "a count rising again brings it back");
}
