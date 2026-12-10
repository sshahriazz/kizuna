//! Emoji art reaching the screen in a headless window (docs/04 §8.8.6; R1): a frame uploads at
//! most 2 new sheets and 24 new stills a window, the rest landing in the frames after; a rest
//! frame whose raster fails, or panics (a file the rasteriser can't take), shows the emoji's
//! font still instead, drawn again by itself; a sheet that fails leaves the emoji at rest. A
//! view that comes back after drawing nothing a while counts its pictures as new uploads; a
//! playing emoji's view, reused between the clock's ticks while other frames sweep, doesn't.
//!
//! The art is `TestArt`, whose looks have their own colours, so what was painted says which
//! picture it was.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, StyleRefinement, Styled as _, TestAppContext, VisualTestContext, Window, div, px,
    size,
};
use kizuna_ui_kit::emoji::assets::{uploads_so_far, uploads_this_frame};
use kizuna_ui_kit::emoji::{
    self, Cause, EmojiArt, EmojiProps, EmojiSize, Look, Playback, TestArt, animated_emoji, catalog,
    clock, emoji_still,
};
use kizuna_ui_kit::theme::Preferences;

/// Frames in a test animation.
const CELLS: u32 = 8;
/// The caps a frame (`assets.rs`).
const SHEETS_A_FRAME: u32 = 2;
const STILLS_A_FRAME: u32 = 24;

/// Stills of `stills`, and animated emoji with their playbacks.
struct Bench {
    stills: Vec<SharedString>,
    playing: Vec<(SharedString, Playback)>,
    /// Drawn (else the window is empty).
    shown: bool,
}

impl Render for Bench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().flex_wrap().size_full();
        if !self.shown {
            return row;
        }
        for text in &self.stills {
            row = row.child(emoji_still(text.clone(), EmojiSize::Picker, window, cx));
        }
        for (i, (text, playback)) in self.playing.iter().enumerate() {
            let props = EmojiProps {
                playback: Some(playback.clone()),
                ..EmojiProps::still(EmojiSize::Reaction)
            };
            row = row.child(animated_emoji(
                ("playing", i),
                text.clone(),
                props,
                window,
                cx,
            ));
        }
        row
    }
}

/// `n` emoji in picker order, animated ones only if `animated`.
fn emoji(n: usize, animated: bool) -> Vec<SharedString> {
    catalog()
        .all()
        .iter()
        .filter(|e| !animated || e.animated)
        .take(n)
        .map(|e| SharedString::from(e.text.to_string()))
        .collect()
}

/// A focused window of `bench`, drawn by `art`.
fn open(cx: &mut TestAppContext, art: TestArt, bench: Bench) -> &mut VisualTestContext {
    open_with(cx, art, move |_, _| bench).1
}

/// A focused window of the view `build` makes, drawn by `art`.
fn open_with<V: Render>(
    cx: &mut TestAppContext,
    art: TestArt,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) -> (Entity<V>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        let art: Arc<dyn EmojiArt> = Arc::new(art);
        emoji::set_art(Some(art), cx);
    });
    let (view, cx) = cx.add_window_view(build);
    cx.simulate_resize(size(px(800.), px(600.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (view, cx)
}

/// The next display frame: what was waiting for one (`request_animation_frame`) is drawn.
fn frame(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
    });
    cx.run_until_parked();
}

/// A bench of `stills` and `animated` emoji, with their playbacks.
fn bench(stills: &[SharedString], animated: &[SharedString]) -> (Bench, Vec<Playback>) {
    let playing: Vec<(SharedString, Playback)> = animated
        .iter()
        .map(|t| (t.clone(), Playback::new()))
        .collect();
    let playbacks = playing.iter().map(|(_, p)| p.clone()).collect();
    let bench = Bench {
        stills: stills.to_vec(),
        playing,
        shown: true,
    };
    (bench, playbacks)
}

