//! The text field (docs/04 §9.3 *Text field*): the editor's box with what sits at its end.
//!
//! The [`TextEditor`] draws the box, the text, the leading icon and a unit, and keeps room at
//! its end; this view draws the trailing button over that room, as the editor's sibling, so
//! screen readers hear a field and then a button, never a button inside a field:
//!
//! - **Clear** ([`Trailing::Clear`]): an `x` icon button (`size-control-sm`, a full target),
//!   shown while there is text to clear. It isn't a Tab stop: the keyboard clears with Esc in
//!   a search field, or by selecting and deleting.
//! - **Show** ([`Trailing::Reveal`], secret fields): a toggle button, `eye` while the secret is
//!   hidden and `eye-off` while it shows, a Tab stop after the field. Shown, a secret is still
//!   never copied (`TextEditor::set_revealed`).
//!
//! A **search field** ([`TextField::search`]) has a leading `search` icon and a clear button.
//! Esc clears it, and a second Esc goes on to close what it is in. While a search waits on the
//! server (shown after `delay-pending`, the caller's timer) its icon sways
//! ([`TextField::set_searching`]); [`TextField::search_sent`] keeps that timer and hands the
//! caller the moment "Searching…" goes to the live region. A filter over a list beside it ([`TextField::filter`], the shortcut sheet's)
//! is a search field whose ↑ ↓ go on to the list.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Task, Window, div,
    prelude::FluentBuilder,
};

use crate::button::{IconButtonSize, icon_button};
use crate::icon::Icon;
use crate::traits::{Clickable as _, Disableable as _, Toggleable as _};
use crate::{ActiveTheme as _, Dismiss, TextEditor};

/// What sits at the end of a text field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Trailing {
    #[default]
    None,
    /// A clear button while there is text.
    Clear,
    /// A secret's show toggle.
    Reveal,
}

/// A text field: an editor and its trailing button. Make it with `cx.new` and one of
/// [`TextField::new`], [`TextField::single_line`], [`TextField::search`] or
/// [`TextField::secret`]; set the text, hint and error on [`TextField::editor`], and put it in
/// a [`FormField::text`](super::FormField::text).
pub struct TextField {
    editor: Entity<TextEditor>,
    trailing: Trailing,
    /// Esc clears the text before it closes anything.
    search: bool,
    /// The show toggle's Tab stop.
    reveal: FocusHandle,
    /// The trailing button's name ("Clear search", "Show token").
    button_name: SharedString,
    /// The search on its way: the wait before its icon sways.
    search_wait: Option<Task<()>>,
}

impl Focusable for TextField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.read(cx).focus_handle().clone()
    }
}

impl TextField {
    /// A field around the editor `make` builds, with `trailing` at its end.
    pub fn new(
        trailing: Trailing,
        cx: &mut Context<Self>,
        make: impl FnOnce(&mut Context<TextEditor>) -> TextEditor,
    ) -> Self {
        let editor = cx.new(|cx| {
            let mut editor = make(cx);
            editor.set_end_room(trailing != Trailing::None);
            editor
        });
        let label = editor.read(cx).label().clone();
        let verb = match trailing {
            Trailing::Reveal => "Show",
            Trailing::None | Trailing::Clear => "Clear",
        };
        Self {
            editor,
            trailing,
            search: false,
            reveal: cx.focus_handle().tab_stop(true),
            button_name: format!("{verb} {}", in_sentence(&label)).into(),
            search_wait: None,
        }
    }

    /// A one-line field named `label`.
    pub fn single_line(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self::new(Trailing::None, cx, |cx| TextEditor::single_line(label, cx))
    }

    /// A field over several lines named `label` (a description), saying `placeholder` while
    /// empty: three lines tall, growing with its text (§9.3 *Text field*, Multi-line). Enter
    /// starts a new line.
    pub fn multi_line(
        label: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new(Trailing::None, cx, |cx| {
            TextEditor::multi_line(label, cx).placeholder(placeholder)
        })
    }

    /// A search field named `label`: a leading `search` icon, a clear button, Esc clears.
    pub fn search(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let mut field = Self::new(Trailing::Clear, cx, |cx| {
            TextEditor::single_line(label, cx).leading(Icon::Search)
        });
        field.search = true;
        field
    }

    /// A search field named `label` over a list beside it (the shortcut sheet's filter, the
    /// emoji picker's search): as [`Self::search`], and its ↑ ↓ go on to the views around it
    /// (`MoveUp`, `MoveDown`), so ↓ can move into the list.
    pub fn filter(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let mut field = Self::new(Trailing::Clear, cx, |cx| {
            TextEditor::single_line(label, cx)
                .leading(Icon::Search)
                .pass_arrows()
        });
        field.search = true;
        field
    }

