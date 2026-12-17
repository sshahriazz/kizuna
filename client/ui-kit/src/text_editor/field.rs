//! What makes an editor a text field (docs/04 §9.3 *Text field*, K14): read-only, a hint, a
//! leading icon that may wait, a unit, room for a trailing button, and a secret shown in clear.
//! The form field ([`crate::form`]) draws the label, hint and error line around it; the text
//! field draws its clear and show buttons over the end room.

use gpui::{Context, SharedString, Window};

use super::TextEditor;
use crate::icon::Icon;

impl TextEditor {
    /// Starts read-only (see [`Self::set_read_only`]).
    #[must_use]
    pub const fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Makes the field read-only (§10.2): its text can be read, selected and copied but not
    /// changed; it keeps `bg-sunken` with a `border-subtle` edge, stays a Tab stop and is
    /// announced as read-only. A composition under way is dropped.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        if self.read_only == read_only {
            return;
        }
        self.read_only = read_only;
        if read_only {
            self.editor.cancel_preedit();
        }
        cx.notify();
    }

    #[must_use]
    pub const fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Whether typing, pasting and commands change it: neither disabled nor read-only.
    pub(super) const fn editable(&self) -> bool {
        !self.disabled && !self.read_only
    }

    /// A line of help under the field (docs/04 §9.3 *Form field*), heard in its description.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Changes the line of help, or takes it away.
    pub fn set_hint(&mut self, hint: Option<SharedString>, cx: &mut Context<Self>) {
        if self.hint != hint {
            self.hint = hint;
            cx.notify();
        }
    }

    #[must_use]
    pub const fn hint_text(&self) -> Option<&SharedString> {
        self.hint.as_ref()
    }

    /// The field's accessible name (its visible label, which the form field draws).
    #[must_use]
    pub const fn label(&self) -> &SharedString {
        &self.label
    }

    /// `icon` before the text, at `size-icon-md` in `text-muted`, `space-2` from it.
    #[must_use]
    pub const fn leading(mut self, icon: Icon) -> Self {
        self.leading = Some(icon);
        self
    }

    /// The leading icon moves while something real is awaited, shown only after
    /// `delay-pending` (the caller's timer): a search field's magnifier sways (§8.6 `search`).
    pub fn set_waiting(&mut self, waiting: bool, cx: &mut Context<Self>) {
        if self.waiting != waiting {
            self.waiting = waiting;
            cx.notify();
        }
    }

    /// Whether a search waits on the server (its icon sways).
    #[must_use]
    pub const fn is_waiting(&self) -> bool {
        self.waiting
    }

    /// A unit after the text, in `small` `text-muted` ("MB", "days"), heard in the field's
    /// description.
    #[must_use]
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// Its text in the `code` role, not `body`: a code, a key, an ID (a plain field's).
    #[must_use]
    pub const fn code(mut self) -> Self {
        self.code = true;
        self
    }

    /// Its figures tabular, so a value's digits line up as it is typed (a date, a time).
    #[must_use]
    pub const fn tabular(mut self) -> Self {
        self.tabular = true;
        self
    }

    /// Keeps room at the end of the box for a button drawn over it (the text field's).
    pub(crate) const fn set_end_room(&mut self, room: bool) {
        self.end_room = room;
    }

    /// A secret shown in clear (`true`) or masked again. It is still never copied, cut or
    /// handed to the system's Look Up or Services.
    pub fn set_revealed(&mut self, revealed: bool, cx: &mut Context<Self>) {
        if self.secret && self.revealed != revealed {
            self.revealed = revealed;
            cx.notify();
        }
    }

    #[must_use]
    pub const fn is_secret(&self) -> bool {
        self.secret
    }

    #[must_use]
    pub const fn is_revealed(&self) -> bool {
        self.revealed
    }

    /// Drawn and read as dots: a secret not shown in clear.
    pub(super) const fn masked(&self) -> bool {
        self.secret && !self.revealed
    }

    /// Whether it holds no text.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.editor.is_empty()
    }

    /// Types `text` at the caret, as if typed there (a list that sends typing on to its search
    /// field, docs/04 §8.8.4), and tells the owner. Does nothing while disabled or read-only.
    pub fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.editable() && !text.is_empty() {
            self.apply(window, cx, false, |this| this.editor.insert_text(text));
        }
    }

    /// Removes all the text, as one undo step, and tells the owner (a clear button, Esc in a
    /// search field). Does nothing while disabled or read-only.
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editable() && !self.editor.is_empty() {
            self.apply(window, cx, false, |this| this.editor.clear());
        }
    }

    /// What screen readers hear after the name and value: the error, the hint and the unit,
    /// in that order.
    pub(super) fn description(&self) -> Option<SharedString> {
        let parts: Vec<&SharedString> = [&self.error, &self.hint, &self.unit]
            .into_iter()
            .flatten()
            .collect();
        match parts.as_slice() {
            [] => None,
            [one] => Some((*one).clone()),
            many => Some(
                many.iter()
                    .map(|p| p.as_ref())
                    .collect::<Vec<&str>>()
                    .join(" ")
                    .into(),
            ),
        }
    }
}
