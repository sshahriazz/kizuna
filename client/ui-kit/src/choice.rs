//! Choice controls (§9, §10): checkbox (with a mixed state), switch, radio
//! group, tabs and the select button.
//!
//! Each is one focusable row whose label is part of the target, so a click
//! on the text works too. Space (or Enter) toggles a checkbox or switch;
//! radio groups and tab lists are one tab stop each, moved with the arrow
//! keys, Home and End (wrap them with [`crate::focus::roving`]), and select
//! as focus moves. Disabled ones are 40 % opacity, skipped by Tab and
//! announced as unavailable. The checkmark and the switch knob move with
//! `spring-snappy` when the value changes (still under reduce motion).

use std::rc::Rc;

use gpui::{
    AnimationExt, App, ClickEvent, CursorStyle, Div, ElementId, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Toggled, Window, div, prelude::*, px,
};

use crate::FocusGlow;
use crate::button::{Button, ButtonStyle, button};
use crate::focus::RovingList;
use crate::icon::{self, Icon};
use crate::motion;
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The row every choice control sits in: focus, label, disabled, click.
fn row(
    id: ElementId,
    role: Role,
    label: SharedString,
    focus: &FocusHandle,
    disabled: bool,
    on_click: Option<OnClick>,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    div()
        .id(id)
        .role(role)
        .aria_label(label)
        .a11y_synthetic_children(move |b| {
            if disabled {
                b.parent_node().set_disabled();
            }
        })
        .flex()
        .items_center()
        .gap(px(space::S2))
        .py(px(space::S1))
        .px(px(space::S1_5))
        .rounded(px(radius::MD))
        .type_style(&typography::BODY)
        .text_color(c.text_primary)
        .when(disabled, |d| {
            d.opacity(0.4).cursor(CursorStyle::OperationNotAllowed)
        })
        .when(!disabled, |d| {
            let d = d
                .track_focus(focus)
                .cursor_pointer()
                .hover(move |s| s.bg(c.bg_hover))
                .focus_glow(theme);
            match on_click {
                Some(f) => d.on_click(move |e, w, cx| f(e, w, cx)),
                None => d,
            }
        })
}

// ── checkbox ────────────────────────────────────────────────────────────────

/// A checkbox's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Off,
    On,
    /// Some of what it stands for is on ("select all" over a partial list).
    Mixed,
}

impl Check {
    #[must_use]
    pub fn toggled(self) -> Toggled {
        match self {
            Self::Off => Toggled::False,
            Self::On => Toggled::True,
            Self::Mixed => Toggled::Mixed,
        }
    }

    /// What a click makes it (mixed → on).
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off | Self::Mixed => Self::On,
        }
    }
}

/// A 16-px box (`border.control`; checked: `accent.solid` with a check) and
/// its label.
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    value: Check,
    focus: FocusHandle,
    disabled: bool,
    on_click: Option<OnClick>,
}

#[must_use]
pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: Check,
    focus: &FocusHandle,
) -> Checkbox {
    Checkbox {
        id: id.into(),
        label: label.into(),
        value,
        focus: focus.clone(),
        disabled: false,
        on_click: None,
    }
}

impl Checkbox {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Runs on a click or Space; set the next value ([`Check::next`]).
    #[must_use]
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let changes = motion::changes((self.id.clone(), "value"), &self.value, window, cx);
        crate::focus::name(&self.focus, format!("checkbox:{}", self.label), cx);
        let mark = match self.value {
            Check::Off => None,
            Check::On => Some(Icon::Check),
            Check::Mixed => Some(Icon::Minus),
        };
        let filled = mark.is_some();
        let mark = mark.map(|m| {
            icon::icon(m, c.text_on_accent)
                .size(px(12.0))
                .with_animation(
                    ElementId::NamedInteger(format!("{}-change", self.id).into(), changes as u64),
                    motion::spring_curve(motion::SPRING_SNAPPY),
                    move |svg, t| {
                        let t = if changes == 0 { 1.0 } else { t };
                        svg.size(px(12.0 * t.clamp(0.0, 1.2)))
                    },
                )
        });
        let box_ = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .rounded(px(radius::SM))
            .border_1()
            .border_color(if filled {
                c.accent_solid
            } else {
                c.border_control
            })
            .when(filled, |d| d.bg(c.accent_solid))
            .children(mark);
        row(
            self.id,
            Role::CheckBox,
            self.label.clone(),
            &self.focus,
            self.disabled,
            self.on_click,
            &theme,
        )
        .aria_toggled(self.value.toggled())
        .child(box_)
        .child(self.label)
    }
}

// ── switch ──────────────────────────────────────────────────────────────────

const TRACK_W: f32 = 32.0;
const TRACK_H: f32 = 20.0;
const KNOB: f32 = 14.0;
const INSET: f32 = (TRACK_H - KNOB) / 2.0;

/// An on/off switch for a setting that applies at once: a 32 × 20 track
/// (`border.control` off, `accent.solid` on) with a sliding knob, then its
/// label.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    label: SharedString,
    on: bool,
    focus: FocusHandle,
    disabled: bool,
    on_click: Option<OnClick>,
}

#[must_use]
pub fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    focus: &FocusHandle,
) -> Switch {
    Switch {
        id: id.into(),
        label: label.into(),
        on,
        focus: focus.clone(),
        disabled: false,
        on_click: None,
    }
}

