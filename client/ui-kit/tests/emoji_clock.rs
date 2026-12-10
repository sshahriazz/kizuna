//! The emoji clock in a headless window (docs/04 §8.8.3, §8.8.6; R1): a playing emoji redraws
//! its own row and no other (the rows are cached views, as the message list's are); a play
//! runs one cycle and the clock stops; at most `emoji-max-playing` play, the ninth stays
//! still and never plays later, and your own displaces the oldest someone-else's; nothing
//! starts under reduce motion, at zero `emoji-fps`, with the Animate switch off or in a window
//! that isn't focused; reduce motion turned on mid-play, or the window losing focus, leaves it
//! at rest; an emoji clipped out of view never takes a place, and one scrolled away mid-play
//! doesn't replay when it comes back; a sheet is drawn once. Every stop that must show the rest
//! frame is checked in what was painted, not only in the play's state.
//!
//! The art is `TestArt` (solid squares, 8 frames a cycle, a colour for the rest frame and a
//! shade for each sheet cell), drawn on the background executor as the real art is. Ticks are
//! delivered by advancing the test clock.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StyleRefinement, Styled as _, TestAppContext, Window, WindowHandle, div, px,
};
use kizuna_ui_kit::emoji::{
    self, Cause, EmojiArt, EmojiProps, EmojiSize, Playback, TestArt, animated_emoji, clock,
};
use kizuna_ui_kit::theme::Preferences;

/// Frames in a test animation.
const CELLS: u32 = 8;

/// One cached row holding one emoji; counts its renders.
struct Row {
    text: &'static str,
    playback: Playback,
    /// Drawn below the clip, out of view.
    hidden: bool,
    renders: Rc<Cell<usize>>,
}

impl Render for Row {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let props = EmojiProps {
            playback: Some(self.playback.clone()),
            ..EmojiProps::still(EmojiSize::Reaction)
        };
        let emoji = animated_emoji("emoji", self.text, props, window, cx);
        let shift = if self.hidden { px(200.) } else { px(0.) };
        div()
            .size(px(40.))
            .overflow_hidden()
            .child(div().mt(shift).child(emoji))
    }
}

struct List {
    rows: Vec<Entity<Row>>,
}

impl Render for List {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = self
            .rows
            .iter()
            .map(|row| AnyView::from(row.clone()).cached(StyleRefinement::default().size(px(40.))));
        div().flex().flex_col().children(rows)
    }
}

struct Fixture {
    window: WindowHandle<List>,
    rows: Vec<Entity<Row>>,
    renders: Vec<Rc<Cell<usize>>>,
    playbacks: Vec<Playback>,
    art: Arc<TestArt>,
}

/// A focused window of `texts.len()` rows, with the test art.
fn open(cx: &mut TestAppContext, texts: &[&'static str], hidden: &[usize]) -> Fixture {
    let art = Arc::new(TestArt::new(CELLS));
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        emoji::set_art(Some(Arc::clone(&art) as Arc<dyn EmojiArt>), cx);
    });
    let renders: Vec<Rc<Cell<usize>>> = texts.iter().map(|_| Rc::default()).collect();
    let playbacks: Vec<Playback> = texts.iter().map(|_| Playback::new()).collect();
    let window = cx.add_window({
        let (renders, playbacks) = (renders.clone(), playbacks.clone());
        let hidden = hidden.to_vec();
        let texts = texts.to_vec();
        move |_, cx| List {
            rows: texts
                .iter()
                .enumerate()
                .map(|(i, &text)| {
                    cx.new(|_| Row {
                        text,
                        playback: playbacks[i].clone(),
                        hidden: hidden.contains(&i),
                        renders: renders[i].clone(),
                    })
                })
                .collect(),
        }
    });
    window
        .update(cx, |_, window, _| window.activate_window())
        .expect("the window is open");
    cx.run_until_parked();
    let rows = window
        .update(cx, |list, _, _| list.rows.clone())
        .expect("the window is open");
    Fixture {
        window,
        rows,
        renders,
        playbacks,
        art,
    }
}

impl Fixture {
    /// Asks row `i` to play for `cause`, as the caller does at the moment, and redraws it.
    fn play(&self, cx: &mut TestAppContext, i: usize, cause: Cause) {
        let now = cx.update(|cx| clock::now(cx));
        self.playbacks[i].play(cause, now);
        self.rows[i].update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }

    /// `n` ticks of the clock.
    fn ticks(&self, cx: &mut TestAppContext, n: usize) {
        let fps = cx.update(|cx| kizuna_ui_kit::ActiveTheme::theme(cx).motion.emoji.fps);
        let tick = Duration::from_secs_f32(1.0 / fps.max(1.0)) + Duration::from_millis(1);
        for _ in 0..n {
            cx.executor().advance_clock(tick);
            cx.run_until_parked();
        }
    }

