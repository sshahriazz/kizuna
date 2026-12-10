//! The link dialog (docs/04 §9.3 *Link dialog*; v1's `link.rs`: its address checks ported,
//! its look rebuilt on K16's [`Popover`] with a K14 text field). ⌘⇧U, the toolbar's `link`
//! tool, "Link…" in the `/` list or the Format menu open it under the selection: the address
//! field (in a form field, so its error line is `small` `danger-text` and read out), then
//! "Remove link" (ghost, `danger-text`) and "Apply" (primary), right-aligned `space-2` apart.
//! It fades in moving away from the selection (§7.3 row 9).
//!
//! On a link with nothing selected, the link's text is selected and its address shown,
//! selected. Enter or Apply links the selection to the address (a bare domain becomes
//! `https://`, an email address `mailto:`); an empty address removes the link there, or
//! closes the dialog if there is none; anything else is refused with the error line, and
//! typing clears it. Remove link removes it. Esc, a press outside or Tab past either end
//! closes it changing nothing; focus goes back to the editor with the selection it had.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, IntoElement as _,
    ParentElement as _, Styled as _, WeakEntity, Window, div,
};
use kizuna_rich_text::safe_url;

use super::{TextEditor, TextEditorEvent};
use crate::ActiveTheme as _;
use crate::button::{ButtonStyle, button};
use crate::form::{FormField, TextField};
use crate::overlay::{Kind, Popover, Side};
use crate::traits::{Clickable as _, Disableable as _};

/// What the error line says when the address can't be a link (docs/04 §12: what happened,
/// what to do).
const NOT_AN_ADDRESS: &str = "Use a web address (https://…) or an email address.";

/// An address as typed, as a safe link: http, https and mailto as they are; a bare domain
/// gets `https://`, an email address `mailto:`. `None` for anything else (another scheme, a
/// space inside, a word without a dot).
#[must_use]
pub fn normalize(input: &str) -> Option<String> {
    let typed = input.trim();
    if typed.is_empty() || typed.chars().any(char::is_whitespace) {
        return None;
    }
    if let Some(url) = safe_url(typed) {
        return Some(url);
    }
    let lower = typed.to_ascii_lowercase();
    if lower.contains("://") || lower.starts_with("mailto:") {
        return None;
    }
    // A scheme of another kind ("javascript:", "data:") before any dot or slash.
    let scheme = typed
        .find(':')
        .is_some_and(|at| !typed[..at].contains(['.', '/', '@']));
    if scheme {
        return None;
    }
    if typed.contains('@') {
        return safe_url(&format!("mailto:{typed}"));
    }
    if typed.contains('.') {
        return safe_url(&format!("https://{typed}"));
    }
    None
}

/// The open link dialog's controls.
pub(super) struct LinkForm {
    field: Entity<TextField>,
    /// There was a link here when it opened: an empty address removes it.
    existing: bool,
    remove: FocusHandle,
    apply: FocusHandle,
}

impl LinkForm {
    /// The popover's content: the address field, then Remove link and Apply.
    fn content(
        &self,
        editor: WeakEntity<TextEditor>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static + use<> {
        let (field, existing) = (self.field.clone(), self.existing);
        let (remove, apply) = (self.remove.clone(), self.apply.clone());
        move |_, cx| {
            let theme = cx.theme();
            let (removes, applies) = (editor.clone(), editor.clone());
            let buttons = div()
                .flex()
                .justify_end()
                .gap(theme.space.s2)
                .child(
                    button("link-remove", "Remove link")
                        .variant(ButtonStyle::Ghost)
                        .destructive()
                        .focusable(&remove)
                        .disabled(!existing)
                        .reason("There is no link here.")
                        .on_click(move |_, window, cx| {
                            removes
                                .update(cx, |t, cx| t.finish_link(None, window, cx))
                                .ok();
                        }),
                )
                .child(
                    button("link-apply", "Apply")
                        .variant(ButtonStyle::Primary)
                        .focusable(&apply)
                        .on_click(move |_, window, cx| {
                            applies.update(cx, |t, cx| t.apply_link(window, cx)).ok();
                        }),
                );
            div()
                .flex()
                .flex_col()
                .gap(theme.space.s3)
                .child(FormField::text("link-address", &field))
                .child(buttons)
                .into_any_element()
        }
    }
}

impl TextEditor {
    /// Whether the link dialog is open.
    #[must_use]
    pub fn link_open(&self) -> bool {
        self.menus.link.is_open()
    }

