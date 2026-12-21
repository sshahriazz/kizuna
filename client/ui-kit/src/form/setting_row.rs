//! The setting row (docs/04 §9.4 *Setting row*): a setting's name in `body` `text-primary`,
//! a line about it in `small` `text-muted`, and its control at the row's end (a switch, a
//! select, a segmented control or a button), top-aligned with the name's line. The row is
//! padded `space-3` × `space-4` and at least `size-control` tall inside; rows in a panel are
//! split by `line-divider` rules in `border-subtle` ([`panel().rows()`](crate::card::panel)).
//!
//! - **Label column** ([`SettingRow::columns`], and always for a text field): the text takes
//!   the label column (§5), `size-label-column-medium` growing to `size-label-column` as the
//!   row has room, and the control follows, up to `size-field-max` wide.
//! - **Narrow rows**: the row reads its own width, never the window's: when the text and the
//!   control don't fit side by side (a field narrower than `size-label-column`, a select past
//!   the row's end) the control drops under the text. In a compact window a field's label
//!   sits above it and the field takes the whole line (§5).
//! - **Errors**: a text field's error (its editor's, [`crate::TextEditor::set_error`]) shows
//!   under the field, as a form field's does (§9.3), announced as it appears.
//! - **Locked** ([`SettingRow::locked`]): a policy or a role decides it. The row disables its
//!   control itself ([`SettingRow::control`] takes only controls that can be disabled; a text
//!   field, [`SettingRow::field`], must already be, which debug builds assert), then adds
//!   `lock` at `size-icon-sm` and "Set by your admin" in `small` `text-muted` after it.
//!
//! Screen readers hear the row as a group named by the setting, described by its line (and
//! the lock's), so its control is heard inside "Compact mode, Fit more messages on screen".
//! Name a control that has no words of its own (a switch, a select) with the setting's name.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::form::TextField;
use crate::form::lines::error_line;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::responsive::{SizeClass, WindowClass};
use crate::traits::Disableable;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What a locked row says (§9.4).
const LOCKED: &str = "Set by your admin";

/// A row's control, kept until render so a locked row can disable it.
enum Control {
    /// A control the row disables when locked (given `true`).
    Plain(Box<dyn FnOnce(bool) -> AnyElement>),
    /// A text field, which disables itself (its state lives in its entity).
    Field(Entity<TextField>),
    /// Several controls together, each disabled by its caller (an icon's preview, its colour
    /// and its picture's buttons).
    Group(AnyElement),
}

/// A setting. Build it with [`setting_row`].
#[derive(IntoElement)]
pub struct SettingRow {
    id: ElementId,
    name: SharedString,
    about: Option<SharedString>,
    control: Option<Control>,
    locked: bool,
    columns: bool,
}

/// A setting named `name` ("Compact mode"), with element `id`.
#[must_use]
pub fn setting_row(id: impl Into<ElementId>, name: impl Into<SharedString>) -> SettingRow {
    SettingRow {
        id: id.into(),
        name: name.into(),
        about: None,
        control: None,
        locked: false,
        columns: false,
    }
}

impl SettingRow {
    /// A line about the setting, under its name.
    #[must_use]
    pub fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }

    /// Its control, at the row's end: disabled by the row while it is locked.
    #[must_use]
    pub fn control(mut self, control: impl IntoElement + Disableable + 'static) -> Self {
        self.control = Some(Control::Plain(Box::new(move |locked| {
            if locked {
                control.disabled(true).into_any_element()
            } else {
                control.into_any_element()
            }
        })));
        self
    }

    /// A text field as its control. A locked row's field must be disabled already (set on
    /// its editor, where its state lives); debug builds assert it.
    #[must_use]
    pub fn field(mut self, field: &Entity<TextField>) -> Self {
        self.control = Some(Control::Field(field.clone()));
        self
    }

    /// Several controls as its control (a preview and the buttons that change it), in the
    /// label column's layout. Each must already be disabled while the row is locked: the row
    /// can't reach inside.
    #[must_use]
    pub fn group(mut self, controls: impl IntoElement) -> Self {
        self.control = Some(Control::Group(controls.into_any_element()));
        self
    }

    /// A policy or a role decides it: the row disables its control and adds "Set by your
    /// admin" with a lock after it.
    #[must_use]
    pub const fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    /// The text in the label column and the control after it (a settings form's select or
    /// field), in medium and wide windows.
    #[must_use]
    pub const fn columns(mut self) -> Self {
        self.columns = true;
        self
    }

    /// What screen readers hear after the name: the line about it, then the lock's words.
    fn description(&self) -> Option<SharedString> {
        match (&self.about, self.locked) {
            (Some(about), true) => Some(format!("{about} {LOCKED}.").into()),
            (Some(about), false) => Some(about.clone()),
            (None, true) => Some(format!("{LOCKED}.").into()),
            (None, false) => None,
        }
    }
}

