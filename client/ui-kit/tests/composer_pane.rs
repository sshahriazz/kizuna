//! The composer's pane, in a headless GPUI window: files dragged over it show the card that says
//! what letting go does, over the whole pane, and only while they are over it; let go, the
//! owner gets where they are, or nothing where files are refused; and F6 stays on a pane with
//! nothing to focus (the read-only strip), its ring on the strip, and goes on from there.

use std::path::PathBuf;

use gpui::{
    Entity, ExternalPaths, FileDropEvent, FocusHandle, InputEvent as _, Pixels, Point,
    TestAppContext, VisualTestContext, point, px,
};
use kizuna_ui_kit::composer::{Dropping, file_drop, read_only_strip};
use kizuna_ui_kit::focus::Regions;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::theme::Preferences;

const LIST: &str = "list";
const COMPOSER: &str = "composer";

/// A pane 400 tall that takes files, over a composer you may only read, beside a list.
struct Pane {
    regions: Regions,
    row: FocusHandle,
    dropping: Dropping,
    dropped: Vec<Vec<PathBuf>>,
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let list = self.regions.container(LIST).clone();
        let composer = self.regions.container(COMPOSER).clone();
        let pane = div()
            .id("pane")
            .debug_selector(|| "pane".into())
            .h(px(400.0))
            .w_full()
            .child(
                div()
                    .track_focus(&list)
                    .child(div().id("row").track_focus(&self.row).child("A row")),
            )
            .child(div().track_focus(&composer).child(
                read_only_strip("strip", "You can read #deploys but not post.").region(&composer),
            ));
        let drop = move |paths: Vec<PathBuf>, _: &mut Window, cx: &mut App| {
            this.update(cx, |p, _| p.dropped.push(paths));
        };
        file_drop(pane, "pane", &self.dropping, drop, cx)
    }
}

fn open(dropping: Dropping, cx: &mut TestAppContext) -> (Entity<Pane>, &mut VisualTestContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (pane, cx) = cx.add_window_view(|_, cx| Pane {
        regions: Regions::new(&[LIST, COMPOSER], cx),
        row: cx.focus_handle().tab_stop(true),
        dropping,
        dropped: Vec::new(),
    });
    cx.run_until_parked();
    (pane, cx)
}

fn drag(event: FileDropEvent, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.dispatch_event(event.to_platform_input(), cx);
    });
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn over(position: Point<Pixels>, cx: &mut VisualTestContext) {
    let paths = ExternalPaths(vec![PathBuf::from("/a/plan.pdf"), PathBuf::from("/a/b.png")].into());
    drag(FileDropEvent::Entered { position, paths }, cx);
    drag(FileDropEvent::Pending { position }, cx);
}

/// Whether the card is painted, over the whole pane but its margin.
fn covered(cx: &mut VisualTestContext) -> bool {
    let pane = cx.debug_bounds("pane").expect("drawn");
    cx.debug_bounds("file-drop").is_some_and(|card| {
        let margin = card.top() - pane.top();
        margin < px(16.0) && card == pane.inset(margin)
    })
}

#[gpui::test]
fn files_dropped_on_the_pane_go_to_its_owner(cx: &mut TestAppContext) {
    let (pane, cx) = open(Dropping::Takes("Drop to attach to #design".into()), cx);
    assert!(!covered(cx), "nothing dragged, no card");
    over(point(px(20.0), px(300.0)), cx);
    assert!(covered(cx), "anywhere on the pane, the card covers it");
    drag(
        FileDropEvent::Submit {
            position: point(px(20.0), px(300.0)),
        },
        cx,
    );
    let dropped = pane.read_with(cx, |p, _| p.dropped.clone());
    assert_eq!(
        dropped,
        [[PathBuf::from("/a/plan.pdf"), PathBuf::from("/a/b.png")]]
    );
}

#[gpui::test]
fn files_refused_go_nowhere(cx: &mut TestAppContext) {
    let why = "You can read #deploys but not post.";
    let (pane, cx) = open(Dropping::Refuses(why.into()), cx);
    let position = point(px(20.0), px(20.0));
    over(position, cx);
    assert!(covered(cx), "it says why");
    drag(FileDropEvent::Submit { position }, cx);
    assert!(pane.read_with(cx, |p, _| p.dropped.is_empty()));
}

/// Someone types, then drags a file in from another app without the pointer ever moving over
/// the window: GPUI hovers nothing while the last input was a key.
#[gpui::test]
fn files_dragged_in_after_typing_are_taken(cx: &mut TestAppContext) {
    let (pane, cx) = open(Dropping::Takes("Drop to attach".into()), cx);
    cx.simulate_keystrokes("a");
    assert!(cx.update(|window, _| window.last_input_was_keyboard()));
    let position = point(px(20.0), px(300.0));
    let paths = ExternalPaths(vec![PathBuf::from("/a/plan.pdf")].into());
    drag(FileDropEvent::Entered { position, paths }, cx);
    assert!(covered(cx), "the card shows at once");
    drag(FileDropEvent::Submit { position }, cx);
    let dropped = pane.read_with(cx, |p, _| p.dropped.clone());
    assert_eq!(dropped, [[PathBuf::from("/a/plan.pdf")]]);
}

#[gpui::test]
fn files_dragged_away_drop_nothing(cx: &mut TestAppContext) {
    let (pane, cx) = open(Dropping::Takes("Drop to attach".into()), cx);
    over(point(px(20.0), px(20.0)), cx);
    drag(FileDropEvent::Exited, cx);
    assert!(!covered(cx), "the card goes with them");
    assert!(pane.read_with(cx, |p, _| p.dropped.is_empty()));
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
}

#[gpui::test]
fn f6_stays_on_a_pane_with_nothing_to_focus(cx: &mut TestAppContext) {
    let (pane, cx) = open(Dropping::Takes("Drop to attach".into()), cx);
    let mut on = Vec::new();
    for _ in 0..3 {
        cx.update(|window, cx| {
            pane.update(cx, |p, cx| p.regions.cycle(true, window, cx));
        });
        cx.run_until_parked();
        on.push(cx.update(|window, cx| {
            let pane = pane.read(cx);
            (
                pane.regions.current(window, cx),
                pane.row.is_focused(window),
            )
        }));
    }
    assert_eq!(
        on,
        [
            (Some(LIST), true),
            (Some(COMPOSER), false),
            (Some(LIST), true)
        ]
    );
}
