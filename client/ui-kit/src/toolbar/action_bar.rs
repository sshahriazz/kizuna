//! The action bar (docs/04 §9.1 "Action bar"): the foot of a pane, page or sheet. A
//! `line-divider` rule in `border-subtle` above, padded `space-3` × `space-4`; an optional note
//! on the left in `small` `text-muted`, then its buttons right-aligned `space-2` apart. It
//! wraps when narrow. No elevation, no motion.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::{ActiveTheme as _, TypographyExt as _};

/// An action bar. Build it with [`action_bar`]; its children are its buttons, in order.
#[derive(IntoElement)]
pub struct ActionBar {
    id: ElementId,
    note: Option<SharedString>,
    buttons: Vec<AnyElement>,
}

/// An action bar with element `id`.
#[must_use]
pub fn action_bar(id: impl Into<ElementId>) -> ActionBar {
    ActionBar {
        id: id.into(),
        note: None,
        buttons: Vec::new(),
    }
}

impl ActionBar {
    /// A note on the left ("Changes save for everyone in the workspace."), read on its own by
    /// screen readers.
    #[must_use]
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        let note = note.into();
        self.note = (!note.is_empty()).then_some(note);
        self
    }
}

impl ParentElement for ActionBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.buttons.extend(elements);
    }
}

impl RenderOnce for ActionBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let note = self.note.map(|note| {
            div()
                .id("note")
                .role(Role::Label)
                .aria_label(note.clone())
                .min_w_0()
                .type_style(&theme.text.small)
                .text_color(c.text_muted)
                .child(note)
        });
        div()
            .id(self.id)
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(s.s2)
            .py(s.s3)
            .px(s.s4)
            .border_t(theme.line.divider)
            .border_color(c.border_subtle)
            .children(note)
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .items_center()
                    .gap(s.s2)
                    .children(self.buttons),
            )
    }
}
