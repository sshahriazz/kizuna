//! Icon motion costs what docs/04 §7.4 and §8.7 allow, counted in a headless window:
//!
//! - **A moment is Leaf.** It re-renders only its own `IconMoment` view and the thin views
//!   above it, once per frame while it moves, and then nothing at all. The heavy content beside
//!   it, in a cached view, is never re-rendered. (GPUI 0.3.16 marks every ancestor of a
//!   notified view dirty, so the thin parents render with the leaf; and a cached view that
//!   re-renders re-renders every cached view inside it, so the views above the icon stay
//!   uncached and thin, and the cached content sits beside the icon, never above it.)
//! - **The loops are GPU.** A waiting loader or search never re-renders the view holding it.
//! - Under reduce motion a moment that only ends draws once; one that tints asks for frames only
//!   while the tint fades. With motion zeroed nothing animates. One moment at a time, the
//!   inbox at most once per `icon-quiet`, and the copied check swaps back after
//!   `delay-copied`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, StyleRefinement,
    Styled as _, TestAppContext, Window, WindowHandle, div, px,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::icon::{Icon, IconMoment, icon};
use kizuna_ui_kit::motion::MomentPlayer;
use kizuna_ui_kit::motion::icon::Moment;
use kizuna_ui_kit::theme::{self, Preferences};

type Count = Rc<Cell<usize>>;

fn bump(count: &Count) {
    count.set(count.get() + 1);
}

/// Heavy content beside the icon: cached, it must never re-render for a moment.
struct Content {
    renders: Count,
}

impl Render for Content {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        div().size_full()
    }
}

/// A region (a header, a composer): a thin view holding its cached content and the icon in
/// its own leaf view.
struct Region {
    content: Entity<Content>,
    icon: Entity<IconMoment>,
    renders: Count,
}

impl Render for Region {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        div()
            .flex()
            .child(
                self.content
                    .clone()
                    .cached(StyleRefinement::default().size(px(100.))),
            )
            .child(self.icon.clone())
    }
}

/// The window's root, holding the region as a thin, uncached view.
struct Root {
    region: Entity<Region>,
    renders: Count,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        div().size(px(300.)).child(self.region.clone())
    }
}

/// The renders of the root, the region and the content.
#[derive(Clone, Default)]
struct Counts {
    root: Count,
    region: Count,
    content: Count,
}

impl Counts {
    fn now(&self) -> [usize; 3] {
        [self.root.get(), self.region.get(), self.content.get()]
    }
}

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
}

/// A window with `glyph` as an icon moment inside a region.
fn open(cx: &mut TestAppContext, glyph: Icon) -> (WindowHandle<Root>, Counts, Entity<IconMoment>) {
    let counts = Counts::default();
    let content = cx.new({
        let renders = counts.content.clone();
        |_| Content { renders }
    });
    let moment = cx.new(|_| IconMoment::new(glyph, MomentPlayer::new()));
    let region = cx.new({
        let (renders, icon) = (counts.region.clone(), moment.clone());
        |_| Region {
            content,
            icon,
            renders,
        }
    });
    let window = cx.add_window({
        let renders = counts.root.clone();
        move |_, _| Root { region, renders }
    });
    cx.run_until_parked();
    (window, counts, moment)
}

/// `frames` frames `ms` apart: clock, frame callbacks, renders.
fn run<V: Render + 'static>(
    window: &WindowHandle<V>,
    cx: &mut TestAppContext,
    frames: usize,
    ms: u64,
) {
    for _ in 0..frames {
        cx.executor().advance_clock(Duration::from_millis(ms));
        window
            .update(cx, |_, window, cx| window.simulate_next_frame(cx))
            .expect("the window is open");
        cx.run_until_parked();
    }
}

const FRAME_MS: u64 = 8;

/// How many `FRAME_MS` frames `length` spans.
fn frames_in(length: Duration) -> usize {
    (length.as_millis() / u128::from(FRAME_MS)) as usize
}

