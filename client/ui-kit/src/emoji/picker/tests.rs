//! The picker's preview and parts in a headless window, with the test art (8 frames a cycle)
//! and real motion: the keyboard takes the preview from the pointer (its emoji plays once; the
//! pointer's loop ends at rest, its state kept); a preview tick redraws the footer alone, never
//! the header or the grid; crossing into a category says it in the live region; and an open
//! picker with nothing playing (or nothing allowed to: reduce motion, the Animate switch off)
//! schedules nothing, no timer and no frame, so the window draws nothing more. The selected tab
//! follows the wheel and the keyboard; the pointer coming back to an emoji loops it again.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Bounds, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, ScrollDelta, ScrollEvent, Styled as _, TestAppContext, VisualTestContext, Window, div,
    point, px, size,
};

use super::{EmojiPicker, Opener};
use crate::emoji::catalog::{Ref, catalog};
use crate::emoji::{EmojiArt, Playback, TestArt, clock, set_art};
use crate::overlay::{Kind, Side, Slot};
use crate::theme::Preferences;
use crate::{ActiveTheme as _, focus};

const CELLS: u32 = 8;

struct Host {
    root: FocusHandle,
    slot: Slot<EmojiPicker>,
    /// Draws of the window's root: any view told to draw again draws it too.
    renders: usize,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let root = div().track_focus(&self.root).size_full();
        focus::window_keys(root).children(self.slot.render())
    }
}

/// A focused window with the picker open, the test art and the theme's own motion.
fn open(cx: &mut TestAppContext) -> (Entity<EmojiPicker>, &mut VisualTestContext) {
    let (_, picker, cx) = open_in(cx);
    (picker, cx)
}