    fn read<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&Window, &gpui::App) -> R) -> R {
        self.window
            .update(cx, |_, window, cx| f(window, cx))
            .expect("the window is open")
    }

    fn playing(&self, cx: &mut TestAppContext) -> usize {
        self.read(cx, clock::playing)
    }

    fn ticking(&self, cx: &mut TestAppContext) -> bool {
        self.read(cx, clock::ticking)
    }

    fn reset(&self) {
        self.renders.iter().for_each(|r| r.set(0));
    }

    /// What was painted for row `i` last: the rest frame, or a cell of its sheet.
    fn painted(&self, i: usize) -> Option<[u8; 4]> {
        self.playbacks[i].painted()
    }

    /// Row `i` was painted mid-play: a sheet cell past the first.
    fn mid_play(&self, i: usize) -> bool {
        let painted = self.painted(i);
        (1..CELLS).any(|cell| painted == Some(TestArt::cell(cell, CELLS)))
    }
}

/// The rest frame, as painted.
const REST: Option<[u8; 4]> = Some(TestArt::REST);

#[gpui::test]
fn a_playing_emoji_redraws_its_own_row_only_and_stops_after_one_cycle(cx: &mut TestAppContext) {
    let f = open(cx, &["😀"; 10], &[]);
    f.play(cx, 0, Cause::Mine);
    assert_eq!(f.playing(cx), 1);
    assert!(f.ticking(cx), "the clock runs while something plays");
    f.reset();
    f.ticks(cx, 4);
    assert!(
        f.renders[0].get() >= 4,
        "its row redraws each tick: {}",
        f.renders[0].get()
    );
    let others: usize = f.renders[1..].iter().map(|r| r.get()).sum();
    assert_eq!(others, 0, "no other row redraws");
    assert!(f.mid_play(0), "a sheet cell is painted: {:?}", f.painted(0));
    f.ticks(cx, CELLS as usize + 2);
    assert_eq!(f.playing(cx), 0, "one cycle, then at rest");
    assert_eq!(f.painted(0), REST, "painted at rest");
    assert!(!f.ticking(cx), "and the clock stops");
    f.reset();
    f.ticks(cx, 3);
    assert_eq!(f.renders[0].get(), 0, "nothing redraws once it rests");
    // Played again: the sheet is the cached one.
    let sheets = f.art.sheets();
    f.play(cx, 0, Cause::Mine);
    assert_eq!(f.playing(cx), 1);
    assert_eq!(f.art.sheets(), sheets, "a sheet is drawn once and kept");
}

#[gpui::test]
fn the_ninth_stays_still_and_yours_displaces_someone_elses(cx: &mut TestAppContext) {
    let f = open(cx, &["😀"; 9], &[]);
    let cap = cx.update(|cx| {
        kizuna_ui_kit::ActiveTheme::theme(cx)
            .motion
            .emoji
            .max_playing
    });
    assert_eq!(cap, 8, "Matsuri's emoji-max-playing");
    for i in 0..8 {
        f.play(cx, i, Cause::Mine);
    }
    assert_eq!(f.playing(cx), 8);
    f.play(cx, 8, Cause::Mine);
    assert_eq!(f.playing(cx), 8, "the ninth of your own stays still");
    assert!(!f.playbacks[8].is_playing());
    f.ticks(cx, CELLS as usize + 2);
    assert!(!f.playbacks[8].is_playing(), "and never plays later");
    assert_eq!(f.playing(cx), 0);

    // Someone else's fills the last place; your own then takes it.
    for i in 0..7 {
        f.play(cx, i, Cause::Mine);
    }
    f.play(cx, 7, Cause::Others);
    assert_eq!(f.playing(cx), 8);
    f.play(cx, 8, Cause::Mine);
    assert!(
        f.playbacks[8].is_playing(),
        "yours displaces the oldest someone-else's"
    );
    assert!(!f.playbacks[7].is_playing(), "which goes back to rest");
    f.ticks(cx, 1);
    assert_eq!(f.painted(7), REST, "painted at rest");
}

#[gpui::test]
fn someone_elses_play_within_a_second_of_another_is_skipped(cx: &mut TestAppContext) {
    let f = open(cx, &["😀", "😂"], &[]);
    f.play(cx, 0, Cause::Others);
    f.play(cx, 1, Cause::Others);
    assert!(f.playbacks[0].is_playing());
    assert!(!f.playbacks[1].is_playing(), "the calm second (§8.8.3)");
}

