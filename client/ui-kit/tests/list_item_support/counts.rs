//! Renders counted (docs/04 §7.3 rows 39–41, 48–49, §8.7): a thin root holding a thin region,
//! which holds the Inbox shortcut (a nav row whose icon is an `IconMoment` leaf), the sidebar's
//! channel rows in a cached view, and heavy content in a cached view beside them. One channel
//! row carries a mention badge with its `CountMotion`. Frames are delivered by hand (tests have
//! no frame loop) and never refresh the window, as a real display wouldn't.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, Hsla, IntoElement, Modifiers, ParentElement as _, Render,
    StyleRefinement, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::icon::{Icon, IconMoment, IconSize};
use kizuna_ui_kit::list_item::{CountMotion, nav_item};
use kizuna_ui_kit::motion::MomentPlayer;
use kizuna_ui_kit::theme::{self, Mode, Preferences};

use super::inside;

pub type Count = Rc<Cell<usize>>;

fn bump(count: &Count) {
    count.set(count.get() + 1);
}

/// Heavy content beside the rows: cached, it must never re-render for them.
pub struct Content {
    renders: Count,
}

impl Render for Content {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        div().size_full()
    }
}

/// The sidebar's channel rows, a cached region. "busy" shows its mentions with a badge.
pub struct Channels {
    renders: Count,
    pub mentions: u32,
    motion: CountMotion,
}

impl Render for Channels {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        div()
            .flex()
            .flex_col()
            .w(px(240.))
            .child(nav_item("general", "general").icon(Icon::Hash))
            .child(nav_item("design", "design").icon(Icon::Hash).unread(true))
            .child(nav_item("random", "random").icon(Icon::Hash).muted(true))
            .child(
                nav_item("busy", "busy")
                    .icon(Icon::Hash)
                    .badge_motion(&self.motion)
                    .mentions(self.mentions),
            )
    }
}

/// A region (the sidebar): thin and uncached, holding the Inbox shortcut, its cached rows and
/// the cached content beside them.
pub struct Region {
    channels: Entity<Channels>,
    content: Entity<Content>,
    inbox: Entity<IconMoment>,
    renders: Count,
}

impl Render for Region {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        let sidebar = div()
            .flex()
            .flex_col()
            .w(px(240.))
            .child(
                nav_item("inbox", "Inbox")
                    .moment(self.inbox.clone())
                    .count(3),
            )
            .child(
                self.channels
                    .clone()
                    .cached(StyleRefinement::default().w(px(240.)).h(px(200.))),
            );
        div().flex().gap(px(16.)).child(sidebar).child(
            self.content
                .clone()
                .cached(StyleRefinement::default().size(px(100.))),
        )
    }
}

/// The window's root, holding the region as a thin, uncached view.
pub struct Root {
    region: Entity<Region>,
    renders: Count,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        div().size_full().child(self.region.clone())
    }
}

/// Renders so far.
#[derive(Clone, Default)]
pub struct Counts {
    pub root: Count,
    pub region: Count,
    pub channels: Count,
    pub content: Count,
}

/// The renders of the root, the region, the cached rows and the cached content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub root: usize,
    pub region: usize,
    pub channels: usize,
    pub content: usize,
}

impl Counts {
    #[must_use]
    pub fn now(&self) -> Now {
        Now {
            root: self.root.get(),
            region: self.region.get(),
            channels: self.channels.get(),
            content: self.content.get(),
        }
    }
}

pub struct Counted {
    pub counts: Counts,
    pub channels: Entity<Channels>,
    pub inbox: Entity<IconMoment>,
}

/// The region in a headless window, light, with motion on (not zeroed), "busy" showing
/// `mentions`, and the pointer off the rows.
pub fn open(cx: &mut TestAppContext, mentions: u32) -> (Counted, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(false, cx);
    });
    let counts = Counts::default();
    let made = counts.clone();
    let (root, cx) = cx.add_window_view(move |_, cx| {
        let channels = cx.new(|_| Channels {
            renders: made.channels.clone(),
            mentions,
            motion: CountMotion::new(),
        });
        let content = cx.new(|_| Content {
            renders: made.content.clone(),
        });
        let inbox =
            cx.new(|_| IconMoment::new(Icon::Inbox, MomentPlayer::new()).icon_size(IconSize::Md));
        let region = cx.new(|_| Region {
            channels,
            content,
            inbox,
            renders: made.region.clone(),
        });
        Root {
            region,
            renders: made.root.clone(),
        }
    });
    cx.simulate_resize(size(px(640.), px(480.)));
    cx.run_until_parked();
    cx.simulate_mouse_move(point(px(600.), px(460.)), None, Modifiers::none());
    cx.run_until_parked();
    let (channels, inbox) = root.read_with(cx, |root, cx| {
        let region = root.region.read(cx);
        (region.channels.clone(), region.inbox.clone())
    });
    (
        Counted {
            counts,
            channels,
            inbox,
        },
        cx,
    )
}

/// Frames are this far apart.
pub const FRAME_MS: u64 = 8;

/// How many `FRAME_MS` frames `length` spans.
#[must_use]
pub fn frames_in(length: Duration) -> usize {
    usize::try_from(length.as_millis() / u128::from(FRAME_MS)).unwrap_or(usize::MAX)
}

/// `frames` frames `ms` apart: the clock, the frame callbacks, the renders; no refresh.
pub fn run(cx: &mut VisualTestContext, frames: usize, ms: u64) {
    for _ in 0..frames {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
}

/// The pointer over `name`'s centre (no refresh: only what the hover asks for redraws).
pub fn hover(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx
        .debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
        .center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
}

/// The theme's badge fill.
pub fn badge_fill(cx: &mut VisualTestContext) -> Hsla {
    cx.update(|_, cx| cx.theme().colors.badge_bg)
}

/// The badge's opacity on "busy" as last drawn: the strongest badge-coloured fill inside the
/// row, or `None` when nothing of the badge is drawn.
pub fn badge_alpha(cx: &mut VisualTestContext) -> Option<f32> {
    let row = cx.debug_bounds("busy").expect("the badge's row is drawn");
    let badge = badge_fill(cx);
    cx.update(|window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .filter(|quad| inside(&quad.bounds, row, scale))
            .filter_map(|quad| quad.background.as_solid())
            .filter(|c| {
                c.a > 0.0
                    && (c.h - badge.h).abs() < 0.01
                    && (c.s - badge.s).abs() < 0.01
                    && (c.l - badge.l).abs() < 0.01
            })
            .map(|c| c.a)
            .reduce(f32::max)
    })
}