/// Asks every one of `playbacks` to play now (the window must be focused: a moment it isn't
/// is missed).
fn ask(playbacks: &[Playback], cx: &mut gpui::App) {
    let now = clock::now(cx);
    for p in playbacks {
        p.play(Cause::Mine, now);
    }
    cx.refresh_windows();
}

#[gpui::test]
fn a_frame_uploads_at_most_two_sheets_and_24_stills(cx: &mut TestAppContext) {
    let stills = emoji(60, false);
    let animated = emoji(5, true);
    // A first window draws them all, so every raster is in the picture cache...
    let (first, playbacks) = bench(&stills, &animated);
    let warm = open(cx, TestArt::new(CELLS), first);
    warm.update(|_, cx| ask(&playbacks, cx));
    warm.run_until_parked();
    for _ in 0..8 {
        frame(warm);
    }
    let playing = warm.update(|window, cx| clock::playing(window, cx));
    assert_eq!(playing, 5, "every sheet drawn");
    // ...then a second shows all of them in one frame: each is new to its atlas.
    let (mut second, playbacks) = bench(&stills, &animated);
    second.shown = false;
    let window = cx.add_window(move |_, _| second);
    window
        .update(cx, |_, window, cx| {
            window.activate_window();
            ask(&playbacks, cx);
        })
        .expect("open");
    cx.run_until_parked();
    window
        .update(cx, |bench, _, cx| {
            bench.shown = true;
            cx.notify();
        })
        .expect("open");
    cx.run_until_parked();
    let mut frames = Vec::new();
    for _ in 0..6 {
        let counts = window
            .update(cx, |_, window, cx| {
                let counts = uploads_this_frame(window, cx);
                window.simulate_next_frame(cx);
                counts
            })
            .expect("open");
        frames.push(counts);
        cx.run_until_parked();
    }
    for (sheets, stills) in &frames {
        assert!(*sheets <= SHEETS_A_FRAME, "{frames:?}");
        assert!(*stills <= STILLS_A_FRAME, "{frames:?}");
    }
    assert_eq!(
        frames.first(),
        Some(&(SHEETS_A_FRAME, STILLS_A_FRAME)),
        "the first frame meets both caps: {frames:?}"
    );
    let landed: u32 = frames.iter().map(|(_, s)| s).sum();
    assert!(
        landed >= 60,
        "the rest land in the frames after: {frames:?}"
    );
    let playing = window
        .update(cx, |_, window, cx| clock::playing(window, cx))
        .expect("open");
    assert_eq!(playing, 5, "every sheet too");
}

/// One animated emoji (😀) with its playback, drawn by `art`.
fn one(cx: &mut TestAppContext, art: TestArt) -> (Playback, &mut VisualTestContext) {
    let playback = Playback::new();
    let cx = open(
        cx,
        art,
        Bench {
            stills: Vec::new(),
            playing: vec![("\u{1f600}".into(), playback.clone())],
            shown: true,
        },
    );
    for _ in 0..3 {
        frame(cx);
    }
    (playback, cx)
}

#[gpui::test]
fn a_rest_frame_that_fails_shows_the_font_still(cx: &mut TestAppContext) {
    let (playback, _) = one(cx, TestArt::new(CELLS).failing(Look::Rest, false));
    assert_eq!(
        playback.painted(),
        Some(TestArt::GLYPH),
        "its font still, drawn again by itself"
    );
}

#[gpui::test]
fn a_rest_frame_whose_raster_panics_shows_the_font_still(cx: &mut TestAppContext) {
    let (playback, _) = one(cx, TestArt::new(CELLS).failing(Look::Rest, true));
    assert_eq!(playback.painted(), Some(TestArt::GLYPH), "never a crash");
}

