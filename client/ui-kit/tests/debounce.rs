//! The search pause (docs/04 §7.2.1 `delay-search`): typing restarts the wait, so a word is one
//! search; the pause survives the tests' zeroed motion (input timing); Cancel drops it.

use std::time::Duration;

use gpui::{AppContext as _, Context, TestAppContext};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::form::Debounce;
use kizuna_ui_kit::theme::Preferences;

#[derive(Default)]
struct Field {
    pause: Debounce,
    sent: Vec<&'static str>,
}

impl Field {
    fn typed(&mut self, words: &'static str, cx: &mut Context<Self>) {
        self.pause
            .restart(cx, move |f: &mut Self, _| f.sent.push(words));
    }
}

fn delay(cx: &mut TestAppContext) -> Duration {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        cx.theme().motion.delay.search
    })
}

#[gpui::test]
fn a_word_typed_is_one_search_after_the_pause(cx: &mut TestAppContext) {
    let pause = delay(cx);
    assert!(!pause.is_zero(), "input timing is kept in tests");
    let field = cx.new(|_| Field::default());
    for words in ["a", "ad", "ada"] {
        field.update(cx, |f, cx| f.typed(words, cx));
        cx.executor().advance_clock(pause / 2);
        cx.run_until_parked();
    }
    assert!(
        field.read_with(cx, |f, _| f.sent.is_empty()),
        "still typing"
    );
    assert!(field.read_with(cx, |f, _| f.pause.waiting()));
    cx.executor().advance_clock(pause);
    cx.run_until_parked();
    assert_eq!(field.read_with(cx, |f, _| f.sent.clone()), ["ada"]);
    assert!(!field.read_with(cx, |f, _| f.pause.waiting()));
}

#[gpui::test]
fn cancel_drops_the_waiting_search(cx: &mut TestAppContext) {
    let pause = delay(cx);
    let field = cx.new(|_| Field::default());
    field.update(cx, |f, cx| {
        f.typed("ada", cx);
        f.pause.cancel();
    });
    cx.executor().advance_clock(pause * 2);
    cx.run_until_parked();
    assert!(field.read_with(cx, |f, _| f.sent.is_empty()));
    assert!(!field.read_with(cx, |f, _| f.pause.waiting()));
}
