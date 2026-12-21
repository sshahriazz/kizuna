//! The checkbox (docs/04 §9.2): a box and its label, one target, heard as one checkbox.
//!
//! The box is `size-check`, `radius-xs`, with a `line-control` edge in `border-control` on
//! `bg-sunken`; checked, `accent-solid` with `check` (`size-icon-xs`, `text-on-accent`); mixed,
//! the same with `minus` ("select all" over a partly chosen list: a press turns it on). The
//! label is `body`, `space-2` after the box, and the row is at least 24 tall. Hover, pressed and
//! the keyboard ring show on the box, whichever part the pointer is on (§10.3).
//!
//! The mark grows in and fades out on a value change only (§7.3 row 43), in an
//! [`IconMoment`] leaf view kept beside the checkbox by its id.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Div, ElementId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{OnToggle, style};
use crate::icon::{Icon, IconColor, IconMoment, IconSize, icon};
use crate::motion::MomentPlayer;
use crate::motion::icon::Moment;
use crate::press::{self, Held, Press};
use crate::traits::{Clickable as _, Disableable, ToggleState, Toggleable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A checkbox. Build it with [`checkbox`].
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    focus: Option<FocusHandle>,
    on_toggle: Option<OnToggle>,
    press: Press,
    held: Option<Held>,
}

/// An unchecked checkbox labelled `label` (what turning it on does: "Show link previews"),
/// with element `id`. Give it its value with [`Toggleable::toggle_state`], a Tab stop with
/// [`Checkbox::focusable`] and what a press does with [`Checkbox::on_toggle`].
#[must_use]
pub fn checkbox(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Checkbox {
    Checkbox {
        id: id.into(),
        label: label.into(),
        focus: None,
        on_toggle: None,
        press: Press::default(),
        held: None,
    }
}

impl Checkbox {
    /// A Tab stop through `focus`, its box ringed while focus came from the keyboard.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self.press = self.press.focusable(focus);
        self
    }

    /// Hears the value a press (a click on the box or the label, Space or Enter) asks for:
    /// off and mixed turn on, on turns off. The caller keeps the value.
    #[must_use]
    pub fn on_toggle(mut self, f: impl Fn(ToggleState, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }
}

impl Disableable for Checkbox {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Toggleable for Checkbox {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.press = self.press.toggle_state(state);
        self
    }
}

/// The glyph a value shows (off shows the last one, fading out).
const fn glyph(value: ToggleState) -> Icon {
    match value {
        ToggleState::Indeterminate => Icon::Minus,
        ToggleState::On | ToggleState::Off => Icon::Check,
    }
}

const fn mark_color(disabled: bool) -> IconColor {
    if disabled {
        IconColor::Disabled
    } else {
        IconColor::OnAccent
    }
}

/// A checkbox's mark and the value it last showed, kept beside the checkbox.
struct Marked {
    shown: ToggleState,
    mark: Entity<IconMoment>,
}

/// The mark of checkbox `id` now `value`: it grows in or fades out when the value changed
/// since it was last drawn, and is at rest otherwise.
pub(crate) fn live_mark(
    id: &ElementId,
    value: ToggleState,
    disabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<IconMoment> {
    let key = ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static("mark"));
    let color = mark_color(disabled);
    let state = window.use_keyed_state(key, cx, |_, cx| {
        let resting = if value == ToggleState::Off {
            Moment::Uncheck
        } else {
            Moment::Check
        };
        let moment = IconMoment::new(glyph(value), MomentPlayer::resting(resting))
            .icon_size(IconSize::Xs)
            .color(color);
        Marked {
            shown: value,
            mark: cx.new(|_| moment),
        }
    });
    let (shown, mark) = {
        let marked = state.read(cx);
        (marked.shown, marked.mark.clone())
    };
    if shown != value {
        state.update(cx, |marked, _| marked.shown = value);
    }
    mark.update(cx, |mark, cx| {
        if shown != value {
            if value != ToggleState::Off {
                mark.set_glyph(glyph(value), cx);
            }
            mark.set_checked(value != ToggleState::Off, cx);
        }
        mark.set_color(color, cx);
    });
    mark
}

/// The mark held still: shown when checked or mixed.
fn still_mark(value: ToggleState, disabled: bool) -> Option<AnyElement> {
    (value != ToggleState::Off).then(|| {
        icon(glyph(value))
            .icon_size(IconSize::Xs)
            .color(mark_color(disabled))
            .into_any_element()
    })
}

/// A checkbox's box or a radio's circle (`round`): `size-check`, `radius-xs` or round, a
/// `line-control` edge, the mark centred. Its debug selector is `<id>-box`.
pub(crate) fn choice_box(id: &ElementId, round: bool, theme: &Theme) -> Stateful<Div> {
    let part = SharedString::from(format!("{id}-box"));
    let selector = part.clone();
    let el = div()
        .id(part)
        .debug_selector(move || selector.to_string())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(theme.size.check)
        .border(theme.line.control);
    if round {
        el.rounded_full()
    } else {
        el.rounded(theme.radius.xs)
    }
}

/// The row a box or track sits in with its label: `space-2` apart, at least 24 tall.
pub(super) fn label_row(id: &ElementId, theme: &Theme) -> Stateful<Div> {
    let selector = id.to_string();
    div()
        .id(id.clone())
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .items_center()
        .gap(theme.space.s2)
        .min_h(theme.size.min_target)
        .type_style(&theme.text.body)
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let value = self.press.toggled();
        let disabled = self.press.is_disabled();
        let layers = style::mark_box(value, &theme);
        let looks = layers.resolve(self.press.status(window, cx), &theme);
        let row_layers = style::row(&theme);
        let row = label_row(&self.id, &theme);
        if let Some(held) = self.held {
            let status = if disabled {
                press::Status::Disabled
            } else {
                press::Status::Ready
            };
            let look = held.of(&layers.resolve(status, &theme));
            let content = row_layers.resolve(status, &theme).rest.content;
            let part = press::still(choice_box(&self.id, false, &theme), &look, &theme)
                .children(still_mark(value, disabled));
            return row
                .role(Role::Image)
                .aria_label(held.label(&self.label))
                .when_some(content, |row, color| row.text_color(color))
                .child(part)
                .child(self.label)
                .into_any_element();
        }
        let mark = live_mark(&self.id, value, disabled, window, cx);
        let ring = press::ring_shown(self.focus.as_ref(), window, cx);
        let part =
            press::part(choice_box(&self.id, false, &theme), &looks, ring, &theme).child(mark);
        let row = row
            .role(Role::CheckBox)
            .aria_label(self.label.clone())
            .child(part)
            .child(self.label);
        let on_toggle = self.on_toggle;
        let press = self.press.ring_on_part().on_click(move |_, window, cx| {
            if let Some(toggle) = &on_toggle {
                toggle(value.next(), window, cx);
            }
        });
        press.wire(row, &row_layers, window, cx).into_any_element()
    }
}