/// Plays `play` on a fresh `glyph` and runs well past `length`: the renders it caused (the
/// root's; the region's are asserted equal) and that nothing rendered after.
fn renders_of(
    cx: &mut TestAppContext,
    glyph: Icon,
    length: Duration,
    play: impl FnOnce(&mut IconMoment, &mut Context<IconMoment>),
) -> usize {
    let (window, counts, moment) = open(cx, glyph);
    let [root, region, content] = counts.now();
    moment.update(cx, play);
    cx.run_until_parked();
    run(&window, cx, frames_in(length) + 20, FRAME_MS);
    let [root_after, region_after, content_after] = counts.now();
    let ticks = root_after - root;
    assert_eq!(
        region_after - region,
        ticks,
        "the region renders only with its leaf"
    );
    assert_eq!(content_after, content, "cached content never re-renders");
    run(&window, cx, 30, 16);
    assert_eq!(
        counts.now(),
        [root_after, region_after, content_after],
        "then nothing"
    );
    ticks
}

#[gpui::test]
fn a_moment_re_renders_its_leaf_and_thin_parents_never_cached_content(cx: &mut TestAppContext) {
    init(cx);
    let m = cx.update(|cx| cx.theme().motion);
    for (glyph, moment) in [
        (Icon::Send, Moment::Send),
        (Icon::Inbox, Moment::Inbox),
        (Icon::Chevron, Moment::Chevron { collapse: true }),
    ] {
        let length = moment.length(&m);
        assert!(!length.is_zero(), "{moment:?} has a length to test");
        let ticks = renders_of(cx, glyph, length, |icon, cx| match glyph {
            Icon::Send => icon.sent(cx),
            Icon::Inbox => icon.landed(cx),
            _ => icon.set_collapsed(true, cx),
        });
        assert!(ticks > 1, "{moment:?} moves: {ticks} renders");
        assert!(
            ticks <= frames_in(length) + 3,
            "{moment:?}: {ticks} renders over {length:?}, one a frame at most"
        );
    }
}

/// A view holding the two waiting loops.
struct Waiting {
    renders: Count,
}

impl Render for Waiting {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        div()
            .child(icon(Icon::Loader).waiting(true))
            .child(icon(Icon::Search).waiting(true))
    }
}

#[gpui::test]
fn the_waiting_loops_never_re_render_their_view(cx: &mut TestAppContext) {
    init(cx);
    let (spin, sway) = cx.update(|cx| {
        let d = &cx.theme().motion.duration;
        (d.spin.enter, d.loop_.enter)
    });
    assert!(!spin.is_zero() && !sway.is_zero(), "loops with a period");
    let renders = Count::default();
    let window = cx.add_window({
        let renders = renders.clone();
        move |_, _| Waiting { renders }
    });
    cx.run_until_parked();
    let first = renders.get();
    run(&window, cx, 60, 16);
    assert_eq!(renders.get(), first, "a second of waiting: no render");
}

#[gpui::test]
fn under_reduce_motion_an_ending_draws_once_and_a_tint_only_while_it_fades(
    cx: &mut TestAppContext,
) {
    init(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let m = cx.update(|cx| cx.theme().motion);
    let check = Moment::Check.length(&m);
    let ticks = renders_of(cx, Icon::Check, check, |icon, cx| {
        icon.set_checked(false, cx)
    });
    assert!(ticks <= 1, "unticked at once: {ticks} renders");

    let fade = m.icon.duration_tint;
    let hold = m.icon.duration_tint_hold;
    let tint = fade * 2 + hold;
    let ticks = renders_of(cx, Icon::Send, tint, |icon, cx| icon.sent(cx));
    assert!(ticks > 0, "the send tints");
    // Each fade's frames (rounded up), the play's first draw, the wake after the hold and the
    // rest at the end, and one spare: far fewer than the hold's own frames would add.
    let bound = (frames_in(fade) + 1) * 2 + 4;
    assert!(
        bound < frames_in(hold),
        "the bound would hide frames across the hold"
    );
    assert!(
        ticks <= bound,
        "{ticks} renders: frames only while the tint fades, one timer across the hold"
    );
}

#[gpui::test]
fn with_motion_zeroed_nothing_animates(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| theme::set_motion_zeroed(true, cx));
    cx.run_until_parked();
    let ticks = renders_of(cx, Icon::Send, Duration::ZERO, |icon, cx| icon.sent(cx));
    assert!(ticks <= 1, "{ticks} renders");
}

