//! The copy field (docs/04 §9.3 *Text field*, *Copy field*): a read-only text field holding
//! something to copy (an invite link, a code), then `space-2` later a Small secondary "Copy"
//! button ("Copy link" for a link: [`CopyField::button_says`]) with `copy`, which swaps to a `check` in `success-text` (§8.6 `copy`). Codes take the
//! `code` role. The field is a Tab stop whose text can be selected; the button copies all of
//! it. While the check shows, a polite live region says "Copied" (§11.3; K19): it takes no
//! room in the row.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div,
};
use kizuna_rich_text::Clip;

use crate::button::button;
use crate::clipboard;
use crate::icon::{Icon, IconMoment};
use crate::motion::MomentPlayer;
use crate::press::{Politeness, live};
use crate::traits::{Clickable as _, Sizable as _, Size};
use crate::{ActiveTheme as _, TextEditor};

/// A value to read and copy. Make it with `cx.new` and [`CopyField::new`] or
/// [`CopyField::code`].
pub struct CopyField {
    field: Entity<TextEditor>,
    copy: Entity<IconMoment>,
    /// The button's Tab stop.
    button: FocusHandle,
    /// The button's words ("Copy"; "Copy link" for a link).
    says: SharedString,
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
        let copy = cx.new(|_| IconMoment::new(Icon::Copy, MomentPlayer::new()));
        // The check swapping back ends "Copied": redraw to take the live region away.
        cx.observe(&copy, |_, _, cx| cx.notify()).detach();
        Self {
            field,
            copy,
            button: cx.focus_handle().tab_stop(true),
            says: SharedString::new_static("Copy"),
        }
    }

    /// The button says `words` instead of "Copy" ("Copy link").
    #[must_use]
    pub fn button_says(mut self, words: impl Into<SharedString>) -> Self {
        self.says = words.into();
        self
    }

    /// The read-only field.
    #[must_use]
    pub const fn field(&self) -> &Entity<TextEditor> {
        &self.field
    }

    /// The Copy button's Tab stop (where focus goes as a new value arrives by a button that
    /// is gone).
    #[must_use]
    pub const fn button_focus(&self) -> &FocusHandle {
        &self.button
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
        let copy = button("copy", self.says.clone())
            .size(Size::Small)
            .moment(self.copy.clone())
            .focusable(&self.button)
            .on_click(cx.listener(|this, _, _, cx| this.copy(cx)));
        let copied = self.copy.read(cx).shown() == Icon::Check;
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(theme.space.s2)
            .child(div().flex_1().min_w_0().child(self.field.clone()))
            .child(copy)
            .when(copied, |row| {
                // Out of the flow (no gap, no size): heard, not seen; the check is the sight.
                let said = div()
                    .id("copied")
                    .absolute()
                    .role(Role::Status)
                    .aria_label("Copied");
                row.child(live(said, Politeness::Polite))
            })
    }
}
