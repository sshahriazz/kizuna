//! The ⌘⇧U link dialog (slice 1.5): a small popover at the selection with one
//! field for the address. Enter applies, Esc cancels, "Remove link" unlinks.
//! Focus moves into the field and Tab stays inside until it closes; its
//! owner puts focus back in the editor.

use gpui::{
    App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::*, px,
};

use super::{TextEditor, TextEditorEvent};
use crate::focus;
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{Elevation, radius, space};
use crate::typography::{self, TypographyExt};
use crate::{Dismiss, FocusGlow, FocusNext, FocusPrev};

/// What the dialog asks its owner to do (it also emits [`DismissEvent`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkEvent {
    /// Link the selection (or the link under the caret) to this address.
    Apply(String),
    /// Remove the link under the caret.
    Remove,
}

/// The address as a safe link: `https://` is added to a bare domain and
/// `mailto:` to an email address; anything else that is not http, https or
/// mailto is refused.
#[must_use]
pub fn normalize(input: &str) -> Option<String> {
    let text = input.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return None;
    }
    if let Some(url) = kizuna_rich_text::safe_url(text) {
        return Some(url);
    }
    if text.contains("://") || text.starts_with("mailto:") {
        return None;
    }
    let guess = if text.contains('@') {
        format!("mailto:{text}")
    } else if text.contains('.') {
        format!("https://{text}")
    } else {
        return None;
    };
    kizuna_rich_text::safe_url(&guess)
}

pub struct LinkDialog {
    field: Entity<TextEditor>,
    existing: bool,
    error: bool,
    focus: FocusHandle,
    _submit: Subscription,
}

impl EventEmitter<LinkEvent> for LinkDialog {}
impl EventEmitter<DismissEvent> for LinkDialog {}

impl Focusable for LinkDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl LinkDialog {
    /// A dialog showing `url` (selected), with "Remove link" when editing
    /// an `existing` link. Focuses the field.
    pub fn new(url: &str, existing: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Link address", cx).placeholder("Paste or type a link")
        });
        field.update(cx, |f, cx| {
            f.update_editor(cx, |e| {
                e.insert_text(url);
                e.select_all();
            });
        });
        let handle = field.read(cx).focus_handle().clone();
        window.focus(&handle, cx);
        let submit = cx.subscribe(&field, |this, _, event: &TextEditorEvent, cx| match event {
            TextEditorEvent::Submit => this.apply(cx),
            TextEditorEvent::Changed => {
                if this.error {
                    this.error = false;
                    cx.notify();
                }
            }
        });
        Self {
            field,
            existing,
            error: false,
            focus: cx.focus_handle(),
            _submit: submit,
        }
    }

    /// The field (tests type into it).
    #[must_use]
    pub fn field(&self) -> &Entity<TextEditor> {
        &self.field
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let text = self.field.read(cx).editor().plain_text();
        match normalize(&text) {
            Some(url) => cx.emit(LinkEvent::Apply(url)),
            None if text.trim().is_empty() && self.existing => cx.emit(LinkEvent::Remove),
            None if text.trim().is_empty() => cx.emit(DismissEvent),
            None => {
                self.error = true;
                cx.notify();
            }
        }
    }
}

fn button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let c = theme.colors;
    let (bg, fg, hover) = if primary {
        (c.accent_solid, c.text_on_accent, c.accent_solid_hover)
    } else {
        (c.bg_overlay, c.danger_text, c.bg_hover)
    };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .px(px(space::S3))
        .py(px(space::S1))
        .rounded(px(radius::MD))
        .bg(bg)
        .text_color(fg)
        .type_style(&typography::SMALL)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .focus_glow_on(theme, bg)
        .child(label)
}

impl Render for LinkDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let error: Option<SharedString> = self
            .error
            .then(|| "Use a web address (https://…) or an email address".into());
        div()
            .id("link-dialog")
            .key_context("LinkDialog")
            .track_focus(&self.focus)
            .role(Role::Dialog)
            .aria_label("Link")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(DismissEvent)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| {
                focus::trap_next(&this.focus, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusPrev, window, cx| {
                focus::trap_prev(&this.focus, window, cx);
            }))
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .w(px(320.0))
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .p(px(space::S3))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_subtle)
            .bg(c.bg_overlay)
            .text_color(c.text_primary)
            .type_style(&typography::BODY)
            .shadow(theme.shadow(Elevation::Overlay))
            .child(self.field.clone())
            .when_some(error, |d, error| {
                d.child(
                    div()
                        .id("link-error")
                        .role(Role::Label)
                        .aria_label(error.clone())
                        .type_style(&typography::SMALL)
                        .text_color(c.danger_text)
                        .child(error),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(space::S2))
                    .when(self.existing, |d| {
                        d.child(
                            button("link-remove", "Remove link", false, &theme)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(LinkEvent::Remove))),
                        )
                    })
                    .child(
                        button("link-apply", "Apply", true, &theme)
                            .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn bare_domains_and_emails_become_safe_links() {
        assert_eq!(
            normalize(" kizuna.app/docs "),
            Some("https://kizuna.app/docs".into())
        );
        assert_eq!(normalize("http://x.io"), Some("http://x.io".into()));
        assert_eq!(
            normalize("mei@kizuna.app"),
            Some("mailto:mei@kizuna.app".into())
        );
        assert_eq!(normalize("javascript:alert(1)"), None);
        assert_eq!(normalize("ftp://x.io"), None);
        assert_eq!(normalize("two words.com"), None);
        assert_eq!(normalize("hello"), None);
    }
}