impl RenderOnce for SettingRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (s, size, t) = (&theme.space, &theme.size, &theme.text);
        let compact = WindowClass::of(window, cx).width == SizeClass::Compact;
        let description = self.description();
        let locked = self.locked;
        // A text field always takes the label-column layout (§5): it has no width of its own
        // to sit at the row's end with.
        let columns =
            self.columns || matches!(self.control, Some(Control::Field(_) | Control::Group(_)));
        let control = self.control.map(|control| match control {
            Control::Plain(make) => make(locked),
            Control::Group(controls) => controls,
            Control::Field(field) => {
                let editor = field.read(cx).editor().read(cx);
                debug_assert!(
                    !locked || editor.is_disabled(),
                    "a locked setting row's field must be disabled: {}",
                    self.name
                );
                // What is wrong with it, under it (§9.3 *Form field*): announced as it
                // appears, and the field's description too.
                let error = editor.error().cloned();
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(s.s1_5)
                    .child(field)
                    .children(error.map(|why| error_line("error", why, &theme)))
                    .into_any_element()
            }
        });
        let named = self.name.clone();
        let text = div()
            .debug_selector(move || format!("setting-text:{named}"))
            .flex()
            .flex_col()
            .gap(s.s0_5)
            .min_w_0()
            .child(
                div()
                    .type_style(&t.body)
                    .text_color(theme.colors.text_primary)
                    .child(self.name.clone()),
            )
            .children(self.about.map(|about| {
                div()
                    .type_style(&t.small)
                    .text_color(theme.colors.text_muted)
                    .child(about)
            }));
        let named = self.name.clone();
        let end = div()
            .debug_selector(move || format!("setting-end:{named}"))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(s.s2)
            .min_w_0()
            .children(control)
            .when(locked, |d| d.child(lock_line(&theme)));
        let row = div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.name)
            .when_some(description, |d, about| d.aria_description(about))
            .flex()
            .flex_wrap()
            .items_start()
            .gap_x(s.s4)
            .gap_y(s.s2)
            .py(s.s3)
            .px(s.s4)
            .min_h(size.control + s.s3 * 2.);
        // The row lays itself out from the width it has (the page's, not the window's): the
        // text and the control side by side while both fit, the control dropping under the
        // text when they don't (flex wrapping; no size class needed).
        if columns && compact {
            // A compact window: the label above its field, the field taking the line (§5).
            row.child(text.w_full()).child(end.w_full())
        } else if columns {
            // The label column grows from `size-label-column-medium` to `size-label-column` as
            // there is room; the field takes the rest, up to `size-field-max`. A field narrower
            // than `size-label-column` drops under the label and takes the line.
            row.child(
                text.flex_grow_1()
                    .flex_shrink_0()
                    .flex_basis(size.label_column_medium)
                    .max_w(size.label_column),
            )
            .child(
                end.flex_grow(4.)
                    .flex_shrink_1()
                    .flex_basis(size.label_column)
                    .max_w(size.field_max),
            )
        } else {
            // The text takes the line; the control keeps its own width at the end, and drops
            // under the text when the two don't fit beside each other.
            row.child(
                text.flex_grow_1()
                    .flex_shrink_1()
                    .flex_basis(size.label_column_medium),
            )
            .child(end.flex_none().max_w_full())
        }
    }
}

/// `lock` and "Set by your admin": plain text, already in the row's description.
fn lock_line(theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(theme.space.s1_5)
        .type_style(&theme.text.small)
        .text_color(theme.colors.text_muted)
        .child(
            icon(Icon::Lock)
                .icon_size(IconSize::Sm)
                .color(IconColor::Muted),
        )
        .child(LOCKED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_describes_its_setting_and_its_lock() {
        let row = setting_row("compact", "Compact mode");
        assert_eq!(row.description(), None);
        let row = row.about("Fit more messages on screen.");
        assert_eq!(
            row.description().as_deref(),
            Some("Fit more messages on screen.")
        );
        let row = row.locked(true);
        assert_eq!(
            row.description().as_deref(),
            Some("Fit more messages on screen. Set by your admin.")
        );
        let bare = setting_row("x", "Retention").locked(true);
        assert_eq!(bare.description().as_deref(), Some("Set by your admin."));
    }
}