impl Switch {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Runs on a click or Space; flip the setting.
    #[must_use]
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let on = self.on;
        crate::focus::name(&self.focus, format!("switch:{}", self.label), cx);
        let changes = motion::changes((self.id.clone(), "value"), &on, window, cx);
        let (from, to) = {
            let (off_x, on_x) = (INSET, TRACK_W - KNOB - INSET);
            if on { (off_x, on_x) } else { (on_x, off_x) }
        };
        let knob = div()
            .debug_selector({
                let id = self.id.clone();
                move || format!("{id}-knob")
            })
            .absolute()
            .top(px(INSET))
            .size(px(KNOB))
            .rounded_full()
            .bg(if on { c.text_on_accent } else { c.bg_app })
            .with_animation(
                ElementId::NamedInteger(format!("{}-change", self.id).into(), changes as u64),
                motion::spring_curve(motion::SPRING_SNAPPY),
                move |d, t| {
                    let t = if changes == 0 { 1.0 } else { t };
                    d.left(px(from + (to - from) * t))
                },
            );
        let track = div()
            .flex_none()
            .relative()
            .w(px(TRACK_W))
            .h(px(TRACK_H))
            .rounded_full()
            .bg(if on { c.accent_solid } else { c.border_control })
            .child(knob);
        row(
            self.id,
            Role::Switch,
            self.label.clone(),
            &self.focus,
            self.disabled,
            self.on_click,
            &theme,
        )
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .child(track)
        .child(self.label)
    }
}

// ── radio group ─────────────────────────────────────────────────────────────

/// A radio group named `label`: one of `options`, the `selected` one filled.
/// One tab stop; wrap it with [`crate::focus::roving`] (`Axis::Both`) and
/// select in its `on_move` so arrows move and select. `on_select` handles
/// clicks.
pub fn radio_group(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    options: &[SharedString],
    selected: usize,
    list: &RovingList,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    let id: ElementId = id.into();
    let on_select = Rc::new(on_select);
    let rows = options
        .iter()
        .enumerate()
        .map(|(i, option)| {
            let is_on = i == selected;
            let on_select = on_select.clone();
            let dot = div()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.0))
                .rounded_full()
                .border_1()
                .border_color(if is_on {
                    c.accent_solid
                } else {
                    c.border_control
                })
                .when(is_on, |d| {
                    d.bg(c.accent_solid)
                        .child(div().size(px(6.0)).rounded_full().bg(c.text_on_accent))
                });
            row(
                ElementId::NamedInteger(format!("{id}-option").into(), i as u64),
                Role::RadioButton,
                option.clone(),
                &list.handle(i),
                false,
                Some(Rc::new(
                    move |_: &ClickEvent, w: &mut Window, cx: &mut App| {
                        on_select(i, w, cx);
                    },
                )),
                theme,
            )
            .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
            .aria_position_in_set(i + 1)
            .aria_size_of_set(options.len())
            .child(dot)
            .child(option.clone())
        })
        .collect::<Vec<_>>();
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(label)
        .flex()
        .flex_col()
        .gap(px(space::S0_5))
        .children(rows)
}

// ── tabs ────────────────────────────────────────────────────────────────────

/// A tab list named `label`: `tabs` in a row over a 1-px rule, the
/// `selected` one in `text.primary` over a 2-px `accent.solid` bar. One tab
/// stop; wrap it with [`crate::focus::roving`] (`Axis::Horizontal`) and
/// select in its `on_move` (tabs follow focus). Put the content in a
/// [`tab_panel`].
pub fn tabs(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tabs: &[SharedString],
    selected: usize,
    list: &RovingList,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    let id: ElementId = id.into();
    let on_select = Rc::new(on_select);
    let items = tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let is_on = i == selected;
            let on_select = on_select.clone();
            div()
                .id(ElementId::NamedInteger(
                    format!("{id}-tab").into(),
                    i as u64,
                ))
                .track_focus(&list.handle(i))
                .role(Role::Tab)
                .aria_label(tab.clone())
                .aria_selected(is_on)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(tabs.len())
                .relative()
                .flex()
                .items_center()
                .h(px(36.0))
                .px(px(space::S3))
                .rounded_t(px(radius::MD))
                .type_style(if is_on {
                    &typography::BODY_STRONG
                } else {
                    &typography::BODY
                })
                .text_color(if is_on {
                    c.text_primary
                } else {
                    c.text_secondary
                })
                .cursor_pointer()
                .hover(move |s| s.text_color(c.text_primary).bg(c.bg_hover))
                .focus_glow(theme)
                .on_click(move |_, w, cx| on_select(i, w, cx))
                .child(tab.clone())
                .when(is_on, |d| {
                    d.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left(px(space::S2))
                            .right(px(space::S2))
                            .h(px(2.0))
                            .rounded_full()
                            .bg(c.accent_solid),
                    )
                })
        })
        .collect::<Vec<_>>();
    div()
        .id(id)
        .role(Role::TabList)
        .aria_label(label)
        .flex()
        .flex_wrap()
        .gap(px(space::S1))
        .border_b_1()
        .border_color(c.border_subtle)
        .children(items)
}

/// The content of the selected tab, named like it.
pub fn tab_panel(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div().id(id).role(Role::TabPanel).aria_label(label)
}

// ── select ──────────────────────────────────────────────────────────────────

/// The button of a select: `label: value ▾` (named that way for screen
/// readers), opening a menu of choices with the current one checked
/// ([`crate::menu::ContextMenu::below`]). Set `aria_expanded` while open.
pub fn select_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    focus: &FocusHandle,
    theme: &Theme,
) -> Button {
    let (label, value) = (label.into(), value.into());
    button(id, value.clone(), ButtonStyle::Secondary, focus, theme)
        .aria_label(format!("{label}: {value}"))
        .gap(px(space::S1_5))
        .child(icon::icon(Icon::ChevronDown, theme.colors.text_secondary))
}
