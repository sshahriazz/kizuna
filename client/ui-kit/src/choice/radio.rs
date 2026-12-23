//! The radio group (docs/04 §9.2): one choice of a few, all shown.
//!
//! Each option is a `size-check` circle (round, a `line-control` edge in `border-control`,
//! `bg-sunken`) and its `body` label `space-2` after it; chosen, the circle is `accent-solid`
//! with a `size-dot` dot in `text-on-accent`. Options stand `space-2` apart in a column or
//! `space-4` apart in a row ([`RadioGroup::horizontal`]), under the group's label in `small`,
//! `space-1-5` above the first. Hover, pressed and the ring show on the circle (§10.3).
//!
//! One Tab stop (§11.2): Tab lands on the chosen option, the arrow keys (either direction)
//! move and choose, wrapping, Home and End jump to the ends, and typing a letter finds an
//! option. The dot grows in like the check mark (§7.3 row 43), in a leaf view of its own.

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::checkbox::{choice_box, label_row};
use super::dot::RadioDot;
use super::rove::{self, Rove};
use super::{OnChoose, style};
use crate::focus::Axis;
use crate::icon::IconColor;
use crate::press::{self, Held, Press, Status};
use crate::traits::{Clickable as _, Disableable, ToggleState, Toggleable as _};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// One option of a radio group. Build it with [`radio`].
#[derive(Debug, Clone)]
pub struct Radio {
    label: SharedString,
    disabled: bool,
}

/// An option labelled `label`.
#[must_use]
pub fn radio(label: impl Into<SharedString>) -> Radio {
    Radio {
        label: label.into(),
        disabled: false,
    }
}

impl Disableable for Radio {
    /// Can't be chosen; still reached by the arrows, so it can be read.
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A radio group. Build it with [`radio_group`]; add options with [`RadioGroup::child`].
#[derive(IntoElement)]
pub struct RadioGroup {
    id: ElementId,
    label: SharedString,
    options: Vec<Radio>,
    chosen: Option<usize>,
    on_change: Option<OnChoose>,
    disabled: bool,
    horizontal: bool,
    held: Option<Held>,
}

/// A radio group named `label` (shown above it, and heard), with element `id`.
#[must_use]
pub fn radio_group(id: impl Into<ElementId>, label: impl Into<SharedString>) -> RadioGroup {
    RadioGroup {
        id: id.into(),
        label: label.into(),
        options: Vec::new(),
        chosen: None,
        on_change: None,
        disabled: false,
        horizontal: false,
        held: None,
    }
}

impl RadioGroup {
    /// Adds `option`.
    #[must_use]
    pub fn child(mut self, option: Radio) -> Self {
        self.options.push(option);
        self
    }

    /// Option `index` is the chosen one (`None`: none yet).
    #[must_use]
    pub const fn chosen(mut self, index: Option<usize>) -> Self {
        self.chosen = index;
        self
    }

