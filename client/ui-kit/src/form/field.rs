//! The form field (docs/04 §9.3 *Form field*, §5 *Label columns and forms*): a label, a
//! control, a hint under it and the error line under the hint.
//!
//! | Where | Label | Control | Gap |
//! |---|---|---|---|
//! | Dialogs and compact windows ([`FieldLayout::Above`]) | above, `small` `text-primary` | full width | `space-1-5` |
//! | Search fields ([`FieldLayout::Hidden`]) | none: the control is still named | full width | — |
//! | Settings, wide windows ([`FieldLayout::Columns`]) | a `size-label-column` column, on the field's first line | up to `size-field-max` | `space-4` |
//! | Settings, medium windows | a `size-label-column-medium` column | up to `size-field-max` | `space-3` |
//!
//! The hint is `space-1-5` under the control and the error `space-1-5` under the hint. Under a
//! checkbox, radio or switch ([`FormField::choice`]) the control carries its own label, and
//! the hint and error line up with that label: `size-check` plus `space-2` in.
//!
//! **Who names what.** GPUI 0.3.16 has no `aria-labelledby`, so the visible label isn't linked
//! to the control: the control's own name must be the label. [`FormField::text`] takes care of
//! it, reading the label, hint and error from the field itself (its accessible name and
//! description), so they can't drift apart. For any other control, name it with the same words
//! as the label; its hint is then read on its own, as a `Label`.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div,
};

use super::TextField;
use super::lines::{error_line, hint};
use crate::responsive::{SizeClass, WindowClass};
use crate::scroll::in_sight::together;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// Where a form field's label goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FieldLayout {
    /// Above the control (dialogs, compact windows).
    #[default]
    Above,
    /// In the label column of a settings page in medium and wide windows; above in compact
    /// ones (§5.1: labels go above their fields).
    Columns,
    /// No visible label: a search field whose icon and placeholder say what it is (§9.11's
    /// search overlay). The control is still named; the hint and error lines stay.
    Hidden,
}

/// What the field holds.
enum Holds {
    /// A text field: its label, hint and error are the field's own.
    Text(Entity<TextField>),
    /// Any other control, labelled by the form field.
    Control {
        label: Option<SharedString>,
        control: Option<AnyElement>,
        hint: Option<SharedString>,
        error: Option<SharedString>,
    },
}

/// A label, a control, a hint and an error. Build it with [`form_field`],
/// [`FormField::text`] or [`FormField::choice`].
#[derive(IntoElement)]
pub struct FormField {
    id: ElementId,
    holds: Holds,
    layout: FieldLayout,
    /// Under a checkbox, radio or switch: no label of its own, the lines indented.
    choice: bool,
}

/// A form field labelled `label`, with element `id`: give it its control with
/// [`FormField::control`], named `label` too.
#[must_use]
pub fn form_field(id: impl Into<ElementId>, label: impl Into<SharedString>) -> FormField {
    FormField {
        id: id.into(),
        holds: Holds::Control {
            label: Some(label.into()),
            control: None,
            hint: None,
            error: None,
        },
        layout: FieldLayout::Above,
        choice: false,
    }
}

impl FormField {
    /// A form field around `field`, labelled by the field's name, with its hint and error
    /// (set them on its editor: `set_hint`, `set_error`).
    #[must_use]
    pub fn text(id: impl Into<ElementId>, field: &Entity<TextField>) -> Self {
        Self {
            id: id.into(),
            holds: Holds::Text(field.clone()),
            layout: FieldLayout::Above,
            choice: false,
        }
    }

    /// A hint and an error under a checkbox, radio or switch, which carries its own label:
    /// they line up with that label.
    #[must_use]
    pub fn choice(id: impl Into<ElementId>, control: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            holds: Holds::Control {
                label: None,
                control: Some(control.into_any_element()),
                hint: None,
                error: None,
            },
            layout: FieldLayout::Above,
            choice: true,
        }
    }

    /// Where the label goes (above by default).
    #[must_use]
    pub const fn layout(mut self, layout: FieldLayout) -> Self {
        self.layout = layout;
        self
    }

    /// The control (not for [`FormField::text`], which holds its field).
    #[must_use]
    pub fn control(mut self, el: impl IntoElement) -> Self {
        if let Holds::Control { control, .. } = &mut self.holds {
            *control = Some(el.into_any_element());
        }
        self
    }

    /// A line of help under the control (a text field's is its editor's).
    #[must_use]
    pub fn hint(mut self, text: impl Into<SharedString>) -> Self {
        if let Holds::Control { hint, .. } = &mut self.holds {
            *hint = Some(text.into());
        }
        self
    }

    /// What is wrong, or `None` (a text field's is its editor's). Say what happened and what
    /// to do (§12); update it as the person types and clear it once the value is fixed.
    #[must_use]
    pub fn error(mut self, text: Option<SharedString>) -> Self {
        if let Holds::Control { error, .. } = &mut self.holds {
            *error = text;
        }
        self
    }
}

/// The parts drawn: the label, the control and the lines under it.
struct Parts {
    label: Option<SharedString>,
    control: Option<AnyElement>,
    hint: Option<SharedString>,
    error: Option<SharedString>,
    /// The control describes itself with the hint (a text field).
    described: bool,
}

impl Holds {
    fn parts(self, cx: &App) -> Parts {
        match self {
            Self::Text(field) => {
                let editor = field.read(cx).editor().read(cx);
                Parts {
                    label: Some(editor.label().clone()),
                    hint: editor.hint_text().cloned(),
                    error: editor.error().cloned(),
                    control: Some(field.into_any_element()),
                    described: true,
                }
            }
            Self::Control {
                label,
                control,
                hint,
                error,
            } => Parts {
                label,
                control,
                hint,
                error,
                described: false,
            },
        }
    }
}

impl RenderOnce for FormField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (s, size) = (&theme.space, &theme.size);
        let parts = self.holds.parts(cx);
        let lines: Vec<AnyElement> = parts
            .hint
            .map(|text| hint("hint", text, !parts.described, &theme))
            .into_iter()
            .chain(
                parts
                    .error
                    .map(|text| error_line("error", text, &theme).into_any_element()),
            )
            .collect();
        let field = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(s.s1_5)
            .children(parts.control)
            .when(!lines.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(s.s1_5)
                        .when(self.choice, |d| d.pl(size.check + s.s2))
                        .children(lines),
                )
            });
        let label = parts
            .label
            .filter(|_| self.layout != FieldLayout::Hidden)
            .map(|text| label_text(text, &theme));
        let column = match (self.layout, WindowClass::of(window, cx).width) {
            (FieldLayout::Columns, SizeClass::Wide) => Some((size.label_column, s.s4)),
            (FieldLayout::Columns, SizeClass::Medium) => Some((size.label_column_medium, s.s3)),
            _ => None,
        };
        let selector = self.id.clone();
        let el = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .w_full()
            .flex();
        let el = match column {
            Some((width, gap)) => el
                .gap(gap)
                .child(
                    // On the field's first line: a control's height, its text centred.
                    div()
                        .flex_none()
                        .w(width)
                        .min_h(size.control)
                        .flex()
                        .items_center()
                        .children(label),
                )
                .child(field.flex_1().max_w(size.field_max)),
            None => el.flex_col().gap(s.s1_5).children(label).child(field),
        };
        // Its label and lines are seen with the control.
        together(el)
    }
}

/// The visible label: `small`, `text-primary`. Plain text: the control carries the name.
fn label_text(text: SharedString, theme: &Theme) -> Div {
    div()
        .type_style(&theme.text.small)
        .text_color(theme.colors.text_primary)
        .child(text)
}
