//! Spoilers in a message's words (docs/04 §9.3 "Rich text"): hidden on a `bg-pressed` fill,
//! `radius-xs`, until the reader shows them; the author always reads their own.
//!
//! - **Pointer:** a click on a hidden spoiler shows it; a click on one shown hides it again.
//! - **Keyboard:** each spoiler has a Tab stop of its own beside the line's text (the line is one
//!   shaped text, so its words can't hold focus), a button named "Show spoiler" while hidden and
//!   "Hide spoiler, " and its words once shown, so a screen reader hears them; Enter or Space
//!   does what a click does. While it holds keyboard focus `ring-focus` is drawn round the
//!   spoiler's words, as a link's is.
//! - **Heard:** while one is hidden the line is heard with "(spoiler)" in its place (its words
//!   are drawn in the fill's colour, and never reach the accessibility tree).
//! - **Kept** while the line is drawn (the row's own state): a row scrolled far away and back,
//!   or the conversation opened again, hides them again.

use std::ops::Range;

use gpui::{
    AnyElement, App, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::press::{Layers, Paint, Press};
use crate::traits::Clickable as _;

/// A hidden spoiler's Tab stop.
pub const SHOW: &str = "Show spoiler";
/// The start of a shown spoiler's Tab stop's name ("Hide spoiler, the twist").
pub const HIDE: &str = "Hide spoiler";
/// A hidden spoiler in the line as a screen reader hears it (the view's quotes say the same).
pub const HIDDEN: &str = "(spoiler)";

/// `text` as a screen reader hears it: each hidden spoiler (`ranges` where `shown` is false)
/// heard as [`HIDDEN`], never its words.
pub(super) fn heard(text: &str, ranges: &[Range<usize>], shown: &[bool]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (range, shown) in ranges.iter().zip(shown) {
        if *shown || range.start < at {
            continue;
        }
        out.push_str(text.get(at..range.start).unwrap_or_default());
        out.push_str(HIDDEN);
        at = range.end;
    }
    out.push_str(text.get(at..).unwrap_or_default());
    out
}

/// Which of a line's spoilers the reader has shown.
#[derive(Debug, Default)]
pub(super) struct Shown(Vec<bool>);

impl Shown {
    /// Whether spoiler `i` shows.
    pub fn is_shown(&self, i: usize) -> bool {
        self.0.get(i).copied().unwrap_or(false)
    }

    /// Shows spoiler `i`, or hides it again.
    pub fn toggle(&mut self, i: usize) {
        if self.0.len() <= i {
            self.0.resize(i + 1, false);
        }
        self.0[i] = !self.0[i];
    }
}

/// Toggles spoiler `i` of the line whose state is `shown`, drawing its view again.
pub(super) fn toggle(shown: &Entity<Shown>, i: usize, cx: &mut App) {
    shown.update(cx, |shown, cx| {
        shown.toggle(i);
        cx.notify();
    });
}

/// The spoiler ranges of a line's runs, each `(len, spoiler)` in order: neighbouring spoiler
/// runs (part of one bold) are one spoiler.
pub(super) fn ranges(runs: impl IntoIterator<Item = (usize, bool)>) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut at = 0;
    for (len, spoiler) in runs {
        let end = at + len;
        if spoiler {
            match out.last_mut() {
                Some(last) if last.end == at => last.end = end,
                _ => out.push(at..end),
            }
        }
        at = end;
    }
    out
}

/// Spoiler `i`'s Tab stop beside a line's text: no size, a button named for what a press does
/// (`words` once shown), Enter or Space does `on_press`.
pub(super) fn spoiler_stop(
    i: usize,
    shown: bool,
    words: &str,
    focus: &FocusHandle,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let label = if shown {
        SharedString::from(format!("{HIDE}, {words}"))
    } else {
        SharedString::new_static(SHOW)
    };
    let stop = div()
        .id(ElementId::NamedInteger(
            SharedString::new_static("spoiler"),
            i as u64,
        ))
        .absolute()
        .size_0()
        .role(Role::Button)
        .aria_label(label);
    let layers = Layers {
        style: Paint::CLEAR,
        value: Paint::CLEAR,
        hover: Paint::CLEAR,
        pressed: Paint::CLEAR,
        disabled: Paint::CLEAR,
    };
    Press::default()
        .focusable(focus)
        .on_click(move |_, window, cx| on_press(window, cx))
        .wire(stop, &layers, window, cx)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_spoiler_is_heard_as_spoiler_and_a_shown_one_as_its_words() {
        let text = "The winner: 8 px, see the notes";
        let ranges = [12..16, 22..31];
        assert_eq!(
            heard(text, &ranges, &[false, false]),
            "The winner: (spoiler), see (spoiler)"
        );
        assert_eq!(
            heard(text, &ranges, &[true, false]),
            "The winner: 8 px, see (spoiler)"
        );
        assert_eq!(heard(text, &ranges, &[true, true]), text);
    }

    #[test]
    fn neighbouring_spoiler_runs_are_one_spoiler() {
        let runs = [(3, false), (4, true), (2, true), (1, false), (5, true)];
        assert_eq!(ranges(runs), vec![3..9, 10..15]);
        assert!(ranges([(4, false)]).is_empty());
    }

    #[test]
    fn a_spoiler_shows_and_hides_again() {
        let mut shown = Shown::default();
        assert!(!shown.is_shown(2));
        shown.toggle(2);
        assert!(shown.is_shown(2) && !shown.is_shown(0));
        shown.toggle(2);
        assert!(!shown.is_shown(2));
    }
}
