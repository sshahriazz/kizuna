//! Avatars whose pictures wait for the host (G39, `MediaSource::once_ready`): a list of 50
//! rows by 10 people reads nothing and shows initials while the pictures can't be read (each
//! draw tells the host they are wanted), then reads each person's picture once, whatever sizes
//! it is drawn at, and decodes it once per size, however many rows show them and however often
//! they are drawn. The
//! host's side (one batched ask for the links) is `kizuna-session`'s `tests::faces`.

mod media_support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px,
    size,
};
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::media::{MediaSource, Readiness};
use media_support::{Reads, counted, init, png, redraw, sizes, snapshot};

/// The host's gate: shut until a test opens it, counting how often it is told it is wanted.
#[derive(Default)]
struct Gate {
    open: AtomicBool,
    wanted: AtomicUsize,
}

impl Readiness for Gate {
    fn ready(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    fn want(&self) {
        self.wanted.fetch_add(1, Ordering::SeqCst);
    }
}

/// Fifty message rows by ten people, each row's avatar at the message's size, and (`small`)
/// a second, smaller face of the same person beside it (a thread summary's).
struct Rows {
    people: Vec<Person>,
    small: bool,
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = (0..50).map(|row| {
            let who = &self.people[row % self.people.len()];
            div()
                .flex()
                .child(avatar(("row", row), who).avatar_size(AvatarSize::S32))
                .children(
                    self.small
                        .then(|| avatar(("small", row), who).avatar_size(AvatarSize::S20)),
                )
        });
        div().flex().flex_col().children(rows)
    }
}

#[gpui::test]
fn fifty_rows_by_ten_people_read_each_picture_once_and_only_once_ready(cx: &mut TestAppContext) {
    init(cx);
    let reads = Reads::default();
    let gate = Arc::new(Gate::default());
    let bytes = png(128, 128);
    let people: Vec<Person> = (0..10)
        .map(|n| {
            let source: MediaSource = counted(format!("avatar:{n}"), &bytes, &reads)
                .once_ready(Arc::clone(&gate) as Arc<dyn Readiness>);
            Person::new(&format!("acc-{n}"), format!("Person {n}")).picture(source)
        })
        .collect();
    let (view, cx) = cx.add_window_view(|_, _| Rows {
        people,
        small: false,
    });
    cx.simulate_resize(size(px(640.), px(4000.)));
    cx.run_until_parked();
    // Shut: initials, nothing read or filed, and the host told it is wanted.
    assert_eq!(reads.count(), 0, "nothing read before it can be");
    let held = snapshot(cx);
    assert_eq!((held.ready, held.waiting, held.decoding), (0, 0, 0));
    assert!(gate.wanted.load(Ordering::SeqCst) > 0, "the host was told");
    // Open (its link came): each person's picture is read and decoded once, at the avatar's
    // side in device pixels (32 at scale 2).
    gate.open.store(true, Ordering::SeqCst);
    redraw(cx);
    assert_eq!(reads.count(), 10, "one read per person, not per row");
    assert_eq!(sizes(&snapshot(cx)), vec![(64, 64); 10]);
    for _ in 0..3 {
        redraw(cx);
    }
    assert_eq!(reads.count(), 10, "drawn again: nothing read again");
    // A second size: one more decode per person, at its own side; still none per row.
    view.update(cx, |rows, cx| {
        rows.small = true;
        cx.notify();
    });
    cx.run_until_parked();
    redraw(cx);
    let mut decoded = sizes(&snapshot(cx));
    decoded.sort_unstable();
    let mut want = vec![(40, 40); 10];
    want.extend(vec![(64, 64); 10]);
    assert_eq!(decoded, want, "one decode per person per size");
    assert_eq!(reads.count(), 10, "one read per person, whatever sizes");
}