    /// Hears the option a click, an arrow key or a typed letter chooses. The caller keeps it.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Its options in a row, `space-4` apart (a column, `space-2` apart, by default).
    #[must_use]
    pub const fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    /// Shows every option still in `held`, as pictures that take no input (the Gallery).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }
}

impl Disableable for RadioGroup {
    /// The whole group: out of the Tab order, every option unavailable.
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// What option `index` needs to draw itself.
struct Choice {
    id: ElementId,
    label: SharedString,
    index: usize,
    count: usize,
    chosen: bool,
    disabled: bool,
}

/// The dot of `option`, in its leaf view kept beside it.
fn dot(option: &Choice, window: &mut Window, cx: &mut App) -> AnyElement {
    let key = ElementId::NamedChild(Arc::new(option.id.clone()), SharedString::new_static("dot"));
    let color = dot_color(option.disabled);
    let chosen = option.chosen;
    let dot = window.use_keyed_state(key, cx, |_, _| RadioDot::new(chosen, color));
    dot.update(cx, |dot, cx| dot.set(chosen, color, cx));
    dot.into_any_element()
}

const fn dot_color(disabled: bool) -> IconColor {
    if disabled {
        IconColor::Disabled
    } else {
        IconColor::OnAccent
    }
}

/// The dot held still: shown when chosen.
fn still_dot(option: &Choice, theme: &Theme) -> Option<AnyElement> {
    option.chosen.then(|| {
        div()
            .size(theme.size.dot)
            .rounded_full()
            .bg(dot_color(option.disabled).of(theme))
            .into_any_element()
    })
}

/// Option `option` live: a radio button with its circle, reached through `focus`.
fn live(
    option: Choice,
    focus: &FocusHandle,
    reachable: bool,
    choose: &OnChoose,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let value = ToggleState::from(option.chosen);
    let press = Press::default()
        .focusable(focus)
        .focusable_when_disabled(reachable)
        .disabled(option.disabled)
        .toggle_state(value);
    let looks = style::mark_box(value, &theme).resolve(press.status(window, cx), &theme);
    let ring = press::ring_shown(Some(focus), window, cx);
    let circle = press::part(choice_box(&option.id, true, &theme), &looks, ring, &theme)
        .child(dot(&option, window, cx));
    let selector = option.label.clone();
    let row = label_row(&option.id, &theme)
        .debug_selector(move || format!("radio:{selector}"))
        .role(Role::RadioButton)
        .aria_label(option.label.clone())
        .aria_position_in_set(option.index + 1)
        .aria_size_of_set(option.count)
        .child(circle)
        .child(option.label);
    let (choose, index) = (Rc::clone(choose), option.index);
    let press = press
        .ring_on_part()
        .on_click(move |_, window, cx| choose(index, window, cx));
    press
        .wire(row, &style::row(&theme), window, cx)
        .into_any_element()
}

/// Option `option` held still in `held`.
fn still(option: &Choice, held: Held, theme: &Theme) -> AnyElement {
    let value = ToggleState::from(option.chosen);
    let status = if option.disabled {
        Status::Disabled
    } else {
        Status::Ready
    };
    let look = held.of(&style::mark_box(value, theme).resolve(status, theme));
    let content = style::row(theme).resolve(status, theme).rest.content;
    let circle = press::still(choice_box(&option.id, true, theme), &look, theme)
        .children(still_dot(option, theme));
    label_row(&option.id, theme)
        .role(Role::Image)
        .aria_label(held.label(&option.label))
        .when_some(content, |row, color| row.text_color(color))
        .child(circle)
        .child(option.label.clone())
        .into_any_element()
}

impl RenderOnce for RadioGroup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let count = self.options.len();
        let options: Vec<Choice> = self
            .options
            .iter()
            .enumerate()
            .map(|(index, radio)| Choice {
                id: ElementId::NamedChild(Arc::new(self.id.clone()), radio.label.clone()),
                label: radio.label.clone(),
                index,
                count,
                chosen: self.chosen == Some(index),
                disabled: self.disabled || radio.disabled,
            })
            .collect();
        let list = div()
            .flex()
            .when(self.horizontal, |list| {
                list.flex_row().flex_wrap().gap(theme.space.s4)
            })
            .when(!self.horizontal, |list| list.flex_col().gap(theme.space.s2));
        let group = div()
            .id(self.id.clone())
            .flex()
            .flex_col()
            .gap(theme.space.s1_5)
            .child(
                div()
                    .type_style(&theme.text.small)
                    .text_color(theme.colors.text_secondary)
                    .child(self.label.clone()),
            );
        if let Some(held) = self.held {
            let stills = options.iter().map(|option| still(option, held, &theme));
            return group
                .role(Role::Group)
                .aria_label(held.label(&self.label))
                .child(list.children(stills))
                .into_any_element();
        }
        let labels = options.iter().map(|o| o.label.clone()).collect();
        let state: gpui::Entity<Rove> = rove::rove(&self.id, labels, self.chosen, window, cx);
        let handles = rove::handles(&state, cx);
        let enabled: Rc<[bool]> = options.iter().map(|o| !o.disabled).collect();
        let choose = rove::chooser(self.on_change, enabled, self.chosen);
        let reachable = !self.disabled;
        let items: Vec<AnyElement> = options
            .into_iter()
            .zip(handles)
            .map(|(option, focus)| live(option, &focus, reachable, &choose, window, cx))
            .collect();
        let group = group
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .child(list.children(items));
        if self.disabled {
            return group.into_any_element();
        }
        rove::keys(group, Axis::Both, &state, &choose, true).into_any_element()
    }
}