#[gpui::test]
fn a_sheet_that_fails_leaves_the_emoji_at_rest(cx: &mut TestAppContext) {
    let (playback, cx) = one(cx, TestArt::new(CELLS).failing(Look::Sheet, false));
    assert_eq!(playback.painted(), Some(TestArt::REST));
    let now = cx.update(|_, cx| clock::now(cx));
    playback.play(Cause::Mine, now);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_millis(40));
        frame(cx);
    }
    assert_eq!(playback.painted(), Some(TestArt::REST), "no frame to show");
}

/// A bench shown or not (cached, as the message list's rows are, or drawn with its parent),
/// beside a still of its own that keeps frames drawing (and the picture cache sweeping) while
/// the bench draws nothing.
struct Comeback {
    stills: Entity<Bench>,
    shown: bool,
    cached: bool,
    own: SharedString,
}

impl Render for Comeback {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = div().flex().size_full().child(emoji_still(
            self.own.clone(),
            EmojiSize::Picker,
            window,
            cx,
        ));
        match (self.shown, self.cached) {
            (false, _) => row,
            (true, false) => row.child(self.stills.clone()),
            (true, true) => row.child(
                AnyView::from(self.stills.clone())
                    .cached(StyleRefinement::default().w(px(600.)).h(px(200.))),
            ),
        }
    }
}

#[gpui::test]
fn a_view_back_after_drawing_nothing_counts_its_pictures_again(cx: &mut TestAppContext) {
    let all = emoji(11, false);
    let (own, stills) = all.split_first().expect("emoji");
    let (bench, _) = bench(stills, &[]);
    let (view, cx) = open_with(cx, TestArt::new(CELLS), |_, cx| Comeback {
        stills: cx.new(|_| bench),
        shown: true,
        cached: false,
        own: own.clone(),
    });
    for _ in 0..3 {
        frame(cx);
    }
    // Hidden for frames that draw only the view's own still, past the cache's hold: the cache
    // drops the stills from the atlas, and GPUI frees their tiles (nothing paints them).
    for shown in [false, false, false, true] {
        cx.executor().advance_clock(Duration::from_secs(1));
        view.update(cx, |v, cx| {
            v.shown = shown;
            cx.notify();
        });
        cx.run_until_parked();
    }
    let (_, uploaded) = cx.update(|window, cx| uploads_this_frame(window, cx));
    assert_eq!(
        uploaded as usize,
        stills.len(),
        "each of the view's stills is uploaded again, and counted"
    );
}

/// A display frame at 60 Hz: the emoji clock's 30 fps ticks every other one.
const DISPLAY_FRAME: Duration = Duration::from_micros(16_667);

#[gpui::test]
fn a_playing_emoji_reused_between_its_ticks_uploads_nothing_new(cx: &mut TestAppContext) {
    let own = emoji(1, false);
    let animated = emoji(2, true);
    let (bench, playbacks) = bench(&[], &animated);
    let (view, cx) = open_with(cx, TestArt::new(CELLS), |_, cx| Comeback {
        stills: cx.new(|_| bench),
        shown: true,
        cached: true,
        own: own[0].clone(),
    });
    cx.update(|_, cx| ask(&playbacks, cx));
    cx.run_until_parked();
    for _ in 0..4 {
        frame(cx);
    }
    let (sheets, _) = cx.update(|window, cx| uploads_so_far(window, cx));
    assert_eq!(sheets, 2, "both sheets landed");
    // Every display frame draws the own still (the cache sweeps); the bench is reused, its
    // emoji painted all along, and drawn again only when the clock ticks: a sweep or more
    // apart from their last draw, every time.
    for _ in 0..8 {
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        cx.executor().advance_clock(DISPLAY_FRAME);
        frame(cx);
    }
    let playing = cx.update(|window, cx| clock::playing(window, cx));
    assert_eq!(playing, 2, "both still play");
    let (now, _) = cx.update(|window, cx| uploads_so_far(window, cx));
    assert_eq!(now, sheets, "no sheet counted as uploaded again");
}
