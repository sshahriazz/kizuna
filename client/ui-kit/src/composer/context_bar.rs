//! The composer's context bar (docs/04 §9.3 "Composer", reply and edit modes): at the frame's
//! top, `reply` or `pencil` at `size-icon-sm` in `text-muted`; "Replying to **Aiko Tanaka**"
//! (the words in `small` `text-secondary`, the name in `text-primary`) or "Editing message";
//! an `x` icon button (`size-tool`) at the end. Padding `space-1-5` × `space-3`; a
//! `line-divider` rule in `border-subtle` under it.
//!
//! The words are a label read on its own (the caller's whole sentence, [`ContextBar::a11y_label`]);
//! the `x` is a button named by the caller ("Cancel reply"), a Tab stop of its own.

use std::sync::Arc;

use gpui::{
    App, ClickEvent, ElementId, Font, FontStyle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledText, TextRun, Window, div,
};

use super::{part_id, tab_stop};
use crate::button::{IconButtonSize, icon_button};
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::traits::Clickable as _;
use crate::typography::TypeStyle;
use crate::{ActiveTheme as _, TypographyExt as _};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What the bar says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextKind {
    /// Reply mode: `lead` ("Replying to ") before the author's `name`.
    Reply {
        lead: SharedString,
        name: SharedString,
    },
    /// Edit mode: its words ("Editing message").
    Edit { text: SharedString },
}

/// The context bar. Build it with [`context_bar`].
#[derive(IntoElement)]
pub struct ContextBar {
    id: ElementId,
    kind: ContextKind,
    cancel_label: SharedString,
    on_cancel: Option<OnClick>,
    a11y_label: Option<SharedString>,
}

/// The bar for `kind`, its `x` named `cancel_label` ("Cancel reply"), with element `id`.
#[must_use]
pub fn context_bar(
    id: impl Into<ElementId>,
    kind: ContextKind,
    cancel_label: impl Into<SharedString>,
) -> ContextBar {
    ContextBar {
        id: id.into(),
        kind,
        cancel_label: cancel_label.into(),
        on_cancel: None,
        a11y_label: None,
    }
}

impl ContextBar {
    /// What the `x` does (leave the mode).
    #[must_use]
    pub fn on_cancel(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_cancel = Some(Box::new(f));
        self
    }

    /// What screen readers hear for the words ("Replying to Aiko Tanaka"); the words as
    /// drawn when not given.
    #[must_use]
    pub fn a11y_label(mut self, label: impl Into<SharedString>) -> Self {
        self.a11y_label = Some(label.into());
        self
    }
}

/// A run of `len` bytes in `style` and `color`.
fn run(len: usize, style: &TypeStyle, color: Hsla) -> TextRun {
    TextRun {
        len,
        font: Font {
            family: style.family.clone(),
            features: style.features.clone(),
            fallbacks: style.fallbacks.clone(),
            weight: style.weight,
            style: FontStyle::Normal,
        },
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

impl RenderOnce for ContextBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s, t) = (&theme.colors, &theme.space, &theme.text);
        let (glyph, words, runs) = match &self.kind {
            ContextKind::Reply { lead, name } => {
                let text = format!("{lead}{name}");
                let mut runs = Vec::new();
                if !lead.is_empty() {
                    runs.push(run(lead.len(), &t.small, c.text_secondary));
                }
                if !name.is_empty() {
                    runs.push(run(name.len(), &t.small, c.text_primary));
                }
                (Icon::Reply, SharedString::from(text), runs)
            }
            ContextKind::Edit { text } => {
                let runs = vec![run(text.len(), &t.small, c.text_secondary)];
                (Icon::Pencil, text.clone(), runs)
            }
        };
        let label = self.a11y_label.unwrap_or_else(|| words.clone());
        let focus = tab_stop(&self.id, window, cx);
        let mut cancel = icon_button(part_id(&self.id, "cancel"), Icon::X, self.cancel_label)
            .box_size(IconButtonSize::Tool)
            .focusable(&focus);
        if let Some(f) = self.on_cancel {
            cancel = cancel.on_click(f);
        }
        let words_el = div()
            .id(part_id(&self.id, "words"))
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .role(Role::Label)
            .aria_label(label)
            .type_style(&t.small)
            .child(StyledText::new(words).with_runs(runs));
        div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(s.s2)
            .py(s.s1_5)
            .px(s.s3)
            .border_b(theme.line.divider)
            .border_color(c.border_subtle)
            .child(icon(glyph).icon_size(IconSize::Sm).color(IconColor::Muted))
            .child(words_el)
            .child(cancel)
    }
}