/// [`open`], with the window's root.
fn open_in(cx: &mut TestAppContext) -> (Entity<Host>, Entity<EmojiPicker>, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::init(Preferences::default(), cx);
        let art: Arc<dyn EmojiArt> = Arc::new(TestArt::new(CELLS));
        set_art(Some(art), cx);
    });
    let (host, cx) = cx.add_window_view(|window, cx| {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        Host {
            slot: Slot::new(&root),
            root,
            renders: 0,
        }
    });
    cx.simulate_resize(size(px(800.), px(700.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let trigger = Bounds::new(point(px(20.), px(20.)), size(px(40.), px(24.)));
    let picker = host.update_in(cx, |h, window, cx| {
        h.slot.open(
            Kind::Popover,
            |h: &mut Host| &mut h.slot,
            move |window, cx| EmojiPicker::new(Opener::Reaction, trigger, Side::Below, window, cx),
            window,
            cx,
        )
    });
    cx.run_until_parked();
    (host, picker, cx)
}

/// `n` ticks of the emoji clock.
fn ticks(cx: &mut VisualTestContext, n: u32) {
    let fps = cx.update(|_, cx| cx.theme().motion.emoji.fps);
    let tick = Duration::from_secs_f32(1.0 / fps.max(1.0)) + Duration::from_millis(1);
    for _ in 0..n {
        cx.executor().advance_clock(tick);
        cx.run_until_parked();
    }
}

/// The first two cells whose emoji animate, and their emoji.
fn animated(picker: &Entity<EmojiPicker>, cx: &mut VisualTestContext) -> [(usize, Ref); 2] {
    picker.read_with(cx, |p, _| {
        let found: Vec<(usize, Ref)> = (0..p.grid.len())
            .filter_map(|n| {
                let (_, _, cell) = p.grid.cell(n)?;
                catalog()
                    .get(cell.shown)
                    .is_some_and(|e| e.animated)
                    .then_some((n, cell.shown))
            })
            .take(2)
            .collect();
        [found[0], found[1]]
    })
}

/// The preview's playback of `emoji`, if it has one.
fn playback(picker: &Entity<EmojiPicker>, emoji: Ref, cx: &mut VisualTestContext) -> Playback {
    picker.read_with(cx, |p, _| {
        p.preview
            .iter()
            .flatten()
            .find(|(e, _)| *e == emoji)
            .map(|(_, playback)| playback.clone())
            .expect("the preview has it")
    })
}

fn shown(picker: &Entity<EmojiPicker>, cx: &mut VisualTestContext) -> Option<Ref> {
    picker.read_with(cx, |p, _| p.preview[0].as_ref().map(|(e, _)| *e))
}

#[gpui::test]
fn the_keyboard_takes_the_preview_from_the_pointer(cx: &mut TestAppContext) {
    let (picker, cx) = open(cx);
    let [(a, emoji_a), (b, emoji_b)] = animated(&picker, cx);
    picker.update(cx, |p, cx| p.hover(a, true, cx));
    cx.run_until_parked();
    ticks(cx, 2);
    assert_eq!(shown(&picker, cx), Some(emoji_a), "the pointer's cell");
    let looping = playback(&picker, emoji_a, cx);
    assert!(looping.is_playing(), "the pointer resting on A loops it");

    picker.update_in(cx, |p, window, cx| {
        window.focus(&p.grid_focus, cx);
        p.go(b, cx);
    });
    cx.run_until_parked();
    ticks(cx, 1);
    assert_eq!(shown(&picker, cx), Some(emoji_b), "the latest input's cell");
    let once = playback(&picker, emoji_b, cx);
    assert!(once.is_playing(), "B plays");
    assert_eq!(
        playback(&picker, emoji_a, cx).id(),
        looping.id(),
        "A's playback is kept, not thrown away"
    );
    ticks(cx, CELLS + 2);
    assert!(!once.is_playing(), "B played once");
    assert!(!looping.is_playing(), "A isn't left mid-loop");
    let now = cx.update(|_, cx| clock::now(cx));
    assert_eq!(
        looping.wants(now, Duration::from_secs(1)),
        None,
        "nor wants to loop again: the pointer's hover ended"
    );
    let playing = cx.update(|window, cx| clock::playing(window, cx));
    assert_eq!(playing, 0);
}

#[gpui::test]
fn a_preview_tick_redraws_the_footer_alone(cx: &mut TestAppContext) {
    let (picker, cx) = open(cx);
    let [(a, _), _] = animated(&picker, cx);
    // On the grid, as the keyboard would be.
    picker.update_in(cx, |p, window, cx| window.focus(&p.grid_focus, cx));
    picker.update(cx, |p, cx| p.hover(a, true, cx));
    cx.run_until_parked();
    // Past the picker's own entrance, which fades the whole panel in.
    ticks(cx, 15);
    let renders = |cx: &mut VisualTestContext| {
        picker.read_with(cx, |p, cx| {
            let parts = p.parts.as_ref().expect("drawn");
            [&parts.header, &parts.grid, &parts.footer].map(|part| part.read(cx).renders)
        })
    };
    let before = renders(cx);
    ticks(cx, 4);
    let after = renders(cx);
    assert_eq!(after[0], before[0], "the header isn't redrawn");
    assert_eq!(after[1], before[1], "the grid isn't redrawn");
    assert!(after[2] >= before[2] + 4, "the footer is, each tick");
}

#[gpui::test]
fn crossing_into_a_category_says_it(cx: &mut TestAppContext) {
    let (picker, cx) = open(cx);
    let (first, next) = picker.read_with(cx, |p, _| {
        let first = p.grid.first_cell(0).expect("Frequently used");
        let next = p.grid.first_cell(1).expect("Smileys and emotion");
        (first, next)
    });
    picker.update_in(cx, |p, window, cx| {
        window.focus(&p.grid_focus, cx);
        p.go(first, cx);
    });
    let said = |cx: &mut VisualTestContext| picker.read_with(cx, |p, _| p.live_words());
    assert_eq!(said(cx), None, "within a category, nothing");
    picker.update(cx, |p, cx| p.go(next, cx));
    assert_eq!(said(cx).as_deref(), Some("Smileys and emotion"));
    picker.update(cx, |p, cx| p.go(next + 1, cx));
    assert_eq!(
        said(cx).as_deref(),
        Some("Smileys and emotion"),
        "unchanged within it, so not said again"
    );
}

/// `seconds` of display frames (60 a second): the clock moves on, timers fire, frame
/// callbacks run and whatever they told to draw draws.
fn frames(cx: &mut VisualTestContext, seconds: u32) {
    for _ in 0..seconds * 60 {
        cx.executor().advance_clock(Duration::from_secs(1) / 60);
        cx.run_until_parked();
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
}

/// After `settle` seconds, `seconds` more draw nothing: no view was told to draw again, by a
/// timer, a frame callback or anything else, and the emoji clock never ticked.
fn draws_nothing(host: &Entity<Host>, cx: &mut VisualTestContext, why: &str) {
    frames(cx, 2);
    let renders = host.read_with(cx, |h, _| h.renders);
    let ticks = cx.update(|window, cx| clock::ticks(window, cx));
    frames(cx, 10);
    assert_eq!(
        host.read_with(cx, |h, _| h.renders),
        renders,
        "{why}: drew again"
    );
    assert_eq!(
        cx.update(|window, cx| clock::ticks(window, cx)),
        ticks,
        "{why}: ticked"
    );
    assert_eq!(
        cx.update(|window, cx| clock::playing(window, cx)),
        0,
        "{why}"
    );
}

#[gpui::test]
fn an_idle_open_picker_schedules_nothing(cx: &mut TestAppContext) {
    let (host, picker, cx) = open_in(cx);
    draws_nothing(&host, cx, "the search field focused");
    picker.update_in(cx, |p, window, cx| window.focus(&p.grid_focus, cx));
    draws_nothing(&host, cx, "the grid focused");
}

#[gpui::test]
fn a_hovered_emoji_schedules_nothing_under_reduce_motion_or_the_switch_off(
    cx: &mut TestAppContext,
) {
    let (host, picker, cx) = open_in(cx);
    let [(a, _), (b, _)] = animated(&picker, cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    picker.update(cx, |p, cx| p.hover(a, true, cx));
    draws_nothing(&host, cx, "reduce motion");
    picker.update(cx, |p, cx| p.hover(a, false, cx));
    cx.update(|_, cx| {
        cx.set_reduce_motion(false);
        crate::emoji::set_animate(false, cx);
    });
    picker.update(cx, |p, cx| p.hover(b, true, cx));
    draws_nothing(&host, cx, "the Animate switch off");
}

/// The tab the header shows, and the one in view.
fn tabs(
    picker: &Entity<EmojiPicker>,
    cx: &mut VisualTestContext,
) -> (Option<usize>, Option<usize>) {
    picker.read_with(cx, |p, _| (p.tab_drawn.get(), p.tab_in_view()))
}

#[gpui::test]
fn the_wheel_over_the_grid_scrolls_it_and_the_tab_follows(cx: &mut TestAppContext) {
    let (picker, cx) = open(cx);
    assert_eq!(tabs(&picker, cx), (Some(0), Some(0)), "Frequently used");
    let over = cx
        .debug_bounds("emoji-cell-0")
        .expect("the first cell")
        .center();
    // GPUI calls the list's scroll handler while it holds the list's state: reading it there
    // panicked ("already mutably borrowed").
    for _ in 0..4 {
        cx.simulate_event(ScrollEvent {
            position: over,
            delta: ScrollDelta::Pixels(point(px(0.), px(-200.))),
            ..ScrollEvent::default()
        });
        cx.run_until_parked();
    }
    let (drawn, in_view) = tabs(&picker, cx);
    assert_ne!(in_view, Some(0), "scrolled past Frequently used");
    assert_eq!(drawn, in_view, "the header shows the tab in view");
}

#[gpui::test]
fn the_tab_follows_the_keyboard_across_categories(cx: &mut TestAppContext) {
    let (picker, cx) = open(cx);
    picker.update_in(cx, |p, window, cx| window.focus(&p.grid_focus, cx));
    let mut crossed = false;
    for _ in 0..30 {
        picker.update(cx, |p, cx| p.go(p.cursor + super::COLUMNS, cx));
        cx.run_until_parked();
        // The list scrolls the cell into view as it lays out; the tab is checked the frame
        // after.
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        let (drawn, in_view) = tabs(&picker, cx);
        assert_eq!(drawn, in_view, "the header shows the tab in view");
        crossed |= in_view != Some(0);
    }
    assert!(crossed, "the keyboard went past Frequently used");
}

#[gpui::test]
fn coming_back_to_an_emoji_loops_it_again(cx: &mut TestAppContext) {
    let (picker, cx) = open(cx);
    let [(a, emoji_a), (b, _)] = animated(&picker, cx);
    picker.update(cx, |p, cx| p.hover(a, true, cx));
    ticks(cx, 2);
    // To B: the pointer comes onto B before it leaves A.
    picker.update(cx, |p, cx| {
        p.hover(b, true, cx);
        p.hover(a, false, cx);
    });
    ticks(cx, CELLS + 2);
    // Back to A, again onto it before leaving B.
    picker.update(cx, |p, cx| {
        p.hover(a, true, cx);
        p.hover(b, false, cx);
    });
    ticks(cx, 2);
    assert_eq!(shown(&picker, cx), Some(emoji_a));
    let looping = playback(&picker, emoji_a, cx);
    assert!(looping.is_playing(), "A loops again");
    ticks(cx, CELLS + 2);
    assert!(
        looping.is_playing(),
        "and keeps looping while the pointer rests on it"
    );
}
