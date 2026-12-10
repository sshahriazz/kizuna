//! The copy field (docs/04 §9.3 *Text field*, *Copy field*): a read-only text field holding
//! something to copy (an invite link, a code), then `space-2` later a Small secondary "Copy"
//! button with `copy`, which swaps to a `check` in `success-text` (§8.6 `copy`). Codes take the
//! `code` role. The field is a Tab stop whose text can be selected; the button copies all of
//! it. "Copied" for the live region comes with K19's announcements.

use std::sync::Arc;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use kizuna_rich_text::Clip;

use crate::button::button;
use crate::clipboard;
use crate::icon::{Icon, IconMoment};
use crate::motion::MomentPlayer;
use crate::traits::{Clickable as _, Sizable as _, Size};
use crate::{ActiveTheme as _, TextEditor};

/// A value to read and copy. Make it with `cx.new` and [`CopyField::new`] or
/// [`CopyField::code`].
pub struct CopyField {
    field: Entity<TextEditor>,
    copy: Entity<IconMoment>,
    /// The button's Tab stop.
    button: FocusHandle,
}

impl CopyField {
    /// `value` in a read-only field named `label` ("Invite link").
    pub fn new(
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::make(label.into(), value.into(), false, cx)
    }

    /// A code (`kz-Q4mR`, a recovery code), drawn in the `code` role.
    pub fn code(
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::make(label.into(), value.into(), true, cx)
    }

    fn make(label: SharedString, value: SharedString, code: bool, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            let field = TextEditor::single_line(label, cx).read_only(true);
            let mut field = if code { field.code() } else { field };
            field.update_editor(cx, |e| e.insert_text(&value));
            field
        });
        Self {
            field,
            copy: cx.new(|_| IconMoment::new(Icon::Copy, MomentPlayer::new())),
            button: cx.focus_handle().tab_stop(true),
        }
    }

    /// The read-only field.
    #[must_use]
    pub const fn field(&self) -> &Entity<TextEditor> {
        &self.field
    }

    /// Shows `value` instead (a new invite link).
    pub fn set_value(&mut self, value: &str, cx: &mut Context<Self>) {
        self.field.update(cx, |f, cx| {
            f.update_editor(cx, |e| {
                e.clear();
                e.insert_text(value);
            });
        });
    }

    /// Copies the whole value, and the button's icon says so.
    fn copy(&mut self, cx: &mut Context<Self>) {
        let text = self.field.read(cx).editor().plain_text();
        clipboard::write(&Clip::text(text), cx);
        self.copy.update(cx, |m, cx| m.copied(cx));
    }
}

impl Render for CopyField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let copy = button("copy", "Copy")
            .size(Size::Small)
            .moment(self.copy.clone())
            .focusable(&self.button)
            .on_click(cx.listener(|this, _, _, cx| this.copy(cx)));
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(theme.space.s2)
            .child(div().flex_1().min_w_0().child(self.field.clone()))
            .child(copy)
    }
}