#[gpui::test]
fn nothing_starts_under_reduce_motion_zero_fps_the_switch_or_an_unfocused_window(
    cx: &mut TestAppContext,
) {
    let f = open(cx, &["😀"], &[]);
    let stays_still = |f: &Fixture, cx: &mut TestAppContext, why: &str| {
        f.play(cx, 0, Cause::Mine);
        f.ticks(cx, 2);
        assert_eq!(f.playing(cx), 0, "{why}");
        assert!(!f.ticking(cx), "{why}: no timer");
    };
    cx.update(|cx| cx.set_reduce_motion(true));
    stays_still(&f, cx, "reduce motion");
    cx.update(|cx| cx.set_reduce_motion(false));

    cx.update(|cx| emoji::set_animate(false, cx));
    stays_still(&f, cx, "the Animate emoji switch");
    cx.update(|cx| emoji::set_animate(true, cx));

    cx.update(|cx| kizuna_ui_kit::theme::set_motion_zeroed(true, cx));
    stays_still(&f, cx, "zeroed motion (emoji-fps 0)");
    cx.update(|cx| kizuna_ui_kit::theme::set_motion_zeroed(false, cx));

    let other = cx.add_window(|_, _| List { rows: Vec::new() });
    other
        .update(cx, |_, window, _| window.activate_window())
        .expect("open");
    cx.run_until_parked();
    stays_still(&f, cx, "a window that isn't focused");
}

#[gpui::test]
fn a_play_pauses_at_rest_when_its_window_loses_focus(cx: &mut TestAppContext) {
    let f = open(cx, &["😀"], &[]);
    f.play(cx, 0, Cause::Mine);
    f.ticks(cx, 2);
    assert_eq!(f.playing(cx), 1);
    assert!(f.mid_play(0), "mid-play: {:?}", f.painted(0));
    let other = cx.add_window(|_, _| List { rows: Vec::new() });
    other
        .update(cx, |_, window, _| window.activate_window())
        .expect("open");
    cx.run_until_parked();
    f.ticks(cx, 2);
    assert_eq!(f.playing(cx), 0, "paused: at its rest frame");
    assert_eq!(f.painted(0), REST, "painted at rest");
    assert!(!f.playbacks[0].is_playing(), "a play cut off is dropped");
}

#[gpui::test]
fn an_emoji_out_of_view_never_takes_a_place(cx: &mut TestAppContext) {
    let f = open(cx, &["😀"], &[0]);
    f.play(cx, 0, Cause::Mine);
    f.ticks(cx, 2);
    assert_eq!(f.playing(cx), 0);
    assert_eq!(f.art.sheets(), 0, "and its sheet is never drawn");
}

#[gpui::test]
fn a_hover_loop_starts_no_cycle_after_hover_max(cx: &mut TestAppContext) {
    let f = open(cx, &["😀"], &[]);
    let (fps, max) = cx.update(|cx| {
        let m = kizuna_ui_kit::ActiveTheme::theme(cx).motion;
        (m.emoji.fps, m.emoji.hover_max)
    });
    let now = cx.update(|cx| clock::now(cx));
    f.playbacks[0].hover(true, now);
    f.rows[0].update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(f.playing(cx), 1, "the pointer resting on it loops it");
    let cycles = (max.as_secs_f32() * fps) as usize / CELLS as usize;
    f.ticks(cx, (cycles + 2) * CELLS as usize);
    assert_eq!(
        f.playing(cx),
        0,
        "past hover-max: it finishes its cycle and rests"
    );
}

#[gpui::test]
fn reduce_motion_turned_on_mid_play_leaves_it_at_rest(cx: &mut TestAppContext) {
    let f = open(cx, &["😀"], &[]);
    f.play(cx, 0, Cause::Mine);
    f.ticks(cx, 2);
    assert_eq!(f.playing(cx), 1, "mid-play");
    assert!(f.mid_play(0), "a sheet cell is painted: {:?}", f.painted(0));
    cx.update(|cx| cx.set_reduce_motion(true));
    f.ticks(cx, 2);
    assert_eq!(f.playing(cx), 0, "at rest, never a frame from the middle");
    assert_eq!(f.painted(0), REST, "painted at rest");
    assert!(!f.playbacks[0].is_playing(), "the play is dropped");
    assert!(!f.ticking(cx), "and the clock stops");
    cx.update(|cx| cx.set_reduce_motion(false));
    f.ticks(cx, 2);
    assert_eq!(
        f.playing(cx),
        0,
        "turning it off again doesn't resume the play"
    );
}

#[gpui::test]
fn a_row_scrolled_away_mid_play_doesnt_replay_when_it_comes_back(cx: &mut TestAppContext) {
    let f = open(cx, &["😀"], &[]);
    f.play(cx, 0, Cause::Mine);
    f.ticks(cx, 2);
    assert_eq!(f.playing(cx), 1);
    assert!(f.mid_play(0), "mid-play: {:?}", f.painted(0));
    f.rows[0].update(cx, |row, cx| {
        row.hidden = true;
        cx.notify();
    });
    // Unseen for a tick, its place is freed on the next.
    f.ticks(cx, 3);
    assert_eq!(f.playing(cx), 0, "out of view: its place is freed");
    f.rows[0].update(cx, |row, cx| {
        row.hidden = false;
        cx.notify();
    });
    cx.run_until_parked();
    f.ticks(cx, 2);
    assert_eq!(f.playing(cx), 0, "back in view: at rest, no replay");
    assert_eq!(f.painted(0), REST, "painted at rest");
    assert!(!f.playbacks[0].is_playing());
}