#[gpui::test]
fn one_moment_at_a_time_except_where_the_icon_carries_state(cx: &mut TestAppContext) {
    init(cx);
    let (_window, _counts, send) = open(cx, Icon::Send);
    send.update(cx, |icon, cx| {
        icon.sent(cx);
        icon.sent(cx);
    });
    assert_eq!(send.read_with(cx, |icon, _| icon.player().plays()), 1);

    let (_window, _counts, chevron) = open(cx, Icon::Chevron);
    chevron.update(cx, |icon, cx| {
        icon.set_collapsed(true, cx);
        icon.set_collapsed(false, cx);
    });
    assert_eq!(chevron.read_with(cx, |icon, _| icon.player().plays()), 2);
}

#[gpui::test]
fn the_inbox_dips_at_most_once_per_quiet_period(cx: &mut TestAppContext) {
    init(cx);
    let m = cx.update(|cx| cx.theme().motion);
    let (_window, _counts, inbox) = open(cx, Icon::Inbox);
    let plays = |cx: &mut TestAppContext| inbox.read_with(cx, |icon, _| icon.player().plays());
    inbox.update(cx, |icon, cx| icon.landed(cx));
    cx.executor()
        .advance_clock(Moment::Inbox.length(&m) + Duration::from_millis(1));
    inbox.update(cx, |icon, cx| icon.landed(cx));
    assert_eq!(plays(cx), 1, "quiet: the second dip is dropped");
    cx.executor().advance_clock(m.delay.icon_quiet);
    inbox.update(cx, |icon, cx| icon.landed(cx));
    assert_eq!(plays(cx), 2, "after icon-quiet it dips again");
}

#[gpui::test]
fn copied_swaps_to_a_check_and_back_after_its_delay(cx: &mut TestAppContext) {
    init(cx);
    let copied = cx.update(|cx| cx.theme().motion.delay.copied);
    let (_window, _counts, copy) = open(cx, Icon::Copy);
    copy.update(cx, |icon, cx| icon.copied(cx));
    assert_eq!(copy.read_with(cx, |icon, _| icon.shown()), Icon::Check);
    cx.executor().advance_clock(copied / 2);
    cx.run_until_parked();
    assert_eq!(
        copy.read_with(cx, |icon, _| icon.shown()),
        Icon::Check,
        "held"
    );
    cx.executor().advance_clock(copied);
    cx.run_until_parked();
    assert_eq!(
        copy.read_with(cx, |icon, _| icon.shown()),
        Icon::Copy,
        "back"
    );
}

#[gpui::test]
fn muting_swaps_the_bell_at_once_and_unmuting_swings_it(cx: &mut TestAppContext) {
    init(cx);
    let (_window, _counts, bell) = open(cx, Icon::Bell);
    bell.update(cx, |icon, cx| icon.set_muted(true, cx));
    assert_eq!(bell.read_with(cx, |icon, _| icon.shown()), Icon::BellOff);
    assert_eq!(
        bell.read_with(cx, |icon, _| icon.player().plays()),
        0,
        "no motion"
    );
    bell.update(cx, |icon, cx| icon.set_muted(false, cx));
    assert_eq!(bell.read_with(cx, |icon, _| icon.shown()), Icon::Bell);
    assert_eq!(
        bell.read_with(cx, |icon, _| icon.player().plays()),
        1,
        "it swings"
    );
}