    /// A secret field named `label` (a token, a key), with its show toggle.
    pub fn secret(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self::new(Trailing::Reveal, cx, |cx| TextEditor::secret(label, cx))
    }

    /// The editor: its text, hint, error, and its events.
    #[must_use]
    pub const fn editor(&self) -> &Entity<TextEditor> {
        &self.editor
    }

    /// A search is waiting on the server: its icon sways (call it after `delay-pending`, and
    /// again with `false` when results arrive).
    pub fn set_searching(&mut self, searching: bool, cx: &mut Context<Self>) {
        self.editor.update(cx, |e, cx| e.set_waiting(searching, cx));
    }

    /// A search went to the server: once it has waited `delay-pending` its icon sways and
    /// `waited` runs (the caller says "Searching…" to the live region). A search sent before
    /// the last was answered takes its place; [`Self::search_answered`] ends it.
    pub fn search_sent(&mut self, waited: impl FnOnce(&mut App) + 'static, cx: &mut Context<Self>) {
        let delay = cx.theme().motion.delay.pending;
        self.search_wait = Some(cx.spawn(async move |field, cx| {
            cx.background_executor().timer(delay).await;
            let swayed = field.update(cx, |field, cx| field.set_searching(true, cx));
            if swayed.is_ok() {
                cx.update(waited);
            }
        }));
    }

    /// The search on its way was answered (or dropped): the icon stops.
    pub fn search_answered(&mut self, cx: &mut Context<Self>) {
        self.search_wait = None;
        self.set_searching(false, cx);
    }

    /// Whether the icon sways now (tests).
    #[must_use]
    pub fn searching(&self, cx: &App) -> bool {
        self.editor.read(cx).is_waiting()
    }

    /// Esc in a search field: clears the text, or, when there is none, goes on to close what
    /// the field is in.
    fn dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<Self>) {
        let cleared = self.editor.update(cx, |e, cx| {
            let had = !e.is_empty() && !e.is_read_only() && !e.is_disabled();
            e.clear(window, cx);
            had
        });
        if !cleared {
            cx.propagate();
        }
    }

    /// The trailing button, if one shows now.
    fn trailing_button(&self, cx: &App) -> Option<gpui::AnyElement> {
        let editor = self.editor.read(cx);
        let disabled = editor.is_disabled();
        let name = self.button_name.clone();
        match self.trailing {
            Trailing::None => None,
            Trailing::Clear if editor.is_empty() || disabled || editor.is_read_only() => None,
            Trailing::Clear => {
                let field = self.editor.clone();
                let button = icon_button("clear", Icon::X, name)
                    .box_size(IconButtonSize::Small)
                    .on_click(move |_, window, cx| {
                        field.update(cx, |e, cx| e.clear(window, cx));
                        let focus = field.read(cx).focus_handle().clone();
                        window.focus(&focus, cx);
                    });
                Some(button.into_any_element())
            }
            Trailing::Reveal => {
                let shown = editor.is_revealed();
                let field = self.editor.clone();
                let glyph = if shown { Icon::EyeOff } else { Icon::Eye };
                let button = icon_button("reveal", glyph, name)
                    .box_size(IconButtonSize::Small)
                    .toggle_state(shown)
                    .disabled(disabled)
                    .focusable(&self.reveal)
                    .on_click(move |_, _, cx| {
                        field.update(cx, |e, cx| e.set_revealed(!e.is_revealed(), cx));
                    });
                Some(button.into_any_element())
            }
        }
    }
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = std::sync::Arc::clone(cx.theme());
        let button = self.trailing_button(cx);
        div()
            .relative()
            .w_full()
            .when(self.search, |d| d.on_action(cx.listener(Self::dismiss)))
            .child(self.editor.clone())
            .children(button.map(|button| {
                // Over the editor's end room, on its first line; it takes the pointer, so a
                // press on it never reaches the text behind.
                div()
                    .absolute()
                    .top_0()
                    .right(theme.space.s1)
                    .h(theme.size.control)
                    .flex()
                    .items_center()
                    .occlude()
                    .debug_selector(|| "text-field-button".to_owned())
                    .child(button)
            }))
    }
}

/// `label` inside a sentence: its first letter lower-cased, unless the word is an initialism
/// ("Token" → "token", "API key" stays).
fn in_sentence(label: &str) -> String {
    let mut chars = label.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if first.is_uppercase() && !second.is_uppercase() => {
            first.to_lowercase().chain(label.chars().skip(1)).collect()
        }
        _ => label.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::in_sentence;

    #[test]
    fn a_label_reads_inside_a_sentence() {
        assert_eq!(in_sentence("Token"), "token");
        assert_eq!(in_sentence("API key"), "API key");
        assert_eq!(in_sentence("search messages"), "search messages");
        assert_eq!(in_sentence(""), "");
    }
}
