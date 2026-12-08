//! The rail and the sidebar as cached views.
//!
//! The shell's state draws them (they are [`ShellView`] methods), but each
//! sits in its own view so GPUI can reuse last frame's layout and paint when
//! nothing they show changed: a key typed in the composer, a blink of the
//! caret or the pointer over the messages redraws only what changed.
//!
//! **When they draw again.** The shell notifies them whenever it changes
//! (see `ShellView::new`); the pointer entering or leaving one of their
//! controls notifies the part itself; and a window refresh (focus moving,
//! the theme or text size changing) draws every cached view.

use gpui::{
    AnyElement, Context, IntoElement, Render, StyleRefinement, Styled as _, WeakEntity, Window,
    div, px,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::tokens::layout;

use super::ShellView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Rail,
    Sidebar,
}

pub(super) struct ShellPart {
    shell: WeakEntity<ShellView>,
    part: Part,
}

impl ShellPart {
    pub(super) fn new(shell: WeakEntity<ShellView>, part: Part) -> Self {
        Self { shell, part }
    }

    /// The part's outer box, as its parent lays it out (a cached view is
    /// placed by this style, without drawing it).
    pub(super) fn style(part: Part) -> StyleRefinement {
        match part {
            Part::Rail => StyleRefinement::default()
                .flex_none()
                .w(px(layout::RAIL))
                .h_full(),
            Part::Sidebar => StyleRefinement::default().size_full(),
        }
    }
}

impl Render for ShellPart {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let part = self.part;
        self.shell
            .update(cx, |shell, cx| -> AnyElement {
                match part {
                    Part::Rail => shell.rail(&theme, cx).into_any_element(),
                    Part::Sidebar => shell.sidebar(&theme, cx).into_any_element(),
                }
            })
            // The shell is gone with its window.
            .unwrap_or_else(|_| div().into_any_element())
    }
}