    /// The open link dialog's address field (tests type into it).
    #[must_use]
    pub fn link_field(&self) -> Option<&Entity<TextField>> {
        self.menus
            .link_form
            .as_ref()
            .filter(|_| self.menus.link.is_open())
            .map(|form| &form.field)
    }

    /// ⌘⇧U: opens the link dialog for the selection (a rich, editable field only).
    pub(super) fn open_link_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editor.config().rich || !self.editable() {
            return;
        }
        self.close_popup(cx);
        let existing = self.editor.link_at_selection();
        if let Some((range, _)) = existing.clone()
            && self.editor.selection().is_empty()
        {
            self.apply(window, cx, false, |t| {
                t.editor.select(range.start, range.end)
            });
        }
        let address = existing
            .as_ref()
            .map(|(_, url)| url.clone())
            .unwrap_or_default();
        let field = cx.new(|cx| TextField::single_line("Link address", cx));
        let input = field.read(cx).editor().clone();
        input.update(cx, |e, cx| {
            e.set_placeholder("Paste or type a link", cx);
            e.update_editor(cx, |m| {
                m.insert_text(&address);
                m.select_all();
            });
        });
        let form = LinkForm {
            field,
            existing: existing.is_some(),
            remove: cx.focus_handle().tab_stop(true),
            apply: cx.focus_handle().tab_stop(true),
        };
        let content = form.content(cx.weak_entity());
        let first = input.read(cx).focus_handle().clone();
        let head = self.editor.selection().head;
        let under = self
            .selection_bounds()
            .or_else(|| self.caret_bounds(head))
            .unwrap_or_default();
        self.menus.link.open(
            Kind::Popover,
            |t: &mut Self| &mut t.menus.link,
            move |_, cx| Popover::new("Link", under, Side::Below, content, cx).focus_first(&first),
            window,
            cx,
        );
        let typed = cx.subscribe_in(
            &input,
            window,
            |t, _, event: &TextEditorEvent, window, cx| match event {
                TextEditorEvent::Submit => t.apply_link(window, cx),
                TextEditorEvent::Changed => t.clear_link_error(cx),
            },
        );
        self.menus.link.keep(typed);
        self.menus.link_form = Some(form);
    }

    /// Enter or Apply: links the selection to the address, removes the link for an empty one
    /// (or just closes), or refuses what can't be a link.
    fn apply_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.menus.link_form.as_ref() else {
            return;
        };
        let input = form.field.read(cx).editor().clone();
        let typed = input.read(cx).editor().plain_text();
        let existing = form.existing;
        match normalize(&typed) {
            Some(url) => self.finish_link(Some(url), window, cx),
            None if typed.trim().is_empty() && existing => self.finish_link(None, window, cx),
            None if typed.trim().is_empty() => {
                self.menus.link.close(window, cx);
                self.menus.link_form = None;
            }
            None => input.update(cx, |e, cx| e.set_error(Some(NOT_AN_ADDRESS.into()), cx)),
        }
    }

    /// Typing in the address clears its error.
    fn clear_link_error(&self, cx: &mut Context<Self>) {
        if let Some(form) = &self.menus.link_form {
            let input = form.field.read(cx).editor().clone();
            input.update(cx, |e, cx| e.set_error(None, cx));
        }
    }

    /// Closes the dialog (focus goes back to the editor), then links the selection to `url`,
    /// or removes its link.
    fn finish_link(&mut self, url: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.menus.link.close(window, cx);
        self.menus.link_form = None;
        self.format(window, cx, |e| e.set_link(url.as_deref()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(normalize("javascript:alert(document.cookie)"), None);
        assert_eq!(normalize("ftp://x.io"), None);
        assert_eq!(normalize("two words.com"), None);
        assert_eq!(normalize("hello"), None);
        assert_eq!(normalize("   "), None);
    }
}
